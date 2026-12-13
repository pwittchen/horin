//! The app menu. Items emit their id to the main window as a `menu` event; the frontend acts
//! on it (so the same code runs for the menu, the keyboard and the command palette).

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Runtime};

/// Items that need the calendar UI: off while the welcome screen asks for Calendar access.
const CALENDAR_ITEMS: &[&str] = &[
    "new-event",
    "undo",
    "redo",
    "delete-event",
    "duplicate-event",
    "join",
    "view-day",
    "view-week",
    "view-month",
    "view-year",
    "toggle-sidebar",
    "toggle-details",
    "palette",
    "zoom-in",
    "zoom-out",
    "zoom-reset",
    "refresh",
    "today",
    "prev",
    "next",
    "go-to-date",
];

/// Turns the calendar items of the app menu on or off.
pub fn set_calendar_items_enabled<R: Runtime>(
    app: &AppHandle<R>,
    enabled: bool,
) -> tauri::Result<()> {
    let Some(menu) = app.menu() else {
        return Ok(());
    };
    for kind in menu.items()? {
        let Some(sub) = kind.as_submenu() else {
            continue;
        };
        for id in CALENDAR_ITEMS {
            if let Some(item) = sub.get(*id).and_then(|k| k.as_menuitem().cloned()) {
                item.set_enabled(enabled)?;
            }
        }
    }
    Ok(())
}

/// The horin menu's Install / Uninstall Command Line Tool… item. One item whose label follows
/// the command's state; `main.rs` turns its id into `install-cli` or `uninstall-cli`.
pub const CLI_ITEM: &str = "cli-tool";

fn cli_label(installed: bool) -> &'static str {
    if installed {
        "Uninstall Command Line Tool…"
    } else {
        "Install Command Line Tool…"
    }
}

/// Relabels the Install / Uninstall Command Line Tool… item.
pub fn set_cli_item<R: Runtime>(app: &AppHandle<R>, installed: bool) -> tauri::Result<()> {
    let Some(menu) = app.menu() else {
        return Ok(());
    };
    for kind in menu.items()? {
        if let Some(item) = kind
            .as_submenu()
            .and_then(|sub| sub.get(CLI_ITEM))
            .and_then(|k| k.as_menuitem().cloned())
        {
            item.set_text(cli_label(installed))?;
        }
    }
    Ok(())
}

fn item<R: Runtime>(
    app: &AppHandle<R>,
    id: &str,
    label: &str,
    accel: Option<&str>,
) -> tauri::Result<MenuItem<R>> {
    MenuItem::with_id(app, id, label, true, accel)
}

#[allow(clippy::too_many_lines)]
pub fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    let sep = || PredefinedMenuItem::separator(app);
    let horin = Submenu::with_items(
        app,
        "horin",
        true,
        &[
            &item(app, "about", "About horin", None)?,
            &item(app, "check-updates", "Check for Updates…", None)?,
            &item(app, CLI_ITEM, cli_label(crate::control::installed()), None)?,
            &sep()?,
            &item(app, "settings", "Settings…", Some("CmdOrCtrl+,"))?,
            &sep()?,
            &PredefinedMenuItem::services(app, None)?,
            &sep()?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &sep()?,
            &PredefinedMenuItem::quit(app, None)?,
        ],
    )?;
    let file = Submenu::with_items(
        app,
        "File",
        true,
        &[
            &item(app, "new-event", "New Event", Some("CmdOrCtrl+N"))?,
            &sep()?,
            &item(app, "close-window", "Close Window", Some("CmdOrCtrl+W"))?,
        ],
    )?;
    let edit = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &item(app, "undo", "Undo", Some("CmdOrCtrl+Z"))?,
            &item(app, "redo", "Redo", Some("CmdOrCtrl+Shift+Z"))?,
            &sep()?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
            &sep()?,
            &item(app, "delete-event", "Delete Event", None)?,
            &item(
                app,
                "duplicate-event",
                "Duplicate Event",
                Some("CmdOrCtrl+D"),
            )?,
            &item(app, "join", "Join Meeting", Some("CmdOrCtrl+J"))?,
        ],
    )?;
    let view = Submenu::with_items(
        app,
        "View",
        true,
        &[
            &item(app, "view-day", "Day", None)?,
            &item(app, "view-week", "Week", None)?,
            &item(app, "view-month", "Month", None)?,
            &item(app, "view-year", "Year", None)?,
            &sep()?,
            &item(
                app,
                "toggle-sidebar",
                "Toggle Sidebar",
                Some("CmdOrCtrl+\\"),
            )?,
            &item(
                app,
                "toggle-details",
                "Toggle Details",
                Some("CmdOrCtrl+Alt+\\"),
            )?,
            &item(app, "palette", "Command Palette…", Some("CmdOrCtrl+K"))?,
            &sep()?,
            &item(app, "text-bigger", "Make Text Bigger", Some("CmdOrCtrl+="))?,
            &item(
                app,
                "text-smaller",
                "Make Text Smaller",
                Some("CmdOrCtrl+-"),
            )?,
            &item(app, "text-reset", "Actual Size", Some("CmdOrCtrl+0"))?,
            &sep()?,
            &item(app, "zoom-in", "Taller Hours", Some("CmdOrCtrl+Alt+="))?,
            &item(app, "zoom-out", "Shorter Hours", Some("CmdOrCtrl+Alt+-"))?,
            &item(app, "zoom-reset", "Default Hour Height", None)?,
            &sep()?,
            &item(
                app,
                "appearance",
                "Switch Appearance…",
                Some("CmdOrCtrl+Shift+L"),
            )?,
            &item(app, "theme", "Switch Theme…", None)?,
            &sep()?,
            &item(app, "refresh", "Refresh", Some("CmdOrCtrl+R"))?,
            &PredefinedMenuItem::fullscreen(app, None)?,
        ],
    )?;
    let go = Submenu::with_items(
        app,
        "Go",
        true,
        &[
            &item(app, "today", "Today", None)?,
            &item(app, "prev", "Previous Period", None)?,
            &item(app, "next", "Next Period", None)?,
            &item(app, "go-to-date", "Go to Date…", None)?,
        ],
    )?;
    let window = Submenu::with_items(
        app,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, None)?,
        ],
    )?;
    let help = Submenu::with_items(
        app,
        "Help",
        true,
        &[
            &item(app, "whats-new", "What's New", None)?,
            &item(app, "website", "horin on GitHub", None)?,
        ],
    )?;
    Menu::with_items(app, &[&horin, &file, &edit, &view, &go, &window, &help])
}
