//! Place suggestions for the location field, from Apple Maps (`MKLocalSearch`): free, with no
//! API key, the same search Calendar.app uses.

use serde::Serialize;

/// A place to suggest: its name and its one-line address (either may be empty).
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub name: String,
    pub address: String,
}

/// The most places shown for one query.
const MAX_PLACES: usize = 8;

/// Places matching `query`, best first.
#[cfg(target_os = "macos")]
pub async fn search(app: &tauri::AppHandle, query: &str) -> Result<Vec<Place>, String> {
    use std::sync::Mutex;

    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::{AnyThread, msg_send};
    use objc2_foundation::{NSError, NSString};
    use objc2_map_kit::{
        MKLocalSearch, MKLocalSearchRequest, MKLocalSearchResponse, MKLocalSearchResultType,
    };

    let query = query.trim().to_owned();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let (tx, rx) = tokio::sync::oneshot::channel::<Result<Vec<Place>, String>>();
    // MapKit calls back on the main thread, so the search starts there too.
    app.run_on_main_thread(move || {
        let tx = Mutex::new(Some(tx));
        let block = RcBlock::new(
            move |response: *mut MKLocalSearchResponse, error: *mut NSError| {
                let result = if let Some(response) = unsafe { response.as_ref() } {
                    // SAFETY: a response's items are map items.
                    let items = unsafe { response.mapItems() };
                    Ok(items
                        .iter()
                        .filter_map(|item| {
                            // SAFETY: `name` has no preconditions; `placemark.title` is the
                            // `MKAnnotation` one-line address (available since macOS 10.x).
                            let name = unsafe { item.name() }
                                .map(|s| s.to_string())
                                .unwrap_or_default();
                            let placemark: Retained<objc2::runtime::NSObject> =
                                unsafe { msg_send![&*item, placemark] };
                            let title: Option<Retained<NSString>> =
                                unsafe { msg_send![&*placemark, title] };
                            place(name, title.map(|s| s.to_string()).unwrap_or_default())
                        })
                        .take(MAX_PLACES)
                        .collect())
                } else if let Some(error) = unsafe { error.as_ref() } {
                    Err(error.localizedDescription().to_string())
                } else {
                    Ok(Vec::new())
                };
                if let Some(tx) = tx.lock().ok().and_then(|mut t| t.take()) {
                    let _ = tx.send(result);
                }
            },
        );
        // SAFETY: the request and search are plain objects made here; MapKit copies the block.
        unsafe {
            let request = MKLocalSearchRequest::new();
            request.setNaturalLanguageQuery(Some(&NSString::from_str(&query)));
            request.setResultTypes(
                MKLocalSearchResultType::Address | MKLocalSearchResultType::PointOfInterest,
            );
            let search = MKLocalSearch::initWithRequest(MKLocalSearch::alloc(), &request);
            search.startWithCompletionHandler(RcBlock::as_ptr(&block));
        }
    })
    .map_err(|e| e.to_string())?;
    match tokio::time::timeout(std::time::Duration::from_secs(10), rx).await {
        Ok(Ok(result)) => result,
        Ok(Err(_)) => Err("The place search stopped.".to_owned()),
        Err(_) => Err("The place search timed out.".to_owned()),
    }
}

#[cfg(not(target_os = "macos"))]
pub async fn search(_app: &tauri::AppHandle, _query: &str) -> Result<Vec<Place>, String> {
    Ok(Vec::new())
}

/// A suggestion from a map item's name and address; an address result's name is just the start
/// of its address, so it is dropped there.
fn place(name: String, address: String) -> Option<Place> {
    let name = name.trim().to_owned();
    let address = address.trim().to_owned();
    match (name.is_empty(), address.is_empty()) {
        (true, true) => None,
        (true, false) => Some(Place {
            name: address,
            address: String::new(),
        }),
        (false, _) if address.starts_with(&name) => Some(Place {
            name: address,
            address: String::new(),
        }),
        _ => Some(Place { name, address }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_names_repeated_by_the_address() {
        assert_eq!(
            place(
                "Marszałkowska 10".into(),
                "Marszałkowska 10, 00-590 Warsaw, Poland".into()
            ),
            Some(Place {
                name: "Marszałkowska 10, 00-590 Warsaw, Poland".into(),
                address: String::new()
            })
        );
        assert_eq!(
            place(
                "Café Bristol".into(),
                "Krakowskie Przedmieście 42, Warsaw".into()
            ),
            Some(Place {
                name: "Café Bristol".into(),
                address: "Krakowskie Przedmieście 42, Warsaw".into()
            })
        );
        assert_eq!(place(" ".into(), String::new()), None);
    }
}
