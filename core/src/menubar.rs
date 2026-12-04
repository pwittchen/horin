//! The menu bar item (SPEC.md §7): tray icon with today's date, the next event's title and
//! countdown, the minute tick, and the popover window anchored under the item.

use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::image::Image;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::window::{Effect, EffectState, EffectsBuilder};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, Rect, WebviewUrl,
    WebviewWindowBuilder,
};

use crate::clock::{self, DAY, MINUTE};
use crate::config::{MenubarConfig, MenubarStyle};
use crate::model::Event;
use crate::next_event::{self, Next};
use crate::state::{AppState, lock};

const TRAY_ID: &str = "horin";
pub const POPOVER: &str = "menubar";
const POPOVER_WIDTH: f64 = 320.0;
const POPOVER_MAX_HEIGHT: f64 = 480.0;

/// What the menu bar shows now (also the `next_event` MCP tool).
static NEXT: Mutex<Option<Next>> = Mutex::new(None);
/// The day number drawn in the icon.
static ICON_DAY: AtomicU32 = AtomicU32::new(0);
/// When the popover was last hidden by losing focus, so the click that caused it doesn't
/// reopen it.
static HIDDEN_AT: Mutex<Option<Instant>> = Mutex::new(None);
/// Bumped by each refresh; a slower, older one doesn't overwrite a newer result.
static REFRESH_SEQ: AtomicI64 = AtomicI64::new(0);

pub fn current() -> Option<Next> {
    lock(&NEXT).clone()
}

// ------------------------------------------------------------------ icon

/// 3×5 bitmaps of the digits, one row per byte (bit 2 = leftmost column): a thin face, drawn
/// at 2× so strokes are 1 pt, like the system's small menu bar glyphs.
const DIGITS: [[u8; 5]; 10] = [
    [7, 5, 5, 5, 7],
    [2, 6, 2, 2, 7],
    [7, 1, 7, 4, 7],
    [7, 1, 3, 1, 7],
    [5, 5, 7, 1, 1],
    [7, 4, 7, 1, 7],
    [7, 4, 7, 5, 7],
    [7, 1, 1, 2, 2],
    [7, 5, 7, 5, 7],
    [7, 5, 7, 1, 7],
];

const ICON: u32 = 36;

fn in_rounded_rect(x: f64, y: f64, (x0, y0, x1, y1): (f64, f64, f64, f64), r: f64) -> bool {
    if x < x0 || x > x1 || y < y0 || y > y1 {
        return false;
    }
    let cx = x.clamp(x0 + r, x1 - r);
    let cy = y.clamp(y0 + r, y1 - r);
    (x - cx).powi(2) + (y - cy).powi(2) <= r * r
}

/// A small calendar page with `day` in it: a monochrome template image on a 36×36 px canvas
/// (18 pt at 2×). The page itself is 12 pt wide, as compact as the system's own menu bar
/// icons: a 1 pt outline, a filled top band and the day number.
pub fn render_icon(day: u32) -> Vec<u8> {
    let size = ICON as usize;
    let mut alpha = vec![0f64; size * size];
    let outer = (6.0, 6.5, 30.0, 29.5);
    let inner = (8.0, 8.5, 28.0, 27.5);
    // Shapes, 4×4 supersampled.
    for (py, row) in (0..ICON).zip(alpha.chunks_mut(size)) {
        for (px, cell) in (0..ICON).zip(row.iter_mut()) {
            let mut hits = 0;
            for sy in 0..4u8 {
                for sx in 0..4u8 {
                    let (x, y) = (
                        f64::from(px) + (f64::from(sx) + 0.5) / 4.0,
                        f64::from(py) + (f64::from(sy) + 0.5) / 4.0,
                    );
                    let page = in_rounded_rect(x, y, outer, 4.5);
                    let ring = page && !in_rounded_rect(x, y, inner, 2.5);
                    let header = page && y < 12.0;
                    if ring || header {
                        hits += 1;
                    }
                }
            }
            *cell = f64::from(hits) / 16.0;
        }
    }
    // Digits, 2× scaled 3×5 glyphs, centred in the page below the band.
    let digits: Vec<usize> = day
        .to_string()
        .bytes()
        .map(|b| usize::from(b - b'0'))
        .collect();
    let width = digits.len() * 6 + (digits.len() - 1) * 2;
    let mut left = (size - width) / 2;
    let top = 15;
    for d in digits {
        for (row, bits) in DIGITS[d].iter().enumerate() {
            for col in 0..3 {
                if bits & (0x4 >> col) != 0 {
                    for dy in 0..2 {
                        for dx in 0..2 {
                            alpha[(top + row * 2 + dy) * size + left + col * 2 + dx] = 1.0;
                        }
                    }
                }
            }
        }
        left += 8;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    alpha
        .into_iter()
        .flat_map(|a| [0, 0, 0, (a * 255.0).round() as u8])
        .collect()
}

fn icon_for_today() -> (Image<'static>, u32) {
    use chrono::Datelike;
    let day = clock::local_date(clock::now_ms()).day();
    (Image::new_owned(render_icon(day), ICON, ICON), day)
}

// ------------------------------------------------------------------ tray

fn ensure_tray(app: &AppHandle, style: MenubarStyle) {
    if style == MenubarStyle::Off {
        let _ = app.remove_tray_by_id(TRAY_ID);
        ICON_DAY.store(0, Ordering::SeqCst);
        hide_popover(app);
        return;
    }
    let (icon, day) = icon_for_today();
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        if ICON_DAY.swap(day, Ordering::SeqCst) != day {
            let _ = tray.set_icon_templated(Some(icon));
        }
        return;
    }
    ICON_DAY.store(day, Ordering::SeqCst);
    let built = TrayIconBuilder::with_id(TRAY_ID)
        .icon_templated(icon)
        .show_menu_on_left_click(false)
        .tooltip("horin")
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left | MouseButton::Right,
                button_state: MouseButtonState::Up,
                rect,
                ..
            } = event
            {
                toggle_popover(tray.app_handle(), rect);
            }
        })
        .build(app);
    if let Err(e) = built {
        eprintln!("horin: cannot create the menu bar item: {e}");
    }
}

/// Sets the item's text: system menu bar font with monospaced digits, the accent color when
/// `highlight` (SPEC.md §7.2).
fn set_title(app: &AppHandle, title: Option<String>, highlight: bool) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    // The plain title first: tray-icon sizes its click area from it.
    let _ = tray.set_title(title.as_deref().map(|t| format!(" {t}")));
    #[cfg(target_os = "macos")]
    if let Some(text) = title {
        let _ = tray.with_inner_tray_icon(move |inner| {
            if let Some(item) = inner.ns_status_item() {
                attributed_title(&item, &format!(" {text}"), highlight);
            }
        });
    }
    #[cfg(not(target_os = "macos"))]
    let _ = highlight;
}

#[cfg(target_os = "macos")]
fn attributed_title(item: &objc2_app_kit::NSStatusItem, text: &str, highlight: bool) {
    use objc2::AnyThread;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2_app_kit::{NSColor, NSFont, NSFontAttributeName, NSForegroundColorAttributeName};
    use objc2_foundation::{MainThreadMarker, NSAttributedString, NSDictionary, NSString};

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let Some(button) = item.button(mtm) else {
        return;
    };
    let size = NSFont::menuBarFontOfSize(0.0).pointSize();
    let font = NSFont::monospacedDigitSystemFontOfSize_weight(size, 0.0);
    // SAFETY: the attribute names are framework constants; values have the matching types.
    unsafe {
        let mut keys: Vec<&NSString> = vec![NSFontAttributeName];
        let mut values: Vec<Retained<AnyObject>> =
            vec![Retained::into_super(Retained::into_super(font))];
        if highlight {
            keys.push(NSForegroundColorAttributeName);
            values.push(Retained::into_super(Retained::into_super(
                NSColor::controlAccentColor(),
            )));
        }
        let values: Vec<&AnyObject> = values.iter().map(|v| &**v).collect();
        let attributes = NSDictionary::from_slices(&keys, &values);
        let string = NSAttributedString::initWithString_attributes(
            NSAttributedString::alloc(),
            &NSString::from_str(text),
            Some(&attributes),
        );
        button.setAttributedTitle(&string);
    }
}

/// Recomputes what the item shows (on a change, a tick, wake or a time zone change).
pub fn refresh(app: &AppHandle) {
    let app = app.clone();
    let seq = REFRESH_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    tauri::async_runtime::spawn(async move {
        let cfg = lock(&app.state::<AppState>().config).menubar.clone();
        let next = compute(&app, &cfg).await.ok().flatten();
        if REFRESH_SEQ.load(Ordering::SeqCst) != seq {
            return;
        }
        lock(&NEXT).clone_from(&next);
        let style = cfg.style;
        let title = next_event::title(next.as_ref(), style, cfg.max_title_length);
        let highlight = cfg.highlight_soon
            && next
                .as_ref()
                .is_some_and(|n| n.phase == next_event::Phase::Soon);
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            ensure_tray(&handle, style);
            set_title(&handle, title, highlight);
        });
        let _ = app.emit_to(POPOVER, "menubar://changed", ());
    });
}

/// Events the menu bar considers: the calendars set in `[menubar] calendars`, or the visible
/// ones.
async fn candidates(
    app: &AppHandle,
    cfg: &MenubarConfig,
    start: i64,
    end: i64,
) -> Result<Vec<Event>, String> {
    if cfg.calendars.is_empty() {
        crate::actions::visible_events(app, start, end).await
    } else {
        let allowed = cfg.calendars.iter().cloned().collect();
        crate::actions::events(app, start, end, Some(allowed)).await
    }
}

async fn compute(app: &AppHandle, cfg: &MenubarConfig) -> Result<Option<Next>, String> {
    let now = clock::now_ms();
    let horizon = now + (cfg.lookahead_hours.max(0) * 60 * MINUTE).max(DAY);
    let events = candidates(app, cfg, now - DAY, horizon).await?;
    Ok(next_event::select(
        &events,
        now,
        clock::end_of_day(now),
        cfg,
    ))
}

/// Ticks at the start of every minute: the now line, past dimming and the countdown.
pub fn start_ticks(app: &AppHandle) {
    let app = app.clone();
    std::thread::Builder::new()
        .name("minute-tick".into())
        .spawn(move || {
            loop {
                let now = clock::now_ms();
                let wait = MINUTE - now.rem_euclid(MINUTE) + 20;
                #[allow(clippy::cast_sign_loss)]
                std::thread::sleep(Duration::from_millis(wait as u64));
                let _ = app.emit("clock://minute", clock::now_ms());
                refresh(&app);
                crate::notify::check(&app);
            }
        })
        .expect("cannot start the minute tick");
}

// ------------------------------------------------------------------ popover

/// Creates the popover window, hidden, so it opens instantly (SPEC.md §7.3).
pub fn create_popover(app: &AppHandle) {
    let built = WebviewWindowBuilder::new(app, POPOVER, WebviewUrl::App("menubar.html".into()))
        .title("horin")
        .inner_size(POPOVER_WIDTH, 360.0)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .focused(false)
        .shadow(true)
        .effects(
            EffectsBuilder::new()
                .effect(Effect::Popover)
                .state(EffectState::Active)
                .radius(12.0)
                .build(),
        )
        .build();
    if let Err(e) = built {
        eprintln!("horin: cannot create the menu bar popover: {e}");
    }
}

pub fn hide_popover(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(POPOVER) {
        let _ = w.hide();
    }
}

/// Called when the popover loses focus.
pub fn popover_blurred(app: &AppHandle) {
    *lock(&HIDDEN_AT) = Some(Instant::now());
    hide_popover(app);
}

fn toggle_popover(app: &AppHandle, rect: Rect) {
    let Some(window) = app.get_webview_window(POPOVER) else {
        return;
    };
    if window.is_visible().unwrap_or(false) {
        let _ = window.hide();
        return;
    }
    // The click that took focus from the popover (hiding it) shouldn't reopen it.
    if lock(&HIDDEN_AT).is_some_and(|t| t.elapsed() < Duration::from_millis(300)) {
        return;
    }
    let scale = window.scale_factor().unwrap_or(2.0);
    let pos = rect.position.to_physical::<f64>(scale);
    let size = rect.size.to_physical::<f64>(scale);
    let width = POPOVER_WIDTH * scale;
    let mut x = pos.x + size.width / 2.0 - width / 2.0;
    if let Ok(Some(monitor)) = window
        .current_monitor()
        .or_else(|_| window.primary_monitor())
    {
        let m = monitor.position();
        let ms = monitor.size();
        let right = f64::from(m.x) + f64::from(ms.width) - width - 8.0 * scale;
        x = x.clamp(f64::from(m.x) + 8.0 * scale, right.max(f64::from(m.x)));
    }
    let y = pos.y + size.height + 4.0 * scale;
    let _ = window.set_position(PhysicalPosition::new(x, y));
    let _ = window.show();
    let _ = window.set_focus();
    let _ = app.emit_to(POPOVER, "menubar://opened", ());
}

/// Fits the popover to its content, up to 480 px.
pub fn resize_popover(app: &AppHandle, height: f64) {
    if let Some(w) = app.get_webview_window(POPOVER) {
        let _ = w.set_size(LogicalSize::new(
            POPOVER_WIDTH,
            height.clamp(80.0, POPOVER_MAX_HEIGHT),
        ));
    }
}

/// What the popover lists.
#[derive(Debug, Clone, Serialize)]
pub struct PopoverData {
    pub next: Option<Next>,
    /// The rest of today (not past), without the next event.
    pub today: Vec<Event>,
    /// Tomorrow's first 3 events.
    pub tomorrow: Vec<Event>,
    pub now: i64,
}

pub async fn popover_data(app: &AppHandle) -> Result<PopoverData, String> {
    let cfg = lock(&app.state::<AppState>().config).menubar.clone();
    let now = clock::now_ms();
    let today_end = clock::end_of_day(now);
    let tomorrow_end = clock::end_of_day(today_end);
    let next = compute(app, &cfg).await?;
    let events = candidates(app, &cfg, clock::start_of_day(now), tomorrow_end).await?;
    let next_id = next.as_ref().map(|n| n.event.id.clone());
    let visible = |e: &&Event| !e.declined() && !e.cancelled();
    let today = events
        .iter()
        .filter(visible)
        .filter(|e| e.start < today_end && e.end > now && Some(&e.id) != next_id.as_ref())
        .filter(|e| !e.all_day)
        .cloned()
        .collect();
    let tomorrow = events
        .iter()
        .filter(visible)
        .filter(|e| e.start >= today_end && e.start < tomorrow_end)
        .take(3)
        .cloned()
        .collect();
    Ok(PopoverData {
        next,
        today,
        tomorrow,
        now,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_is_template_sized_and_drawn() {
        for day in [1, 9, 10, 31] {
            let px = render_icon(day);
            assert_eq!(px.len(), (ICON * ICON * 4) as usize);
            assert!(px.chunks(4).all(|p| p[0] == 0 && p[1] == 0 && p[2] == 0));
            let ink = px.chunks(4).filter(|p| p[3] > 0).count();
            assert!(ink > 100, "{day}: {ink}");
        }
        assert_ne!(render_icon(1), render_icon(7));
    }
}
