//! Tabs whose panes share one tab-bar entry. Each pane is a `Tab` in the
//! app's list; a tab-bar entry ("group") is a run of them with the same
//! group id, left to right. These helpers work on the ids and the panes'
//! weights (their shares of the width).

use std::ops::Range;

/// Index ranges of `ids` that hold the same id, in order.
pub fn ranges(ids: impl Iterator<Item = u64>) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    let mut last = None;
    for (i, id) in ids.enumerate() {
        match out.last_mut() {
            Some(r) if last == Some(id) => r.end = i + 1,
            _ => out.push(i..i + 1),
        }
        last = Some(id);
    }
    out
}

/// The group index of tab `i`, and its range.
pub fn of(ranges: &[Range<usize>], i: usize) -> (usize, Range<usize>) {
    let g = ranges.iter().position(|r| r.contains(&i)).unwrap_or(ranges.len().saturating_sub(1));
    (g, ranges.get(g).cloned().unwrap_or(0..0))
}

/// Closes pane `k` of a group: its weight goes to its left neighbour, or
/// the right one if it was leftmost. Returns the pane (index after the
/// removal) that takes the focus.
pub fn close(weights: &mut Vec<f32>, k: usize) -> usize {
    let w = weights.remove(k);
    let heir = k.saturating_sub(1);
    if let Some(n) = weights.get_mut(heir) {
        *n += w;
    }
    heir
}

/// Where pane (tab index) `i` sits in the group with panes `r`; None when
/// it is not one of them.
pub fn local(r: &Range<usize>, i: usize) -> Option<usize> {
    r.contains(&i).then(|| i - r.start)
}

/// Halves pane `k`'s weight; the new pane, after it, gets the other half.
pub fn split(weights: &mut Vec<f32>, k: usize) {
    let half = weights[k] / 2.0;
    weights[k] = half;
    weights.insert(k + 1, half);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_follow_runs_of_ids() {
        assert_eq!(ranges([1, 1, 2, 3, 3, 3].into_iter()), [0..2, 2..3, 3..6]);
        assert!(ranges(std::iter::empty()).is_empty());
    }

    #[test]
    fn group_numbers_count_entries_not_panes() {
        let r = ranges([1, 1, 2, 3, 3, 3].into_iter());
        assert_eq!(of(&r, 4), (2, 3..6));
        assert_eq!(of(&r, 1), (0, 0..2));
        assert_eq!(of(&r, 2), (1, 2..3));
    }

    #[test]
    fn closing_a_pane_gives_its_weight_to_the_left_neighbour() {
        let mut w = vec![1.0, 0.5, 0.5];
        assert_eq!(close(&mut w, 2), 1);
        assert_eq!(w, [1.0, 1.0]);
    }

    #[test]
    fn closing_the_leftmost_gives_to_the_right() {
        let mut w = vec![0.5, 0.5];
        assert_eq!(close(&mut w, 0), 0);
        assert_eq!(w, [1.0]);
    }

    #[test]
    fn splitting_halves_the_pane() {
        let mut w = vec![1.0, 2.0];
        split(&mut w, 1);
        assert_eq!(w, [1.0, 1.0, 1.0]);
    }

    #[test]
    fn a_pane_outside_the_group_has_no_place_in_it() {
        assert_eq!(local(&(3..6), 4), Some(1));
        assert_eq!(local(&(3..6), 2), None);
        assert_eq!(local(&(3..6), 6), None);
    }
}
