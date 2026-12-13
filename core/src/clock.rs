//! Local-time helpers: days in the system time zone, as milliseconds since the epoch.

use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveTime, TimeZone, Utc};
use std::sync::atomic::{AtomicU8, Ordering};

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

/// How dates are written for people: `[view] date_format`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DateStyle {
    /// Each place keeps its own wording (`Fri 4 Dec`, `Dec 4, 2026`).
    #[default]
    System,
    /// `2026-12-04`
    Iso,
    /// `04.12.2026`
    DotDmy,
    /// `04/12/2026`
    SlashDmy,
    /// `12/04/2026`
    SlashMdy,
    /// `4 Dec 2026`
    TextDmy,
    /// `Dec 4, 2026`
    TextMdy,
}

/// The values of `[view] date_format`, "system" aside.
pub const DATE_FORMATS: [&str; 6] = [
    "YYYY-MM-DD",
    "DD.MM.YYYY",
    "DD/MM/YYYY",
    "MM/DD/YYYY",
    "D MMM YYYY",
    "MMM D, YYYY",
];

static DATE_STYLE: AtomicU8 = AtomicU8::new(0);

impl DateStyle {
    const ALL: [Self; 7] = [
        Self::System,
        Self::Iso,
        Self::DotDmy,
        Self::SlashDmy,
        Self::SlashMdy,
        Self::TextDmy,
        Self::TextMdy,
    ];

    /// The style a `date_format` value names; anything unknown is `System`.
    pub fn from_config(value: &str) -> Self {
        DATE_FORMATS
            .iter()
            .position(|f| *f == value)
            .map_or(Self::System, |i| Self::ALL[i + 1])
    }

    /// The `strftime` pattern of a date, with its year or (where that still reads as a date)
    /// without. `None` for `System`.
    pub fn pattern(self, with_year: bool) -> Option<&'static str> {
        Some(match (self, with_year) {
            (Self::System, _) => return None,
            (Self::Iso, _) => "%Y-%m-%d",
            (Self::DotDmy, true) => "%d.%m.%Y",
            (Self::DotDmy, false) => "%d.%m.",
            (Self::SlashDmy, true) => "%d/%m/%Y",
            (Self::SlashDmy, false) => "%d/%m",
            (Self::SlashMdy, true) => "%m/%d/%Y",
            (Self::SlashMdy, false) => "%m/%d",
            (Self::TextDmy, true) => "%-d %b %Y",
            (Self::TextDmy, false) => "%-d %b",
            (Self::TextMdy, true) => "%b %-d, %Y",
            (Self::TextMdy, false) => "%b %-d",
        })
    }

    /// `date` in this style; `System` falls back to the `strftime` pattern `system`.
    pub fn format(self, date: NaiveDate, with_year: bool, system: &str) -> String {
        date.format(self.pattern(with_year).unwrap_or(system))
            .to_string()
    }

    /// `date` with its short weekday in front: `Fri 04.12.2026`.
    pub fn format_day(self, date: NaiveDate, with_year: bool, system: &str) -> String {
        match self.pattern(with_year) {
            Some(p) => date.format(&format!("%a {p}")).to_string(),
            None => date.format(system).to_string(),
        }
    }
}

/// The date style of the running app, kept in step with the config.
pub fn date_style() -> DateStyle {
    DateStyle::ALL[usize::from(DATE_STYLE.load(Ordering::Relaxed)) % DateStyle::ALL.len()]
}

pub fn set_date_style(style: DateStyle) {
    let i = DateStyle::ALL.iter().position(|s| *s == style).unwrap_or(0);
    DATE_STYLE.store(u8::try_from(i).unwrap_or(0), Ordering::Relaxed);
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

/// The Mac's language and region as a BCP 47 tag, e.g. `de-DE`, for dates written the
/// system's way (`[view] date_format = "system"`). The web view can't tell: it only knows the
/// languages horin itself is translated into, so a German Mac looked like `en-US` there.
pub fn system_locale() -> String {
    #[cfg(target_os = "macos")]
    {
        use objc2_foundation::NSLocale;
        let language = NSLocale::preferredLanguages()
            .firstObject()
            .map(|l| l.to_string())
            .unwrap_or_default();
        let region = NSLocale::currentLocale()
            .regionCode()
            .map(|c| c.to_string());
        locale_tag(&language, region.as_deref())
    }
    #[cfg(not(target_os = "macos"))]
    {
        locale_tag(
            &std::env::var("LANG").unwrap_or_default().replace('_', "-"),
            None,
        )
    }
}

/// `language` (`de`, `de-DE`, `zh-Hans-CN`) with the region added when it has none.
fn locale_tag(language: &str, region: Option<&str>) -> String {
    let language = language.split(['.', '@']).next().unwrap_or("").trim();
    if language.is_empty() {
        return region.map_or_else(|| "en-US".into(), |r| format!("en-{r}"));
    }
    let has_region = language.split('-').skip(1).any(|part| {
        (part.len() == 2 && part.chars().all(|c| c.is_ascii_uppercase()))
            || (part.len() == 3 && part.chars().all(|c| c.is_ascii_digit()))
    });
    match region {
        Some(r) if !has_region && !r.is_empty() => format!("{language}-{r}"),
        _ => language.to_owned(),
    }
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
    fn date_styles() {
        let d = parse_date("2026-12-04").unwrap();
        let system = "%a %-d %b";
        assert_eq!(DateStyle::from_config("system"), DateStyle::System);
        assert_eq!(locale_tag("de-DE", Some("DE")), "de-DE");
        assert_eq!(locale_tag("de", Some("AT")), "de-AT");
        assert_eq!(locale_tag("en-GB", Some("DE")), "en-GB");
        assert_eq!(locale_tag("zh-Hans", Some("CN")), "zh-Hans-CN");
        assert_eq!(locale_tag("es-419", Some("MX")), "es-419");
        assert_eq!(locale_tag("", Some("DE")), "en-DE");
        assert_eq!(locale_tag("", None), "en-US");
        assert_eq!(DateStyle::from_config("nope"), DateStyle::System);
        assert_eq!(DateStyle::System.format_day(d, false, system), "Fri 4 Dec");
        let all: Vec<String> = DATE_FORMATS
            .iter()
            .map(|f| DateStyle::from_config(f).format(d, true, system))
            .collect();
        assert_eq!(
            all,
            [
                "2026-12-04",
                "04.12.2026",
                "04/12/2026",
                "12/04/2026",
                "4 Dec 2026",
                "Dec 4, 2026"
            ]
        );
        let dots = DateStyle::from_config("DD.MM.YYYY");
        assert_eq!(dots.format(d, false, system), "04.12.");
        assert_eq!(dots.format_day(d, true, system), "Fri 04.12.2026");
        assert_eq!(
            DateStyle::Iso.format_day(d, false, system),
            "Fri 2026-12-04"
        );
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
