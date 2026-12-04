//! Fetched events per time range (SPEC.md §6.1): the visible range plus one period before
//! and after is fetched at once, so moving to the next period is served from here. Any store
//! change clears it.

use std::collections::VecDeque;

use crate::model::Event;

pub struct RangeCache {
    entries: VecDeque<(i64, i64, Vec<Event>)>,
    capacity: usize,
}

impl RangeCache {
    pub fn new(capacity: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            capacity,
        }
    }

    /// Events overlapping `[start, end)` when a cached range covers it.
    pub fn get(&mut self, start: i64, end: i64) -> Option<Vec<Event>> {
        let i = self
            .entries
            .iter()
            .position(|(s, e, _)| *s <= start && *e >= end)?;
        // Most recently used goes to the front.
        let entry = self.entries.remove(i)?;
        let hit = if entry.0 == start && entry.1 == end {
            entry.2.clone()
        } else {
            entry
                .2
                .iter()
                .filter(|ev| overlaps(ev, start, end))
                .cloned()
                .collect()
        };
        self.entries.push_front(entry);
        Some(hit)
    }

    pub fn put(&mut self, start: i64, end: i64, events: Vec<Event>) {
        self.entries.retain(|(s, e, _)| !(*s >= start && *e <= end));
        self.entries.push_front((start, end, events));
        self.entries.truncate(self.capacity);
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

pub fn overlaps(e: &Event, start: i64, end: i64) -> bool {
    (e.end > start && e.start < end) || (e.start == e.end && e.start >= start && e.start < end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(id: &str, start: i64, end: i64) -> Event {
        let mut e = crate::model::tests_support::event();
        e.id = id.into();
        e.start = start;
        e.end = end;
        e
    }

    #[test]
    fn serves_contained_ranges() {
        let mut c = RangeCache::new(2);
        c.put(
            0,
            100,
            vec![ev("a", 0, 10), ev("b", 50, 60), ev("c", 90, 95)],
        );
        let hit = c.get(40, 70).unwrap();
        assert_eq!(hit.len(), 1);
        assert_eq!(hit[0].id, "b");
        assert_eq!(c.get(0, 100).unwrap().len(), 3);
        assert!(c.get(50, 150).is_none());
    }

    #[test]
    fn evicts_and_clears() {
        let mut c = RangeCache::new(2);
        c.put(0, 10, vec![]);
        c.put(20, 30, vec![]);
        c.put(40, 50, vec![]);
        assert!(c.get(0, 10).is_none());
        assert!(c.get(20, 30).is_some());
        c.clear();
        assert!(c.get(20, 30).is_none());
    }

    #[test]
    fn zero_length_events_count_inside() {
        assert!(overlaps(&ev("a", 5, 5), 0, 10));
        assert!(!overlaps(&ev("a", 10, 10), 0, 10));
    }
}
