//! Weather for the sidebar (SPEC.md §5.2), off unless `[ui] show_weather` is on: the Mac's
//! location from `CoreLocation`, its place name from `CLGeocoder` (Apple's, like the place
//! search) and the current conditions from Open-Meteo (free, no API key). The coordinates are
//! rounded to 0.01° (about 1 km) before they leave the Mac.
//!
//! The request goes through the system `curl`, like the update check, so no HTTP client is
//! compiled in.

use std::process::Command;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

/// Open-Meteo's forecast endpoint.
const FORECAST: &str = "https://api.open-meteo.com/v1/forecast";

/// What the sidebar shows, as `kind`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Report {
    Current(Current),
    /// No location: `denied` when the user (or a policy) turned Location Services off for horin.
    NoLocation {
        denied: bool,
    },
    Failed {
        error: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Current {
    /// The city (or the area) the Mac is in; empty when it can't be named.
    pub place: String,
    pub temperature: f64,
    /// Today's high and low.
    pub high: Option<f64>,
    pub low: Option<f64>,
    /// WMO weather interpretation code (0 clear … 99 thunderstorm with hail).
    pub code: u32,
    pub is_day: bool,
    /// "celsius" | "fahrenheit"
    pub unit: String,
}

/// A location, rounded for the request.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coords {
    pub lat: f64,
    pub lon: f64,
}

impl Coords {
    /// Rounded to 0.01° (about 1 km), so the request never carries a precise position.
    fn rounded(lat: f64, lon: f64) -> Self {
        let r = |v: f64| (v * 100.0).round() / 100.0;
        Self {
            lat: r(lat),
            lon: r(lon),
        }
    }
}

/// Why there's no location.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoLocation {
    Denied,
    Unavailable,
}

/// Whether horin may use the Mac's location, as `location_access` reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Access {
    /// Allowed.
    Allowed,
    /// Never asked yet: asking shows the macOS prompt.
    NotDetermined,
    /// Turned off for horin (or restricted by a policy).
    Denied,
    /// Location Services are off for the whole Mac.
    ServicesOff,
    /// Not known (not macOS, or the main thread didn't answer).
    Unknown,
}

/// Whether horin may use the location; with `ask`, shows the macOS prompt when it was never
/// asked.
pub async fn location_access(app: &tauri::AppHandle, ask: bool) -> Access {
    access(app, ask).await
}

/// The last place name, by rounded coordinates, so a refresh in the same place doesn't geocode
/// again (Apple rate-limits geocoding).
static PLACE: Mutex<Option<((i64, i64), String)>> = Mutex::new(None);

/// The current weather where the Mac is, in `unit` ("system" | "celsius" | "fahrenheit").
pub async fn current(app: &tauri::AppHandle, unit: &str) -> Report {
    let coords = match locate(app).await {
        Ok(c) => c,
        Err(NoLocation::Denied) => return Report::NoLocation { denied: true },
        Err(NoLocation::Unavailable) => return Report::NoLocation { denied: false },
    };
    let unit = resolve_unit(unit);
    let fetch = {
        let unit = unit.clone();
        tauri::async_runtime::spawn_blocking(move || fetch(coords, &unit))
    };
    let place = place_name(app, coords).await;
    match fetch.await {
        Ok(Ok(mut current)) => {
            current.place = place;
            Report::Current(current)
        }
        Ok(Err(error)) => Report::Failed { error },
        Err(e) => Report::Failed {
            error: e.to_string(),
        },
    }
}

/// "celsius" or "fahrenheit"; "system" follows the macOS temperature setting (Language & Region).
fn resolve_unit(unit: &str) -> String {
    match unit {
        "celsius" | "fahrenheit" => unit.to_owned(),
        _ => system_unit().to_owned(),
    }
}

#[cfg(target_os = "macos")]
fn system_unit() -> &'static str {
    use objc2_foundation::{NSUserDefaults, ns_string};
    let unit =
        NSUserDefaults::standardUserDefaults().stringForKey(ns_string!("AppleTemperatureUnit"));
    if unit.is_some_and(|u| u.to_string().eq_ignore_ascii_case("fahrenheit")) {
        "fahrenheit"
    } else {
        "celsius"
    }
}

#[cfg(not(target_os = "macos"))]
fn system_unit() -> &'static str {
    "celsius"
}

fn forecast_url(coords: Coords, unit: &str) -> String {
    format!(
        "{FORECAST}?latitude={:.2}&longitude={:.2}&current=temperature_2m,weather_code,is_day\
         &daily=temperature_2m_max,temperature_2m_min&forecast_days=1&timezone=auto\
         &temperature_unit={unit}",
        coords.lat, coords.lon
    )
}

/// Fetches the conditions from Open-Meteo (blocking).
fn fetch(coords: Coords, unit: &str) -> Result<Current, String> {
    let out = Command::new("/usr/bin/curl")
        .args([
            "--fail",
            "--silent",
            "--show-error",
            "--proto",
            "=https",
            "--max-time",
            "20",
            "--user-agent",
            "horin",
        ])
        .arg(forecast_url(coords, unit))
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }
    parse_forecast(&String::from_utf8_lossy(&out.stdout), unit)
}

#[derive(Deserialize)]
struct Forecast {
    current: ForecastCurrent,
    daily: Option<ForecastDaily>,
}

#[derive(Deserialize)]
struct ForecastCurrent {
    temperature_2m: f64,
    weather_code: u32,
    is_day: u8,
}

#[derive(Deserialize)]
struct ForecastDaily {
    #[serde(default)]
    temperature_2m_max: Vec<Option<f64>>,
    #[serde(default)]
    temperature_2m_min: Vec<Option<f64>>,
}

fn parse_forecast(json: &str, unit: &str) -> Result<Current, String> {
    let f: Forecast =
        serde_json::from_str(json).map_err(|e| format!("unexpected response: {e}"))?;
    let first = |v: Option<&Vec<Option<f64>>>| v.and_then(|v| v.first().copied().flatten());
    Ok(Current {
        place: String::new(),
        temperature: f.current.temperature_2m,
        high: first(f.daily.as_ref().map(|d| &d.temperature_2m_max)),
        low: first(f.daily.as_ref().map(|d| &d.temperature_2m_min)),
        code: f.current.weather_code,
        is_day: f.current.is_day != 0,
        unit: unit.to_owned(),
    })
}

/// The place name at `coords`, from the cache when the Mac hasn't moved.
async fn place_name(app: &tauri::AppHandle, coords: Coords) -> String {
    #[allow(clippy::cast_possible_truncation)]
    let key = (
        (coords.lat * 100.0).round() as i64,
        (coords.lon * 100.0).round() as i64,
    );
    if let Some((k, name)) = PLACE.lock().ok().and_then(|p| p.clone())
        && k == key
    {
        return name;
    }
    let name = reverse_geocode(app, coords).await.unwrap_or_default();
    if !name.is_empty()
        && let Ok(mut p) = PLACE.lock()
    {
        *p = Some((key, name.clone()));
    }
    name
}

// ---- CoreLocation ----

// `CLGeocoder` is deprecated in macOS 26 for MapKit's `MKReverseGeocodingRequest`, which older
// macOS versions lack; it still works everywhere.
#[cfg(target_os = "macos")]
#[allow(deprecated)]
mod mac {
    use std::cell::OnceCell;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::ProtocolObject;
    use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, define_class, msg_send};
    use objc2_core_location::{
        CLAuthorizationStatus, CLGeocoder, CLLocation, CLLocationManager,
        CLLocationManagerDelegate, CLPlacemark, kCLLocationAccuracyKilometer,
    };
    use objc2_foundation::{NSArray, NSError, NSObject, NSObjectProtocol};
    use tauri::AppHandle;

    use super::{Access, Coords, NoLocation};

    /// How long to wait for a fix once access is granted.
    const FIX_TIMEOUT: Duration = Duration::from_secs(20);
    /// How long to wait for the user to answer the permission prompt.
    const PROMPT_TIMEOUT: Duration = Duration::from_secs(120);
    /// A fix older than this is refreshed first (it is still used if no new one comes).
    const FRESH: f64 = 15.0 * 60.0;
    const POLL: Duration = Duration::from_millis(500);

    define_class!(
        /// The location manager's delegate. Without one, macOS never hands the manager's
        /// permission request to `locationd`: no prompt shows and the status stays "not
        /// determined". The status is read by polling, so the callback does nothing.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "HorinLocationDelegate"]
        struct LocationDelegate;

        unsafe impl NSObjectProtocol for LocationDelegate {}

        unsafe impl CLLocationManagerDelegate for LocationDelegate {
            #[unsafe(method(locationManagerDidChangeAuthorization:))]
            fn did_change_authorization(&self, _manager: &CLLocationManager) {}
        }
    );

    impl LocationDelegate {
        fn new(mtm: MainThreadMarker) -> Retained<Self> {
            let this = Self::alloc(mtm).set_ivars(());
            // SAFETY: NSObject's plain `init`.
            unsafe { msg_send![super(this), init] }
        }
    }

    thread_local! {
        // CoreLocation objects live on the main thread, which runs the run loop they report on.
        static MANAGER: OnceCell<Retained<CLLocationManager>> = const { OnceCell::new() };
        /// Kept alive here: the manager holds its delegate weakly.
        static DELEGATE: OnceCell<Retained<LocationDelegate>> = const { OnceCell::new() };
        static GEOCODER: OnceCell<Retained<CLGeocoder>> = const { OnceCell::new() };
    }

    /// What the main thread saw.
    struct Seen {
        status: CLAuthorizationStatus,
        enabled: bool,
        /// Latitude, longitude and age in seconds of the manager's last fix.
        fix: Option<(f64, f64, f64)>,
    }

    /// Runs `f` on the main thread and returns its result.
    async fn on_main<T: Send + 'static>(
        app: &AppHandle,
        f: impl FnOnce() -> T + Send + 'static,
    ) -> Option<T> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        app.run_on_main_thread(move || {
            let _ = tx.send(f());
        })
        .ok()?;
        rx.await.ok()
    }

    /// Asks for access when not yet decided, keeps location updates running and reports.
    fn poke(start: bool) -> Seen {
        MANAGER.with(|cell| {
            let manager = cell.get_or_init(|| {
                // SAFETY: a plain object made and used on the main thread only.
                unsafe {
                    let m = CLLocationManager::new();
                    m.setDesiredAccuracy(kCLLocationAccuracyKilometer);
                    if let Some(mtm) = MainThreadMarker::new() {
                        let delegate =
                            DELEGATE.with(|d| d.get_or_init(|| LocationDelegate::new(mtm)).clone());
                        m.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
                    }
                    m
                }
            });
            // SAFETY: plain property reads and requests on the manager's own thread.
            unsafe {
                let status = manager.authorizationStatus();
                let enabled = CLLocationManager::locationServicesEnabled_class();
                if start {
                    if status == CLAuthorizationStatus::NotDetermined {
                        manager.requestWhenInUseAuthorization();
                    }
                    if enabled
                        && status != CLAuthorizationStatus::Denied
                        && status != CLAuthorizationStatus::Restricted
                    {
                        manager.startUpdatingLocation();
                    }
                }
                let fix = manager.location().map(|l| {
                    let c = l.coordinate();
                    (
                        c.latitude,
                        c.longitude,
                        -l.timestamp().timeIntervalSinceNow(),
                    )
                });
                Seen {
                    status,
                    enabled,
                    fix,
                }
            }
        })
    }

    /// Whether horin may use the location; with `ask`, prompts when it was never asked.
    pub async fn access(app: &AppHandle, ask: bool) -> Access {
        let seen = on_main(app, move || {
            let seen = poke(false);
            if ask && seen.enabled && seen.status == CLAuthorizationStatus::NotDetermined {
                MANAGER.with(|cell| {
                    if let Some(m) = cell.get() {
                        // SAFETY: on the manager's own thread.
                        unsafe { m.requestWhenInUseAuthorization() };
                    }
                });
            }
            seen
        })
        .await;
        let Some(seen) = seen else {
            return Access::Unknown;
        };
        if !seen.enabled {
            Access::ServicesOff
        } else if seen.status == CLAuthorizationStatus::NotDetermined {
            Access::NotDetermined
        } else if seen.status == CLAuthorizationStatus::Denied
            || seen.status == CLAuthorizationStatus::Restricted
        {
            Access::Denied
        } else {
            Access::Allowed
        }
    }

    fn stop() {
        MANAGER.with(|cell| {
            if let Some(m) = cell.get() {
                // SAFETY: on the manager's own thread.
                unsafe { m.stopUpdatingLocation() };
            }
        });
    }

    /// The Mac's location: a fresh fix, else the last one, else why there's none.
    pub async fn locate(app: &AppHandle) -> Result<Coords, NoLocation> {
        let begun = Instant::now();
        let mut last = None;
        let result = loop {
            let Some(seen) = on_main(app, || poke(true)).await else {
                break Err(NoLocation::Unavailable);
            };
            if !seen.enabled
                || seen.status == CLAuthorizationStatus::Denied
                || seen.status == CLAuthorizationStatus::Restricted
            {
                break Err(NoLocation::Denied);
            }
            if let Some((lat, lon, age)) = seen.fix {
                if age < FRESH {
                    break Ok(Coords::rounded(lat, lon));
                }
                last = Some(Coords::rounded(lat, lon));
            }
            let limit = if seen.status == CLAuthorizationStatus::NotDetermined {
                PROMPT_TIMEOUT
            } else {
                FIX_TIMEOUT
            };
            if begun.elapsed() > limit {
                break last.ok_or(NoLocation::Unavailable);
            }
            tokio::time::sleep(POLL).await;
        };
        on_main(app, stop).await;
        result
    }

    /// The locality (or the place's name) at `coords`.
    pub async fn reverse_geocode(app: &AppHandle, coords: Coords) -> Option<String> {
        let (tx, rx) = tokio::sync::oneshot::channel::<Option<String>>();
        app.run_on_main_thread(move || {
            let tx = Mutex::new(Some(tx));
            let block = RcBlock::new(
                move |placemarks: *mut NSArray<CLPlacemark>, _error: *mut NSError| {
                    // SAFETY: the array, when given, holds placemarks.
                    let name = unsafe { placemarks.as_ref() }
                        .and_then(NSArray::firstObject)
                        .and_then(|p| unsafe { p.locality().or_else(|| p.name()) })
                        .map(|s| s.to_string());
                    if let Some(tx) = tx.lock().ok().and_then(|mut t| t.take()) {
                        let _ = tx.send(name);
                    }
                },
            );
            GEOCODER.with(|cell| {
                // SAFETY: plain objects made here; CoreLocation copies the block and calls it
                // back on the main thread.
                unsafe {
                    let geocoder = cell.get_or_init(|| CLGeocoder::new());
                    let location = CLLocation::initWithLatitude_longitude(
                        CLLocation::alloc(),
                        coords.lat,
                        coords.lon,
                    );
                    geocoder.reverseGeocodeLocation_completionHandler(
                        &location,
                        RcBlock::as_ptr(&block),
                    );
                }
            });
        })
        .ok()?;
        tokio::time::timeout(Duration::from_secs(10), rx)
            .await
            .ok()?
            .ok()?
    }
}

#[cfg(target_os = "macos")]
use mac::{access, locate, reverse_geocode};

#[cfg(not(target_os = "macos"))]
async fn access(_app: &tauri::AppHandle, _ask: bool) -> Access {
    Access::Unknown
}

#[cfg(not(target_os = "macos"))]
async fn locate(_app: &tauri::AppHandle) -> Result<Coords, NoLocation> {
    Err(NoLocation::Unavailable)
}

#[cfg(not(target_os = "macos"))]
async fn reverse_geocode(_app: &tauri::AppHandle, _coords: Coords) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounds_coordinates_to_about_a_kilometre() {
        assert_eq!(
            Coords::rounded(52.229_676, 21.012_229),
            Coords {
                lat: 52.23,
                lon: 21.01
            }
        );
        let url = forecast_url(Coords::rounded(-33.868_82, 151.209_29), "celsius");
        assert!(url.contains("latitude=-33.87&longitude=151.21"), "{url}");
        assert!(url.ends_with("temperature_unit=celsius"), "{url}");
    }

    #[test]
    fn parses_the_forecast() {
        let json = r#"{"latitude":52.23,"current":{"time":"2026-12-08T14:00","temperature_2m":3.4,"weather_code":61,"is_day":1},
            "daily":{"time":["2026-12-08"],"temperature_2m_max":[5.1],"temperature_2m_min":[-0.6]}}"#;
        assert_eq!(
            parse_forecast(json, "celsius").unwrap(),
            Current {
                place: String::new(),
                temperature: 3.4,
                high: Some(5.1),
                low: Some(-0.6),
                code: 61,
                is_day: true,
                unit: "celsius".into(),
            }
        );
        let bare = r#"{"current":{"temperature_2m":70,"weather_code":0,"is_day":0}}"#;
        let c = parse_forecast(bare, "fahrenheit").unwrap();
        assert_eq!((c.high, c.low, c.is_day), (None, None, false));
        assert!(parse_forecast("{}", "celsius").is_err());
    }

    #[test]
    fn explicit_units_are_kept() {
        assert_eq!(resolve_unit("fahrenheit"), "fahrenheit");
        assert_eq!(resolve_unit("celsius"), "celsius");
    }
}
