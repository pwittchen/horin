//! The one shared `EKEventStore` (SPEC.md §4.1), owned by a dedicated calendar thread.
//! Commands, the menu bar and the MCP server send it jobs over a channel and await the reply,
//! so no UI thread ever blocks on `EventKit`.

pub mod convert;
pub mod observer;

use std::collections::{HashMap, HashSet};
use std::sync::mpsc;

use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2_event_kit::{
    EKAuthorizationStatus, EKCalendar, EKEntityType, EKEvent, EKEventStore, EKSpan,
};
use objc2_foundation::{NSArray, NSError};

use crate::cache::RangeCache;
use crate::clock;
use crate::model::{Access, Account, Calendar, Draft, Event, Patch, Span};

type Job = Box<dyn FnOnce(&mut Store) + Send>;

/// Handle to the calendar thread; cheap to clone.
#[derive(Clone)]
pub struct Calendars {
    tx: mpsc::Sender<Job>,
}

impl Calendars {
    /// Starts the calendar thread with its store.
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name("calendar".into())
            .spawn(move || {
                let mut store = Store::new();
                for job in rx {
                    // Autorelease the Objective-C temporaries of each job.
                    objc2::rc::autoreleasepool(|_| job(&mut store));
                }
            })
            .expect("cannot start the calendar thread");
        Self { tx }
    }

    /// Runs `f` on the calendar thread and returns its result.
    pub async fn run<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Store) -> T + Send + 'static,
    ) -> Result<T, String> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.tx
            .send(Box::new(move |store| {
                let _ = tx.send(f(store));
            }))
            .map_err(|_| "calendar thread stopped".to_owned())?;
        rx.await.map_err(|_| "calendar thread stopped".to_owned())
    }

    /// Queues `f` without waiting for it.
    pub fn spawn(&self, f: impl FnOnce(&mut Store) + Send + 'static) {
        let _ = self.tx.send(Box::new(f));
    }
}

pub struct Store {
    ek: Retained<EKEventStore>,
    cache: RangeCache,
}

fn error(e: &NSError) -> String {
    e.localizedDescription().to_string()
}

pub fn access() -> Access {
    // SAFETY: a class method without preconditions.
    let status = unsafe { EKEventStore::authorizationStatusForEntityType(EKEntityType::Event) };
    match status {
        EKAuthorizationStatus::FullAccess => Access::Granted,
        EKAuthorizationStatus::WriteOnly => Access::WriteOnly,
        EKAuthorizationStatus::Denied => Access::Denied,
        EKAuthorizationStatus::Restricted => Access::Restricted,
        _ => Access::NotDetermined,
    }
}

impl Store {
    fn new() -> Self {
        // SAFETY: creating an event store has no preconditions.
        let ek = unsafe { EKEventStore::new() };
        Self {
            ek,
            cache: RangeCache::new(16),
        }
    }

    /// Asks for full access; `done` gets whether it was granted (on some `EventKit` thread).
    pub fn request_access(&self, done: impl Fn(bool) + Send + Sync + 'static) {
        let block = block2::RcBlock::new(move |granted: Bool, _err: *mut NSError| {
            done(granted.as_bool());
        });
        // SAFETY: the block lives as long as EventKit keeps it (it is copied by the callee).
        unsafe {
            self.ek
                .requestFullAccessToEventsWithCompletion(block2::RcBlock::as_ptr(&block));
        }
    }

    /// Forgets cached events and reloads the store's objects (after a change notification).
    pub fn invalidate(&mut self) {
        self.cache.clear();
    }

    /// Re-reads everything from the database, e.g. after access was granted.
    pub fn reset(&mut self) {
        // SAFETY: called on the store's own thread.
        unsafe { self.ek.reset() };
        self.cache.clear();
    }

    /// Asks macOS to pull from the servers now.
    pub fn refresh(&self) {
        // SAFETY: called on the store's own thread.
        unsafe { self.ek.refreshSourcesIfNecessary() };
    }

    fn calendars(&self) -> Retained<NSArray<EKCalendar>> {
        // SAFETY: called on the store's own thread.
        unsafe { self.ek.calendarsForEntityType(EKEntityType::Event) }
    }

    fn calendar(&self, id: &str) -> Option<Retained<EKCalendar>> {
        // SAFETY: called on the store's own thread.
        unsafe { self.ek.calendarWithIdentifier(&convert::ns(id)) }
    }

    /// Accounts with their calendars, sorted as in SPEC.md §4.2.
    pub fn accounts(&self, hidden: &HashSet<String>, excluded: &HashSet<String>) -> Vec<Account> {
        let mut accounts: HashMap<String, Account> = HashMap::new();
        for cal in &self.calendars() {
            // SAFETY: plain property reads.
            let (source, id, title) = unsafe {
                (
                    cal.source(),
                    cal.calendarIdentifier().to_string(),
                    cal.title().to_string(),
                )
            };
            let (source_id, source_title, kind) = source.as_ref().map_or_else(
                || ("other".to_owned(), "Other".to_owned(), "other"),
                |s| unsafe {
                    (
                        s.sourceIdentifier().to_string(),
                        s.title().to_string(),
                        convert::source_kind(s),
                    )
                },
            );
            let title_for_account = match kind {
                "local" => "On My Mac".to_owned(),
                "subscribed" => "Subscribed".to_owned(),
                "birthdays" => "Birthdays".to_owned(),
                _ => source_title,
            };
            let account = accounts
                .entry(source_id.clone())
                .or_insert_with(|| Account {
                    id: source_id.clone(),
                    title: title_for_account,
                    kind: kind.into(),
                    calendars: vec![],
                });
            account.calendars.push(Calendar {
                visible: !hidden.contains(&id) && !excluded.contains(&id),
                excluded: excluded.contains(&id),
                id,
                title,
                color: convert::color(&cal),
                writable: convert::writable(&cal),
                account_id: source_id,
                account: account.title.clone(),
            });
        }
        let mut list: Vec<Account> = accounts.into_values().collect();
        for a in &mut list {
            a.calendars.sort_by_key(|c| c.title.to_lowercase());
        }
        list.sort_by(|a, b| {
            convert::source_rank(&a.kind)
                .cmp(&convert::source_rank(&b.kind))
                .then(a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        });
        list
    }

    /// All calendars' events overlapping `[start, end)`, cached per range.
    pub fn events(&mut self, start: i64, end: i64) -> Vec<Event> {
        if let Some(hit) = self.cache.get(start, end) {
            return hit;
        }
        let events = self.fetch(start, end, None);
        self.cache.put(start, end, events.clone());
        events
    }

    fn fetch(&self, start: i64, end: i64, calendars: Option<&NSArray<EKCalendar>>) -> Vec<Event> {
        // SAFETY: the predicate comes from this store, on its own thread.
        let found = unsafe {
            let predicate = self.ek.predicateForEventsWithStartDate_endDate_calendars(
                &convert::date(start),
                &convert::date(end),
                calendars,
            );
            self.ek.eventsMatchingPredicate(&predicate)
        };
        let mut events: Vec<Event> = found
            .iter()
            .map(|e| convert::event(&e))
            .filter(|e| {
                e.end > start && e.start < end
                    || (e.start == e.end && e.start >= start && e.start < end)
            })
            .collect();
        events.sort_by(|a, b| {
            a.start
                .cmp(&b.start)
                .then(b.end.cmp(&a.end))
                .then(a.id.cmp(&b.id))
        });
        events
    }

    /// Finds the occurrence an id names.
    fn find(&self, id: &str) -> Option<Retained<EKEvent>> {
        let (item, occurrence) = convert::parse_id(id)?;
        // SAFETY: called on the store's own thread.
        let master = unsafe { self.ek.calendarItemWithIdentifier(&convert::ns(item)) }?;
        let master: Retained<EKEvent> = master.downcast().ok()?;
        // SAFETY: plain property reads and a predicate from this store.
        unsafe {
            if !master.hasRecurrenceRules() && convert::occurrence_ms(&master) == occurrence {
                return Some(master);
            }
            let calendar = master.calendar()?;
            let calendars = NSArray::from_retained_slice(&[calendar]);
            let predicate = self.ek.predicateForEventsWithStartDate_endDate_calendars(
                &convert::date(occurrence - 2 * clock::DAY),
                &convert::date(occurrence + 2 * clock::DAY),
                Some(&calendars),
            );
            let found = self.ek.eventsMatchingPredicate(&predicate);
            let hit = found.iter().find(|e| {
                e.calendarItemIdentifier().to_string() == item
                    && convert::occurrence_ms(e) == occurrence
            });
            hit.or_else(|| (!master.hasRecurrenceRules()).then_some(master))
        }
    }

    pub fn event(&self, id: &str) -> Option<Event> {
        self.find(id).map(|e| convert::event(&e))
    }

    /// The calendar new events go to: `preferred` when it is writable, else the system default.
    pub fn default_calendar(&self, preferred: &str) -> Option<Retained<EKCalendar>> {
        if !preferred.is_empty()
            && let Some(c) = self.calendar(preferred)
            && convert::writable(&c)
        {
            return Some(c);
        }
        // SAFETY: called on the store's own thread.
        unsafe { self.ek.defaultCalendarForNewEvents() }
            .filter(|c| convert::writable(c))
            .or_else(|| self.calendars().iter().find(|c| convert::writable(c)))
    }

    pub fn default_calendar_id(&self, preferred: &str) -> Option<String> {
        self.default_calendar(preferred)
            .map(|c| unsafe { c.calendarIdentifier() }.to_string())
    }

    fn writable_calendar(&self, id: &str) -> Result<Retained<EKCalendar>, String> {
        let cal = self
            .calendar(id)
            .ok_or_else(|| "That calendar no longer exists.".to_owned())?;
        if !convert::writable(&cal) {
            let title = unsafe { cal.title() };
            return Err(format!("Calendar “{title}” is read-only."));
        }
        Ok(cal)
    }

    /// Creates an event; returns it as saved.
    pub fn create(&mut self, draft: &Draft, default_calendar: &str) -> Result<Event, String> {
        let calendar = match draft.calendar_id.as_deref().filter(|c| !c.is_empty()) {
            Some(id) => self.writable_calendar(id)?,
            None => self
                .default_calendar(default_calendar)
                .ok_or_else(|| "There is no writable calendar.".to_owned())?,
        };
        // SAFETY: a new event of this store, on its own thread.
        let e = unsafe { EKEvent::eventWithEventStore(&self.ek) };
        unsafe { e.setCalendar(Some(&calendar)) };
        let end = if draft.end > draft.start {
            draft.end
        } else if draft.all_day {
            draft.start + clock::DAY
        } else {
            draft.start + 30 * clock::MINUTE
        };
        convert::set_times(&e, draft.start, end, draft.all_day);
        convert::set_text(
            &e,
            Some(draft.title.trim()),
            Some(&draft.location),
            Some(&draft.url),
            Some(&draft.notes),
        );
        if let Some(a) = &draft.alerts {
            convert::set_alerts(&e, a);
        }
        convert::set_repeat(&e, draft.repeat.as_ref());
        if let Some(a) = &draft.availability {
            convert::set_availability(&e, a);
        }
        // SAFETY: saving an event of this store, on its own thread.
        unsafe {
            self.ek
                .saveEvent_span_commit_error(&e, EKSpan::ThisEvent, true)
        }
        .map_err(|err| error(&err))?;
        self.cache.clear();
        Ok(convert::event(&e))
    }

    /// Changes an event; returns it as saved (its id changes when its start moves).
    pub fn update(&mut self, id: &str, patch: &Patch, span: Span) -> Result<Event, String> {
        let e = self
            .find(id)
            .ok_or_else(|| "That event no longer exists.".to_owned())?;
        let current = convert::event(&e);
        if !current.writable {
            return Err(format!("Calendar “{}” is read-only.", current.calendar));
        }
        if let Some(cal) = patch
            .calendar_id
            .as_deref()
            .filter(|c| *c != current.calendar_id)
        {
            let cal = self.writable_calendar(cal)?;
            unsafe { e.setCalendar(Some(&cal)) };
        }
        if patch.start.is_some() || patch.end.is_some() || patch.all_day.is_some() {
            let all_day = patch.all_day.unwrap_or(current.all_day);
            let start = patch.start.unwrap_or(current.start);
            let end = patch.end.unwrap_or_else(|| {
                if all_day && !current.all_day {
                    clock::end_of_day(start)
                } else if !all_day && current.all_day {
                    start + clock::HOUR
                } else {
                    start + (current.end - current.start)
                }
            });
            convert::set_times(&e, start, end, all_day);
        }
        convert::set_text(
            &e,
            patch.title.as_deref().map(str::trim),
            patch.location.as_deref(),
            patch.url.as_deref(),
            patch.notes.as_deref(),
        );
        if let Some(a) = &patch.alerts {
            convert::set_alerts(&e, a);
        }
        if let Some(r) = &patch.repeat {
            convert::set_repeat(&e, Some(r));
        }
        if let Some(a) = &patch.availability {
            convert::set_availability(&e, a);
        }
        // Changing the repeat rule itself always applies to future events (SPEC.md §8.2).
        let span = if patch.changes_repeat() || span == Span::Future {
            EKSpan::FutureEvents
        } else {
            EKSpan::ThisEvent
        };
        // SAFETY: saving an event of this store, on its own thread.
        let saved = unsafe { self.ek.saveEvent_span_commit_error(&e, span, true) };
        if let Err(err) = saved {
            unsafe { e.rollback() };
            return Err(error(&err));
        }
        self.cache.clear();
        Ok(convert::event(&e))
    }

    /// Deletes an event (or this and the following occurrences).
    pub fn delete(&mut self, id: &str, span: Span) -> Result<Event, String> {
        let e = self
            .find(id)
            .ok_or_else(|| "That event no longer exists.".to_owned())?;
        let current = convert::event(&e);
        if !current.writable {
            return Err(format!("Calendar “{}” is read-only.", current.calendar));
        }
        let span = match span {
            Span::This => EKSpan::ThisEvent,
            Span::Future => EKSpan::FutureEvents,
        };
        // SAFETY: removing an event of this store, on its own thread.
        unsafe { self.ek.removeEvent_span_commit_error(&e, span, true) }
            .map_err(|err| error(&err))?;
        self.cache.clear();
        Ok(current)
    }

    /// The account titles (for the "no accounts" onboarding state).
    pub fn has_calendars(&self) -> bool {
        self.calendars().count() > 0
    }
}
