//! Which event the menu bar shows and its text (SPEC.md §7.2). Pure.

use serde::Serialize;

use crate::config::MenubarConfig;
use crate::model::Event;

const MINUTE: i64 = 60_000;

/// Why an event was chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Phase {
    /// Starts within `soon_minutes`.
    Soon,
    InProgress,
    Upcoming,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Next {
    pub event: Event,
    pub phase: Phase,
    /// `in 12m`, `now`, `12m left`, …
    pub relative: String,
}

/// Whether an event may be shown in the menu bar at all.
pub fn qualifies(e: &Event, cfg: &MenubarConfig) -> bool {
    !e.all_day && !e.declined() && !e.cancelled() && (!cfg.skip_free || !e.free())
}

/// Picks the event to show at `now` from `events` (already limited to the right calendars).
/// `end_of_today` is local midnight after `now`.
pub fn select(events: &[Event], now: i64, end_of_today: i64, cfg: &MenubarConfig) -> Option<Next> {
    let candidates: Vec<&Event> = events.iter().filter(|e| qualifies(e, cfg)).collect();
    let soon_limit = now + cfg.soon_minutes.max(0) * MINUTE;
    // 1. Starting soon wins, even over one in progress.
    let soon = candidates
        .iter()
        .filter(|e| e.start >= now && e.start <= soon_limit)
        .min_by_key(|e| (e.start, e.end));
    if let Some(e) = soon {
        return Some(next(e, Phase::Soon, now));
    }
    // 2. In progress: the latest-started one.
    let current = candidates
        .iter()
        .filter(|e| e.start <= now && e.end > now)
        .max_by_key(|e| (e.start, std::cmp::Reverse(e.end)));
    if let Some(e) = current {
        return Some(next(e, Phase::InProgress, now));
    }
    // 3. The next one within the look-ahead (and today).
    let mut limit = now + cfg.lookahead_hours.max(0) * 60 * MINUTE;
    if cfg.today_only {
        limit = limit.min(end_of_today);
    }
    candidates
        .iter()
        .filter(|e| e.start > now && e.start < limit)
        .min_by_key(|e| (e.start, e.end))
        .map(|e| next(e, Phase::Upcoming, now))
}

fn next(e: &Event, phase: Phase, now: i64) -> Next {
    let relative = if phase == Phase::InProgress {
        left(e.end - now)
    } else {
        until(e.start - now)
    };
    Next {
        event: e.clone(),
        phase,
        relative,
    }
}

/// Minutes rounded up, so "in 1m" is shown until the minute it starts.
fn minutes_ceil(ms: i64) -> i64 {
    (ms.max(0) + MINUTE - 1) / MINUTE
}

fn hours_minutes(minutes: i64) -> String {
    let (h, m) = (minutes / 60, minutes % 60);
    match (h, m) {
        (0, m) => format!("{m}m"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m}m"),
    }
}

/// Time until the start: `in 1h 25m`, `in 3h`, `in 12m`, `now`.
pub fn until(ms: i64) -> String {
    if ms < MINUTE {
        return "now".into();
    }
    format!("in {}", hours_minutes(minutes_ceil(ms)))
}

/// Time left of an event in progress: `12m left`, `1h 5m left`.
pub fn left(ms: i64) -> String {
    format!("{} left", hours_minutes(minutes_ceil(ms).max(1)))
}

/// Shortens `title` to `max` characters with an ellipsis.
pub fn truncate(title: &str, max: usize) -> String {
    let title = title.trim();
    if title.chars().count() <= max {
        return title.to_owned();
    }
    let kept: String = title.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end())
}

/// The menu bar text for a style; `None` shows the icon alone.
pub fn title(
    next: Option<&Next>,
    style: crate::config::MenubarStyle,
    max_len: usize,
) -> Option<String> {
    use crate::config::MenubarStyle;
    let next = next?;
    match style {
        MenubarStyle::EventAndCountdown => {
            let name = if next.event.title.trim().is_empty() {
                "(No title)".to_owned()
            } else {
                truncate(&next.event.title, max_len)
            };
            Some(format!("{name} · {}", next.relative))
        }
        MenubarStyle::Countdown => Some(next.relative.clone()),
        MenubarStyle::Icon | MenubarStyle::Off => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::MenubarStyle;

    const H: i64 = 60 * MINUTE;

    fn ev(id: &str, start: i64, end: i64) -> Event {
        let mut e = crate::model::tests_support::event();
        e.id = id.into();
        e.title = id.into();
        e.start = start;
        e.end = end;
        e.alarms = vec![];
        e
    }

    const NOW: i64 = 1_000 * H;
    const MIDNIGHT: i64 = NOW + 10 * H;

    fn cfg() -> MenubarConfig {
        MenubarConfig::default()
    }

    #[test]
    fn soon_wins_over_in_progress() {
        let events = [
            ev("current", NOW - H, NOW + H),
            ev("soon", NOW + 10 * MINUTE, NOW + H),
        ];
        let n = select(&events, NOW, MIDNIGHT, &cfg()).unwrap();
        assert_eq!(n.event.id, "soon");
        assert_eq!(n.phase, Phase::Soon);
        assert_eq!(n.relative, "in 10m");
    }

    #[test]
    fn latest_started_in_progress() {
        let events = [ev("a", NOW - 2 * H, NOW + H), ev("b", NOW - H, NOW + 2 * H)];
        let n = select(&events, NOW, MIDNIGHT, &cfg()).unwrap();
        assert_eq!(n.event.id, "b");
        assert_eq!(n.relative, "2h left");
    }

    #[test]
    fn upcoming_within_lookahead_and_today() {
        let events = [ev("later", NOW + 3 * H, NOW + 4 * H)];
        let n = select(&events, NOW, MIDNIGHT, &cfg()).unwrap();
        assert_eq!(n.phase, Phase::Upcoming);
        assert_eq!(n.relative, "in 3h");
        // Tomorrow is skipped with today_only.
        let events = [ev("tomorrow", MIDNIGHT + H, MIDNIGHT + 2 * H)];
        assert!(select(&events, NOW, MIDNIGHT, &cfg()).is_none());
        let mut c = cfg();
        c.today_only = false;
        assert!(select(&events, NOW, MIDNIGHT, &c).is_some());
        c.lookahead_hours = 1;
        assert!(select(&events, NOW, MIDNIGHT, &c).is_none());
    }

    #[test]
    fn skips_all_day_declined_cancelled_and_free() {
        let mut all_day = ev("a", NOW + MINUTE, NOW + H);
        all_day.all_day = true;
        let mut declined = ev("d", NOW + MINUTE, NOW + H);
        declined.my_status = Some("declined".into());
        let mut cancelled = ev("c", NOW + MINUTE, NOW + H);
        cancelled.status = "cancelled".into();
        let mut free = ev("f", NOW + MINUTE, NOW + H);
        free.availability = "free".into();
        let events = [all_day, declined, cancelled, free.clone()];
        assert_eq!(
            select(&events, NOW, MIDNIGHT, &cfg()).unwrap().event.id,
            "f"
        );
        let mut c = cfg();
        c.skip_free = true;
        assert!(select(&events, NOW, MIDNIGHT, &c).is_none());
    }

    #[test]
    fn starting_now() {
        let events = [ev("x", NOW + 30_000, NOW + H)];
        assert_eq!(
            select(&events, NOW, MIDNIGHT, &cfg()).unwrap().relative,
            "now"
        );
        let events = [ev("x", NOW, NOW + H)];
        let n = select(&events, NOW, MIDNIGHT, &cfg()).unwrap();
        assert_eq!(n.relative, "now");
    }

    #[test]
    fn texts() {
        assert_eq!(until(85 * MINUTE), "in 1h 25m");
        assert_eq!(until(3 * H), "in 3h");
        assert_eq!(until(12 * MINUTE), "in 12m");
        assert_eq!(until(11 * MINUTE + 1), "in 12m");
        assert_eq!(until(59_000), "now");
        assert_eq!(left(12 * MINUTE), "12m left");
        assert_eq!(left(65 * MINUTE), "1h 5m left");
    }

    #[test]
    fn titles_per_style() {
        let events = [ev(
            "Design review with the whole team",
            NOW + 12 * MINUTE,
            NOW + H,
        )];
        let n = select(&events, NOW, MIDNIGHT, &cfg());
        assert_eq!(
            title(n.as_ref(), MenubarStyle::EventAndCountdown, 24).as_deref(),
            Some("Design review with the… · in 12m")
        );
        assert_eq!(
            title(n.as_ref(), MenubarStyle::Countdown, 24).as_deref(),
            Some("in 12m")
        );
        assert_eq!(title(n.as_ref(), MenubarStyle::Icon, 24), None);
        assert_eq!(title(None, MenubarStyle::Countdown, 24), None);
    }

    #[test]
    fn truncation() {
        assert_eq!(truncate("short", 24), "short");
        assert_eq!(truncate("abcdef", 4), "abc…");
        assert_eq!(truncate("żółć gęś", 5), "żółć…");
    }
}
