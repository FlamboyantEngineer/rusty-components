//! What the navigation widgets share: which items of a row fit (`OverflowList`'s rule, its
//! priorities and measured widths), one-line labels cut with an ellipsis, and roving focus.

use std::{collections::HashMap, sync::Arc};

use egui::{
    Context, EventFilter, FontId, Galley, Id, Key, Response, Ui,
    text::{LayoutJob, TextFormat, TextWrapping},
};

use crate::overflow_list::CollapseFrom;

/// A width is the same as another within this much, as ui-components' half-pixel tolerance.
pub(crate) const TOLERANCE: f32 = 0.5;

/// How many of `sizes` fit in `available` (UIC-OVERFLOW-LIST-1.4): all of them when they fit
/// together, otherwise as many as fit from the kept end beside an indicator of `indicator`
/// pixels, possibly none. `gap` separates neighbouring items and the last kept item from the
/// indicator.
pub fn resolve_overflow_count(
    sizes: &[f32],
    available: f32,
    gap: f32,
    indicator: f32,
    collapse_from: CollapseFrom,
) -> usize {
    let total: f32 = sizes.iter().sum::<f32>() + gap * sizes.len().saturating_sub(1) as f32;
    if total <= available + TOLERANCE {
        return sizes.len();
    }
    let room = available - indicator - gap + TOLERANCE;
    let ordered: Vec<f32> = match collapse_from {
        CollapseFrom::End => sizes.to_vec(),
        CollapseFrom::Start => sizes.iter().rev().copied().collect(),
    };
    let mut used = 0.0;
    let mut count = 0;
    for size in ordered {
        used += size + if count > 0 { gap } else { 0.0 };
        if used > room {
            break;
        }
        count += 1;
    }
    count
}

/// The positions of items in the order they are kept: the highest priority first, then from the
/// kept end (UIC-OVERFLOW-LIST-1.5).
fn keep_order(priorities: &[i32], count: usize, collapse_from: CollapseFrom) -> Vec<usize> {
    let mut order: Vec<usize> = (0..count).collect();
    let priority = |index: usize| priorities.get(index).copied().unwrap_or(0);
    order.sort_by(|&left, &right| {
        priority(right)
            .cmp(&priority(left))
            .then(match collapse_from {
                CollapseFrom::End => left.cmp(&right),
                CollapseFrom::Start => right.cmp(&left),
            })
    });
    order
}

/// The items kept in a row, by position in `sizes` and in their order: as many as fit in keep
/// order beside the indicator, and at least `min_visible` of them.
pub(crate) fn kept_items(
    sizes: &[f32],
    priorities: &[i32],
    available: f32,
    gap: f32,
    indicator: f32,
    collapse_from: CollapseFrom,
    min_visible: usize,
) -> Vec<usize> {
    let order = keep_order(priorities, sizes.len(), collapse_from);
    let ordered: Vec<f32> = order.iter().map(|&index| sizes[index]).collect();
    // The keep order already starts at the kept end.
    let count = resolve_overflow_count(&ordered, available, gap, indicator, CollapseFrom::End)
        .max(min_visible.min(sizes.len()));
    let mut kept: Vec<usize> = order.into_iter().take(count).collect();
    kept.sort_unstable();
    kept
}

/// Widths a row last measured, by item identity, kept in egui's temporary memory so hidden items
/// keep their last size (UIC-OVERFLOW-LIST-1.3).
#[derive(Clone, Debug, Default)]
pub(crate) struct Widths {
    by_key: HashMap<Id, f32>,
}

impl Widths {
    pub(crate) fn load(ctx: &Context, id: Id) -> Self {
        ctx.data(|data| data.get_temp::<Self>(id))
            .unwrap_or_default()
    }

    pub(crate) fn store(self, ctx: &Context, id: Id) {
        ctx.data_mut(|data| data.insert_temp(id, self));
    }

    pub(crate) fn get(&self, key: Id) -> Option<f32> {
        self.by_key.get(&key).copied()
    }

    /// Records a width, and says whether it differs from the one known before.
    pub(crate) fn record(&mut self, key: Id, width: f32) -> bool {
        let before = self.by_key.insert(key, width);
        before.is_none_or(|before| (before - width).abs() > TOLERANCE)
    }

    /// Forgets the widths of items no longer in the row.
    pub(crate) fn retain(&mut self, keys: &[Id]) {
        self.by_key.retain(|key, _| keys.contains(key));
    }
}

/// One line of `text` in `font`, cut with an ellipsis to `max_width`; says whether it was cut.
pub(crate) fn one_line(
    ui: &Ui,
    text: &str,
    font: FontId,
    color: egui::Color32,
    max_width: f32,
) -> (Arc<Galley>, bool) {
    let mut job = LayoutJob::single_section(text.to_owned(), TextFormat::simple(font, color));
    job.wrap = TextWrapping {
        max_width: max_width.max(0.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let cut = galley.elided;
    (galley, cut)
}

/// Keeps the arrow keys (and Home and End) with the focused item of a group, which moves focus
/// itself, instead of egui's spatial focus moves.
pub(crate) fn hold_arrows(ui: &Ui, response: &Response) {
    if response.has_focus() {
        ui.memory_mut(|memory| {
            memory.set_focus_lock_filter(
                response.id,
                EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    ..EventFilter::default()
                },
            );
        });
    }
}

/// A focus move the keys ask of a group's focused item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Next,
    Previous,
    First,
    Last,
}

/// Reads the move pressed this frame, with no modifier held: `vertical` groups move with Up and
/// Down, horizontal ones with Left and Right, mirrored right to left (`rtl`).
pub(crate) fn step_pressed(ui: &Ui, vertical: bool, rtl: bool) -> Option<Step> {
    ui.input(|input| {
        if input.modifiers.any() {
            return None;
        }
        let (forward, back) = if vertical {
            (Key::ArrowDown, Key::ArrowUp)
        } else if rtl {
            (Key::ArrowLeft, Key::ArrowRight)
        } else {
            (Key::ArrowRight, Key::ArrowLeft)
        };
        if input.key_pressed(forward) {
            Some(Step::Next)
        } else if input.key_pressed(back) {
            Some(Step::Previous)
        } else if input.key_pressed(Key::Home) {
            Some(Step::First)
        } else if input.key_pressed(Key::End) {
            Some(Step::Last)
        } else {
            None
        }
    })
}

/// The position `step` reaches among `count` items from `from`, skipping those `usable` refuses
/// and stopping at both ends.
pub(crate) fn step_target(
    step: Step,
    from: usize,
    count: usize,
    usable: impl Fn(usize) -> bool,
) -> Option<usize> {
    match step {
        Step::Next => (from + 1..count).find(|&index| usable(index)),
        Step::Previous => (0..from).rev().find(|&index| usable(index)),
        Step::First => (0..count).find(|&index| usable(index)),
        Step::Last => (0..count).rev().find(|&index| usable(index)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-OVERFLOW-LIST-1.4: all fit together, else as many as fit from the kept end.
    #[test]
    fn resolves_how_many_fit() {
        let sizes = [40.0, 40.0, 40.0];
        assert_eq!(
            resolve_overflow_count(&sizes, 130.0, 5.0, 20.0, CollapseFrom::End),
            3
        );
        assert_eq!(
            resolve_overflow_count(&sizes, 129.0, 5.0, 20.0, CollapseFrom::End),
            2
        );
        assert_eq!(
            resolve_overflow_count(&sizes, 30.0, 5.0, 20.0, CollapseFrom::Start),
            0
        );
        let mixed = [10.0, 50.0, 50.0];
        // From the start, the last two (100 + gap) do not fit beside the indicator, one does.
        assert_eq!(
            resolve_overflow_count(&mixed, 100.0, 5.0, 20.0, CollapseFrom::Start),
            1
        );
    }

    // RC-OVERFLOW-LIST-1.5: a lower priority is hidden first; the minimum is always kept.
    #[test]
    fn keeps_by_priority_then_minimum() {
        let sizes = [40.0; 5];
        let priorities = [1, 0, 0, 0, 1];
        let kept = kept_items(
            &sizes,
            &priorities,
            140.0,
            0.0,
            20.0,
            CollapseFrom::Start,
            0,
        );
        assert_eq!(kept, vec![0, 3, 4]);
        let narrow = kept_items(&sizes, &priorities, 10.0, 0.0, 20.0, CollapseFrom::Start, 2);
        assert_eq!(narrow, vec![0, 4]);
    }
}
