//! Free-slot search for the `find_free_time` MCP tool (SPEC.md §11.3). Pure.
//!
//! Busy time is the union of the given busy intervals; free slots are the gaps of at least
//! `duration` inside the range, optionally clipped to working hours on each day.

use crate::model::Event;

/// A half-open interval of milliseconds since the epoch.
pub type Interval = (i64, i64);

/// Whether `e` takes up time. Cancelled and declined events never do. Timed events do unless
/// they are marked free. All-day events are skipped (birthdays, holidays of subscribed
/// calendars), except in `all_day_calendars` (`[calendars] busy_all_day`) or when `all_day` is
/// set: then they block their whole days, even when marked free, since holiday calendars mark
/// their events free.
pub fn is_busy(e: &Event, all_day_calendars: &[String], all_day: bool) -> bool {
    if e.cancelled() || e.declined() {
        return false;
    }
    if e.all_day {
        return all_day || all_day_calendars.contains(&e.calendar_id);
    }
    !e.free()
}

/// Merges overlapping or touching intervals.
pub fn merge(mut busy: Vec<Interval>) -> Vec<Interval> {
    busy.retain(|(s, e)| e > s);
    busy.sort_unstable();
    let mut out: Vec<Interval> = Vec::with_capacity(busy.len());
    for (s, e) in busy {
        match out.last_mut() {
            Some(last) if s <= last.1 => last.1 = last.1.max(e),
            _ => out.push((s, e)),
        }
    }
    out
}

/// Gaps of at least `duration` ms within `windows` (sorted, non-overlapping) not covered by
/// `busy`.
pub fn free_slots(windows: &[Interval], busy: Vec<Interval>, duration: i64) -> Vec<Interval> {
    let busy = merge(busy);
    let mut out = vec![];
    for &(ws, we) in windows {
        let mut cursor = ws;
        for &(bs, be) in busy.iter().filter(|(bs, be)| *be > ws && *bs < we) {
            if bs - cursor >= duration {
                out.push((cursor, bs));
            }
            cursor = cursor.max(be);
        }
        if we - cursor >= duration {
            out.push((cursor, we));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests_support::event;

    #[test]
    fn merges() {
        assert_eq!(
            merge(vec![(5, 7), (1, 3), (2, 4), (4, 5), (9, 9)]),
            vec![(1, 7)]
        );
    }

    #[test]
    fn finds_gaps() {
        let slots = free_slots(&[(0, 100)], vec![(10, 20), (50, 60)], 15);
        assert_eq!(slots, vec![(20, 50), (60, 100)]);
    }

    #[test]
    fn respects_windows_and_duration() {
        let slots = free_slots(&[(0, 30), (100, 130)], vec![(20, 110)], 10);
        assert_eq!(slots, vec![(0, 20), (110, 130)]);
        let slots = free_slots(&[(0, 30), (100, 130)], vec![(20, 110)], 25);
        assert!(slots.is_empty());
    }

    #[test]
    fn all_free_and_all_busy() {
        assert_eq!(free_slots(&[(0, 60)], vec![], 60), vec![(0, 60)]);
        assert!(free_slots(&[(0, 60)], vec![(-10, 70)], 1).is_empty());
    }

    #[test]
    fn busy_rules() {
        let none: &[String] = &[];
        let holidays = ["holidays".to_owned()];
        let mut e = event();
        assert!(is_busy(&e, none, false));
        e.availability = "free".into();
        assert!(!is_busy(&e, none, false));

        let mut day = event();
        day.all_day = true;
        day.calendar_id = "holidays".into();
        day.availability = "free".into();
        assert!(!is_busy(&day, none, false));
        assert!(is_busy(&day, &holidays, false));
        assert!(is_busy(&day, none, true));
        day.calendar_id = "birthdays".into();
        assert!(!is_busy(&day, &holidays, false));

        day.calendar_id = "holidays".into();
        day.status = "cancelled".into();
        assert!(!is_busy(&day, &holidays, true));
        let mut declined = event();
        declined.my_status = Some("declined".into());
        assert!(!is_busy(&declined, none, true));
    }
}
