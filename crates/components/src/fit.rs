//! What the navigation widgets share: which items of a row fit (`OverflowList`'s rule, its
//! priorities and measured widths), one-line labels cut with an ellipsis, roving focus with its
//! steps along a row and across a grid, and typeahead.

use std::{collections::HashMap, sync::Arc};

use egui::{
    Context, EventFilter, FontId, Galley, Id, Key, Modifiers, Response, Sense, Ui,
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
        hold_arrows_of(ui, response.id);
    }
}

/// [`hold_arrows`] for the focused widget `id`, where the caller has no `Response`.
pub(crate) fn hold_arrows_of(ui: &Ui, id: Id) {
    ui.memory_mut(|memory| {
        memory.set_focus_lock_filter(
            id,
            EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..EventFilter::default()
            },
        );
    });
}

/// How an item of a roving group senses: the tab stop takes focus, the others only clicks (the
/// keys reach them through the group), a disabled item only the pointer's hover.
#[allow(dead_code, reason = "shared helper the size review's area fixes adopt")]
pub(crate) fn roving_sense(enabled: bool, is_stop: bool) -> Sense {
    match (enabled, is_stop) {
        (false, _) => Sense::hover(),
        (true, true) => Sense::click(),
        (true, false) => Sense::CLICK,
    }
}

/// Roving focus over a group of keyed items (RC-FOCUS-1): one tab stop, the item the user last
/// focused or pressed, and the item focused now. Keep it in the group's memory.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code, reason = "shared helper the size review's area fixes adopt")]
pub(crate) struct Roving<K> {
    /// The item that takes Tab into the group.
    pub(crate) stop: Option<K>,
    /// The item that had focus at the end of the last pass.
    pub(crate) focused: Option<K>,
}

impl<K> Default for Roving<K> {
    fn default() -> Self {
        Self {
            stop: None,
            focused: None,
        }
    }
}

#[allow(dead_code, reason = "shared helper the size review's area fixes adopt")]
impl<K: Clone + PartialEq> Roving<K> {
    /// Whether `key` is the tab stop.
    pub(crate) fn is_stop(&self, key: &K) -> bool {
        self.stop.as_ref() == Some(key)
    }

    /// Keeps the stop on a usable item of `keys`: the remembered one while it is there and
    /// usable, else the one nearest to where it was in `before` (the order last pass), else the
    /// first usable. Returns the stop's position.
    pub(crate) fn settle(
        &mut self,
        before: &[K],
        keys: &[K],
        usable: impl Fn(usize) -> bool,
    ) -> Option<usize> {
        let here = self
            .stop
            .as_ref()
            .and_then(|stop| keys.iter().position(|key| key == stop))
            .filter(|&index| usable(index));
        let index = here.or_else(|| match &self.stop {
            Some(stop) => nearest_remaining(before, stop, keys, &usable),
            None => (0..keys.len()).find(|&index| usable(index)),
        });
        self.stop = index.map(|index| keys[index].clone());
        index
    }

    /// Follows one item after it was drawn: a press or an assistive technology's focus request
    /// on a usable item that is not the stop makes it the stop and focuses it; the focused item
    /// keeps the arrow keys for the group and becomes the stop. Says whether it has focus.
    pub(crate) fn track(&mut self, ui: &Ui, response: &Response, key: &K, enabled: bool) -> bool {
        let asked = ui.input(|input| {
            input.has_accesskit_action_request(response.id, egui::accesskit::Action::Focus)
        });
        if enabled && !self.is_stop(key) && (asked || response.clicked()) {
            self.focus(ui, key.clone(), response.id);
        }
        let focused = response.has_focus();
        if focused {
            hold_arrows(ui, response);
            self.stop = Some(key.clone());
            self.focused = Some(key.clone());
        }
        focused
    }

    /// Moves focus to the item `key`, whose widget is `id`, and makes it the stop.
    pub(crate) fn focus(&mut self, ui: &Ui, key: K, id: Id) {
        ui.memory_mut(|memory| memory.request_focus(id));
        self.stop = Some(key.clone());
        self.focused = Some(key);
        ui.ctx().request_repaint();
    }
}

/// Where focus goes when the item `lost` left the group: the nearest usable item of `keys` to its
/// place in `before`, looking after it first, then before it, else the first usable item.
#[allow(dead_code, reason = "shared helper the size review's area fixes adopt")]
pub(crate) fn nearest_remaining<K: PartialEq>(
    before: &[K],
    lost: &K,
    keys: &[K],
    usable: impl Fn(usize) -> bool,
) -> Option<usize> {
    let first = || (0..keys.len()).find(|&index| usable(index));
    let Some(position) = before.iter().position(|key| key == lost) else {
        return first();
    };
    let usable_key = |key: &K| {
        keys.iter()
            .position(|candidate| candidate == key)
            .filter(|&index| usable(index))
    };
    for distance in 1..=before.len() {
        if let Some(index) = before.get(position + distance).and_then(usable_key) {
            return Some(index);
        }
        if let Some(index) = position
            .checked_sub(distance)
            .and_then(|at| before.get(at))
            .and_then(usable_key)
        {
            return Some(index);
        }
    }
    first()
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

/// A focus move across a grid's cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code, reason = "shared helper the size review's area fixes adopt")]
pub(crate) enum GridStep {
    Up,
    Down,
    Left,
    Right,
    /// Page Up: a page of rows up.
    PageUp,
    /// Page Down: a page of rows down.
    PageDown,
    /// Home: the row's first cell.
    RowStart,
    /// End: the row's last cell.
    RowEnd,
    /// Control or Command with Home: the first cell.
    First,
    /// Control or Command with End: the last cell.
    Last,
}

/// Takes the grid move pressed this pass: the arrows, Home and End with no modifier, Page Up and
/// Page Down when the grid pages (`page_keys`), and Control or Command with Home or End. The key
/// is consumed, so egui and the views around do not move as well.
#[allow(dead_code, reason = "shared helper the size review's area fixes adopt")]
pub(crate) fn grid_step_pressed(ui: &Ui, page_keys: bool) -> Option<GridStep> {
    ui.input_mut(|input| {
        if input.modifiers.command_only() {
            return if input.consume_key(Modifiers::COMMAND, Key::Home) {
                Some(GridStep::First)
            } else if input.consume_key(Modifiers::COMMAND, Key::End) {
                Some(GridStep::Last)
            } else {
                None
            };
        }
        if !input.modifiers.is_none() {
            return None;
        }
        [
            (Key::ArrowUp, GridStep::Up),
            (Key::ArrowDown, GridStep::Down),
            (Key::ArrowLeft, GridStep::Left),
            (Key::ArrowRight, GridStep::Right),
            (Key::PageUp, GridStep::PageUp),
            (Key::PageDown, GridStep::PageDown),
            (Key::Home, GridStep::RowStart),
            (Key::End, GridStep::RowEnd),
        ]
        .into_iter()
        .filter(|(key, _)| page_keys || !matches!(key, Key::PageUp | Key::PageDown))
        .find(|(key, _)| input.consume_key(Modifiers::NONE, *key))
        .map(|(_, step)| step)
    })
}

/// The cell `(row, column)` that `step` reaches from `at` on a grid of `rows` by `columns`
/// cells, `page` rows to a page, stopping at the edges.
#[allow(dead_code, reason = "shared helper the size review's area fixes adopt")]
pub(crate) fn grid_target(
    (row, column): (usize, usize),
    step: GridStep,
    (rows, columns): (usize, usize),
    page: usize,
) -> (usize, usize) {
    let last_row = rows.saturating_sub(1);
    let last_column = columns.saturating_sub(1);
    let page = page.max(1);
    match step {
        GridStep::Up => (row.saturating_sub(1), column),
        GridStep::Down => ((row + 1).min(last_row), column),
        GridStep::Left => (row, column.saturating_sub(1)),
        GridStep::Right => (row, (column + 1).min(last_column)),
        GridStep::PageUp => (row.saturating_sub(page), column),
        GridStep::PageDown => ((row + page).min(last_row), column),
        GridStep::RowStart => (row, 0),
        GridStep::RowEnd => (row, last_column),
        GridStep::First => (0, 0),
        GridStep::Last => (last_row, last_column),
    }
}

/// How long typed letters keep adding to one typeahead search: React Aria's one second, which
/// most of ui-components' collections use (the outline pauses half a second).
#[allow(dead_code, reason = "shared helper the size review's area fixes adopt")]
pub(crate) const TYPEAHEAD_PAUSE: f64 = 1.0;

/// Typeahead over a collection (RC-LIST-ROW-3, RC-TREE-3): typed letters move focus to the next
/// item whose label starts with them; letters typed within the pause add to one search. Keep it in
/// the collection's memory.
#[derive(Clone, Debug, Default, PartialEq)]
#[allow(dead_code, reason = "shared helper the size review's area fixes adopt")]
pub(crate) struct Typeahead {
    typed: String,
    typed_at: f64,
}

/// How typed text and labels are compared.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(dead_code, reason = "shared helper the size review's area fixes adopt")]
pub(crate) enum TypeaheadFold {
    /// Lowercase only.
    #[default]
    Lowercase,
    /// The crate's filter folding (case, accents, separators), as text matches fold.
    MatchText,
}

#[allow(dead_code, reason = "shared helper the size review's area fixes adopt")]
impl Typeahead {
    /// Reads this pass's typed text (none while Command or Alt is held) and returns the item to
    /// focus, if one matches: searching from the item after `from` for a new single letter, from
    /// `from` itself while the search grows, wrapping round the `count` items. `label` gives an
    /// item's label, `None` for an item that cannot take focus.
    pub(crate) fn step<'a>(
        &mut self,
        ui: &Ui,
        pause: f64,
        fold: TypeaheadFold,
        from: usize,
        count: usize,
        label: impl Fn(usize) -> Option<&'a str>,
    ) -> Option<usize> {
        let typed: String = ui.input(|input| {
            if input.modifiers.command || input.modifiers.alt {
                return String::new();
            }
            input
                .events
                .iter()
                .filter_map(|event| match event {
                    egui::Event::Text(text) => Some(text.as_str()),
                    _ => None,
                })
                .collect()
        });
        let now = ui.input(|input| input.time);
        self.search(&typed, now, pause, fold, from, count, &label)
    }

    /// [`Typeahead::step`] for text typed at `now`.
    #[allow(clippy::too_many_arguments)]
    fn search<'a>(
        &mut self,
        typed: &str,
        now: f64,
        pause: f64,
        fold: TypeaheadFold,
        from: usize,
        count: usize,
        label: &dyn Fn(usize) -> Option<&'a str>,
    ) -> Option<usize> {
        if typed.trim().is_empty() || count == 0 {
            return None;
        }
        if now - self.typed_at > pause {
            self.typed.clear();
        }
        self.typed.push_str(typed);
        self.typed_at = now;
        let folded = |text: &str| match fold {
            TypeaheadFold::Lowercase => text.to_lowercase(),
            TypeaheadFold::MatchText => crate::text_match::normalize_match_text(
                text,
                crate::text_match::MatchOptions::default(),
            ),
        };
        let needle = folded(&self.typed);
        let start = if self.typed.chars().count() > 1 {
            from
        } else {
            from + 1
        };
        (0..count)
            .map(|offset| (start + offset) % count)
            .find(|&index| label(index).is_some_and(|label| folded(label).starts_with(&needle)))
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

    #[test]
    fn grid_steps_stop_at_the_edges() {
        let size = (4, 3);
        assert_eq!(grid_target((0, 0), GridStep::Up, size, 2), (0, 0));
        assert_eq!(grid_target((0, 0), GridStep::Down, size, 2), (1, 0));
        assert_eq!(grid_target((3, 2), GridStep::Right, size, 2), (3, 2));
        assert_eq!(grid_target((1, 1), GridStep::PageDown, size, 2), (3, 1));
        assert_eq!(grid_target((3, 1), GridStep::PageUp, size, 10), (0, 1));
        assert_eq!(grid_target((2, 1), GridStep::RowStart, size, 2), (2, 0));
        assert_eq!(grid_target((2, 1), GridStep::RowEnd, size, 2), (2, 2));
        assert_eq!(grid_target((2, 1), GridStep::First, size, 2), (0, 0));
        assert_eq!(grid_target((0, 1), GridStep::Last, size, 2), (3, 2));
    }

    #[test]
    fn roving_stop_settles_on_a_usable_item() {
        let keys = ["a", "b", "c", "d"];
        let mut roving = Roving::<&str>::default();
        assert_eq!(roving.settle(&[], &keys, |_| true), Some(0));
        roving.stop = Some("c");
        assert_eq!(roving.settle(&keys, &keys, |index| index != 2), Some(3));
        assert_eq!(roving.stop, Some("d"));
        // The stop left: the nearest remaining item after its place, then before it.
        let after = ["a", "b"];
        assert_eq!(roving.settle(&keys, &after, |_| true), Some(1));
        assert!(roving.is_stop(&"b"));
        assert_eq!(
            nearest_remaining(&keys, &"b", &["a", "c"], |_| true),
            Some(1),
            "after its place first"
        );
        assert_eq!(
            nearest_remaining(&keys, &"x", &["a", "d"], |index| index == 1),
            Some(1)
        );
    }

    #[test]
    fn roving_sense_by_state() {
        assert_eq!(roving_sense(true, true), Sense::click());
        assert_eq!(roving_sense(true, false), Sense::CLICK);
        assert_eq!(roving_sense(false, true), Sense::hover());
    }

    // RC-LIST-ROW-3.2: a letter moves to the next match, wrapping; letters within the pause add to
    // one search that may stay on the current item; after the pause a new search starts.
    #[test]
    fn typeahead_searches_forward_and_grows() {
        let labels = ["Apple", "Banana", "Blueberry", "avocado", "Cherry"];
        let label = |index: usize| labels.get(index).copied();
        let mut typeahead = Typeahead::default();
        let fold = TypeaheadFold::Lowercase;
        assert_eq!(typeahead.search("b", 0.0, 1.0, fold, 0, 5, &label), Some(1));
        assert_eq!(typeahead.search("l", 0.5, 1.0, fold, 1, 5, &label), Some(2));
        assert_eq!(typeahead.search("a", 3.0, 1.0, fold, 0, 5, &label), Some(3));
        assert_eq!(typeahead.search("a", 5.0, 1.0, fold, 3, 5, &label), Some(0));
        // A disabled item is skipped.
        let some = |index: usize| (index != 1).then(|| labels[index]);
        let mut fresh = Typeahead::default();
        assert_eq!(fresh.search("b", 0.0, 1.0, fold, 0, 5, &some), Some(2));
        assert_eq!(fresh.search("z", 9.0, 1.0, fold, 0, 5, &some), None);
    }

    #[test]
    fn typeahead_folds_as_text_matches_do() {
        let labels = ["Zebra", "user_name"];
        let label = |index: usize| labels.get(index).copied();
        let mut typeahead = Typeahead::default();
        assert_eq!(
            typeahead.search("User n", 0.0, 0.5, TypeaheadFold::MatchText, 0, 2, &label),
            Some(1)
        );
        let mut lower = Typeahead::default();
        assert_eq!(
            lower.search("User n", 0.0, 0.5, TypeaheadFold::Lowercase, 0, 2, &label),
            None
        );
    }
}
