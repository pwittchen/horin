//! What the UI and MCP clients do to calendars, through one code path (SPEC.md §11.2): every
//! change lands in `EventKit`, joins the undo history and shows up in the open window.

use std::collections::HashSet;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::clock::{self, DAY, MINUTE};
use crate::layout::{self, Bar, Block, Item};
use crate::model::{Account, Draft, Event, Patch, Span};
use crate::state::{AppState, lock};
use crate::undo::Step;

pub type Result<T> = std::result::Result<T, String>;

/// Who made a change: the user in horin, or an MCP client (by name).
#[derive(Debug, Clone)]
pub enum By {
    User,
    Client(String),
}

fn state(app: &AppHandle) -> &AppState {
    app.state::<AppState>().inner()
}

/// Tells the open windows; for changes by an MCP client also shows a toast.
fn announce(app: &AppHandle, by: &By, title: &str, verb: &str) {
    let _ = app.emit("calendar://changed", ());
    if let By::Client(client) = by {
        let title = if title.trim().is_empty() {
            "(No title)"
        } else {
            title.trim()
        };
        let _ = app.emit("toast", format!("{title} {verb} by {client}"));
    }
    crate::menubar::refresh(app);
}

pub async fn accounts(app: &AppHandle) -> Result<Vec<Account>> {
    let (hidden, excluded) = (state(app).hidden(), state(app).excluded());
    state(app)
        .calendars
        .run(move |store| store.accounts(&hidden, &excluded))
        .await
}

/// Events of the calendars in `allowed` (all when `None`) overlapping `[start, end)`.
pub async fn events(
    app: &AppHandle,
    start: i64,
    end: i64,
    allowed: Option<HashSet<String>>,
) -> Result<Vec<Event>> {
    let events = state(app)
        .calendars
        .run(move |store| store.events(start, end))
        .await?;
    Ok(events
        .into_iter()
        .filter(|e| crate::cache::overlaps(e, start, end))
        .filter(|e| allowed.as_ref().is_none_or(|a| a.contains(&e.calendar_id)))
        .collect())
}

/// Events of the calendars visible in the sidebar (neither hidden there nor turned off
/// in Settings), honouring `show_declined`.
pub async fn visible_events(app: &AppHandle, start: i64, end: i64) -> Result<Vec<Event>> {
    let (hidden, show_declined) = {
        let cfg = lock(&state(app).config);
        (
            cfg.calendars
                .hidden
                .iter()
                .chain(&cfg.calendars.excluded)
                .cloned()
                .collect::<HashSet<_>>(),
            cfg.view.show_declined,
        )
    };
    let events = state(app)
        .calendars
        .run(move |store| store.events(start, end))
        .await?;
    Ok(events
        .into_iter()
        .filter(|e| crate::cache::overlaps(e, start, end))
        .filter(|e| !hidden.contains(&e.calendar_id))
        .filter(|e| show_declined || !e.declined())
        .collect())
}

/// Events of a range of days, positioned for the grid (SPEC.md §13 "Threading").
#[derive(Debug, Clone, Serialize)]
pub struct RangeView {
    /// Local midnights: the start of each day and the end of the last.
    pub bounds: Vec<i64>,
    pub events: Vec<Event>,
    pub blocks: Vec<Block>,
    pub bars: Vec<Bar>,
}

/// Whether an event goes into the all-day lane rather than the time grid.
pub fn in_all_day_lane(e: &Event) -> bool {
    e.all_day || e.end - e.start >= DAY
}

pub async fn range(app: &AppHandle, first: &str, days: usize) -> Result<RangeView> {
    let first = clock::parse_date(first).ok_or_else(|| format!("invalid date: {first}"))?;
    let days = days.clamp(1, 62);
    let bounds = clock::day_bounds(first, days);
    let (start, end) = (bounds[0], bounds[days]);
    // One period before and after too, so the next period is served from the cache.
    let span = end - start;
    let all = visible_events(app, start - span, end + span).await?;
    let events: Vec<Event> = all
        .into_iter()
        .filter(|e| crate::cache::overlaps(e, start, end))
        .collect();
    let by_created = lock(&state(app).config).view.all_day_sort == "created";
    Ok(view(bounds, events, by_created))
}

/// How many events touch each of `days` days from `first`: Year view's heat map. Up to 372
/// days (a year plus the padding of its first and last week).
pub async fn day_counts(app: &AppHandle, first: &str, days: usize) -> Result<Vec<u32>> {
    let first = clock::parse_date(first).ok_or_else(|| format!("invalid date: {first}"))?;
    let days = days.clamp(1, 372);
    let bounds = clock::day_bounds(first, days);
    let events = visible_events(app, bounds[0], bounds[days]).await?;
    Ok(count_per_day(&bounds, &events))
}

/// Counts `events` per day of `bounds`; an event spanning days counts on each. Pure.
pub fn count_per_day(bounds: &[i64], events: &[Event]) -> Vec<u32> {
    let days = bounds.len() - 1;
    let mut out = vec![0; days];
    for e in events {
        let from = bounds.partition_point(|b| *b <= e.start).saturating_sub(1);
        for (d, n) in out.iter_mut().enumerate().skip(from) {
            if bounds[d] >= e.end.max(e.start + 1) {
                break;
            }
            if crate::cache::overlaps(e, bounds[d], bounds[d + 1]) {
                *n += 1;
            }
        }
    }
    out
}

/// Lays out `events` over the days of `bounds`. All-day events that start on the same day and
/// last as long are ordered by title, or oldest first with `by_created`. Pure.
pub fn view(bounds: Vec<i64>, events: Vec<Event>, by_created: bool) -> RangeView {
    let mut lane: Vec<&Event> = events.iter().filter(|e| in_all_day_lane(e)).collect();
    lane.sort_by_cached_key(|e| {
        (
            if by_created { e.created } else { 0 },
            e.title.trim().to_lowercase(),
            e.id.clone(),
        )
    });
    let days = bounds.len() - 1;
    let day_of = |ms: i64| {
        bounds
            .partition_point(|b| *b <= ms)
            .saturating_sub(1)
            .min(days - 1)
    };
    let mut items = vec![];
    let mut bar_items = vec![];
    for e in lane {
        let start_day = if e.start < bounds[0] {
            0
        } else {
            day_of(e.start)
        };
        let end_day = if e.end > bounds[days] {
            days
        } else {
            day_of((e.end - 1).max(e.start)) + 1
        };
        bar_items.push((e.id.clone(), start_day, end_day.max(start_day + 1)));
    }
    for e in events.iter().filter(|e| !in_all_day_lane(e)) {
        for day in 0..days {
            let (ds, de) = (bounds[day], bounds[day + 1]);
            if (e.end <= ds || e.start >= de) && (e.start != e.end || e.start < ds || e.start >= de)
            {
                continue;
            }
            items.push(Item {
                id: e.id.clone(),
                day,
                start_min: (e.start - ds).div_euclid(MINUTE),
                end_min: (e.end - ds).div_euclid(MINUTE),
            });
        }
    }
    let minutes: Vec<i64> = bounds.windows(2).map(|w| (w[1] - w[0]) / MINUTE).collect();
    RangeView {
        blocks: layout::layout(&items, &minutes),
        bars: layout::bars(&bar_items),
        bounds,
        events,
    }
}

pub async fn event(app: &AppHandle, id: &str) -> Result<Option<Event>> {
    let id = id.to_owned();
    state(app)
        .calendars
        .run(move |store| store.event(&id))
        .await
}

pub async fn create(app: &AppHandle, draft: Draft, by: &By) -> Result<Event> {
    let default = lock(&state(app).config).calendars.default.clone();
    let d = draft.clone();
    let event = state(app)
        .calendars
        .run(move |store| store.create(&d, &default))
        .await??;
    lock(&state(app).history).record(Step::Delete {
        id: event.id.clone(),
        draft: event.to_draft(),
    });
    announce(app, by, &event.title, "created");
    Ok(event)
}

pub async fn update(app: &AppHandle, id: &str, patch: Patch, span: Span, by: &By) -> Result<Event> {
    if patch.is_empty() {
        return event(app, id)
            .await?
            .ok_or_else(|| "That event no longer exists.".into());
    }
    let before = event(app, id)
        .await?
        .ok_or_else(|| "That event no longer exists.".to_owned())?;
    if matches!(by, By::Client(_)) && before.has_guests {
        return Err(guests_refusal(&before));
    }
    let inverse = patch.inverse(&before);
    let (id_owned, p) = (id.to_owned(), patch.clone());
    let after = state(app)
        .calendars
        .run(move |store| store.update(&id_owned, &p, span))
        .await??;
    {
        let mut history = lock(&state(app).history);
        history.rename(id, &after.id);
        history.record(Step::Patch {
            id: after.id.clone(),
            patch: inverse,
            inverse: patch,
            span,
        });
    }
    announce(app, by, &after.title, "updated");
    Ok(after)
}

fn guests_refusal(e: &Event) -> String {
    format!(
        "“{}” has other guests, so it can only be changed or deleted by the user in horin.",
        e.title
    )
}

pub async fn delete(app: &AppHandle, id: &str, span: Span, by: &By) -> Result<Event> {
    let before = event(app, id)
        .await?
        .ok_or_else(|| "That event no longer exists.".to_owned())?;
    if matches!(by, By::Client(_)) && before.has_guests {
        return Err(guests_refusal(&before));
    }
    let id_owned = id.to_owned();
    let removed = state(app)
        .calendars
        .run(move |store| store.delete(&id_owned, span))
        .await??;
    // Attendees can't be restored, so a delete of an event with guests can't be undone.
    if !removed.has_guests {
        let mut draft = removed.to_draft();
        if removed.recurring && span == Span::This {
            draft.repeat = None;
        }
        lock(&state(app).history).record(Step::Create { draft });
    }
    announce(app, by, &removed.title, "deleted");
    Ok(removed)
}

/// Runs a history step; returns the step that reverts it.
async fn run_step(app: &AppHandle, step: Step) -> Result<Step> {
    let calendars = state(app).calendars.clone();
    let default = lock(&state(app).config).calendars.default.clone();
    match step {
        Step::Delete { id, draft } => {
            calendars
                .run(move |store| store.delete(&id, Span::This))
                .await??;
            Ok(Step::Create { draft })
        }
        Step::Create { draft } => {
            let d = draft.clone();
            let e = calendars
                .run(move |store| store.create(&d, &default))
                .await??;
            Ok(Step::Delete { id: e.id, draft })
        }
        Step::Patch {
            id,
            patch,
            inverse,
            span,
        } => {
            let (i, p) = (id.clone(), patch.clone());
            let e = calendars
                .run(move |store| store.update(&i, &p, span))
                .await??;
            lock(&state(app).history).rename(&id, &e.id);
            Ok(Step::Patch {
                id: e.id,
                patch: inverse,
                inverse: patch,
                span,
            })
        }
    }
}

/// Undoes the last change; returns what was undone ("Delete", "Edit", …), or `None`.
pub async fn undo(app: &AppHandle) -> Result<Option<String>> {
    let Some(step) = lock(&state(app).history).take_undo() else {
        return Ok(None);
    };
    let label = step.label();
    let inverse = run_step(app, step).await?;
    lock(&state(app).history).undone(inverse);
    announce(app, &By::User, "", "");
    Ok(Some(label.into()))
}

pub async fn redo(app: &AppHandle) -> Result<Option<String>> {
    let Some(step) = lock(&state(app).history).take_redo() else {
        return Ok(None);
    };
    let label = step.label();
    let inverse = run_step(app, step).await?;
    lock(&state(app).history).redone(inverse);
    announce(app, &By::User, "", "");
    Ok(Some(label.into()))
}

/// Text search over ±1 year in `allowed` calendars (visible ones when `None`).
pub async fn search(
    app: &AppHandle,
    query: &str,
    allowed: Option<HashSet<String>>,
) -> Result<Vec<Event>> {
    let now = clock::now_ms();
    let (start, end) = (now - 365 * DAY, now + 366 * DAY);
    let events = match allowed {
        Some(a) => events(app, start, end, Some(a)).await?,
        None => visible_events(app, start, end).await?,
    };
    Ok(crate::search::search(&events, query, now))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests_support::event;

    fn ev(id: &str, start: i64, end: i64, all_day: bool) -> Event {
        let mut e = event();
        e.id = id.into();
        e.start = start;
        e.end = end;
        e.all_day = all_day;
        e
    }

    #[test]
    fn view_splits_lanes() {
        let h = 60 * MINUTE;
        let bounds: Vec<i64> = (0..=3).map(|i| i * DAY).collect();
        let v = view(
            bounds,
            vec![
                ev("timed", 9 * h, 10 * h, false),
                ev("overnight", DAY + 22 * h, 2 * DAY + 2 * h, false),
                ev("allday", DAY, 3 * DAY, true),
                ev("long", -DAY, DAY + h, false),
            ],
            false,
        );
        let blocks: Vec<_> = v.blocks.iter().map(|b| (b.id.as_str(), b.day)).collect();
        assert!(blocks.contains(&("timed", 0)));
        assert!(blocks.contains(&("overnight", 1)));
        assert!(blocks.contains(&("overnight", 2)));
        let bar = |id: &str| {
            v.bars
                .iter()
                .find(|b| b.id == id)
                .map(|b| (b.start_day, b.end_day))
        };
        assert_eq!(bar("allday"), Some((1, 3)));
        assert_eq!(bar("long"), Some((0, 2)));
        assert_eq!(bar("timed"), None);
    }

    #[test]
    fn all_day_events_are_ordered_by_title_or_creation() {
        let bounds: Vec<i64> = (0..=1).map(|i| i * DAY).collect();
        let named = |id: &str, title: &str, created: i64| {
            let mut e = ev(id, 0, DAY, true);
            e.title = title.into();
            e.created = created;
            e
        };
        let events = vec![
            named("1", "trash", 30),
            named("2", "Birthday", 20),
            named("3", "Zoo", 10),
        ];
        let order = |by_created: bool| {
            let mut bars = view(bounds.clone(), events.clone(), by_created).bars;
            bars.sort_by_key(|b| b.row);
            bars.into_iter().map(|b| b.id).collect::<Vec<_>>()
        };
        assert_eq!(order(false), ["2", "1", "3"]);
        assert_eq!(order(true), ["3", "2", "1"]);
    }

    #[test]
    fn counts_per_day() {
        let h = 60 * MINUTE;
        let bounds: Vec<i64> = (0..=4).map(|i| i * DAY).collect();
        let counts = count_per_day(
            &bounds,
            &[
                ev("a", 9 * h, 10 * h, false),
                ev("b", 11 * h, 12 * h, false),
                ev("overnight", DAY + 22 * h, 2 * DAY + 2 * h, false),
                ev("allday", 2 * DAY, 4 * DAY, true),
                ev("before", -2 * DAY, DAY + h, false),
                ev("instant", 3 * DAY + h, 3 * DAY + h, false),
                ev("ends-at-midnight", 23 * h, DAY, false),
            ],
        );
        assert_eq!(counts, vec![4, 2, 2, 2]);
    }
}
