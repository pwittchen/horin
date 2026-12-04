//! Event search over titles, locations and notes (SPEC.md §5.3, §11.3). Pure: the caller
//! fetches the ±1 year of events from the visible calendars.

use crate::model::Event;

/// Most results returned.
pub const MAX_RESULTS: usize = 50;

/// Events where every word of `query` appears in the title, location or notes (any case).
/// Upcoming events come first (soonest first), then past ones (most recent first).
pub fn search(events: &[Event], query: &str, now: i64) -> Vec<Event> {
    let words: Vec<String> = query
        .split_whitespace()
        .map(str::to_lowercase)
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() {
        return vec![];
    }
    let mut hits: Vec<(u8, &Event)> = events
        .iter()
        .filter_map(|e| {
            let title = e.title.to_lowercase();
            let rest = format!("{}\n{}", e.location.to_lowercase(), e.notes.to_lowercase());
            let all = words.iter().all(|w| title.contains(w) || rest.contains(w));
            // Matches in the title rank first.
            all.then(|| (u8::from(!words.iter().all(|w| title.contains(w))), e))
        })
        .collect();
    hits.sort_by(|(ra, a), (rb, b)| {
        let (fa, fb) = (a.end > now, b.end > now);
        fb.cmp(&fa).then(ra.cmp(rb)).then_with(|| {
            if fa {
                a.start.cmp(&b.start)
            } else {
                b.start.cmp(&a.start)
            }
        })
    });
    let mut seen = std::collections::HashSet::new();
    hits.into_iter()
        .map(|(_, e)| e)
        .filter(|e| seen.insert(e.id.clone()))
        .take(MAX_RESULTS)
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(id: &str, title: &str, start: i64) -> Event {
        let mut e = crate::model::tests_support::event();
        e.id = id.into();
        e.title = title.into();
        e.location = String::new();
        e.start = start;
        e.end = start + 10;
        e
    }

    #[test]
    fn matches_all_words_in_any_field() {
        let mut b = ev("b", "Lunch", 100);
        b.location = "Pizza place".into();
        let mut c = ev("c", "Sync", 100);
        c.notes = "Talk about pizza budget".into();
        let events = [ev("a", "Design review", 100), b, c];
        let ids = |q: &str| {
            search(&events, q, 0)
                .into_iter()
                .map(|e| e.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids("design"), ["a"]);
        assert_eq!(ids("PIZZA"), ["b", "c"]);
        assert_eq!(ids("pizza budget"), ["c"]);
        assert!(ids("  ").is_empty());
        assert!(ids("nothing").is_empty());
    }

    #[test]
    fn upcoming_first_then_recent_past() {
        let events = [
            ev("past-old", "x", 10),
            ev("future-far", "x", 900),
            ev("past-new", "x", 400),
            ev("future-near", "x", 600),
        ];
        let ids: Vec<_> = search(&events, "x", 500)
            .into_iter()
            .map(|e| e.id)
            .collect();
        assert_eq!(ids, ["future-near", "future-far", "past-new", "past-old"]);
    }

    #[test]
    fn title_matches_rank_first() {
        let mut notes = ev("notes", "Other", 100);
        notes.notes = "budget".into();
        let events = [notes, ev("title", "Budget", 200)];
        let ids: Vec<_> = search(&events, "budget", 0)
            .into_iter()
            .map(|e| e.id)
            .collect();
        assert_eq!(ids, ["title", "notes"]);
    }
}
