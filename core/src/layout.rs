//! Positions of events on the time grid (SPEC.md §6.2) and rows of the all-day lane. Pure.
//!
//! Overlapping events are laid out in columns: each cluster (a run of transitively
//! overlapping events) gets its column count from its widest overlap, and a block expands to
//! the right over the columns next to it that are free for its whole time.

use serde::Serialize;

/// A timed event's piece on one day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub day: usize,
    /// Minutes from the day's start.
    pub start_min: i64,
    pub end_min: i64,
}

/// A positioned block: the frontend only renders these.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Block {
    pub id: String,
    pub day: usize,
    pub top_min: i64,
    pub height_min: i64,
    pub col: usize,
    pub cols: usize,
    /// How many columns the block covers (1 or more, when the columns to its right are free).
    pub span: usize,
    /// Whether the event started on an earlier day / ends on a later one.
    pub continued_before: bool,
    pub continued_after: bool,
}

/// Blocks shorter than this still get this much room, so they stay clickable; layout uses it
/// too, so short events that would visually overlap get their own columns.
pub const MIN_HEIGHT_MIN: i64 = 15;

/// Lays out the items of every day.
pub fn layout(items: &[Item], minutes_per_day: &[i64]) -> Vec<Block> {
    let mut out = Vec::with_capacity(items.len());
    for (day, &day_len) in minutes_per_day.iter().enumerate() {
        let mut day_items: Vec<&Item> = items.iter().filter(|i| i.day == day).collect();
        day_items.sort_by(|a, b| {
            a.start_min
                .cmp(&b.start_min)
                .then(b.end_min.cmp(&a.end_min))
                .then(a.id.cmp(&b.id))
        });
        layout_day(&day_items, day_len, &mut out);
    }
    out
}

fn visual_end(item: &Item) -> i64 {
    item.end_min.max(item.start_min + MIN_HEIGHT_MIN)
}

fn layout_day(items: &[&Item], day_len: i64, out: &mut Vec<Block>) {
    let mut cluster: Vec<(&Item, usize)> = vec![];
    let mut cluster_end = i64::MIN;
    // Each column's end time within the current cluster.
    let mut columns: Vec<i64> = vec![];
    for item in items {
        if item.start_min >= cluster_end && !cluster.is_empty() {
            flush(&cluster, columns.len(), day_len, out);
            cluster.clear();
            columns.clear();
        }
        let col = if let Some(c) = columns.iter().position(|end| *end <= item.start_min) {
            c
        } else {
            columns.push(0);
            columns.len() - 1
        };
        columns[col] = visual_end(item);
        cluster_end = cluster_end.max(visual_end(item));
        if cluster.is_empty() {
            cluster_end = visual_end(item);
        }
        cluster.push((item, col));
    }
    if !cluster.is_empty() {
        flush(&cluster, columns.len(), day_len, out);
    }
}

fn flush(cluster: &[(&Item, usize)], cols: usize, day_len: i64, out: &mut Vec<Block>) {
    for (item, col) in cluster {
        let (start, end) = (item.start_min, visual_end(item));
        // Expand right while no event in the next column overlaps this one.
        let mut span = 1;
        while col + span < cols
            && !cluster.iter().any(|(other, c)| {
                *c == col + span && other.start_min < end && visual_end(other) > start
            })
        {
            span += 1;
        }
        let top = item.start_min.clamp(0, day_len);
        let bottom = item.end_min.clamp(0, day_len);
        out.push(Block {
            id: item.id.clone(),
            day: item.day,
            top_min: top,
            height_min: (bottom - top).max(0),
            col: *col,
            cols,
            span,
            continued_before: item.start_min < 0,
            continued_after: item.end_min > day_len,
        });
    }
}

/// An all-day (or multi-day) event in the all-day lane, as day indexes `[start, end)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Bar {
    pub id: String,
    pub start_day: usize,
    pub end_day: usize,
    pub row: usize,
}

/// Assigns rows in the all-day lane: by first day, longer bars first, each in the first row
/// free for all its days. Bars that start together and last as long keep the order of `items`.
pub fn bars(items: &[(String, usize, usize)]) -> Vec<Bar> {
    let mut sorted: Vec<&(String, usize, usize)> = items.iter().collect();
    sorted.sort_by(|a, b| a.1.cmp(&b.1).then((b.2 - b.1).cmp(&(a.2 - a.1))));
    let mut rows: Vec<Vec<(usize, usize)>> = vec![];
    let mut out = vec![];
    for (id, start, end) in sorted {
        let row = rows
            .iter()
            .position(|r| r.iter().all(|(s, e)| *end <= *s || *start >= *e))
            .unwrap_or_else(|| {
                rows.push(vec![]);
                rows.len() - 1
            });
        rows[row].push((*start, *end));
        out.push(Bar {
            id: id.clone(),
            start_day: *start,
            end_day: *end,
            row,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, start: i64, end: i64) -> Item {
        Item {
            id: id.into(),
            day: 0,
            start_min: start,
            end_min: end,
        }
    }

    fn find<'a>(blocks: &'a [Block], id: &str) -> &'a Block {
        blocks.iter().find(|b| b.id == id).unwrap()
    }

    #[test]
    fn single_event_takes_full_width() {
        let blocks = layout(&[item("a", 60, 120)], &[1440]);
        assert_eq!(
            blocks,
            vec![Block {
                id: "a".into(),
                day: 0,
                top_min: 60,
                height_min: 60,
                col: 0,
                cols: 1,
                span: 1,
                continued_before: false,
                continued_after: false,
            }]
        );
    }

    #[test]
    fn overlapping_events_share_columns() {
        let blocks = layout(&[item("a", 60, 180), item("b", 120, 240)], &[1440]);
        assert_eq!((find(&blocks, "a").col, find(&blocks, "a").cols), (0, 2));
        assert_eq!((find(&blocks, "b").col, find(&blocks, "b").cols), (1, 2));
    }

    #[test]
    fn touching_events_dont_overlap() {
        let blocks = layout(&[item("a", 60, 120), item("b", 120, 180)], &[1440]);
        assert_eq!(find(&blocks, "a").cols, 1);
        assert_eq!(find(&blocks, "b").cols, 1);
    }

    #[test]
    fn cluster_uses_widest_overlap_and_blocks_expand() {
        // a overlaps b and c; b and c don't overlap each other; d overlaps only c.
        let blocks = layout(
            &[
                item("a", 0, 240),
                item("b", 0, 60),
                item("c", 120, 240),
                item("d", 180, 300),
            ],
            &[1440],
        );
        for b in &blocks {
            assert_eq!(b.cols, 3, "{}", b.id);
        }
        assert_eq!(find(&blocks, "a").col, 0);
        assert_eq!(find(&blocks, "b").col, 1);
        assert_eq!(find(&blocks, "c").col, 1);
        assert_eq!(find(&blocks, "d").col, 2);
        // b is free in column 2 for its whole time, so it spans two columns.
        assert_eq!(find(&blocks, "b").span, 2);
        assert_eq!(find(&blocks, "c").span, 1);
        assert_eq!(find(&blocks, "a").span, 1);
    }

    #[test]
    fn separate_clusters_are_independent() {
        let blocks = layout(
            &[item("a", 0, 60), item("b", 30, 90), item("c", 600, 660)],
            &[1440],
        );
        assert_eq!(find(&blocks, "c").cols, 1);
        assert_eq!(find(&blocks, "a").cols, 2);
    }

    #[test]
    fn short_events_get_room() {
        let blocks = layout(&[item("a", 60, 65), item("b", 70, 80)], &[1440]);
        assert_eq!(find(&blocks, "a").cols, 2);
        assert_eq!(find(&blocks, "a").height_min, 5);
    }

    #[test]
    fn pieces_are_clamped_to_the_day() {
        let blocks = layout(&[item("a", -60, 1500)], &[1440]);
        let a = find(&blocks, "a");
        assert_eq!((a.top_min, a.height_min), (0, 1440));
        assert!(a.continued_before && a.continued_after);
    }

    #[test]
    fn days_are_separate() {
        let mut b = item("b", 60, 120);
        b.day = 1;
        let blocks = layout(&[item("a", 60, 120), b], &[1440, 1440]);
        assert_eq!(find(&blocks, "b").day, 1);
        assert_eq!(find(&blocks, "b").cols, 1);
    }

    #[test]
    fn all_day_rows() {
        let rows = bars(&[
            ("a".into(), 0, 3),
            ("b".into(), 1, 2),
            ("c".into(), 3, 5),
            ("d".into(), 1, 4),
        ]);
        let row = |id: &str| rows.iter().find(|b| b.id == id).unwrap().row;
        assert_eq!(row("a"), 0);
        assert_eq!(row("d"), 1);
        assert_eq!(row("b"), 2);
        assert_eq!(row("c"), 0);
    }

    #[test]
    fn equal_bars_keep_the_given_order() {
        let rows = bars(&[("z".into(), 0, 1), ("a".into(), 0, 1), ("m".into(), 0, 1)]);
        let ids: Vec<_> = rows.iter().map(|b| (b.id.as_str(), b.row)).collect();
        assert_eq!(ids, [("z", 0), ("a", 1), ("m", 2)]);
    }
}
