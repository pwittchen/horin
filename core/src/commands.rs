//! `#[tauri::command]` handlers — the frontend's API (SPEC.md §13).

// Tauri commands take their arguments (State, AppHandle, …) by value.
#![allow(clippy::needless_pass_by_value)]

use std::process::Command;
use std::sync::atomic::Ordering;

use serde::{Deserialize, Serialize};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

use crate::actions::{self, By, RangeView};
use crate::clock;
use crate::config::{self, Config};
use crate::model::{Access, Account, Draft, Event, Patch, Span};
use crate::state::{Activity, AppState, MainRequest, lock};
use crate::themes::ThemeFile;
use crate::windows;

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Everything the frontend needs before its first paint, so no wrong theme ever flashes
/// (SPEC.md §9).
#[derive(Serialize)]
pub struct Boot {
    config: Config,
    /// The theme file's colors, when a theme other than the built-in one is set.
    theme: Option<ThemeFile>,
    theme_error: Option<String>,
    appearance: &'static str,
    access: Access,
    version: String,
    /// Today, `YYYY-MM-DD`.
    today: String,
    time_zone: String,
    /// The Mac's language and region, e.g. `de-DE`: dates in the "System" format follow it.
    locale: String,
}

#[tauri::command]
pub fn boot(app: AppHandle, state: State<'_, AppState>) -> Boot {
    let config = state.config();
    let (theme, theme_error) = if config.ui.theme == "horin" {
        (None, None)
    } else {
        match crate::themes::load(&config.ui.theme) {
            Ok(t) => (Some(t), None),
            Err(e) => (None, Some(e)),
        }
    };
    Boot {
        config,
        theme,
        theme_error,
        appearance: windows::system_appearance(),
        access: crate::eventkit::access(),
        version: app.package_info().version.to_string(),
        today: clock::format_date(clock::local_date(clock::now_ms())),
        time_zone: clock::zone_name(),
        locale: clock::system_locale(),
    }
}

/// Marks the main window's frontend as ready and hands over the requests made meanwhile.
#[tauri::command]
pub fn take_pending(state: State<'_, AppState>) -> Vec<MainRequest> {
    *lock(&state.main_ready) = true;
    std::mem::take(&mut *lock(&state.pending))
}

/// Turns the app menu's calendar items off while the welcome screen is shown, on after it.
#[tauri::command]
pub fn set_calendar_menu(app: AppHandle, enabled: bool) -> CmdResult<()> {
    crate::menu::set_calendar_items_enabled(&app, enabled).map_err(err)
}

#[derive(Serialize)]
pub struct AccessInfo {
    access: Access,
    /// Whether any calendar exists (granted but no accounts, SPEC.md §4.1).
    has_calendars: bool,
}

#[tauri::command]
pub async fn access_status(state: State<'_, AppState>) -> CmdResult<AccessInfo> {
    let access = crate::eventkit::access();
    let has_calendars = if access == Access::Granted {
        state.calendars.run(|store| store.has_calendars()).await?
    } else {
        false
    };
    Ok(AccessInfo {
        access,
        has_calendars,
    })
}

/// Shows the system prompt and resolves with the access state once it is answered (also
/// emitted as `calendar://access`). Without a prompt (macOS refused to show one, e.g. for a
/// binary started from a terminal) it resolves right away with the unchanged state.
#[tauri::command]
pub async fn request_access(app: AppHandle, state: State<'_, AppState>) -> CmdResult<Access> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    state
        .calendars
        .run(move |store| {
            let tx = std::sync::Mutex::new(Some(tx));
            store.request_access(move |granted| {
                if let Some(tx) = lock(&tx).take() {
                    let _ = tx.send(granted);
                }
            });
        })
        .await?;
    let granted = rx.await.unwrap_or(false);
    if granted {
        state.calendars.spawn(crate::eventkit::Store::reset);
    }
    let _ = tauri::Emitter::emit(&app, "calendar://access", granted);
    crate::menubar::refresh(&app);
    Ok(crate::eventkit::access())
}

#[tauri::command]
pub async fn list_accounts(app: AppHandle) -> CmdResult<Vec<Account>> {
    actions::accounts(&app).await
}

#[tauri::command]
pub fn set_calendar_visible(app: AppHandle, state: State<'_, AppState>, id: String, visible: bool) {
    state.update_config(&app, |cfg| {
        cfg.calendars.hidden.retain(|h| *h != id);
        if !visible {
            cfg.calendars.hidden.push(id);
        }
    });
}

/// Turns a calendar off or back on in Settings → Accounts.
#[tauri::command]
pub fn set_calendar_excluded(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    excluded: bool,
) {
    state.update_config(&app, |cfg| {
        cfg.calendars.excluded.retain(|h| *h != id);
        if excluded {
            cfg.calendars.excluded.push(id);
        }
    });
}

/// Shows exactly `visible` among `all` (solo, show all, hide all in account).
#[tauri::command]
pub fn set_visible_only(
    app: AppHandle,
    state: State<'_, AppState>,
    all: Vec<String>,
    visible: Vec<String>,
) {
    state.update_config(&app, |cfg| {
        cfg.calendars.hidden.retain(|h| !all.contains(h));
        cfg.calendars
            .hidden
            .extend(all.into_iter().filter(|id| !visible.contains(id)));
    });
}

#[tauri::command]
pub fn set_default_calendar(app: AppHandle, state: State<'_, AppState>, id: String) {
    state.update_config(&app, |cfg| cfg.calendars.default = id);
}

#[tauri::command]
pub async fn default_calendar(state: State<'_, AppState>) -> CmdResult<Option<String>> {
    let preferred = lock(&state.config).calendars.default.clone();
    state
        .calendars
        .run(move |store| store.default_calendar_id(&preferred))
        .await
}

#[tauri::command]
pub async fn events_in_range(app: AppHandle, start: String, days: usize) -> CmdResult<RangeView> {
    actions::range(&app, &start, days).await
}

/// Events per day over up to 372 days, for Year view.
#[tauri::command]
pub async fn day_counts(app: AppHandle, start: String, days: usize) -> CmdResult<Vec<u32>> {
    actions::day_counts(&app, &start, days).await
}

#[tauri::command]
pub async fn event(app: AppHandle, id: String) -> CmdResult<Option<Event>> {
    actions::event(&app, &id).await
}

#[tauri::command]
pub async fn create_event(app: AppHandle, draft: Draft) -> CmdResult<Event> {
    actions::create(&app, draft, &By::User).await
}

#[tauri::command]
pub async fn update_event(
    app: AppHandle,
    id: String,
    patch: Patch,
    span: Option<Span>,
) -> CmdResult<Event> {
    actions::update(&app, &id, patch, span.unwrap_or_default(), &By::User).await
}

#[tauri::command]
pub async fn delete_event(app: AppHandle, id: String, span: Option<Span>) -> CmdResult<()> {
    actions::delete(&app, &id, span.unwrap_or_default(), &By::User)
        .await
        .map(|_| ())
}

#[tauri::command]
pub async fn undo(app: AppHandle) -> CmdResult<Option<String>> {
    actions::undo(&app).await
}

#[tauri::command]
pub async fn redo(app: AppHandle) -> CmdResult<Option<String>> {
    actions::redo(&app).await
}

#[derive(Serialize)]
pub struct SearchResult {
    seq: u64,
    events: Vec<Event>,
}

/// ±1 year search; a result for an outdated `seq` comes back empty.
#[tauri::command]
pub async fn search_events(
    app: AppHandle,
    state: State<'_, AppState>,
    query: String,
    seq: u64,
) -> CmdResult<SearchResult> {
    state.search_seq.fetch_max(seq, Ordering::SeqCst);
    let events = actions::search(&app, &query, None).await?;
    if state.search_seq.load(Ordering::SeqCst) != seq {
        return Ok(SearchResult {
            seq,
            events: vec![],
        });
    }
    Ok(SearchResult { seq, events })
}

#[tauri::command]
pub fn refresh(state: State<'_, AppState>) {
    state.calendars.spawn(|store| {
        store.refresh();
        store.invalidate();
    });
}

fn open(target: &str) -> CmdResult<()> {
    Command::new("/usr/bin/open")
        .arg(target)
        .status()
        .map_err(err)
        .and_then(|s| {
            if s.success() {
                Ok(())
            } else {
                Err(format!("Couldn't open {target}"))
            }
        })
}

/// Schemes `open_url` accepts (SPEC.md §13 "Security & privacy").
fn allowed_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    [
        "http://",
        "https://",
        "mailto:",
        "tel:",
        "maps:",
        "zoommtg:",
        "msteams:",
        "slack:",
        "webex:",
        "x-apple.systempreferences:",
        "ical:",
    ]
    .iter()
    .any(|s| lower.starts_with(s))
}

#[tauri::command]
pub async fn open_url(url: String) -> CmdResult<()> {
    if !allowed_url(&url) {
        return Err(format!("Refusing to open {url}"));
    }
    open(url.trim())
}

/// Opens a meeting link; Zoom links go to the Zoom app when it is installed (SPEC.md §4.5).
#[tauri::command]
pub async fn join(url: String) -> CmdResult<()> {
    let zoom_installed = std::path::Path::new("/Applications/zoom.us.app").exists();
    let target = zoom_installed
        .then(|| crate::conference::zoom_app_url(&url))
        .flatten()
        .unwrap_or(url);
    open_url(target).await
}

fn percent_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Opens a location in Maps.
#[tauri::command]
pub async fn open_location(location: String) -> CmdResult<()> {
    open(&format!("maps://?q={}", percent_encode(location.trim())))
}

/// Places matching what is typed in a location field (Apple Maps, no API key).
#[tauri::command]
pub async fn search_places(app: AppHandle, query: String) -> CmdResult<Vec<crate::places::Place>> {
    crate::places::search(&app, &query).await
}

/// Opens the event in Calendar.app (`ical://`), falling back to showing its day there.
/// The weather where the Mac is, for the sidebar; `unit` is "system" | "celsius" | "fahrenheit".
#[tauri::command]
pub async fn weather(app: AppHandle, unit: String) -> crate::weather::Report {
    crate::weather::current(&app, &unit).await
}

/// Whether horin may use the Mac's location (for the weather); `ask` shows the macOS prompt
/// when it was never asked.
#[tauri::command]
pub async fn location_access(app: AppHandle, ask: bool) -> crate::weather::Access {
    crate::weather::location_access(&app, ask).await
}

#[tauri::command]
pub async fn open_in_calendar(app: AppHandle, id: String) -> CmdResult<()> {
    let event = actions::event(&app, &id)
        .await?
        .ok_or_else(|| "That event no longer exists.".to_owned())?;
    let (item, _) = crate::eventkit::convert::parse_id(&id).ok_or("invalid id")?;
    if open(&format!(
        "ical://ekevent/{}?method=show&options=more",
        percent_encode(item)
    ))
    .is_ok()
    {
        return Ok(());
    }
    let date = clock::local_date(event.start);
    let script = format!(
        "tell application \"Calendar\"\nactivate\nswitch view to day view\nview calendar at date \"{}\"\nend tell",
        date.format("%-m/%-d/%Y")
    );
    Command::new("/usr/bin/osascript")
        .args(["-e", &script])
        .status()
        .map_err(err)
        .map(|_| ())
}

/// Opens a System Settings pane: `privacy` (Calendars), `location` (Location Services),
/// `notifications` (horin's notifications) or `accounts` (Internet Accounts).
#[tauri::command]
pub async fn open_system_settings(app: AppHandle, pane: String) -> CmdResult<()> {
    if pane == "notifications" {
        return open(&format!(
            "x-apple.systempreferences:com.apple.Notifications-Settings.extension?id={}",
            app.config().identifier
        ));
    }
    let url = match pane.as_str() {
        "privacy" => "x-apple.systempreferences:com.apple.preference.security?Privacy_Calendars",
        "location" => {
            "x-apple.systempreferences:com.apple.preference.security?Privacy_LocationServices"
        }
        _ => "x-apple.systempreferences:com.apple.Internet-Accounts-Settings.extension",
    };
    open(url)
}

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> Config {
    state.config()
}

/// Saves the config from Settings; window geometry and the session stay the backend's.
#[tauri::command]
pub fn set_config(app: AppHandle, state: State<'_, AppState>, cfg: Config) {
    state.update_config(&app, move |current| {
        let window = current.window.clone();
        let session = current.session.clone();
        *current = cfg;
        current.window = window;
        current.session = session;
    });
}

/// Remembers the view and date shown, restored at launch.
#[tauri::command]
pub fn set_session(state: State<'_, AppState>, view: String, date: String) {
    let mut cfg = lock(&state.config);
    cfg.session.last_view = Some(view);
    cfg.session.last_date = Some(date);
}

/// Opens `config.toml` in the default text editor.
#[tauri::command]
pub fn open_config_file(state: State<'_, AppState>) -> CmdResult<()> {
    let path = config::config_path();
    if !path.exists() {
        state.save_config();
    }
    Command::new("/usr/bin/open")
        .arg("-t")
        .arg(&path)
        .status()
        .map_err(err)
        .map(|_| ())
}

/// Re-reads `config.toml` if it was edited outside horin; returns the new config then.
#[tauri::command]
pub fn reload_config(app: AppHandle, state: State<'_, AppState>) -> CmdResult<Option<Config>> {
    let Ok(text) = std::fs::read_to_string(config::config_path()) else {
        return Ok(None);
    };
    let current = state.config();
    let cfg = config::parse_edited(&text, &current)
        .map_err(|e| format!("Invalid config: {}", e.message()))?;
    if cfg == current {
        return Ok(None);
    }
    let new = cfg.clone();
    state.update_config(&app, move |c| *c = cfg);
    Ok(Some(new))
}

#[tauri::command]
pub fn get_theme(name: String) -> CmdResult<ThemeFile> {
    crate::themes::load(&name)
}

#[tauri::command]
pub fn list_themes() -> CmdResult<Vec<String>> {
    crate::themes::list()
}

#[tauri::command]
pub fn system_appearance() -> &'static str {
    windows::system_appearance()
}

/// Makes the main window opaque once the frontend painted its first screen.
#[tauri::command]
pub fn show_window(window: WebviewWindow) {
    windows::MAIN_SHOWN.store(true, Ordering::SeqCst);
    windows::set_window_opaque(&window, true);
}

#[tauri::command]
pub fn hide_window(app: AppHandle) {
    windows::hide_main(&app);
}

#[derive(Deserialize)]
pub struct ContextMenuItem {
    /// `None` renders a separator.
    id: Option<String>,
    #[serde(default)]
    label: String,
    #[serde(default = "yes")]
    enabled: bool,
}

fn yes() -> bool {
    true
}

/// Shows a native context menu; the chosen item arrives as a `menu` event with its id.
#[tauri::command]
pub fn show_context_menu(
    app: AppHandle,
    window: WebviewWindow,
    items: Vec<ContextMenuItem>,
) -> CmdResult<()> {
    let menu = Menu::new(&app).map_err(err)?;
    for item in items {
        match item.id {
            Some(id) => menu
                .append(
                    &MenuItem::with_id(&app, id, item.label, item.enabled, None::<&str>)
                        .map_err(err)?,
                )
                .map_err(err)?,
            None => menu
                .append(&PredefinedMenuItem::separator(&app).map_err(err)?)
                .map_err(err)?,
        }
    }
    window.popup_menu(&menu).map_err(err)
}

// ------------------------------------------------------------------ menu bar popover

#[tauri::command]
pub async fn menubar_data(app: AppHandle) -> CmdResult<crate::menubar::PopoverData> {
    crate::menubar::popover_data(&app).await
}

#[tauri::command]
pub fn menubar_resize(app: AppHandle, height: f64) {
    crate::menubar::resize_popover(&app, height);
}

/// An action from the popover: open the main window (optionally with a request) or quit.
#[tauri::command]
pub fn menubar_action(app: AppHandle, action: String, request: Option<MainRequest>) {
    crate::menubar::hide_popover(&app);
    match action.as_str() {
        "quit" => app.exit(0),
        "hide" => {}
        _ => windows::open_main(&app, request),
    }
}

#[tauri::command]
pub fn quit(app: AppHandle) {
    app.exit(0);
}

// ------------------------------------------------------------------ MCP

#[derive(Serialize)]
pub struct McpInfo {
    #[serde(flatten)]
    status: crate::mcp::server::McpStatus,
    /// Only while the server is enabled.
    token: Option<String>,
}

fn mcp_settings(state: &AppState) -> (bool, u16) {
    let cfg = lock(&state.config);
    (cfg.mcp.enabled, cfg.mcp.port)
}

#[tauri::command]
pub async fn mcp_status(app: AppHandle) -> CmdResult<McpInfo> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let (enabled, port) = mcp_settings(&state);
        let token = if enabled {
            state.mcp.token(true)?
        } else {
            None
        };
        Ok(McpInfo {
            status: state.mcp.status(port),
            token,
        })
    })
    .await
    .map_err(err)?
}

#[tauri::command]
pub async fn mcp_regenerate_token(app: AppHandle) -> CmdResult<()> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || handle.state::<AppState>().mcp.regenerate_token())
        .await
        .map_err(err)??;
    let _ = app.emit("mcp://status", ());
    Ok(())
}

/// The snippet for Settings → MCP → Copy client config (`claude_code`, `claude_desktop`, `http`).
#[tauri::command]
pub async fn mcp_client_config(app: AppHandle, kind: String) -> CmdResult<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let (enabled, port) = mcp_settings(&state);
        let port = state.mcp.status(port).port;
        let token = if enabled {
            state.mcp.token(true)?
        } else {
            None
        };
        crate::mcp::server::client_config(&kind, port, token.as_deref())
    })
    .await
    .map_err(err)?
}

#[tauri::command]
pub fn mcp_activity(state: State<'_, AppState>) -> Vec<Activity> {
    lock(&state.activity).iter().cloned().collect()
}

// ------------------------------------------------------------------ updates

#[tauri::command]
pub async fn check_for_updates(app: AppHandle) -> CmdResult<()> {
    tauri::async_runtime::spawn_blocking(move || crate::update::check(&app, true))
        .await
        .map_err(err)
}

#[tauri::command]
pub async fn answer_update(app: AppHandle, answer: String) -> CmdResult<()> {
    tauri::async_runtime::spawn_blocking(move || crate::update::answer(&app, &answer))
        .await
        .map_err(err)
}

#[tauri::command]
pub async fn get_changelog() -> CmdResult<Vec<crate::update::ChangelogEntry>> {
    tauri::async_runtime::spawn_blocking(crate::update::releases)
        .await
        .map_err(err)?
}

#[tauri::command]
pub fn mark_changelog_seen(state: State<'_, AppState>, version: String) {
    lock(&state.config).session.last_seen_version = Some(version);
    state.save_config();
}

/// When horin last checked for updates and whether a newer version is out.
#[tauri::command]
pub fn update_status(app: AppHandle) -> crate::update::Status {
    crate::update::status(&app)
}

/// The config as it is before anything is changed, for Settings' "reset to default".
#[tauri::command]
pub fn default_config() -> Config {
    Config::default()
}

/// Shows a sample event alert through Notification Center, or tells that macOS doesn't let
/// horin's alerts through.
#[tauri::command]
pub async fn test_notification(app: AppHandle) -> crate::notify::TestResult {
    crate::notify::test(&app).await
}

#[tauri::command]
pub fn restart_app(app: AppHandle, state: State<'_, AppState>) {
    state.save_config();
    app.request_restart();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_allowlist() {
        assert!(allowed_url("https://meet.google.com/x"));
        assert!(allowed_url("mailto:a@b.c"));
        assert!(allowed_url("zoommtg://zoom.us/join?confno=1"));
        assert!(!allowed_url("file:///etc/passwd"));
        assert!(!allowed_url("javascript:alert(1)"));
        assert!(!allowed_url("/Applications/Calculator.app"));
    }

    #[test]
    fn encodes() {
        assert_eq!(
            percent_encode("Room 3, Kraków"),
            "Room%203%2C%20Krak%C3%B3w"
        );
    }
}
