//! Local-time helpers: days in the system time zone, as milliseconds since the epoch.

use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveTime, TimeZone, Utc};

pub const MINUTE: i64 = 60_000;
pub const HOUR: i64 = 60 * MINUTE;
pub const DAY: i64 = 24 * HOUR;

pub fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

/// The local date at `ms`.
pub fn local_date(ms: i64) -> NaiveDate {
    DateTime::from_timestamp_millis(ms)
        .unwrap_or_default()
        .with_timezone(&Local)
        .date_naive()
}

/// Local midnight starting `date` (the first valid instant of the day, for DST gaps).
pub fn midnight(date: NaiveDate) -> i64 {
    let naive = date.and_time(NaiveTime::MIN);
    match Local.from_local_datetime(&naive) {
        chrono::LocalResult::Single(t) | chrono::LocalResult::Ambiguous(t, _) => {
            t.timestamp_millis()
        }
        // Midnight skipped by DST: an hour later exists.
        chrono::LocalResult::None => Local
            .from_local_datetime(&(naive + chrono::Duration::hours(1)))
            .earliest()
            .map_or_else(
                || naive.and_utc().timestamp_millis(),
                |t| t.timestamp_millis(),
            ),
    }
}

/// Local midnight at or before `ms`.
pub fn start_of_day(ms: i64) -> i64 {
    midnight(local_date(ms))
}

/// Local midnight after `ms`.
pub fn end_of_day(ms: i64) -> i64 {
    midnight(local_date(ms).succ_opt().unwrap_or(NaiveDate::MAX))
}

/// `YYYY-MM-DD`
pub fn parse_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()
}

pub fn format_date(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

/// Midnights of `days` consecutive days from `first`, plus the one after the last.
pub fn day_bounds(first: NaiveDate, days: usize) -> Vec<i64> {
    (0..=days)
        .map(|i| midnight(first + chrono::Days::new(i as u64)))
        .collect()
}

/// RFC 3339 / ISO 8601 with the local offset, e.g. `2026-12-03T09:00:00+01:00`.
pub fn iso_local(ms: i64) -> String {
    DateTime::from_timestamp_millis(ms)
        .unwrap_or_default()
        .with_timezone(&Local)
        .format("%Y-%m-%dT%H:%M:%S%:z")
        .to_string()
}

/// Parses ISO 8601 with an offset (or `Z`), a local date-time without one, or a plain date
/// (local midnight).
pub fn parse_iso(s: &str) -> Option<i64> {
    let s = s.trim();
    if let Ok(t) = DateTime::parse_from_rfc3339(s) {
        return Some(t.timestamp_millis());
    }
    for fmt in ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M"] {
        if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(s, fmt) {
            return Local
                .from_local_datetime(&naive)
                .earliest()
                .map(|t| t.timestamp_millis());
        }
    }
    parse_date(s).map(midnight)
}

/// The system time zone's IANA name.
pub fn zone_name() -> String {
    iana_name().unwrap_or_else(|| "UTC".into())
}

#[cfg(target_os = "macos")]
#[allow(clippy::unnecessary_wraps)] // the same signature as the other platforms'
fn iana_name() -> Option<String> {
    Some(
        objc2_foundation::NSTimeZone::systemTimeZone()
            .name()
            .to_string(),
    )
}

#[cfg(not(target_os = "macos"))]
fn iana_name() -> Option<String> {
    std::env::var("TZ").ok()
}

/// Weekday name, e.g. "Monday".
pub fn weekday_name(date: NaiveDate) -> &'static str {
    match date.weekday() {
        chrono::Weekday::Mon => "Monday",
        chrono::Weekday::Tue => "Tuesday",
        chrono::Weekday::Wed => "Wednesday",
        chrono::Weekday::Thu => "Thursday",
        chrono::Weekday::Fri => "Friday",
        chrono::Weekday::Sat => "Saturday",
        chrono::Weekday::Sun => "Sunday",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_roundtrip() {
        let d = parse_date("2026-12-03").unwrap();
        let m = midnight(d);
        assert_eq!(local_date(m), d);
        assert_eq!(start_of_day(m + 5 * HOUR), m);
        assert_eq!(local_date(end_of_day(m)), d.succ_opt().unwrap());
        assert_eq!(format_date(d), "2026-12-03");
        assert_eq!(day_bounds(d, 7).len(), 8);
    }

    #[test]
    fn iso() {
        assert_eq!(
            parse_iso("2026-12-03T09:00:00+01:00"),
            parse_iso("2026-12-03T08:00:00Z")
        );
        assert!(parse_iso("2026-12-03T08:00:00Z").is_some());
        let ms = parse_iso("2026-12-03T09:00").unwrap();
        assert_eq!(parse_iso(&iso_local(ms)), Some(ms));
        assert_eq!(
            parse_iso("2026-12-03"),
            Some(midnight(parse_date("2026-12-03").unwrap()))
        );
        assert_eq!(parse_iso("nope"), None);
    }
}
