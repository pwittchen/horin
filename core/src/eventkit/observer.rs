//! System notifications horin reacts to (SPEC.md §4.1, §4.6, §7.2): calendar database changes
//! (`EKEventStoreChangedNotification`, debounced to 250 ms), time zone changes and wake from
//! sleep. Observers are registered on the main thread; they only forward to a channel.

use std::ptr::NonNull;
use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use objc2_app_kit::{NSWorkspace, NSWorkspaceDidWakeNotification};
use objc2_event_kit::EKEventStoreChangedNotification;
use objc2_foundation::{
    NSNotification, NSNotificationCenter, NSSystemTimeZoneDidChangeNotification, NSTimeZone,
};

/// What happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    StoreChanged,
    TimeZoneChanged,
    Woke,
}

const DEBOUNCE: Duration = Duration::from_millis(250);

/// Registers the observers; `on_signal` runs on a background thread, store changes at most
/// once per 250 ms quiet period.
pub fn start(on_signal: impl Fn(Signal) + Send + 'static) {
    let (tx, rx) = mpsc::channel::<Signal>();
    std::thread::Builder::new()
        .name("observer".into())
        .spawn(move || debounce(&rx, &on_signal))
        .expect("cannot start the observer thread");

    let observe = |center: &NSNotificationCenter, name, signal: Signal| {
        let tx = tx.clone();
        let block = RcBlock::new(move |_n: NonNull<NSNotification>| {
            if signal == Signal::TimeZoneChanged {
                NSTimeZone::resetSystemTimeZone();
            }
            let _ = tx.send(signal);
        });
        // SAFETY: the block is copied by the center; the returned token is kept for the
        // lifetime of the app (observers are never removed).
        let token = unsafe {
            center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block)
        };
        std::mem::forget(token);
    };
    let center = NSNotificationCenter::defaultCenter();
    // SAFETY: reading extern statics provided by the frameworks.
    unsafe {
        observe(
            &center,
            EKEventStoreChangedNotification,
            Signal::StoreChanged,
        );
        observe(
            &center,
            NSSystemTimeZoneDidChangeNotification,
            Signal::TimeZoneChanged,
        );
        let workspace = NSWorkspace::sharedWorkspace().notificationCenter();
        observe(&workspace, NSWorkspaceDidWakeNotification, Signal::Woke);
    }
}

fn debounce(rx: &mpsc::Receiver<Signal>, on_signal: &impl Fn(Signal)) {
    while let Ok(first) = rx.recv() {
        if first != Signal::StoreChanged {
            on_signal(first);
            continue;
        }
        // Wait for a quiet period; other signals pass through meanwhile.
        loop {
            match rx.recv_timeout(DEBOUNCE) {
                Ok(Signal::StoreChanged) => {}
                Ok(other) => on_signal(other),
                Err(mpsc::RecvTimeoutError::Timeout) => break,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
        on_signal(Signal::StoreChanged);
    }
}
