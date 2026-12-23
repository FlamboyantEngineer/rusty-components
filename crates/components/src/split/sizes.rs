//! Fits a split's sizes to its panes and its room: ui-components' `normalizeSplitSizes`
//! (RC-SPLIT-2.7).

use super::{Pane, SplitState, Unit};

impl Pane {
    /// The bounds of its open size; a maximum below the minimum gives way.
    fn open_range(&self) -> (f32, f32) {
        (self.min_size(), self.max_size().max(self.min_size()))
    }

    fn clamp_open(&self, size: f32) -> f32 {
        let (min, max) = self.open_range();
        size.clamp(min, max)
    }
}

/// The percent panes' share of 100 other than the pane `skip`.
fn other_shares(sizes: &[f32], panes: &[Pane], skip: usize) -> f32 {
    panes
        .iter()
        .zip(sizes)
        .enumerate()
        .filter(|(index, (pane, _))| *index != skip && pane.unit == Unit::Percent)
        .map(|(_, (_, size))| size)
        .sum()
}

/// Fits the kept sizes to the panes, which hold the same ids: each open pane goes within its
/// bounds, a collapsed one takes its collapsed size, and the last percent pane takes what the
/// others leave of 100. When that breaks the last one's bounds, the nearest open percent panes
/// before it give or take the difference, and its smallest size wins over theirs.
pub(super) fn fit(state: &mut SplitState, panes: &[Pane]) {
    for ((pane, size), (collapsed, &reopen)) in panes
        .iter()
        .zip(&mut state.sizes)
        .zip(state.collapsed.iter_mut().zip(&state.reopen))
    {
        if *collapsed && !pane.collapsible {
            // It can no longer collapse, so it opens.
            *collapsed = false;
            *size = reopen;
        }
        *size = if *collapsed {
            pane.collapsed_size
        } else {
            pane.clamp_open(*size)
        };
    }
    let Some(last) = panes.iter().rposition(|pane| pane.unit == Unit::Percent) else {
        return;
    };
    let givers: Vec<usize> = (0..last)
        .rev()
        .filter(|&index| {
            panes
                .get(index)
                .is_some_and(|pane| pane.unit == Unit::Percent)
        })
        .collect();
    let open: Vec<usize> = givers
        .iter()
        .copied()
        .filter(|&index| !state.is_closed(index))
        .collect();
    let left = 100.0 - other_shares(&state.sizes, panes, last);
    if state.is_closed(last) {
        // It stays shut: the nearest open pane takes what it frees, beyond its largest size if it
        // must, and the open panes give back what they hold too much.
        let gap = left - state.size(last);
        if gap < 0.0 {
            give(&mut state.sizes, panes, &open, -gap);
        } else if let Some(&nearest) = open.first() {
            state.set_size(nearest, state.size(nearest) + gap);
        }
        return;
    }
    let wanted = panes.get(last).map_or(left, |pane| pane.clamp_open(left));
    let missing = give(&mut state.sizes, panes, &open, wanted - left);
    if missing > 0.0
        && let Some(&nearest) = givers.first()
    {
        state.set_size(nearest, (state.size(nearest) - missing).max(0.0));
    }
    state.set_size(last, 100.0 - other_shares(&state.sizes, panes, last));
}

/// Takes `excess` percent from (positive) or gives it to (negative) the panes `open`, nearest
/// first, each within its bounds. Returns what is left over.
fn give(sizes: &mut [f32], panes: &[Pane], open: &[usize], excess: f32) -> f32 {
    let mut left = excess;
    for &index in open {
        let (Some(pane), Some(size)) = (panes.get(index), sizes.get_mut(index)) else {
            continue;
        };
        let (min, max) = pane.open_range();
        let moved = if left > 0.0 {
            left.min((*size - min).max(0.0))
        } else {
            left.max((*size - max).min(0.0))
        };
        *size -= moved;
        left -= moved;
    }
    left
}

/// The sizes to draw in `room` pixels between the separators: those of `state`, with pixel panes
/// that take more than all of it made smaller, the last first, down to their minimum and then to
/// nothing. The kept state is left alone, so they are wider again once there is room.
pub(super) fn shown(state: &SplitState, panes: &[Pane], room: f32) -> SplitState {
    let mut shown = state.clone();
    let taken: f32 = panes
        .iter()
        .zip(&state.sizes)
        .filter(|(pane, _)| pane.unit == Unit::Pixel)
        .map(|(_, size)| size)
        .sum();
    let mut over = taken - room.max(0.0);
    for floor in [Pane::min_size, |_: &Pane| 0.0] {
        for (pane, size) in panes.iter().zip(&mut shown.sizes).rev() {
            if pane.unit != Unit::Pixel {
                continue;
            }
            if over <= 0.0 {
                return shown;
            }
            let cut = over.min((*size - floor(pane)).max(0.0));
            *size -= cut;
            over -= cut;
        }
    }
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(sizes: &[f32], collapsed: &[bool]) -> SplitState {
        SplitState {
            ids: (0..sizes.len()).map(|index| index.to_string()).collect(),
            sizes: sizes.to_vec(),
            collapsed: collapsed.to_vec(),
            reopen: sizes.to_vec(),
        }
    }

    fn fitted(panes: &[Pane], sizes: &[f32], collapsed: &[bool]) -> Vec<f32> {
        let mut state = state(sizes, collapsed);
        fit(&mut state, panes);
        let once = state.sizes.clone();
        fit(&mut state, panes);
        assert_eq!(state.sizes, once, "fitting again changes nothing");
        once
    }

    // RC-SPLIT-2.7: whatever the kept sizes, percent panes share 100 within their bounds.
    #[test]
    fn fitted_sizes_share_a_hundred() {
        let pane = || Pane::percent("p");
        let three = [pane(), pane(), pane()];
        let open = [false; 3];
        assert_eq!(
            fitted(&three, &[90.0, 90.0, 0.0], &open),
            [80.0, 10.0, 10.0]
        );
        assert_eq!(fitted(&three, &[0.0, 0.0, 0.0], &open), [10.0, 10.0, 80.0]);
        assert_eq!(
            fitted(&three, &[10.0, 10.0, 80.0], &[true, false, false]),
            [10.0, 10.0, 80.0],
            "a pane that cannot collapse is open"
        );
        let shut = [pane(), pane(), pane().collapsible(true).collapsed_size(4.0)];
        assert_eq!(
            fitted(&shut, &[30.0, 30.0, 4.0], &[false, false, true]),
            [30.0, 66.0, 4.0]
        );
        assert_eq!(
            fitted(&shut, &[60.0, 60.0, 4.0], &[false, false, true]),
            [60.0, 36.0, 4.0]
        );
    }

    // RC-SPLIT-2.7: a single percent pane takes the whole, over its largest size.
    #[test]
    fn a_lone_percent_pane_takes_the_whole() {
        let panes = [Pane::percent("a"), Pane::pixel("b").min(20.0)];
        assert_eq!(fitted(&panes, &[40.0, 5.0], &[false; 2]), [100.0, 20.0]);
    }

    // RC-SPLIT-2.7: pixel panes give way from the last, to their minimum first.
    #[test]
    fn pixel_panes_give_way_to_the_room() {
        let panes = [
            Pane::pixel("a").min(50.0),
            Pane::percent("b"),
            Pane::pixel("c").min(80.0),
        ];
        let kept = state(&[200.0, 100.0, 300.0], &[false; 3]);
        assert_eq!(shown(&kept, &panes, 600.0).sizes, [200.0, 100.0, 300.0]);
        assert_eq!(shown(&kept, &panes, 400.0).sizes, [200.0, 100.0, 200.0]);
        assert_eq!(shown(&kept, &panes, 200.0).sizes, [120.0, 100.0, 80.0]);
        assert_eq!(shown(&kept, &panes, 60.0).sizes, [50.0, 100.0, 10.0]);
    }
}
