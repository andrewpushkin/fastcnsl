//! Where things go in the window: the tab bar (or the strip above the
//! tab list), the tab list, the panes of the tab shown, the dividers
//! between them and the AI chat panel. Pure arithmetic, so it is tested
//! without a window.

use crate::config::TabPosition;
use crate::ui::Rect;

/// What the window is divided from.
pub struct Input<'a> {
    pub width: f32,
    pub height: f32,
    /// Height of the tab bar (`chrome::tab_bar_height`), also of the row
    /// above the tab list.
    pub bar: f32,
    pub position: TabPosition,
    /// Width of the tab list in pixels (left only, `chrome::list_px`).
    pub list: f32,
    /// Width of the chat panel in pixels; 0 while it is closed.
    pub chat: f32,
    /// The weights of the tab's panes, left to right: each pane gets its
    /// weight's share of the width.
    pub weights: &'a [f32],
    /// Pixels between two panes; the divider is drawn in the middle.
    pub gap: f32,
}

#[derive(Debug, Default)]
pub struct Layout {
    /// The tab bar (top), or the row above the tab list (left).
    pub bar: Rect,
    /// The tab list (left only).
    pub list: Option<Rect>,
    pub chat: Option<Rect>,
    /// The panes, left to right.
    pub panes: Vec<Rect>,
    /// `dividers[k]` is where the divider between panes k and k + 1 can
    /// be grabbed: the gap and as much again on each side.
    pub dividers: Vec<Rect>,
}

/// Divides the window; `out` keeps its vectors' capacity between calls.
pub fn compute(i: &Input, out: &mut Layout) {
    let below = (i.height - i.bar).max(0.0);
    let left = match i.position {
        TabPosition::Top => 0.0,
        TabPosition::Left => i.list.min(i.width),
    };
    // With the tabs on the left the bar is only above the list: the
    // panes and the chat beside it reach the top of the window.
    let (bar_w, top) = match i.position {
        TabPosition::Top => (i.width, i.bar),
        TabPosition::Left => (left, 0.0),
    };
    let area_h = (i.height - top).max(0.0);
    out.bar = Rect { x: 0.0, y: 0.0, w: bar_w, h: i.bar };
    out.list = (i.position == TabPosition::Left).then_some(Rect { x: 0.0, y: i.bar, w: left, h: below });
    out.chat = (i.chat > 0.0).then_some(Rect { x: i.width - i.chat, y: top, w: i.chat, h: area_h });
    let area_w = (i.width - left - i.chat).max(0.0);
    out.panes.clear();
    out.dividers.clear();
    let n = i.weights.len().max(1);
    let room = (area_w - i.gap * (n - 1) as f32).max(0.0);
    let sum: f32 = i.weights.iter().sum();
    let mut x = left;
    let mut used = 0.0;
    for k in 0..n {
        let w = if k + 1 == n {
            room - used
        } else {
            let share = if sum > 0.0 { i.weights[k] / sum } else { 1.0 / n as f32 };
            (share * room).round().min(room - used)
        };
        out.panes.push(Rect { x, y: top, w, h: area_h });
        used += w;
        x += w;
        if k + 1 < n {
            out.dividers.push(Rect { x: x - i.gap, y: top, w: 3.0 * i.gap, h: area_h });
            x += i.gap;
        }
    }
}

/// Moves divider `k` so that its middle is at window x `x`, keeping both
/// panes beside it at least `min_w` pixels wide. `l` is the layout the
/// weights gave.
pub fn drag(weights: &mut [f32], k: usize, x: f32, l: &Layout, min_w: f32) {
    let (Some(a), Some(b)) = (l.panes.get(k), l.panes.get(k + 1)) else { return };
    if k + 1 >= weights.len() {
        return;
    }
    let gap = b.x - (a.x + a.w);
    let total = a.w + b.w;
    if total < 2.0 * min_w {
        return;
    }
    let left = (x - gap / 2.0 - a.x).round().clamp(min_w, total - min_w);
    let pair = weights[k] + weights[k + 1];
    weights[k] = pair * left / total;
    weights[k + 1] = pair - weights[k];
}

/// Whether pane `i` can be cut in two panes at least `min_w` wide.
pub fn can_split(l: &Layout, i: usize, gap: f32, min_w: f32) -> bool {
    l.panes.get(i).is_some_and(|p| p.w - gap >= 2.0 * min_w)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(weights: &[f32]) -> Input<'_> {
        Input { width: 1000.0, height: 600.0, bar: 30.0, position: TabPosition::Top, list: 200.0, chat: 0.0, weights, gap: 6.0 }
    }

    fn run(i: &Input) -> Layout {
        let mut l = Layout::default();
        compute(i, &mut l);
        l
    }

    #[test]
    fn one_pane_fills_the_area_below_the_bar() {
        let l = run(&Input { gap: 0.0, ..input(&[1.0]) });
        assert_eq!(l.bar, Rect { x: 0.0, y: 0.0, w: 1000.0, h: 30.0 });
        assert_eq!(l.panes, [Rect { x: 0.0, y: 30.0, w: 1000.0, h: 570.0 }]);
        assert!(l.dividers.is_empty());
        assert_eq!((l.list, l.chat), (None, None));
    }

    #[test]
    fn left_list_and_chat_take_their_strips() {
        let l = run(&Input { position: TabPosition::Left, chat: 300.0, ..input(&[1.0]) });
        // The bar is only above the list; panes and chat reach the top.
        assert_eq!(l.bar, Rect { x: 0.0, y: 0.0, w: 200.0, h: 30.0 });
        assert_eq!(l.list, Some(Rect { x: 0.0, y: 30.0, w: 200.0, h: 570.0 }));
        assert_eq!(l.chat, Some(Rect { x: 700.0, y: 0.0, w: 300.0, h: 600.0 }));
        assert_eq!(l.panes, [Rect { x: 200.0, y: 0.0, w: 500.0, h: 600.0 }]);
    }

    #[test]
    fn weights_divide_the_width_and_gaps_sit_between() {
        let l = run(&input(&[1.0, 1.0]));
        assert_eq!((l.panes[0].x, l.panes[0].w), (0.0, 497.0));
        assert_eq!((l.panes[1].x, l.panes[1].w), (503.0, 497.0));
        assert_eq!(l.dividers.len(), 1);
        let d = l.dividers[0];
        assert_eq!(d.x + d.w / 2.0, 500.0);
        assert_eq!((d.y, d.h), (30.0, 570.0));
    }

    #[test]
    fn shrinking_keeps_the_proportions() {
        for width in [1000.0, 500.0] {
            let l = run(&Input { width, ..input(&[1.0, 3.0]) });
            let room = width - 6.0;
            assert!((l.panes[0].w - room / 4.0).abs() <= 1.0, "{width}: {:?}", l.panes);
            assert_eq!(l.panes[0].w + l.panes[1].w, room);
        }
    }

    #[test]
    fn dragging_stops_at_the_minimum_width() {
        let mut w = [1.0, 1.0];
        let l = run(&input(&w));
        drag(&mut w, 0, 5.0, &l, 160.0);
        let l = run(&input(&w));
        assert_eq!(l.panes[0].w, 160.0);
        drag(&mut w, 0, 995.0, &l, 160.0);
        let l = run(&input(&w));
        assert_eq!(l.panes[1].w, 160.0);
        drag(&mut w, 0, 400.0, &l, 160.0);
        let l = run(&input(&w));
        assert_eq!(l.dividers[0].x + l.dividers[0].w / 2.0, 400.0);
    }

    #[test]
    fn split_needs_two_minimum_halves() {
        let l = run(&Input { width: 300.0, gap: 0.0, ..input(&[1.0]) });
        assert!(!can_split(&l, 0, 6.0, 160.0));
        let l = run(&Input { width: 400.0, gap: 0.0, ..input(&[1.0]) });
        assert!(can_split(&l, 0, 6.0, 160.0));
    }
}
