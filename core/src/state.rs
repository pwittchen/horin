//! Shared app state: the configuration, the calendar thread, undo history, the MCP server.

use std::collections::{HashSet, VecDeque};
use std::sync::atomic::AtomicU64;
use std::sync::{Mutex, MutexGuard};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::config::{self, Config};
use crate::eventkit::Calendars;
use crate::mcp::server::McpServer;
use crate::undo::History;

/// One MCP tool call, for the activity log in Settings → MCP (SPEC.md §11.1).
#[derive(Debug, Clone, Serialize)]
pub struct Activity {
    pub time: i64,
    pub client: String,
    pub tool: String,
    pub summary: String,
}

/// Something the main window should do once it is ready (SPEC.md §7.3).
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum MainRequest {
    Event { id: String },
    Date { date: String },
    New,
    Settings,
}

pub struct AppState {
    pub config: Mutex<Config>,
    pub calendars: Calendars,
    pub history: Mutex<History>,
    pub mcp: McpServer,
    pub activity: Mutex<VecDeque<Activity>>,
    /// The latest search request (SPEC.md §5.3): older ones return nothing.
    pub search_seq: AtomicU64,
    /// Requests for the main window made while it was (re)loading.
    pub pending: Mutex<Vec<MainRequest>>,
    /// Whether the main window's frontend has started and takes requests as events.
    pub main_ready: Mutex<bool>,
    /// `config.toml` as horin last read or wrote it (empty when it didn't parse at launch).
    /// A file that differs from it was edited outside horin.
    written: Mutex<Option<String>>,
}

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub const MAX_ACTIVITY: usize = 50;

impl AppState {
    /// `on_disk`: `config.toml` as it was read at launch (see `written`).
    pub fn new(config: Config, on_disk: Option<String>) -> Self {
        crate::clock::set_date_style(crate::clock::DateStyle::from_config(
            &config.view.date_format,
        ));
        Self {
            config: Mutex::new(config),
            calendars: Calendars::start(),
            history: Mutex::default(),
            mcp: McpServer::default(),
            activity: Mutex::default(),
            search_seq: AtomicU64::new(0),
            pending: Mutex::default(),
            main_ready: Mutex::new(false),
            written: Mutex::new(on_disk),
        }
    }

    pub fn config(&self) -> Config {
        lock(&self.config).clone()
    }

    /// Saves the config. Edits made to `config.toml` outside horin since it was last written
    /// are taken in (and applied) first, so they aren't overwritten. While the file doesn't
    /// parse it is left alone.
    pub fn save_config(&self, app: &AppHandle) {
        match self.take_in_edits() {
            Ok(changed) => {
                self.write_config();
                if let Some((old, new)) = changed {
                    apply(app, &old, &new);
                }
            }
            Err(e) => eprintln!("horin: not saving the config: {e}"),
        }
    }

    /// Re-reads `config.toml` if it was edited outside horin and applies it. Runs whenever a
    /// horin window gets focus.
    pub fn reload_config(&self, app: &AppHandle) -> Result<(), String> {
        if let Some((old, new)) = self.take_in_edits()? {
            apply(app, &old, &new);
        }
        Ok(())
    }

    /// Takes in edits made to `config.toml` outside horin since horin last wrote it, except
    /// window geometry and the session, which the running app owns. Returns the config
    /// before and after when that changed it.
    fn take_in_edits(&self) -> Result<Option<(Config, Config)>, String> {
        let mut written = lock(&self.written);
        let Ok(text) = std::fs::read_to_string(config::config_path()) else {
            return Ok(None);
        };
        if written.as_deref().is_none_or(|w| w == text) {
            return Ok(None);
        }
        let mut cfg = lock(&self.config);
        let new = config::parse_edited(&text, &cfg)
            .map_err(|e| format!("Invalid config: {}", e.message()))?;
        *written = Some(text);
        if new == *cfg {
            return Ok(None);
        }
        let old = std::mem::replace(&mut *cfg, new.clone());
        Ok(Some((old, new)))
    }

    fn write_config(&self) {
        let mut written = lock(&self.written);
        match config::save_to(&config::config_path(), &self.config()) {
            Ok(text) => *written = Some(text),
            Err(e) => eprintln!("horin: failed to save config: {e}"),
        }
    }

    /// Calendars hidden in the sidebar.
    pub fn hidden(&self) -> HashSet<String> {
        lock(&self.config)
            .calendars
            .hidden
            .iter()
            .cloned()
            .collect()
    }

    /// Calendars turned off in Settings → Accounts.
    pub fn excluded(&self) -> HashSet<String> {
        lock(&self.config)
            .calendars
            .excluded
            .iter()
            .cloned()
            .collect()
    }

    pub fn log_activity(&self, app: &AppHandle, entry: Activity) {
        let mut log = lock(&self.activity);
        log.push_front(entry);
        log.truncate(MAX_ACTIVITY);
        drop(log);
        let _ = app.emit("mcp://activity", ());
    }

    /// Changes the config with `edit`, saves it and applies what changed. Edits made to the
    /// file outside horin are taken in before `edit` runs.
    pub fn update_config(&self, app: &AppHandle, edit: impl FnOnce(&mut Config)) {
        let taken = self.take_in_edits();
        if let Err(e) = &taken {
            eprintln!("horin: not saving the config: {e}");
        }
        let old = match &taken {
            Ok(Some((old, _))) => old.clone(),
            _ => self.config(),
        };
        let new = {
            let mut cfg = lock(&self.config);
            edit(&mut cfg);
            cfg.clone()
        };
        if taken.is_ok() {
            self.write_config();
        }
        apply(app, &old, &new);
    }
}

/// Applies the side effects of a config change (SPEC.md §10: every change applies
/// immediately) and tells every window.
pub fn apply(app: &AppHandle, old: &Config, new: &Config) {
    if old.app.show_in_dock != new.app.show_in_dock {
        crate::windows::set_dock_visible(app, new.app.show_in_dock);
    }
    if old.app.global_shortcut != new.app.global_shortcut {
        crate::windows::register_shortcut(app, &old.app.global_shortcut, &new.app.global_shortcut);
    }
    if old.app.launch_at_login != new.app.launch_at_login {
        crate::windows::set_launch_at_login(app, new.app.launch_at_login);
    }
    if old.mcp.enabled != new.mcp.enabled || old.mcp.port != new.mcp.port {
        let app = app.clone();
        let (enabled, port) = (new.mcp.enabled, new.mcp.port);
        tauri::async_runtime::spawn(async move {
            app.state::<AppState>().mcp.apply(&app, enabled, port).await;
            let _ = app.emit("mcp://status", ());
        });
    }
    if old.menubar != new.menubar
        || old.calendars.hidden != new.calendars.hidden
        || old.calendars.excluded != new.calendars.excluded
        || old.view.show_declined != new.view.show_declined
    {
        crate::menubar::refresh(app);
    }
    if new.notifications.enabled && !old.notifications.enabled {
        crate::notify::ask(app);
    }
    if old.ui.zoom != new.ui.zoom {
        crate::windows::apply_zoom(app);
    }
    if old.ui.language != new.ui.language {
        crate::i18n::set_from_config(new);
    }
    if old.view.date_format != new.view.date_format {
        // Repeat summaries spell a date out: drop the events read with the old format.
        crate::clock::set_date_style(crate::clock::DateStyle::from_config(&new.view.date_format));
        app.state::<AppState>()
            .calendars
            .spawn(crate::eventkit::Store::invalidate);
    }
    let _ = app.emit("config://changed", new);
}
