//! horin — time, on your terms. Bootstrap: windows (main, menu bar popover), activation
//! policy, menu, observers and the minute tick.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod cache;
mod cli;
mod clock;
mod commands;
mod conference;
mod config;
mod control;
mod eventkit;
mod i18n;
mod layout;
mod mcp;
mod menu;
mod menubar;
mod model;
mod next_event;
mod notify;
mod places;
mod search;
mod state;
mod themes;
mod undo;
mod update;
mod weather;
mod windows;

use tauri::menu::MenuEvent;
use tauri::{AppHandle, Emitter, Manager, RunEvent, Window, WindowEvent};

use eventkit::observer::{self, Signal};
use state::{AppState, lock};

#[allow(clippy::too_many_lines)]
fn main() {
    // `horin <command>`: the command line (SPEC.md §11.4), `horin mcp` included; no app, no
    // windows.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if cli::wanted(&args) {
        // Match the app's default-config fallback without creating a file just to run `horin help`.
        let cfg = std::fs::read_to_string(config::config_path())
            .ok()
            .and_then(|text| config::parse(&text).ok())
            .unwrap_or_default();
        i18n::set_from_config(&cfg);
        std::process::exit(cli::main(&args));
    }
    // Started by `horin <command>`: no window, just the menu bar item and the socket. The
    // variable goes, so a restart after an update shows the window again.
    let background = std::env::var_os(control::BACKGROUND_ENV).is_some();
    if background {
        // SAFETY: no other thread runs yet.
        unsafe { std::env::remove_var(control::BACKGROUND_ENV) };
    }
    let config = config::load_from(&config::config_path());
    i18n::set_from_config(&config);
    // The file as horin starts with it. One that doesn't parse counts as edited, so horin
    // leaves it alone until it is fixed instead of overwriting it with defaults.
    let on_disk =
        std::fs::read_to_string(config::config_path())
            .ok()
            .map(|text| match config::parse(&text) {
                Ok(_) => text,
                Err(_) => String::new(),
            });

    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .manage(AppState::new(config, on_disk))
        .menu(menu::build)
        .on_menu_event(|app, event| on_menu_event(app, &event))
        .setup(move |app| {
            let handle = app.handle().clone();
            let state = app.state::<AppState>();
            state.save_config(&handle);
            let cfg = state.config();

            windows::set_dock_visible(&handle, cfg.app.show_in_dock);
            windows::register_shortcut(&handle, "", &cfg.app.global_shortcut);

            // The main window goes on screen transparent and turns opaque once the frontend
            // painted (`show_window`), so launch never flashes an empty or wrongly themed view.
            if let Some(window) = app.get_webview_window(windows::MAIN) {
                windows::restore_geometry(&window, &handle);
                windows::set_window_opaque(&window, false);
                windows::apply_zoom(&handle);
                if !background {
                    window.show()?;
                }
                let fallback = window.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(3));
                    if !windows::MAIN_SHOWN.load(std::sync::atomic::Ordering::SeqCst) {
                        windows::set_window_opaque(&fallback, true);
                    }
                });
            }

            control::serve(&handle);
            control::refresh_cli(&handle);
            menubar::create_popover(&handle);
            menubar::refresh(&handle);
            menubar::start_ticks(&handle);

            let signals = handle.clone();
            observer::start(move |signal| on_signal(&signals, signal));

            if cfg.mcp.enabled {
                let app = handle.clone();
                tauri::async_runtime::spawn(async move {
                    app.state::<AppState>()
                        .mcp
                        .apply(&app, true, cfg.mcp.port)
                        .await;
                });
            }
            update::start_background_checks(&handle);
            notify::setup(&handle);
            Ok(())
        })
        .on_window_event(on_window_event)
        .invoke_handler(tauri::generate_handler![
            commands::boot,
            commands::take_pending,
            commands::access_status,
            commands::request_access,
            commands::set_calendar_menu,
            commands::list_accounts,
            commands::set_calendar_visible,
            commands::set_visible_only,
            commands::save_calendar_group,
            commands::set_calendar_excluded,
            commands::set_default_calendar,
            commands::default_calendar,
            commands::events_in_range,
            commands::day_counts,
            commands::event,
            commands::create_event,
            commands::update_event,
            commands::delete_event,
            commands::undo,
            commands::redo,
            commands::search_events,
            commands::refresh,
            commands::open_url,
            commands::join,
            commands::open_location,
            commands::search_places,
            commands::weather,
            commands::location_access,
            commands::open_in_calendar,
            commands::open_system_settings,
            commands::get_config,
            commands::set_config,
            commands::set_session,
            commands::open_config_file,
            commands::get_theme,
            commands::list_themes,
            commands::system_appearance,
            commands::show_window,
            commands::hide_window,
            commands::show_context_menu,
            commands::menubar_data,
            commands::menubar_resize,
            commands::menubar_action,
            commands::quit,
            commands::mcp_status,
            commands::mcp_regenerate_token,
            commands::mcp_activity,
            commands::mcp_client_config,
            commands::check_for_updates,
            commands::answer_update,
            commands::get_changelog,
            commands::mark_changelog_seen,
            commands::restart_app,
            commands::default_config,
            commands::test_notification,
            commands::update_status,
            control::cli_status,
            control::install_cli,
            control::uninstall_cli,
        ])
        .build(tauri::generate_context!())
        .expect("error while building horin")
        .run(|app, event| match event {
            RunEvent::Reopen { .. } => windows::open_main(app, None),
            RunEvent::Exit => {
                let state = app.state::<AppState>();
                state.save_config(app);
                state.mcp.stop();
                control::stop();
            }
            _ => {}
        });
}

/// System notifications (store changes debounced, time zone, wake).
fn on_signal(app: &AppHandle, signal: Signal) {
    match signal {
        Signal::StoreChanged => {
            app.state::<AppState>()
                .calendars
                .spawn(eventkit::Store::invalidate);
            let _ = app.emit("calendar://changed", ());
        }
        Signal::TimeZoneChanged => {
            app.state::<AppState>()
                .calendars
                .spawn(eventkit::Store::invalidate);
            let _ = app.emit("clock://timezone", clock::zone_name());
        }
        Signal::Woke => {
            let _ = app.emit("clock://minute", clock::now_ms());
            notify::check(app);
        }
    }
    menubar::refresh(app);
}

/// Menu items go to the main window, opened first when it is hidden.
fn on_menu_event(app: &AppHandle, event: &MenuEvent) {
    let mut id = event.id().0.as_str();
    if id == menu::CLI_ITEM {
        id = if control::installed() {
            "uninstall-cli"
        } else {
            "install-cli"
        };
    }
    if id == "close-window" {
        let focused_popover = app
            .get_webview_window(menubar::POPOVER)
            .is_some_and(|w| w.is_visible().unwrap_or(false));
        if focused_popover {
            menubar::hide_popover(app);
        } else {
            windows::hide_main(app);
        }
        return;
    }
    if id.starts_with("ctx:") {
        let _ = app.emit_to(windows::MAIN, "menu", id);
        return;
    }
    let visible = app
        .get_webview_window(windows::MAIN)
        .is_some_and(|w| w.is_visible().unwrap_or(false));
    if !visible {
        windows::open_main(app, None);
    }
    if *lock(&app.state::<AppState>().main_ready) {
        let _ = app.emit_to(windows::MAIN, "menu", id);
    }
}

fn on_window_event(window: &Window, event: &WindowEvent) {
    let app = window.app_handle();
    if window.label() == menubar::POPOVER {
        if let WindowEvent::Focused(false) = event {
            menubar::popover_blurred(app);
        }
        return;
    }
    match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            windows::hide_main(app);
        }
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            if let Some(w) = app.get_webview_window(window.label()) {
                windows::remember_geometry(&w, app);
            }
        }
        WindowEvent::Focused(true) => {
            control::refresh_cli(app);
            // Edits made to config.toml outside horin apply when you come back (SPEC.md §10).
            if let Err(e) = app.state::<AppState>().reload_config(app) {
                let _ = app.emit_to(windows::MAIN, "toast", e);
            }
            let _ = app.emit_to(windows::MAIN, "window://focused", ());
        }
        WindowEvent::ThemeChanged(_) => {
            let _ = app.emit("theme://changed", windows::system_appearance());
        }
        WindowEvent::Destroyed => app.state::<AppState>().save_config(app),
        _ => {}
    }
}
