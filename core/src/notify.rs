//! Event notifications (SPEC.md §8.5): each event's own alerts (the alarms set in the calendar)
//! shown through Notification Center when they come due. Checked at every minute tick and on
//! wake, for the calendars shown in the sidebar. `[notifications] enabled` turns them off.
//! They go through `UNUserNotificationCenter`, which asks for permission at launch.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use chrono::{DateTime, Local};
use tauri::{AppHandle, Manager};

use crate::clock::{self, DAY, MINUTE};
use crate::model::Event;
use crate::state::{AppState, lock};

/// Alerts further back than this (after a long sleep) are skipped, not shown late.
const CATCH_UP: i64 = 10 * MINUTE;
/// Alerts this far before the start are looked for (the longest preset is one week).
const LOOKAHEAD: i64 = 8 * DAY;
/// All-day alerts can come after the start (9:00 on the day = 540 minutes after midnight).
const LOOKBEHIND: i64 = 2 * DAY;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub title: String,
    pub body: String,
}

struct Seen {
    /// The end of the last window checked.
    last: Option<i64>,
    /// Alerts shown: (event id, fire time) → fire time, pruned once long past.
    fired: HashMap<(String, i64), i64>,
}

static SEEN: LazyLock<Mutex<Seen>> = LazyLock::new(|| {
    Mutex::new(Seen {
        last: None,
        fired: HashMap::new(),
    })
});

/// The alerts of `events` that fire in `(from, to]`: each event with its fire time.
pub fn due(events: &[Event], from: i64, to: i64) -> Vec<(&Event, i64)> {
    let mut out: Vec<(&Event, i64)> = events
        .iter()
        .filter(|e| !e.declined() && !e.cancelled())
        .flat_map(|e| {
            let mut times: Vec<i64> = e
                .alarms
                .iter()
                .map(|m| e.start - m * MINUTE)
                .filter(|&t| t > from && t <= to)
                .collect();
            times.sort_unstable();
            times.dedup();
            times.into_iter().map(move |t| (e, t))
        })
        .collect();
    out.sort_by_key(|(e, t)| (*t, e.start));
    out
}

/// "In 10 minutes", "Now", "Started 5 minutes ago"; all-day: "Today", "Tomorrow", "In 3 days".
pub fn when(e: &Event, now: i64) -> String {
    if e.all_day {
        let days = (clock::local_date(e.start) - clock::local_date(now)).num_days();
        return match days {
            ..=0 => "Today".into(),
            1 => "Tomorrow".into(),
            d => format!("In {d} days"),
        };
    }
    let minutes = (e.start - now + MINUTE / 2).div_euclid(MINUTE);
    let span = |m: i64| {
        if m % (24 * 60) == 0 {
            plural(m / (24 * 60), "day")
        } else if m >= 60 && m % 60 == 0 {
            plural(m / 60, "hour")
        } else if m >= 60 {
            format!("{} h {} min", m / 60, m % 60)
        } else {
            plural(m, "minute")
        }
    };
    match minutes {
        0 => "Now".into(),
        m if m > 0 => format!("In {}", span(m)),
        m => format!("Started {} ago", span(-m)),
    }
}

fn plural(n: i64, unit: &str) -> String {
    if n == 1 {
        format!("1 {unit}")
    } else {
        format!("{n} {unit}s")
    }
}

/// `09:00`, or `9:00 AM` with `[view] time_format = "12h"`.
pub fn time(ms: i64, hour12: bool) -> String {
    let t = DateTime::from_timestamp_millis(ms)
        .unwrap_or_default()
        .with_timezone(&Local);
    if hour12 {
        t.format("%-I:%M %p").to_string()
    } else {
        t.format("%H:%M").to_string()
    }
}

/// The notification for one alert: the title, then when and where.
pub fn compose(e: &Event, now: i64, hour12: bool) -> Note {
    let mut line = when(e, now);
    if e.all_day {
        line.push_str(" · All day");
    } else {
        line = format!("{line} · {}–{}", time(e.start, hour12), time(e.end, hour12));
    }
    let location = e.location.lines().next().unwrap_or("").trim();
    let body = if location.is_empty() {
        line
    } else {
        format!("{line}\n{location}")
    };
    Note {
        title: if e.title.trim().is_empty() {
            "(No title)".into()
        } else {
            e.title.trim().into()
        },
        body,
    }
}

/// Looks for alerts due since the last check and shows them.
pub fn check(app: &AppHandle) {
    let state = app.state::<AppState>();
    let (enabled, format) = {
        let cfg = lock(&state.config);
        (cfg.notifications.enabled, cfg.view.time_format.clone())
    };
    let now = clock::now_ms();
    let from = {
        let mut seen = lock(&SEEN);
        let from = seen.last.map_or(now - MINUTE, |l| l.max(now - CATCH_UP));
        seen.last = Some(now);
        seen.fired.retain(|_, t| *t > now - LOOKBEHIND);
        from
    };
    if !enabled || from >= now {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let Ok(events) =
            crate::actions::visible_events(&app, now - LOOKBEHIND, now + LOOKAHEAD).await
        else {
            return;
        };
        let hour12 = format == "12h";
        let notes: Vec<Note> = {
            let mut seen = lock(&SEEN);
            due(&events, from, now)
                .into_iter()
                .filter(|(e, t)| seen.fired.insert((e.id.clone(), *t), *t).is_none())
                .map(|(e, _)| compose(e, now, hour12))
                .collect()
        };
        for n in notes {
            show(&app, n);
        }
    });
}

/// What became of a test alert, for Settings to explain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TestResult {
    Sent,
    /// Notifications are turned off for horin in System Settings.
    Denied,
}

/// Shows a sample alert (Settings → Calendar → Send Test Alert), whether or not
/// `[notifications] enabled` is on: it tells whether macOS lets horin's alerts through. Asks
/// for permission first when macOS hasn't yet.
pub async fn test(app: &AppHandle) -> TestResult {
    if permission(app, true).await == Permission::Denied {
        return TestResult::Denied;
    }
    let state = app.state::<AppState>();
    let (hour12, minutes) = {
        let cfg = lock(&state.config);
        (cfg.view.time_format == "12h", cfg.events.default_alert)
    };
    // An event as far ahead as the default alert comes before it, on a full minute.
    let lead = minutes.max(0) * MINUTE;
    let start = clock::now_ms().div_euclid(MINUTE) * MINUTE + lead;
    let when = match minutes.max(0) {
        0 => "Now".to_owned(),
        m if m % (24 * 60) == 0 => format!("In {}", plural(m / (24 * 60), "day")),
        m if m % 60 == 0 => format!("In {}", plural(m / 60, "hour")),
        m => format!("In {}", plural(m, "minute")),
    };
    show(
        app,
        Note {
            title: "Test alert".into(),
            body: format!(
                "{when} · {}–{}\nThis is how horin shows an event's alert.",
                time(start, hour12),
                time(start + 30 * MINUTE, hour12)
            ),
        },
    );
    TestResult::Sent
}

/// Whether macOS lets horin show notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    Allowed,
    Denied,
    /// Not asked yet, or horin doesn't run from its app bundle (a development build).
    Unknown,
}

/// Sets up Notification Center at launch: alerts show while horin is in front too, a click
/// on one brings horin forward, and with `[notifications] enabled` on, macOS asks for
/// permission the first time (which also lists horin in System Settings → Notifications).
pub fn setup(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    center::setup(app);
    if lock(&app.state::<AppState>().config).notifications.enabled {
        ask(app);
    }
}

/// Asks for permission in the background (`[notifications] enabled` was turned on).
pub fn ask(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        permission(&app, true).await;
    });
}

/// Whether horin may show notifications; with `ask`, macOS asks the user when it hasn't yet.
pub async fn permission(app: &AppHandle, ask: bool) -> Permission {
    #[cfg(target_os = "macos")]
    {
        center::permission(app, ask).await
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, ask);
        Permission::Unknown
    }
}

#[cfg(target_os = "macos")]
fn show(app: &AppHandle, n: Note) {
    if center::available() {
        center::show(&n);
    } else {
        legacy_show(app, n);
    }
}

#[cfg(not(target_os = "macos"))]
fn show(_app: &AppHandle, _n: Note) {}

/// A development build runs outside an app bundle, where the User Notifications framework
/// refuses to work: there it goes through the older `NSUserNotificationCenter`, attributed
/// to Terminal.
#[cfg(target_os = "macos")]
fn legacy_show(app: &AppHandle, n: Note) {
    use std::sync::Once;
    static APP: Once = Once::new();
    APP.call_once(|| {
        if let Err(e) = mac_notification_sys::set_application("com.apple.Terminal") {
            eprintln!("horin: notification app not set: {e}");
        }
    });
    let cache = app.path().app_cache_dir().ok();
    tauri::async_runtime::spawn_blocking(move || {
        let icon = cache.and_then(|dir| app_icon(&dir));
        let mut note = mac_notification_sys::Notification::new();
        note.title(&n.title).message(&n.body).asynchronous(true);
        if let Some(icon) = icon.as_deref().and_then(|p| p.to_str()) {
            note.app_icon(icon);
        }
        if let Err(e) = note.send() {
            eprintln!("horin: notification failed: {e}");
        }
    });
}

/// The app icon as a file, since the older Notification Center loads it by path.
#[cfg(target_os = "macos")]
fn app_icon(dir: &std::path::Path) -> Option<std::path::PathBuf> {
    static ICON: &[u8] = include_bytes!("../icons/128x128@2x.png");
    let path = dir.join("notification-icon.png");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() == ICON.len() as u64) {
        return Some(path);
    }
    std::fs::create_dir_all(dir).ok()?;
    std::fs::write(&path, ICON).ok().map(|()| path)
}

/// `UNUserNotificationCenter`: the notification API macOS registers apps with. The older
/// `NSUserNotificationCenter` never asks for permission, so horin never showed up in System
/// Settings → Notifications and macOS dropped its alerts.
#[cfg(target_os = "macos")]
mod center {
    use std::sync::{Mutex, OnceLock};

    use block2::{DynBlock, RcBlock};
    use objc2::rc::Retained;
    use objc2::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
    use objc2::{AllocAnyThread, define_class, msg_send};
    use objc2_foundation::{NSError, NSString};
    use objc2_user_notifications::{
        UNAuthorizationOptions, UNAuthorizationStatus, UNMutableNotificationContent,
        UNNotification, UNNotificationPresentationOptions, UNNotificationRequest,
        UNNotificationResponse, UNNotificationSettings, UNNotificationSound,
        UNUserNotificationCenter, UNUserNotificationCenterDelegate,
    };
    use tauri::AppHandle;
    use tokio::sync::oneshot::Receiver;

    use super::{Note, Permission};

    static APP: OnceLock<AppHandle> = OnceLock::new();

    define_class!(
        /// Shows alerts while horin is the active app (macOS hides them otherwise) and brings
        /// horin forward when one is clicked.
        #[unsafe(super(NSObject))]
        #[name = "HorinNotificationDelegate"]
        struct Delegate;

        unsafe impl NSObjectProtocol for Delegate {}

        unsafe impl UNUserNotificationCenterDelegate for Delegate {
            #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
            fn will_present(
                &self,
                _center: &UNUserNotificationCenter,
                _notification: &UNNotification,
                handler: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
            ) {
                handler.call((UNNotificationPresentationOptions::Banner
                    | UNNotificationPresentationOptions::List
                    | UNNotificationPresentationOptions::Sound,));
            }

            #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
            fn did_receive(
                &self,
                _center: &UNUserNotificationCenter,
                _response: &UNNotificationResponse,
                handler: &DynBlock<dyn Fn()>,
            ) {
                if let Some(app) = APP.get() {
                    let main = app.clone();
                    let _ = app.run_on_main_thread(move || crate::windows::open_main(&main, None));
                }
                handler.call(());
            }
        }
    );

    /// Whether horin runs from its app bundle: the framework throws without one.
    pub fn available() -> bool {
        static BUNDLED: OnceLock<bool> = OnceLock::new();
        *BUNDLED.get_or_init(|| {
            !tauri::is_dev()
                && std::env::current_exe()
                    .is_ok_and(|p| p.to_string_lossy().contains(".app/Contents/MacOS/"))
        })
    }

    fn center() -> Option<Retained<UNUserNotificationCenter>> {
        available().then(UNUserNotificationCenter::currentNotificationCenter)
    }

    pub fn setup(app: &AppHandle) {
        let _ = APP.set(app.clone());
        let Some(center) = center() else {
            return;
        };
        // SAFETY: NSObject's plain `init` on a class without instance variables.
        let delegate: Retained<Delegate> =
            unsafe { msg_send![super(Delegate::alloc().set_ivars(())), init] };
        center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        // The center holds its delegate weakly; this one lives as long as the app.
        std::mem::forget(delegate);
    }

    /// The objects of the framework aren't `Send`: each call is started in a plain function
    /// and only its answer is awaited.
    pub async fn permission(_app: &AppHandle, ask: bool) -> Permission {
        let Some(status) = settings() else {
            return Permission::Unknown;
        };
        match status.await.unwrap_or(UNAuthorizationStatus::NotDetermined) {
            UNAuthorizationStatus::Denied => Permission::Denied,
            UNAuthorizationStatus::NotDetermined if ask => match request() {
                Some(granted) => {
                    if granted.await.unwrap_or(false) {
                        Permission::Allowed
                    } else {
                        Permission::Denied
                    }
                }
                None => Permission::Unknown,
            },
            UNAuthorizationStatus::NotDetermined => Permission::Unknown,
            _ => Permission::Allowed,
        }
    }

    fn settings() -> Option<Receiver<UNAuthorizationStatus>> {
        let center = center()?;
        let (tx, rx) = tokio::sync::oneshot::channel();
        let tx = Mutex::new(Some(tx));
        let block = RcBlock::new(move |settings: std::ptr::NonNull<UNNotificationSettings>| {
            // SAFETY: the framework hands over a valid settings object.
            let status = unsafe { settings.as_ref() }.authorizationStatus();
            if let Some(tx) = tx.lock().ok().and_then(|mut t| t.take()) {
                let _ = tx.send(status);
            }
        });
        center.getNotificationSettingsWithCompletionHandler(&block);
        Some(rx)
    }

    fn request() -> Option<Receiver<bool>> {
        let center = center()?;
        let (tx, rx) = tokio::sync::oneshot::channel();
        let tx = Mutex::new(Some(tx));
        let block = RcBlock::new(move |granted: Bool, error: *mut NSError| {
            // SAFETY: null or a valid error from the framework.
            if let Some(error) = unsafe { error.as_ref() } {
                eprintln!(
                    "horin: notification permission: {}",
                    error.localizedDescription()
                );
            }
            if let Some(tx) = tx.lock().ok().and_then(|mut t| t.take()) {
                let _ = tx.send(granted.as_bool());
            }
        });
        center.requestAuthorizationWithOptions_completionHandler(
            UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
            &block,
        );
        Some(rx)
    }

    pub fn show(n: &Note) {
        let Some(center) = center() else {
            return;
        };
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(&n.title));
        content.setBody(&NSString::from_str(&n.body));
        content.setSound(Some(&UNNotificationSound::defaultSound()));
        let id = NSString::from_str(&format!(
            "horin-{}-{}",
            crate::clock::now_ms(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let request =
            UNNotificationRequest::requestWithIdentifier_content_trigger(&id, &content, None);
        let done = RcBlock::new(|error: *mut NSError| {
            // SAFETY: null or a valid error from the framework.
            if let Some(error) = unsafe { error.as_ref() } {
                eprintln!(
                    "horin: notification failed: {}",
                    error.localizedDescription()
                );
            }
        });
        center.addNotificationRequest_withCompletionHandler(&request, Some(&done));
    }

    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests_support::event;

    fn ev(id: &str, start: i64, alarms: &[i64]) -> Event {
        let mut e = event();
        e.id = id.into();
        e.start = start;
        e.end = start + 30 * MINUTE;
        e.alarms = alarms.to_vec();
        e
    }

    #[test]
    fn due_in_window_only() {
        let start = 100 * MINUTE;
        let events = vec![ev("a", start, &[0, 10, 60]), ev("b", start + MINUTE, &[10])];
        // Window (89, 90] minutes: a's 10-minute alert.
        let hits = due(&events, 89 * MINUTE, 90 * MINUTE);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0.id, "a");
        // (89, 91]: b's comes a minute later.
        let ids: Vec<_> = due(&events, 89 * MINUTE, 91 * MINUTE)
            .iter()
            .map(|(e, _)| e.id.clone())
            .collect();
        assert_eq!(ids, ["a", "b"]);
        assert!(due(&events, 90 * MINUTE, 90 * MINUTE).is_empty());
    }

    #[test]
    fn skips_declined_and_cancelled() {
        let mut declined = ev("a", 10 * MINUTE, &[0]);
        declined.my_status = Some("declined".into());
        let mut cancelled = ev("b", 10 * MINUTE, &[0]);
        cancelled.status = "cancelled".into();
        assert!(due(&[declined, cancelled], 0, 20 * MINUTE).is_empty());
    }

    #[test]
    fn negative_alerts_come_after_the_start() {
        // All-day at 9:00 on the day.
        let e = ev("a", 0, &[-540]);
        assert_eq!(
            due(std::slice::from_ref(&e), 539 * MINUTE, 540 * MINUTE).len(),
            1
        );
    }

    #[test]
    fn when_texts() {
        let e = ev("a", 60 * MINUTE, &[]);
        assert_eq!(when(&e, 50 * MINUTE), "In 10 minutes");
        assert_eq!(when(&e, 59 * MINUTE), "In 1 minute");
        assert_eq!(when(&e, 60 * MINUTE), "Now");
        assert_eq!(when(&e, 65 * MINUTE), "Started 5 minutes ago");
        assert_eq!(when(&e, 0), "In 1 hour");
        let far = ev("b", 60 * MINUTE + DAY, &[]);
        assert_eq!(when(&far, 60 * MINUTE), "In 1 day");
        let odd = ev("c", 90 * MINUTE, &[]);
        assert_eq!(when(&odd, 0), "In 1 h 30 min");
    }

    #[test]
    fn compose_has_title_time_and_place() {
        let mut e = ev("a", 0, &[10]);
        e.title = "  Standup ".into();
        e.location = "Room 3\nFloor 2".into();
        let n = compose(&e, -10 * MINUTE, false);
        assert_eq!(n.title, "Standup");
        assert!(n.body.starts_with("In 10 minutes · "));
        assert!(n.body.ends_with("\nRoom 3"));
        e.title = String::new();
        e.location = String::new();
        assert_eq!(compose(&e, 0, false).title, "(No title)");
        assert!(!compose(&e, 0, false).body.contains('\n'));
    }
}
