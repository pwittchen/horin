//! The main window and its chrome (SPEC.md §5.1), the dock icon, the global shortcut and
//! launch at login.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewWindow, WebviewWindowBuilder,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::state::{AppState, MainRequest, lock};

pub const MAIN: &str = "main";

/// Whether the main window has been made opaque since its web view was (re)created.
pub static MAIN_SHOWN: AtomicBool = AtomicBool::new(false);

/// Bumped each time the main window is hidden, so a stale destroy timer does nothing.
static HIDE_GENERATION: AtomicU64 = AtomicU64::new(0);

/// How long a hidden main window keeps its web view (SPEC.md §14).
const DESTROY_AFTER: Duration = Duration::from_mins(10);

/// The main window; recreated from tauri.conf.json when it was destroyed while hidden.
pub fn main_window(app: &AppHandle) -> Option<WebviewWindow> {
    if let Some(w) = app.get_webview_window(MAIN) {
        return Some(w);
    }
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == MAIN)?
        .clone();
    *lock(&app.state::<AppState>().main_ready) = false;
    MAIN_SHOWN.store(false, Ordering::SeqCst);
    let window = WebviewWindowBuilder::from_config(app, &config)
        .ok()?
        .build()
        .ok()?;
    restore_geometry(&window, app);
    set_window_opaque(&window, false);
    apply_zoom(app);
    Some(window)
}

/// Sizes the main window's whole interface as `[ui] zoom` says (the web view's page zoom, as
/// `⌘+` / `⌘-` do in a browser).
pub fn apply_zoom(app: &AppHandle) {
    let zoom = lock(&app.state::<AppState>().config).ui.zoom;
    if let Some(window) = app.get_webview_window(MAIN) {
        let _ = window.set_zoom(f64::from(zoom) / 100.0);
    }
}

/// Shows and focuses the main window, then hands it `request` (queued until its frontend is
/// ready).
pub fn open_main(app: &AppHandle, request: Option<MainRequest>) {
    HIDE_GENERATION.fetch_add(1, Ordering::SeqCst);
    let Some(window) = main_window(app) else {
        return;
    };
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
    if let Some(request) = request {
        let state = app.state::<AppState>();
        if *lock(&state.main_ready) {
            let _ = app.emit_to(MAIN, "main://request", request);
        } else {
            lock(&state.pending).push(request);
        }
    }
}

/// Hides the main window (`⌘W`, the close button); its web view goes after a while unless
/// `[app] keep_window_alive` is on.
pub fn hide_main(app: &AppHandle) {
    let Some(window) = app.get_webview_window(MAIN) else {
        return;
    };
    let _ = window.hide();
    let generation = HIDE_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let keep = lock(&app.state::<AppState>().config).app.keep_window_alive;
    if keep {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(DESTROY_AFTER);
        if HIDE_GENERATION.load(Ordering::SeqCst) != generation {
            return;
        }
        if let Some(w) = app.get_webview_window(MAIN)
            && !w.is_visible().unwrap_or(true)
        {
            *lock(&app.state::<AppState>().main_ready) = false;
            let _ = w.destroy();
        }
    });
}

pub fn toggle_main(app: &AppHandle) {
    let visible = app
        .get_webview_window(MAIN)
        .is_some_and(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false));
    if visible {
        hide_main(app);
    } else {
        open_main(app, None);
    }
}

pub fn restore_geometry(window: &WebviewWindow, app: &AppHandle) {
    let geometry = lock(&app.state::<AppState>().config).window.clone();
    let _ = window.set_size(LogicalSize::new(
        geometry.width.max(640),
        geometry.height.max(420),
    ));
    if geometry.has_position() {
        let _ = window.set_position(LogicalPosition::new(geometry.x, geometry.y));
    } else {
        let _ = window.center();
    }
}

pub fn remember_geometry(window: &WebviewWindow, app: &AppHandle) {
    let special = window.is_fullscreen().unwrap_or(false)
        || window.is_minimized().unwrap_or(false)
        || window.is_maximized().unwrap_or(false);
    if special || !window.is_visible().unwrap_or(false) {
        return;
    }
    let (Ok(scale), Ok(pos), Ok(size)) = (
        window.scale_factor(),
        window.outer_position(),
        window.inner_size(),
    ) else {
        return;
    };
    let pos = pos.to_logical::<i32>(scale);
    let size = size.to_logical::<u32>(scale);
    let state = app.state::<AppState>();
    let mut cfg = lock(&state.config);
    cfg.window.x = pos.x;
    cfg.window.y = pos.y;
    cfg.window.width = size.width;
    cfg.window.height = size.height;
}

/// Makes the whole window transparent or opaque. A window on screen at alpha 0 still renders,
/// so the first paint is never an empty web view (as in kayet).
#[cfg(target_os = "macos")]
pub fn set_window_opaque(window: &WebviewWindow, opaque: bool) {
    use objc2_app_kit::NSWindow;
    let w = window.clone();
    let _ = window.run_on_main_thread(move || {
        let Ok(ptr) = w.ns_window() else { return };
        // SAFETY: Tauri hands out a valid NSWindow pointer; we are on the main thread.
        let ns_window: &NSWindow = unsafe { &*ptr.cast::<NSWindow>() };
        ns_window.setAlphaValue(if opaque { 1.0 } else { 0.0 });
    });
}

#[cfg(not(target_os = "macos"))]
pub fn set_window_opaque(_window: &WebviewWindow, _opaque: bool) {}

/// The macOS appearance setting, `"dark"` or `"light"`, read from the user defaults (the app's
/// own appearance follows the theme once one is pinned).
#[cfg(target_os = "macos")]
pub fn system_appearance() -> &'static str {
    use objc2_foundation::{NSUserDefaults, ns_string};
    let style =
        NSUserDefaults::standardUserDefaults().stringForKey(ns_string!("AppleInterfaceStyle"));
    if style.is_some_and(|s| s.to_string().eq_ignore_ascii_case("dark")) {
        "dark"
    } else {
        "light"
    }
}

#[cfg(not(target_os = "macos"))]
pub fn system_appearance() -> &'static str {
    "light"
}

/// Dock icon shown (regular app) or not (menu-bar-only app).
pub fn set_dock_visible(app: &AppHandle, visible: bool) {
    #[cfg(target_os = "macos")]
    {
        let policy = if visible {
            tauri::ActivationPolicy::Regular
        } else {
            tauri::ActivationPolicy::Accessory
        };
        let _ = app.set_activation_policy(policy);
        // Switching back to a regular app needs the window brought forward to show the dock.
        if visible
            && let Some(w) = app.get_webview_window(MAIN)
            && w.is_visible().unwrap_or(false)
        {
            let _ = w.set_focus();
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (app, visible);
}

static SHORTCUT: Mutex<Option<String>> = Mutex::new(None);

/// Replaces the global shortcut toggling the main window; empty disables it.
pub fn register_shortcut(app: &AppHandle, old: &str, new: &str) {
    let gs = app.global_shortcut();
    if let Some(previous) = lock(&SHORTCUT).take() {
        let _ = gs.unregister(previous.as_str());
    } else if !old.is_empty() {
        let _ = gs.unregister(old);
    }
    if new.trim().is_empty() {
        return;
    }
    let result = gs.on_shortcut(new, |app, _shortcut, event| {
        if event.state == ShortcutState::Pressed {
            toggle_main(app);
        }
    });
    match result {
        Ok(()) => *lock(&SHORTCUT) = Some(new.to_owned()),
        Err(e) => {
            let _ = app.emit(
                "toast",
                format!("Couldn't register the shortcut {new}: {e}"),
            );
        }
    }
}

pub fn set_launch_at_login(app: &AppHandle, enabled: bool) {
    use tauri_plugin_autostart::ManagerExt;
    let manager = app.autolaunch();
    let result = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
    if let Err(e) = result {
        let _ = app.emit("toast", format!("Couldn't change launch at login: {e}"));
    }
}
