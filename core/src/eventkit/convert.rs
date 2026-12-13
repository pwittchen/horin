//! `EKEvent` / `EKCalendar` / `EKSource` ⇄ model (`NSDate`, colors, recurrence rules).

use std::fmt::Write as _;

use objc2::AnyThread;
use objc2::rc::Retained;
use objc2_app_kit::NSColorSpace;
use objc2_event_kit::{
    EKAlarm, EKCalendar, EKCalendarType, EKEvent, EKEventAvailability, EKEventStatus,
    EKParticipant, EKParticipantRole, EKParticipantStatus, EKRecurrenceDayOfWeek, EKRecurrenceEnd,
    EKRecurrenceFrequency, EKRecurrenceRule, EKSource, EKSourceType, EKWeekday,
};
use objc2_foundation::{NSArray, NSDate, NSString};

use crate::clock;
use crate::conference;
use crate::model::{Event, Participant, Repeat};

pub fn date(ms: i64) -> Retained<NSDate> {
    #[allow(clippy::cast_precision_loss)]
    NSDate::dateWithTimeIntervalSince1970(ms as f64 / 1000.0)
}

pub fn ms(date: &NSDate) -> i64 {
    #[allow(clippy::cast_possible_truncation)]
    let ms = (date.timeIntervalSince1970() * 1000.0).round() as i64;
    ms
}

fn string(s: Option<Retained<NSString>>) -> String {
    s.map(|s| s.to_string()).unwrap_or_default()
}

pub fn ns(s: &str) -> Retained<NSString> {
    NSString::from_str(s)
}

/// The calendar's color as `#rrggbb`.
pub fn color(calendar: &EKCalendar) -> String {
    // SAFETY: reading a calendar's color has no preconditions.
    let color = unsafe { calendar.color() };
    let Some(rgb) = color.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace()) else {
        return "#8a8a8f".into();
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let c = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}",
        c(rgb.redComponent()),
        c(rgb.greenComponent()),
        c(rgb.blueComponent())
    )
}

/// Whether events can be created / changed in the calendar.
pub fn writable(calendar: &EKCalendar) -> bool {
    // SAFETY: plain property reads.
    unsafe {
        calendar.allowsContentModifications()
            && !calendar.isSubscribed()
            && calendar.r#type() != EKCalendarType::Birthday
    }
}

/// `caldav`, `exchange`, `icloud`, `local`, `subscribed`, `birthdays` or `other`.
pub fn source_kind(source: &EKSource) -> &'static str {
    // SAFETY: plain property reads.
    let (kind, title) = unsafe { (source.sourceType(), source.title().to_string()) };
    match kind {
        EKSourceType::Local => "local",
        EKSourceType::Exchange => "exchange",
        EKSourceType::MobileMe => "icloud",
        EKSourceType::CalDAV if title.eq_ignore_ascii_case("icloud") => "icloud",
        EKSourceType::CalDAV => "caldav",
        EKSourceType::Subscribed => "subscribed",
        EKSourceType::Birthdays => "birthdays",
        _ => "other",
    }
}

/// Sort key for accounts (SPEC.md §4.2): `CalDAV` / Exchange alphabetically, then iCloud,
/// On My Mac, Subscribed, Birthdays.
pub fn source_rank(kind: &str) -> u8 {
    match kind {
        "caldav" | "exchange" => 0,
        "icloud" => 1,
        "local" => 2,
        "subscribed" => 3,
        "birthdays" => 4,
        _ => 5,
    }
}

/// The key of an occurrence: its original date, stable when the occurrence is moved.
pub fn occurrence_ms(event: &EKEvent) -> i64 {
    // SAFETY: plain property reads.
    unsafe {
        event
            .occurrenceDate()
            .map_or_else(|| ms(&event.startDate()), |d| ms(&d))
    }
}

pub fn event_id(event: &EKEvent) -> String {
    // SAFETY: plain property reads.
    let item = unsafe { event.calendarItemIdentifier() }.to_string();
    format!("{item}@{}", occurrence_ms(event) / 1000)
}

/// Splits an event id into the item identifier and the occurrence start (ms).
pub fn parse_id(id: &str) -> Option<(&str, i64)> {
    let (item, secs) = id.rsplit_once('@')?;
    Some((item, secs.parse::<i64>().ok()? * 1000))
}

fn participant(p: &EKParticipant) -> Participant {
    // SAFETY: plain property reads.
    unsafe {
        let url = p
            .URL()
            .absoluteString()
            .map(|s| s.to_string())
            .unwrap_or_default();
        let email = url
            .strip_prefix("mailto:")
            .map(|s| s.split('?').next().unwrap_or(s).to_owned())
            .unwrap_or_default();
        let name = string(p.name());
        Participant {
            name: if name.is_empty() { email.clone() } else { name },
            email,
            status: participant_status(p.participantStatus()).into(),
            role: match p.participantRole() {
                EKParticipantRole::Required => "required",
                EKParticipantRole::Optional => "optional",
                EKParticipantRole::Chair => "chair",
                EKParticipantRole::NonParticipant => "non-participant",
                _ => "unknown",
            }
            .into(),
            me: p.isCurrentUser(),
        }
    }
}

fn participant_status(s: EKParticipantStatus) -> &'static str {
    match s {
        EKParticipantStatus::Pending => "pending",
        EKParticipantStatus::Accepted => "accepted",
        EKParticipantStatus::Declined => "declined",
        EKParticipantStatus::Tentative => "tentative",
        EKParticipantStatus::Delegated => "delegated",
        EKParticipantStatus::Completed => "completed",
        EKParticipantStatus::InProcess => "in-process",
        _ => "unknown",
    }
}

/// Minutes before the start for each alarm.
fn alarms(event: &EKEvent, start: i64) -> Vec<i64> {
    // SAFETY: plain property reads.
    let Some(list) = (unsafe { event.alarms() }) else {
        return vec![];
    };
    let mut out: Vec<i64> = list
        .iter()
        .map(|a| unsafe {
            match a.absoluteDate() {
                Some(d) => (start - ms(&d)) / clock::MINUTE,
                #[allow(clippy::cast_possible_truncation)]
                None => (-a.relativeOffset() / 60.0).round() as i64,
            }
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

fn weekday_name(day: EKWeekday) -> &'static str {
    match day {
        EKWeekday::Sunday => "Sunday",
        EKWeekday::Monday => "Monday",
        EKWeekday::Tuesday => "Tuesday",
        EKWeekday::Wednesday => "Wednesday",
        EKWeekday::Thursday => "Thursday",
        EKWeekday::Friday => "Friday",
        _ => "Saturday",
    }
}

/// The simple rule horin understands, and a readable summary of any rule.
fn repeat(event: &EKEvent) -> (Option<Repeat>, String) {
    // SAFETY: plain property reads.
    unsafe {
        let Some(rule) = event.recurrenceRules().and_then(|r| r.firstObject()) else {
            return (None, String::new());
        };
        let interval = rule.interval().max(1);
        let days: Vec<EKWeekday> = rule
            .daysOfTheWeek()
            .map(|d| d.iter().map(|d| d.dayOfTheWeek()).collect())
            .unwrap_or_default();
        let until = rule
            .recurrenceEnd()
            .and_then(|e| e.endDate())
            .map(|d| clock::start_of_day(ms(&d)));
        let count = rule.recurrenceEnd().map_or(0, |e| e.occurrenceCount());
        let weekdays = days.len() == 5
            && [
                EKWeekday::Monday,
                EKWeekday::Tuesday,
                EKWeekday::Wednesday,
                EKWeekday::Thursday,
                EKWeekday::Friday,
            ]
            .iter()
            .all(|d| days.contains(d));
        let freq = rule.frequency();
        let (simple, mut summary) = match freq {
            EKRecurrenceFrequency::Daily if interval == 1 => (Some("daily"), "Daily".to_owned()),
            EKRecurrenceFrequency::Daily => (None, format!("Every {interval} days")),
            EKRecurrenceFrequency::Weekly if weekdays && interval == 1 => {
                (Some("weekdays"), "Every weekday".to_owned())
            }
            EKRecurrenceFrequency::Weekly => {
                let on = if days.is_empty() {
                    clock::weekday_name(clock::local_date(ms(&event.startDate()))).to_owned()
                } else {
                    days.iter()
                        .map(|d| weekday_name(*d))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                if interval == 1 {
                    (
                        (days.len() <= 1).then_some("weekly"),
                        format!("Weekly on {on}"),
                    )
                } else if interval == 2 {
                    (
                        (days.len() <= 1).then_some("biweekly"),
                        format!("Every 2 weeks on {on}"),
                    )
                } else {
                    (None, format!("Every {interval} weeks on {on}"))
                }
            }
            EKRecurrenceFrequency::Monthly if interval == 1 => {
                (Some("monthly"), "Monthly".to_owned())
            }
            EKRecurrenceFrequency::Monthly => (None, format!("Every {interval} months")),
            EKRecurrenceFrequency::Yearly if interval == 1 => (Some("yearly"), "Yearly".to_owned()),
            _ => (None, format!("Every {interval} years")),
        };
        if let Some(until) = until {
            let _ = write!(
                summary,
                ", until {}",
                clock::date_style().format(clock::local_date(until), true, "%b %-d, %Y")
            );
        } else if count > 0 {
            let _ = write!(summary, ", {count} times");
        }
        let simple = simple.filter(|_| count == 0).map(|freq| Repeat {
            freq: freq.into(),
            until,
        });
        (simple, summary)
    }
}

/// Converts an event; `calendar_info` gives the calendar's color and writability.
pub fn event(e: &EKEvent) -> Event {
    // SAFETY: plain property reads on an event of the store's thread.
    unsafe {
        let all_day = e.isAllDay();
        let mut start = ms(&e.startDate());
        let mut end = ms(&e.endDate());
        if all_day {
            start = clock::start_of_day(start);
            // EventKit ends all-day events at 23:59:59 of the last day.
            end = clock::end_of_day((end - 1).max(start));
        }
        let calendar = e.calendar();
        let (calendar_id, calendar_title, color, writable) = calendar.as_ref().map_or_else(
            || (String::new(), String::new(), "#8a8a8f".to_owned(), false),
            |c| {
                (
                    c.calendarIdentifier().to_string(),
                    c.title().to_string(),
                    color(c),
                    writable(c),
                )
            },
        );
        let attendees: Vec<Participant> = e
            .attendees()
            .map(|list| list.iter().map(|p| participant(&p)).collect())
            .unwrap_or_default();
        let organizer = e.organizer().map(|p| participant(&p));
        let my_status = attendees.iter().find(|p| p.me).map(|p| p.status.clone());
        let i_organize = organizer.as_ref().is_none_or(|o| o.me);
        let has_guests = attendees.iter().any(|p| !p.me);
        let location = string(e.location());
        let url = e
            .URL()
            .and_then(|u| u.absoluteString())
            .map(|s| s.to_string())
            .unwrap_or_default();
        let notes = string(e.notes());
        let (repeat, repeat_summary) = repeat(e);
        let title = e.title().to_string();
        let mut attendees = attendees;
        // Organizer first (SPEC.md §6.5).
        if let Some(o) = &organizer {
            attendees.sort_by_key(|p| p.email != o.email);
        }
        Event {
            id: event_id(e),
            external_id: string(e.calendarItemExternalIdentifier()),
            title,
            start,
            end,
            all_day,
            calendar_id,
            calendar: calendar_title,
            color,
            writable,
            conference: conference::detect(&url, &location, &notes),
            location,
            url,
            notes,
            availability: match e.availability() {
                EKEventAvailability::Free => "free",
                EKEventAvailability::Tentative => "tentative",
                EKEventAvailability::Unavailable => "unavailable",
                _ => "busy",
            }
            .into(),
            status: match e.status() {
                EKEventStatus::Confirmed => "confirmed",
                EKEventStatus::Tentative => "tentative",
                EKEventStatus::Canceled => "cancelled",
                _ => "none",
            }
            .into(),
            my_status,
            organizer,
            attendees,
            i_organize,
            has_guests,
            recurring: e.hasRecurrenceRules(),
            repeat,
            repeat_summary,
            alarms: alarms(e, start),
            time_zone: e
                .timeZone()
                .map(|t| t.name().to_string())
                .unwrap_or_default(),
            created: e.creationDate().map_or(0, |d| ms(&d)),
        }
    }
}

/// Replaces the alerts: one alarm `minutes` before the start for each (negative = after the
/// start, as all-day events use); empty removes them all.
pub fn set_alerts(e: &EKEvent, minutes: &[i64]) {
    let mut list = minutes.to_vec();
    list.sort_unstable();
    list.dedup();
    // SAFETY: setting properties of an event owned by this thread's store.
    unsafe {
        if list.is_empty() {
            e.setAlarms(None);
            return;
        }
        #[allow(clippy::cast_precision_loss)]
        let alarms: Vec<_> = list
            .iter()
            .map(|&m| EKAlarm::alarmWithRelativeOffset(-(m as f64) * 60.0))
            .collect();
        e.setAlarms(Some(&NSArray::from_retained_slice(&alarms)));
    }
}

/// Sets the repeat rule; `None` or `freq = "never"` removes it.
pub fn set_repeat(e: &EKEvent, repeat: Option<&Repeat>) {
    // SAFETY: building rules and setting properties of an event owned by this thread's store.
    unsafe {
        let Some(r) = repeat.filter(|r| r.freq != "never") else {
            e.setRecurrenceRules(None);
            return;
        };
        let end = r.until.map(|until| {
            // The whole last day is included.
            EKRecurrenceEnd::recurrenceEndWithEndDate(&date(clock::end_of_day(until) - 1000))
        });
        let end = end.as_deref();
        let rule = match r.freq.as_str() {
            "weekdays" => {
                let days: Vec<Retained<EKRecurrenceDayOfWeek>> = [
                    EKWeekday::Monday,
                    EKWeekday::Tuesday,
                    EKWeekday::Wednesday,
                    EKWeekday::Thursday,
                    EKWeekday::Friday,
                ]
                .into_iter()
                .map(|d| EKRecurrenceDayOfWeek::dayOfWeek(d))
                .collect();
                let days = NSArray::from_retained_slice(&days);
                EKRecurrenceRule::initRecurrenceWithFrequency_interval_daysOfTheWeek_daysOfTheMonth_monthsOfTheYear_weeksOfTheYear_daysOfTheYear_setPositions_end(
                    EKRecurrenceRule::alloc(),
                    EKRecurrenceFrequency::Weekly,
                    1,
                    Some(&days),
                    None,
                    None,
                    None,
                    None,
                    None,
                    end,
                )
            }
            freq => {
                let frequency = match freq {
                    "daily" => EKRecurrenceFrequency::Daily,
                    "monthly" => EKRecurrenceFrequency::Monthly,
                    "yearly" => EKRecurrenceFrequency::Yearly,
                    _ => EKRecurrenceFrequency::Weekly,
                };
                EKRecurrenceRule::initRecurrenceWithFrequency_interval_end(
                    EKRecurrenceRule::alloc(),
                    frequency,
                    if freq == "biweekly" { 2 } else { 1 },
                    end,
                )
            }
        };
        e.setRecurrenceRules(Some(&NSArray::from_retained_slice(&[rule])));
    }
}

pub fn set_availability(e: &EKEvent, availability: &str) {
    let value = if availability == "free" {
        EKEventAvailability::Free
    } else {
        EKEventAvailability::Busy
    };
    // SAFETY: setting a property of an event owned by this thread's store.
    unsafe { e.setAvailability(value) };
}

/// Sets start, end and all-day; `end` is exclusive (midnight after the last day for all-day).
pub fn set_times(e: &EKEvent, start: i64, end: i64, all_day: bool) {
    // SAFETY: setting properties of an event owned by this thread's store.
    unsafe {
        e.setAllDay(all_day);
        if all_day {
            let start = clock::start_of_day(start);
            let end = clock::end_of_day((end - 1).max(start));
            e.setStartDate(Some(&date(start)));
            e.setEndDate(Some(&date(end - 1000)));
        } else {
            e.setStartDate(Some(&date(start)));
            e.setEndDate(Some(&date(end.max(start))));
        }
    }
}

pub fn set_text(
    e: &EKEvent,
    title: Option<&str>,
    location: Option<&str>,
    url: Option<&str>,
    notes: Option<&str>,
) {
    // SAFETY: setting properties of an event owned by this thread's store.
    unsafe {
        if let Some(t) = title {
            e.setTitle(Some(&ns(t)));
        }
        if let Some(l) = location {
            e.setLocation((!l.is_empty()).then(|| ns(l)).as_deref());
        }
        if let Some(u) = url {
            let parsed = (!u.trim().is_empty())
                .then(|| objc2_foundation::NSURL::URLWithString(&ns(u.trim())))
                .flatten();
            e.setURL(parsed.as_deref());
        }
        if let Some(n) = notes {
            e.setNotes((!n.is_empty()).then(|| ns(n)).as_deref());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_roundtrip() {
        assert_eq!(
            parse_id("ABC-123@1764000000"),
            Some(("ABC-123", 1_764_000_000_000))
        );
        assert_eq!(parse_id("a@b@5"), Some(("a@b", 5000)));
        assert_eq!(parse_id("nope"), None);
        assert_eq!(parse_id("x@y"), None);
    }

    #[test]
    fn dates_roundtrip() {
        assert_eq!(ms(&date(1_764_000_123_000)), 1_764_000_123_000);
    }

    #[test]
    fn account_order() {
        let mut kinds = [
            "birthdays",
            "local",
            "caldav",
            "subscribed",
            "icloud",
            "exchange",
        ];
        kinds.sort_by_key(|k| source_rank(k));
        assert_eq!(
            kinds,
            [
                "caldav",
                "exchange",
                "icloud",
                "local",
                "subscribed",
                "birthdays"
            ]
        );
    }
}
