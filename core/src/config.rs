//! Loading and saving `~/.horin/config.toml` (SPEC.md §10). `~/.horin` stands for horin's
//! folder everywhere in the code; it is `~/.config/horin` when that exists ([`horin_dir`]).

use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub app: AppConfig,
    pub ui: UiConfig,
    pub view: ViewConfig,
    pub calendars: CalendarsConfig,
    pub events: EventsConfig,
    pub menubar: MenubarConfig,
    pub mcp: McpConfig,
    pub window: WindowConfig,
    pub updates: UpdatesConfig,
    pub notifications: NotificationsConfig,
    pub session: SessionConfig,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub show_in_dock: bool,
    pub launch_at_login: bool,
    /// Accelerator toggling the main window from anywhere; empty disables it.
    pub global_shortcut: String,
    /// Keep the main web view alive while the window is hidden (SPEC.md §14).
    pub keep_window_alive: bool,
    /// The app that `Open in …` shows an event in (SPEC.md §8.4).
    pub open_events_in: OpenEventsIn,
}

/// A calendar app other than Calendar.app, reached through its URL scheme.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OpenEventsIn {
    /// The app's name, for the menu item: `Open in <name>`.
    pub name: String,
    /// The URL to open, with `{calendar}`, `{title}`, `{date}`, `{datetime}` and `{start}`
    /// filled in from the event; empty = Calendar.app.
    pub url: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            show_in_dock: true,
            launch_at_login: false,
            global_shortcut: "Ctrl+Alt+Cmd+C".into(),
            keep_window_alive: false,
            open_events_in: OpenEventsIn::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[allow(clippy::struct_excessive_bools)]
pub struct UiConfig {
    /// "horin" (built-in) or the name of a theme file.
    pub theme: String,
    pub mode: Mode,
    /// UI language: `"system"` (follow the Mac), `"en"` or `"zh-CN"`.
    pub language: String,
    pub sidebar_visible: bool,
    pub sidebar_width: u32,
    /// The details panel on the right (shown for the selected event).
    pub details_visible: bool,
    /// Width of the right pane; dragging its edge changes it.
    pub details_width: u32,
    /// The upcoming events, shown while no event is selected.
    pub show_upcoming: bool,
    /// Headings in the upcoming list: Today, Tomorrow, This weekend, Later this week, ...
    pub group_upcoming: bool,
    /// Where the upcoming events are: "right" (default, the right pane) | "left" (the sidebar).
    pub upcoming_side: String,
    /// Where the calendar list is: "left" (default, the sidebar) | "right" (the right pane).
    pub calendars_side: String,
    /// The marker on today's date: "rounded" (default, a rounded square) | "circle".
    pub today_style: String,
    /// IANA time zones shown as clocks in the sidebar, in order (e.g. `America/New_York`).
    pub time_zones: Vec<String>,
    /// Current weather at the Mac's location, in the sidebar above the time zones.
    pub show_weather: bool,
    /// "system" (the macOS temperature setting) | "celsius" | "fahrenheit"
    pub weather_unit: String,
    /// See-through window: the side panes show the desktop behind them, the middle only a little.
    pub transparency: bool,
    /// Size of the whole interface, in percent (70–160); `⌘+` / `⌘-` change it.
    pub zoom: u32,
    /// Text in the sidebar and the right pane, in percent of `zoom` (80–140).
    pub sidebar_text_size: u32,
    /// Text in the calendar (the day, week, month and year views), in percent of `zoom` (80–140).
    pub calendar_text_size: u32,
    /// The "Useful shortcuts" list in the right pane, shown while no event is selected.
    pub show_shortcuts: bool,
}

/// The sizes `[ui] sidebar_text_size` and `calendar_text_size` take, in percent.
pub const TEXT_SIZE_RANGE: std::ops::RangeInclusive<u32> = 80..=140;

/// The sizes `[ui] zoom` takes, in percent.
pub const ZOOM_RANGE: std::ops::RangeInclusive<u32> = 70..=160;

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            theme: "horin".into(),
            mode: Mode::System,
            language: "system".into(),
            sidebar_visible: true,
            sidebar_width: 232,
            details_visible: true,
            details_width: 320,
            show_upcoming: true,
            group_upcoming: true,
            upcoming_side: "right".into(),
            calendars_side: "left".into(),
            today_style: "rounded".into(),
            time_zones: Vec::new(),
            show_weather: false,
            weather_unit: "system".into(),
            transparency: false,
            zoom: 100,
            sidebar_text_size: 100,
            calendar_text_size: 100,
            show_shortcuts: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[allow(clippy::struct_excessive_bools)]
pub struct ViewConfig {
    /// "day" | "week" | "month" | "year"
    pub default_view: String,
    /// "system" | "monday" | "sunday" | "saturday"
    pub first_day_of_week: String,
    /// "24h" (default) | "12h" (AM/PM)
    pub time_format: String,
    /// "system" (default) | "YYYY-MM-DD" | "DD.MM.YYYY" | "DD/MM/YYYY" | "MM/DD/YYYY" |
    /// "D MMM YYYY" | "MMM D, YYYY"
    pub date_format: String,
    pub show_weekends: bool,
    pub show_week_numbers: bool,
    pub show_declined: bool,
    /// Which seven days Week view shows: "week" (default, the calendar week) | "centered"
    /// (the chosen day, today at first, with three days on either side).
    pub week_layout: String,
    /// How far the arrows and a swipe move Week view: "week" (default) | "day".
    pub week_step: String,
    /// Show every row of the all-day lane instead of three and "+N more".
    pub expand_all_day: bool,
    /// Order of all-day events that start on the same day and last as long: "title"
    /// (default, alphabetical) | "created" (oldest first).
    pub all_day_sort: String,
    pub day_start_hour: u32,
    /// In pixels; the hours are taller when the whole day would not fill the window.
    pub hour_height: u32,
    /// How many hours the Day and Week views fit in their height (4–24); 0 = off, the hours
    /// are `hour_height` tall.
    pub visible_hours: u32,
    /// How much of the calendar color fills timed events in the Day and Week views, in percent
    /// (0–100); 0 = no fill.
    pub event_fill: u32,
    /// Opacity of past events, in percent (20–100); 100 = not faded.
    pub past_event_opacity: u32,
    /// IANA name; empty = off.
    pub secondary_timezone: String,
}

/// The values `[view] visible_hours` takes besides 0 (off).
pub const VISIBLE_HOURS: std::ops::RangeInclusive<u32> = 4..=24;

/// The most `[view] event_fill` takes, in percent.
pub const EVENT_FILL_MAX: u32 = 100;

/// The values `[view] past_event_opacity` takes, in percent.
pub const PAST_EVENT_OPACITY: std::ops::RangeInclusive<u32> = 20..=100;

impl Default for ViewConfig {
    fn default() -> Self {
        Self {
            default_view: "week".into(),
            first_day_of_week: "system".into(),
            time_format: "24h".into(),
            date_format: "system".into(),
            show_weekends: true,
            show_week_numbers: false,
            show_declined: true,
            week_layout: "week".into(),
            week_step: "week".into(),
            expand_all_day: false,
            all_day_sort: "title".into(),
            day_start_hour: 8,
            hour_height: 48,
            visible_hours: 0,
            event_fill: 0,
            past_event_opacity: 60,
            secondary_timezone: String::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CalendarsConfig {
    /// `calendarIdentifier` values hidden in horin.
    pub hidden: Vec<String>,
    /// `calendarIdentifier` values turned off in Settings → Accounts: left out of the
    /// sidebar and of every view.
    pub excluded: Vec<String>,
    /// `calendarIdentifier` for new events; empty = system default.
    pub default: String,
    /// `calendarIdentifier` values whose all-day events count as busy when finding free time
    /// (e.g. holidays, out of office). Other all-day events are skipped.
    pub busy_all_day: Vec<String>,
    /// Named sets of calendars to switch between. Left out of the file while there are none: a
    /// written `groups = []` would make a `[[calendars.groups]]` added by hand invalid TOML.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<CalendarGroup>,
}

/// A named visibility set; a calendar can be in several (SPEC.md §5.3).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CalendarGroup {
    pub name: String,
    /// `calendarIdentifier` values, from any account.
    pub calendars: Vec<String>,
}

impl CalendarsConfig {
    /// Adds a group, or gives the one with that name new calendars.
    pub fn save_group(&mut self, name: String, calendars: Vec<String>) {
        match self.groups.iter_mut().find(|g| g.name == name) {
            Some(group) => group.calendars = calendars,
            None => self.groups.push(CalendarGroup { name, calendars }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EventsConfig {
    pub default_duration: u32,
    /// Minutes before; -1 = none.
    pub default_alert: i64,
    pub snap_minutes: u32,
}

impl Default for EventsConfig {
    fn default() -> Self {
        Self {
            default_duration: 30,
            default_alert: 10,
            snap_minutes: 15,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MenubarStyle {
    #[default]
    EventAndCountdown,
    Countdown,
    Icon,
    Off,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[allow(clippy::struct_excessive_bools)]
pub struct MenubarConfig {
    pub style: MenubarStyle,
    /// Empty = all visible calendars.
    pub calendars: Vec<String>,
    pub max_title_length: usize,
    pub soon_minutes: i64,
    pub lookahead_hours: i64,
    pub today_only: bool,
    pub skip_free: bool,
}

impl Default for MenubarConfig {
    fn default() -> Self {
        Self {
            style: MenubarStyle::EventAndCountdown,
            calendars: vec![],
            max_title_length: 24,
            soon_minutes: 15,
            lookahead_hours: 12,
            today_only: true,
            skip_free: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct McpConfig {
    pub enabled: bool,
    pub port: u16,
    pub allow_changes: bool,
    /// Calendars agents can see; empty = all.
    pub calendars: Vec<String>,
}

impl Default for McpConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            port: 7387,
            allow_changes: true,
            calendars: vec![],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowConfig {
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            width: 1200,
            height: 780,
            x: 0,
            y: 0,
        }
    }
}

impl WindowConfig {
    /// `x = 0, y = 0` means "never positioned": the window is centred instead.
    pub fn has_position(&self) -> bool {
        self.x != 0 || self.y != 0
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdatesConfig {
    pub check_automatically: bool,
}

impl Default for UpdatesConfig {
    fn default() -> Self {
        Self {
            check_automatically: true,
        }
    }
}

/// Event notifications (SPEC.md §9).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NotificationsConfig {
    /// Show each event's alerts through Notification Center.
    pub enabled: bool,
}

impl Default for NotificationsConfig {
    fn default() -> Self {
        Self { enabled: true }
    }
}

/// App-owned state (SPEC.md §10, `[session]`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_view: Option<String>,
    /// `YYYY-MM-DD`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skipped_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_seen_version: Option<String>,
    /// When horin last looked for an update and got an answer (ms since the epoch).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_update_check: Option<i64>,
    /// The latest release that check found, e.g. `0.6.0`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest_version: Option<String>,
}

/// horin's folder in the home folder, unless `XDG_STYLE_DIR` exists.
const DEFAULT_DIR: &str = ".horin";
/// Used instead of `DEFAULT_DIR` when it exists. Fixed, not from `$XDG_CONFIG_HOME`: an app
/// started from the Dock doesn't see the shell's variables, so the app and the `horin` command
/// could look in different places.
const XDG_STYLE_DIR: &str = ".config/horin";

/// `~/.config/horin` if it exists, else `~/.horin`. Looked up on every use, so moving the
/// folder works while horin runs.
pub fn horin_dir() -> PathBuf {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = dir_in(&home);
    home.join(dir)
}

/// The folder as shown to the user: `~/.horin` or `~/.config/horin`.
pub fn display_dir() -> String {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    format!("~/{}", dir_in(&home))
}

fn dir_in(home: &Path) -> &'static str {
    if home.join(XDG_STYLE_DIR).is_dir() {
        XDG_STYLE_DIR
    } else {
        DEFAULT_DIR
    }
}

/// `~/.horin/config.toml`
pub fn config_path() -> PathBuf {
    horin_dir().join("config.toml")
}

/// Parses config text; missing keys fall back to defaults.
pub fn parse(text: &str) -> Result<Config, toml::de::Error> {
    let mut cfg: Config = toml::from_str(text)?;
    // Only "12h" means AM/PM; anything else (including the old "system") is 24-hour.
    if cfg.view.time_format != "12h" {
        cfg.view.time_format = "24h".into();
    }
    if !crate::clock::DATE_FORMATS.contains(&cfg.view.date_format.as_str()) {
        cfg.view.date_format = "system".into();
    }
    // Only "circle" changes the today marker; anything else is the rounded square.
    if cfg.ui.today_style != "circle" {
        cfg.ui.today_style = "rounded".into();
    }
    if !matches!(cfg.ui.language.as_str(), "system" | "en" | "zh-CN") {
        cfg.ui.language = "system".into();
    }
    if !matches!(cfg.ui.weather_unit.as_str(), "celsius" | "fahrenheit") {
        cfg.ui.weather_unit = "system".into();
    }
    if cfg.ui.upcoming_side != "left" {
        cfg.ui.upcoming_side = "right".into();
    }
    if cfg.ui.calendars_side != "right" {
        cfg.ui.calendars_side = "left".into();
    }
    if cfg.view.week_layout != "centered" {
        cfg.view.week_layout = "week".into();
    }
    if cfg.view.week_step != "day" {
        cfg.view.week_step = "week".into();
    }
    if cfg.view.all_day_sort != "created" {
        cfg.view.all_day_sort = "title".into();
    }
    cfg.ui.zoom = cfg.ui.zoom.clamp(*ZOOM_RANGE.start(), *ZOOM_RANGE.end());
    let text = |v: u32| v.clamp(*TEXT_SIZE_RANGE.start(), *TEXT_SIZE_RANGE.end());
    cfg.ui.sidebar_text_size = text(cfg.ui.sidebar_text_size);
    cfg.ui.calendar_text_size = text(cfg.ui.calendar_text_size);
    if cfg.view.visible_hours != 0 {
        cfg.view.visible_hours = cfg
            .view
            .visible_hours
            .clamp(*VISIBLE_HOURS.start(), *VISIBLE_HOURS.end());
    }
    cfg.view.event_fill = cfg.view.event_fill.min(EVENT_FILL_MAX);
    cfg.view.past_event_opacity = cfg
        .view
        .past_event_opacity
        .clamp(*PAST_EVENT_OPACITY.start(), *PAST_EVENT_OPACITY.end());
    Ok(cfg)
}

/// Parses a config file the user edited. Window geometry and the session are owned by the
/// running app, so they are kept from `current`.
pub fn parse_edited(text: &str, current: &Config) -> Result<Config, toml::de::Error> {
    let mut cfg = parse(text)?;
    cfg.window = current.window.clone();
    cfg.session = current.session.clone();
    Ok(cfg)
}

/// Loads the config. A missing file or missing keys get defaults, which are written back; a
/// file that doesn't parse is left alone and defaults are used.
pub fn load_from(path: &Path) -> Config {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let cfg = Config::default();
            let _ = save_to(path, &cfg);
            return cfg;
        }
        Err(e) => {
            eprintln!("horin: cannot read {}: {e}", path.display());
            return Config::default();
        }
    };
    match parse(&text) {
        Ok(cfg) => {
            // Write missing keys back, but only when something is missing, so comments in a
            // complete file survive.
            if let Ok(full) = toml::to_string_pretty(&cfg)
                && let (Ok(have), Ok(want)) =
                    (text.parse::<toml::Table>(), full.parse::<toml::Table>())
                && missing_keys(&have, &want)
            {
                let _ = save_to(path, &cfg);
            }
            cfg
        }
        Err(e) => {
            eprintln!("horin: invalid {}: {}", path.display(), e.message());
            Config::default()
        }
    }
}

/// Whether `want` has a key (in any table) that `have` lacks.
fn missing_keys(have: &toml::Table, want: &toml::Table) -> bool {
    want.iter()
        .any(|(key, value)| match (have.get(key), value) {
            (None, _) => true,
            (Some(toml::Value::Table(h)), toml::Value::Table(w)) => missing_keys(h, w),
            _ => false,
        })
}

/// Writes `cfg` to `path` and returns the text written.
pub fn save_to(path: &Path, cfg: &Config) -> io::Result<String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let text = toml::to_string_pretty(cfg).map_err(io::Error::other)?;
    // Write to a temp file and rename, so a crash never leaves a half-written config.
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, &text)?;
    fs::rename(&tmp, path)?;
    Ok(text)
}

/// `theirs` with the settings `mine` changed from `base` put on top: a Settings change made
/// on an older copy of the config keeps edits made to the file in the meantime.
pub fn rebase(base: &Config, mine: &Config, theirs: &Config) -> Config {
    let (Ok(b), Ok(m), Ok(mut t)) = (
        toml::Value::try_from(base),
        toml::Value::try_from(mine),
        toml::Value::try_from(theirs),
    ) else {
        return mine.clone();
    };
    overlay(&mut t, &b, &m);
    t.try_into().unwrap_or_else(|_| mine.clone())
}

fn overlay(theirs: &mut toml::Value, base: &toml::Value, mine: &toml::Value) {
    match (theirs, base, mine) {
        (toml::Value::Table(t), toml::Value::Table(b), toml::Value::Table(m)) => {
            for (key, mv) in m {
                match (t.get_mut(key), b.get(key)) {
                    (Some(tv), Some(bv)) => overlay(tv, bv, mv),
                    (_, bv) if bv != Some(mv) => {
                        t.insert(key.clone(), mv.clone());
                    }
                    _ => {}
                }
            }
        }
        (theirs, base, mine) => {
            if base != mine {
                *theirs = mine.clone();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_format_is_24h_unless_12h() {
        assert_eq!(Config::default().view.time_format, "24h");
        let old = parse("[view]\ntime_format = \"system\"\n").unwrap();
        assert_eq!(old.view.time_format, "24h");
        let ampm = parse("[view]\ntime_format = \"12h\"\n").unwrap();
        assert_eq!(ampm.view.time_format, "12h");
    }

    #[test]
    fn date_format_is_system_unless_known() {
        assert_eq!(Config::default().view.date_format, "system");
        let odd = parse("[view]\ndate_format = \"YY/MM\"\n").unwrap();
        assert_eq!(odd.view.date_format, "system");
        let dots = parse("[view]\ndate_format = \"DD.MM.YYYY\"\n").unwrap();
        assert_eq!(dots.view.date_format, "DD.MM.YYYY");
    }

    #[test]
    fn weather_is_off_by_default_and_unit_falls_back_to_system() {
        let cfg = Config::default();
        assert!(!cfg.ui.show_weather);
        assert_eq!(cfg.ui.weather_unit, "system");
        let odd = parse("[ui]\nweather_unit = \"kelvin\"\n").unwrap();
        assert_eq!(odd.ui.weather_unit, "system");
        let f = parse("[ui]\nshow_weather = true\nweather_unit = \"fahrenheit\"\n").unwrap();
        assert!(f.ui.show_weather);
        assert_eq!(f.ui.weather_unit, "fahrenheit");
    }

    #[test]
    fn week_and_pane_choices_fall_back_to_defaults() {
        let cfg = Config::default();
        assert_eq!(cfg.view.week_layout, "week");
        assert_eq!(cfg.view.week_step, "week");
        assert!(!cfg.view.expand_all_day);
        assert_eq!(cfg.ui.details_width, 320);
        assert_eq!(cfg.ui.upcoming_side, "right");
        assert_eq!(cfg.ui.calendars_side, "left");
        let odd = parse(
            "[view]\nweek_layout = \"rolling\"\nweek_step = \"hour\"\n[ui]\nupcoming_side = \"top\"\ncalendars_side = \"top\"\n",
        )
        .unwrap();
        assert_eq!(odd.view.week_layout, "week");
        assert_eq!(odd.view.week_step, "week");
        assert_eq!(odd.ui.upcoming_side, "right");
        assert_eq!(odd.ui.calendars_side, "left");
        let set = parse(
            "[view]\nweek_layout = \"centered\"\nweek_step = \"day\"\n[ui]\nupcoming_side = \"left\"\ncalendars_side = \"right\"\n",
        )
        .unwrap();
        assert_eq!(set.view.week_layout, "centered");
        assert_eq!(set.view.week_step, "day");
        assert_eq!(set.ui.upcoming_side, "left");
        assert_eq!(set.ui.calendars_side, "right");
    }

    #[test]
    fn zoom_and_all_day_sort_fall_back() {
        let cfg = Config::default();
        assert_eq!(cfg.ui.zoom, 100);
        assert_eq!(cfg.view.all_day_sort, "title");
        let odd = parse("[ui]\nzoom = 900\n[view]\nall_day_sort = \"color\"\n").unwrap();
        assert_eq!(odd.ui.zoom, 160);
        assert_eq!(odd.view.all_day_sort, "title");
        let set = parse("[ui]\nzoom = 120\n[view]\nall_day_sort = \"created\"\n").unwrap();
        assert_eq!(set.ui.zoom, 120);
        assert_eq!(set.view.all_day_sort, "created");
    }

    #[test]
    fn text_sizes_shortcuts_and_visible_hours() {
        let cfg = Config::default();
        assert_eq!(cfg.ui.sidebar_text_size, 100);
        assert_eq!(cfg.ui.calendar_text_size, 100);
        assert!(cfg.ui.show_shortcuts);
        assert_eq!(cfg.view.visible_hours, 0);
        let odd = parse(
            "[ui]\nsidebar_text_size = 10\ncalendar_text_size = 500\n[view]\nvisible_hours = 2\n",
        )
        .unwrap();
        assert_eq!(odd.ui.sidebar_text_size, 80);
        assert_eq!(odd.ui.calendar_text_size, 140);
        assert_eq!(odd.view.visible_hours, 4);
        let set = parse(
            "[ui]\nsidebar_text_size = 120\nshow_shortcuts = false\n[view]\nvisible_hours = 10\n",
        )
        .unwrap();
        assert_eq!(set.ui.sidebar_text_size, 120);
        assert!(!set.ui.show_shortcuts);
        assert_eq!(set.view.visible_hours, 10);
        assert_eq!(
            parse("[view]\nvisible_hours = 99\n")
                .unwrap()
                .view
                .visible_hours,
            24
        );
    }

    #[test]
    fn event_fill_and_past_opacity_keep_the_plain_look_and_clamp() {
        let cfg = Config::default();
        assert_eq!(cfg.view.event_fill, 0);
        assert_eq!(cfg.view.past_event_opacity, 60);
        let odd = parse("[view]\nevent_fill = 300\npast_event_opacity = 0\n").unwrap();
        assert_eq!(odd.view.event_fill, 100);
        assert_eq!(odd.view.past_event_opacity, 20);
        let set = parse("[view]\nevent_fill = 15\npast_event_opacity = 100\n").unwrap();
        assert_eq!(set.view.event_fill, 15);
        assert_eq!(set.view.past_event_opacity, 100);
    }

    #[test]
    fn open_events_in_is_calendar_app_unless_set() {
        assert_eq!(Config::default().app.open_events_in.url, "");
        let cfg = parse(
            "[app]\nopen_events_in = { name = \"BusyCal\", url = \"busycalevent://date/{date}\" }\n",
        )
        .unwrap();
        assert_eq!(cfg.app.open_events_in.name, "BusyCal");
        assert_eq!(cfg.app.open_events_in.url, "busycalevent://date/{date}");
        // The rest of the table and its written form still parse.
        assert!(cfg.app.show_in_dock);
        assert_eq!(parse(&toml::to_string_pretty(&cfg).unwrap()).unwrap(), cfg);
    }

    #[test]
    fn today_style_is_rounded_unless_circle() {
        assert_eq!(Config::default().ui.today_style, "rounded");
        let odd = parse("[ui]\ntoday_style = \"square\"\n").unwrap();
        assert_eq!(odd.ui.today_style, "rounded");
        let circle = parse("[ui]\ntoday_style = \"circle\"\n").unwrap();
        assert_eq!(circle.ui.today_style, "circle");
    }

    fn tempdir_path() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "horin-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn folder_is_in_dot_config_only_when_it_exists_there() {
        let home = tempdir_path();
        assert_eq!(dir_in(&home), ".horin");
        fs::create_dir_all(home.join(".config")).unwrap();
        assert_eq!(dir_in(&home), ".horin");
        // A file of that name isn't the folder.
        fs::write(home.join(".config/horin"), "").unwrap();
        assert_eq!(dir_in(&home), ".horin");
        fs::remove_file(home.join(".config/horin")).unwrap();
        // It wins over ~/.horin, also as a link (dotfiles kept elsewhere).
        fs::create_dir_all(home.join(".horin")).unwrap();
        fs::create_dir_all(home.join("dotfiles")).unwrap();
        std::os::unix::fs::symlink(home.join("dotfiles"), home.join(".config/horin")).unwrap();
        assert_eq!(dir_in(&home), ".config/horin");
    }

    #[test]
    fn defaults_match_spec() {
        let cfg = Config::default();
        assert!(cfg.app.show_in_dock);
        assert_eq!(cfg.app.global_shortcut, "Ctrl+Alt+Cmd+C");
        assert_eq!(cfg.ui.theme, "horin");
        assert_eq!(cfg.ui.sidebar_width, 232);
        assert!(!cfg.ui.transparency);
        assert_eq!(cfg.view.default_view, "week");
        assert_eq!(cfg.view.hour_height, 48);
        assert_eq!(cfg.view.day_start_hour, 8);
        assert_eq!(cfg.events.default_duration, 30);
        assert_eq!(cfg.events.default_alert, 10);
        assert_eq!(cfg.menubar.style, MenubarStyle::EventAndCountdown);
        assert_eq!(cfg.menubar.max_title_length, 24);
        assert!(!cfg.mcp.enabled);
        assert_eq!(cfg.mcp.port, 7387);
        assert!(cfg.mcp.allow_changes);
        assert_eq!(cfg.window.width, 1200);
    }

    #[test]
    fn roundtrips() {
        let mut cfg = Config::default();
        cfg.menubar.style = MenubarStyle::Countdown;
        cfg.calendars.hidden = vec!["a".into()];
        cfg.calendars.excluded = vec!["b".into()];
        cfg.calendars.busy_all_day = vec!["c".into()];
        cfg.session.last_view = Some("month".into());
        let text = toml::to_string_pretty(&cfg).unwrap();
        assert!(text.contains("style = \"countdown\""));
        assert_eq!(parse(&text).unwrap(), cfg);
    }

    #[test]
    fn calendar_groups_can_be_added_by_hand_to_a_written_file() {
        let mut text = toml::to_string_pretty(&Config::default()).unwrap();
        assert!(!text.contains("groups"));
        text.push_str("\n[[calendars.groups]]\nname = \"Family\"\ncalendars = [\"a\", \"b\"]\n");
        text.push_str("\n[[calendars.groups]]\nname = \"Work\"\ncalendars = [\"b\"]\n");
        let cfg = parse(&text).unwrap();
        assert_eq!(cfg.calendars.groups.len(), 2);
        assert_eq!(cfg.calendars.groups[0].name, "Family");
        assert_eq!(cfg.calendars.groups[0].calendars, ["a", "b"]);
        assert_eq!(parse(&toml::to_string_pretty(&cfg).unwrap()).unwrap(), cfg);
        // A Settings change made on a copy without the groups keeps them.
        let base = Config::default();
        let mut mine = base.clone();
        mine.view.show_weekends = false;
        assert_eq!(
            rebase(&base, &mine, &cfg).calendars.groups,
            cfg.calendars.groups
        );
    }

    #[test]
    fn saving_a_group_replaces_the_one_with_its_name() {
        let mut calendars = CalendarsConfig::default();
        calendars.save_group("Family".into(), vec!["a".into()]);
        calendars.save_group("Work".into(), vec!["b".into()]);
        calendars.save_group("Family".into(), vec!["c".into()]);
        assert_eq!(calendars.groups.len(), 2);
        assert_eq!(calendars.groups[0].name, "Family");
        assert_eq!(calendars.groups[0].calendars, ["c"]);
    }

    #[test]
    fn missing_file_gets_defaults_written() {
        let dir = tempdir_path();
        let path = dir.join("config.toml");
        assert_eq!(load_from(&path), Config::default());
        assert!(path.exists());
    }

    #[test]
    fn missing_keys_are_written_back() {
        let dir = tempdir_path();
        let path = dir.join("config.toml");
        fs::write(&path, "[ui]\ntheme = \"nord\"\n").unwrap();
        let cfg = load_from(&path);
        assert_eq!(cfg.ui.theme, "nord");
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("[menubar]"));
    }

    #[test]
    fn complete_file_is_not_rewritten() {
        let dir = tempdir_path();
        let path = dir.join("config.toml");
        let mut text = String::from("# mine\n");
        text.push_str(&toml::to_string_pretty(&Config::default()).unwrap());
        fs::write(&path, &text).unwrap();
        load_from(&path);
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
    }

    #[test]
    fn invalid_file_is_left_alone() {
        let dir = tempdir_path();
        let path = dir.join("config.toml");
        fs::write(&path, "[ui]\ntheme = 1\n").unwrap();
        assert_eq!(load_from(&path), Config::default());
        assert_eq!(fs::read_to_string(&path).unwrap(), "[ui]\ntheme = 1\n");
    }

    #[test]
    fn rebase_keeps_both_sides_changes() {
        let base = Config::default();
        let mut mine = base.clone();
        mine.view.show_weekends = false;
        mine.calendars.busy_all_day = vec!["holidays".into()];
        let mut theirs = base.clone();
        theirs.ui.theme = "nord".into();
        theirs.calendars.hidden = vec!["work".into()];
        let merged = rebase(&base, &mine, &theirs);
        assert!(!merged.view.show_weekends);
        assert_eq!(merged.calendars.busy_all_day, vec!["holidays".to_owned()]);
        assert_eq!(merged.ui.theme, "nord");
        assert_eq!(merged.calendars.hidden, vec!["work".to_owned()]);
        // Both changed the same setting: mine wins.
        mine.ui.theme = "dracula".into();
        assert_eq!(rebase(&base, &mine, &theirs).ui.theme, "dracula");
        // Nothing changed on my side: theirs as it is.
        assert_eq!(rebase(&base, &base, &theirs), theirs);
    }

    #[test]
    fn edited_config_keeps_window_and_session() {
        let mut current = Config::default();
        current.window.width = 999;
        current.session.last_view = Some("day".into());
        let cfg =
            parse_edited("[window]\nwidth = 1\n[view]\nhour_height = 60\n", &current).unwrap();
        assert_eq!(cfg.window.width, 999);
        assert_eq!(cfg.session.last_view.as_deref(), Some("day"));
        assert_eq!(cfg.view.hour_height, 60);
    }
}
