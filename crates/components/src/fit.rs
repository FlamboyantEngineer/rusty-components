//! What the navigation widgets share: which items of a row fit (`OverflowList`'s rule, its
//! priorities and measured widths), one-line labels cut with an ellipsis, roving focus with its
//! steps along a row and across a grid, and typeahead.

use std::{collections::HashMap, sync::Arc};

use egui::{
    Context, Event, EventFilter, FontId, Galley, IMEPurpose, Id, ImeEvent, Key, Rect, Response, Ui,
    text::{LayoutJob, TextFormat, TextWrapping},
};

use crate::common::memory;
use crate::overflow_list::CollapseFrom;
use crate::text_match::fold_base;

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
    let priority = |index: usize| priorities.get(index).copied().unwrap_or(0);
    crate::common::sort::positions(count, &mut |left, right| {
        priority(right)
            .cmp(&priority(left))
            .then(match collapse_from {
                CollapseFrom::End => left.cmp(&right),
                CollapseFrom::Start => right.cmp(&left),
            })
    })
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
    let ordered: Vec<f32> = order
        .iter()
        .filter_map(|&index| sizes.get(index).copied())
        .collect();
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
    /// The room, the gap and the items' widths the row was last solved with.
    solved: (f32, f32, Vec<f32>),
}

impl Widths {
    pub(crate) fn load(ctx: &Context, id: Id) -> Self {
        memory::load::<Self>(ctx, id).unwrap_or_default()
    }

    pub(crate) fn store(self, ctx: &Context, id: Id) {
        memory::store(ctx, id, self);
    }

    pub(crate) fn get(&self, key: Id) -> Option<f32> {
        self.by_key.get(&key).copied()
    }

    /// Notes what the row is solved with, and says whether it was solved with the same before.
    pub(crate) fn solve(&mut self, available: f32, gap: f32, sizes: &[f32]) -> bool {
        let near = |a: f32, b: f32| (a - b).abs() <= TOLERANCE;
        let (room, space, before) = &self.solved;
        let same = near(*room, available)
            && near(*space, gap)
            && before.len() == sizes.len()
            && before.iter().zip(sizes).all(|(a, b)| near(*a, *b));
        if !same {
            self.solved = (available, gap, sizes.to_vec());
        }
        same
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
    let job = LayoutJob::single_section(text.to_owned(), TextFormat::simple(font, color));
    let galley = one_line_job(ui, job, max_width);
    let cut = galley.elided;
    (galley, cut)
}

/// `job` on one line, cut with an ellipsis to `max_width`.
pub(crate) fn one_line_job(ui: &Ui, mut job: LayoutJob, max_width: f32) -> Arc<Galley> {
    job.wrap = TextWrapping {
        max_width: max_width.max(0.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    ui.fonts_mut(|fonts| fonts.layout_job(job))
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
    hold_arrows_along(ui, id, Arrows::Both);
}

/// [`hold_arrows_of`] for the arrows of one axis only. A bar the widget stands in keeps Left and
/// Right where the widget has no use for them.
pub(crate) fn hold_arrows_along(ui: &Ui, id: Id, arrows: Arrows) {
    let (horizontal_arrows, vertical_arrows) = match arrows {
        Arrows::Horizontal => (true, false),
        Arrows::Vertical => (false, true),
        Arrows::Both | Arrows::Rising => (true, true),
    };
    if horizontal_arrows {
        crate::common::rove::keep_arrows(ui.ctx(), id);
    }
    ui.memory_mut(|memory| {
        memory.set_focus_lock_filter(
            id,
            EventFilter {
                horizontal_arrows,
                vertical_arrows,
                ..EventFilter::default()
            },
        );
    });
}

/// [`hold_arrows_of`] for the focused row `id` of a selection that Escape clears (`clears`): egui
/// would drop focus on it.
pub(crate) fn hold_row_keys(ui: &Ui, id: Id, clears: bool) {
    hold_arrows_of(ui, id);
    if clears {
        let filter = EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            escape: true,
            ..EventFilter::default()
        };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
    }
}

/// Asks for the on-screen keyboard and the input method at `rect`, for a focused control that reads
/// typing itself: a phone opens its keyboard only while a control asks.
pub(crate) fn ask_for_keyboard(ui: &Ui, rect: Rect, purpose: IMEPurpose) {
    let rect = crate::common::layer::on_screen(ui.ctx(), ui.layer_id(), rect);
    ui.output_mut(|output| {
        output.ime = Some(egui::output::IMEOutput {
            purpose,
            rect,
            cursor_rect: rect,
            should_interrupt_composition: false,
        });
    });
}

/// The most characters one input method event deletes in a control of a few characters.
const MAX_DELETED: usize = 64;

/// This frame's events for such a control, as [`as_typed`] reads them.
pub(crate) fn typed_events(ui: &Ui) -> Vec<Event> {
    ui.input(|input| as_typed(&input.events))
}

/// `events` with text the input method commits as typed text, and its deletions before the caret as
/// Backspace presses, which is how a phone's keyboard may send them.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's input events: this reads only the ones it names, and egui adds more"
)]
pub(crate) fn as_typed(events: &[Event]) -> Vec<Event> {
    let backspace = Event::Key {
        key: Key::Backspace,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let mut typed = Vec::new();
    for event in events {
        match event {
            Event::Ime(ImeEvent::Commit(text)) => typed.push(Event::Text(text.clone())),
            Event::Ime(ImeEvent::DeleteSurrounding { before_chars, .. }) => {
                let count = (*before_chars).min(MAX_DELETED);
                typed.extend(std::iter::repeat_n(backspace.clone(), count));
            }
            _ => typed.push(event.clone()),
        }
    }
    typed
}

/// The item of `order` nearest to place `at` that `stays`: from `at` on first, then before it.
pub(crate) fn nearest<T>(order: &[T], at: usize, stays: impl Fn(&T) -> bool) -> Option<&T> {
    let (before, after) = order.split_at_checked(at).unwrap_or((order, &[]));
    let stays = |item: &&T| stays(item);
    after
        .iter()
        .find(stays)
        .or_else(|| before.iter().rev().find(stays))
}

/// Where focus goes when the item `lost` left the group: the nearest usable item of `keys` to its
/// place in `before`, looking after it first, then before it, else the first usable item.
pub(crate) fn nearest_remaining<K: PartialEq>(
    before: &[K],
    lost: &K,
    keys: &[K],
    usable: impl Fn(usize) -> bool,
) -> Option<usize> {
    let place = |key: &K| keys.iter().position(|candidate| candidate == key);
    nearest_remaining_by(before, lost, keys.len(), place, usable)
}

/// [`nearest_remaining`] among `count` items found by `place`, for a long group that indexes them.
pub(crate) fn nearest_remaining_by<K: PartialEq>(
    before: &[K],
    lost: &K,
    count: usize,
    place: impl Fn(&K) -> Option<usize>,
    usable: impl Fn(usize) -> bool,
) -> Option<usize> {
    let first = || (0..count).find(|&index| usable(index));
    let Some(position) = before.iter().position(|key| key == lost) else {
        return first();
    };
    let usable_key = |key: &K| place(key).filter(|&index| usable(index));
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

/// The item of a group that holds the focus, and the order the items stood in, so that the focus
/// goes on to the nearest one left when the application removes it (RC-FOCUS-1.5).
#[derive(Clone, Debug, Default)]
pub(crate) struct Seat {
    order: Vec<String>,
    held: Option<(String, Id)>,
}

impl Seat {
    /// The item of `items` that takes the focus of the one that left them or is no longer
    /// `usable`; none when the reader moved the focus elsewhere. Ask before the items are drawn.
    pub(crate) fn heir<T>(
        &self,
        ui: &Ui,
        items: &[T],
        key: impl Fn(&T) -> &str,
        usable: impl Fn(usize) -> bool,
    ) -> Option<usize> {
        let (held, id) = self.held.as_ref()?;
        let place = items.iter().position(|item| key(item) == held);
        if place.is_some_and(&usable) || !crate::common::focus_is_free(ui, *id) {
            return None;
        }
        self.nearest(held, items, key, usable)
    }

    /// Whether the item that held the focus left `items` with it, for a group that has a place
    /// for the focus when it empties; [`Self::next`] is the item to go on to.
    pub(crate) fn lost<T>(&self, ui: &Ui, items: &[T], key: impl Fn(&T) -> &str) -> bool {
        self.held.as_ref().is_some_and(|(held, id)| {
            !items.iter().any(|item| key(item) == held) && crate::common::focus_is_free(ui, *id)
        })
    }

    /// The item nearest to where the one that held the focus stood; none once all left.
    pub(crate) fn next<T>(&self, items: &[T], key: impl Fn(&T) -> &str) -> Option<usize> {
        let (held, _) = self.held.as_ref()?;
        self.nearest(held, items, key, |_| true)
    }

    /// The nearest usable item to where `held` stood.
    fn nearest<T>(
        &self,
        held: &String,
        items: &[T],
        key: impl Fn(&T) -> &str,
        usable: impl Fn(usize) -> bool,
    ) -> Option<usize> {
        let places: HashMap<&str, usize> = items.iter().map(key).zip(0..).collect();
        let place = |key: &String| places.get(key.as_str()).copied();
        nearest_remaining_by(&self.order, held, items.len(), place, usable)
    }

    /// Notes which of the `items` drawn holds the focus, by its key and widget.
    pub(crate) fn note<T>(
        &mut self,
        items: &[T],
        key: impl Fn(&T) -> &str,
        held: Option<(&str, Id)>,
    ) {
        // The order only matters while an item holds the focus.
        if held.is_some() && !self.order.iter().eq(items.iter().map(&key)) {
            self.order = items.iter().map(|item| key(item).to_owned()).collect();
        }
        self.held = held.map(|(key, id)| (key.to_owned(), id));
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

/// The arrow keys that move along a group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Arrows {
    /// Right goes on, Left back.
    Horizontal,
    /// Down goes on, Up back.
    Vertical,
    /// Right and Down go on, as in a group of radios.
    Both,
    /// Right and Up go on, as on a scale.
    Rising,
}

impl Arrows {
    /// The arrows of a group that stands upright, or lies in a row.
    pub(crate) fn upright(vertical: bool) -> Self {
        if vertical {
            Self::Vertical
        } else {
            Self::Horizontal
        }
    }
}

/// Reads the move pressed this frame, with no modifier held (RC-FOCUS-1.8): Left and Right are
/// mirrored right to left (`rtl`).
pub(crate) fn step_pressed(ui: &Ui, arrows: Arrows, rtl: bool) -> Option<Step> {
    if ui.input(|input| input.modifiers.any()) {
        return None;
    }
    step_pressed_with_modifiers(ui, arrows, rtl)
}

/// [`step_pressed`] for a list whose selection reads Shift and Ctrl or Cmd with the move; Alt
/// still belongs to others.
pub(crate) fn step_pressed_with_modifiers(ui: &Ui, arrows: Arrows, rtl: bool) -> Option<Step> {
    ui.input(|input| {
        if input.modifiers.alt {
            return None;
        }
        let along = if rtl {
            [Key::ArrowLeft, Key::ArrowRight]
        } else {
            [Key::ArrowRight, Key::ArrowLeft]
        };
        let down = [Key::ArrowDown, Key::ArrowUp];
        let pairs = match arrows {
            Arrows::Horizontal => [along; 2],
            Arrows::Vertical => [down; 2],
            Arrows::Both => [along, down],
            Arrows::Rising => [along, [Key::ArrowUp, Key::ArrowDown]],
        };
        if pairs.iter().any(|&[forward, _]| input.key_pressed(forward)) {
            Some(Step::Next)
        } else if pairs.iter().any(|&[_, back]| input.key_pressed(back)) {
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
    stride_target(step, from, 1, count, &usable)
}

/// [`step_target`] in strides of `stride` items, which in a grid with that many columns stay in the
/// column.
fn stride_target(
    step: Step,
    from: usize,
    stride: usize,
    count: usize,
    usable: &dyn Fn(usize) -> bool,
) -> Option<usize> {
    let usable = |&index: &usize| usable(index);
    match step {
        Step::Next => (from + stride..count).step_by(stride).find(usable),
        Step::Previous => (0..from)
            .rev()
            .skip(stride - 1)
            .step_by(stride)
            .find(usable),
        Step::First => (0..count).find(usable),
        Step::Last => (0..count).rev().find(usable),
    }
}

/// The cell the key pressed this frame reaches from `from` in a grid of `count` cells in rows of
/// `columns`, passing over those `usable` refuses: Left and Right go on into the row before or
/// after, Up and Down stay in the column, Home and End reach the grid's first and last cell.
pub(crate) fn grid_target(
    ui: &Ui,
    from: usize,
    columns: usize,
    count: usize,
    usable: impl Fn(usize) -> bool,
) -> Option<usize> {
    let (step, stride) = step_pressed(ui, Arrows::Horizontal, false)
        .map(|step| (step, 1))
        .or_else(|| step_pressed(ui, Arrows::Vertical, false).map(|step| (step, columns)))?;
    stride_target(step, from, stride.max(1), count, &usable)
}

/// The position Page Down (or with `down` false Page Up) reaches among `count` items from `from`:
/// `page` items on, stopping at the end, or the usable one nearest to that on the way, else past it.
pub(crate) fn page_target(
    down: bool,
    from: usize,
    page: usize,
    count: usize,
    usable: impl Fn(usize) -> bool,
) -> Option<usize> {
    if down {
        let to = (from + page).min(count.saturating_sub(1));
        let mut on_the_way = (from + 1..=to).rev();
        on_the_way
            .find(|&index| usable(index))
            .or_else(|| (to..count).find(|&index| usable(index)))
            .filter(|&index| index > from)
    } else {
        let to = from.saturating_sub(page);
        (to..from)
            .find(|&index| usable(index))
            .or_else(|| (0..to).rev().find(|&index| usable(index)))
    }
}

/// How long typed letters keep adding to one typeahead search: React Aria's one second, which
/// most of ui-components' collections use (the outline pauses half a second).
pub(crate) const TYPEAHEAD_PAUSE: f64 = 1.0;

/// Typeahead over a collection (RC-LIST-ROW-3, RC-TREE-3): typed letters move focus to the next
/// item whose label starts with them; letters typed within the pause add to one search. Keep it in
/// the collection's memory.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Typeahead {
    typed: String,
    typed_at: f64,
}

impl Typeahead {
    /// Takes the Space key away from the collection's items while a search runs: it is a letter
    /// of the search then, and [`Typeahead::step`] reads its text. Call it before the items read
    /// their keys, on a pass where one of them has focus.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "an egui enum: only the named variants act here, and egui adds more"
    )]
    pub(crate) fn hold_space(&self, ui: &Ui, pause: f64) {
        ui.input_mut(|input| {
            let mut running = !self.typed.is_empty() && input.time - self.typed_at <= pause;
            input.events.retain(|event| match event {
                egui::Event::Text(text) => {
                    running |= !text.trim().is_empty();
                    true
                }
                egui::Event::Key {
                    key: Key::Space,
                    pressed: true,
                    modifiers,
                    ..
                } => !running || modifiers.command || modifiers.alt,
                _ => true,
            });
        });
    }

    /// Reads this pass's typed text (none while Command or Alt is held) and returns the item to
    /// focus, if one matches: searching from the item after `from` for a new single letter, from
    /// `from` itself while the search grows, wrapping round the `count` items. `label` gives an
    /// item's label, `None` for an item that cannot take focus.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "an egui enum: only the named variants act here, and egui adds more"
    )]
    pub(crate) fn step<'a>(
        &mut self,
        ui: &Ui,
        pause: f64,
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
        self.search(&typed, now, pause, from, count, &label)
    }

    /// [`Typeahead::step`] for text typed at `now`.
    fn search<'a>(
        &mut self,
        typed: &str,
        now: f64,
        pause: f64,
        from: usize,
        count: usize,
        label: &dyn Fn(usize) -> Option<&'a str>,
    ) -> Option<usize> {
        if typed.is_empty() || count == 0 {
            return None;
        }
        if now - self.typed_at > pause {
            self.typed.clear();
        }
        self.typed_at = now;
        let mut found = None;
        for letter in typed.chars() {
            // A space starts no search: it is the item's own key then.
            if self.typed.is_empty() && letter.is_whitespace() {
                continue;
            }
            self.typed.push(letter);
            let needle = fold_base(&self.typed);
            // An accent or an emoji's selector alone is no letter: every label starts with none.
            if needle.is_empty() {
                self.typed.clear();
                continue;
            }
            let from = found.unwrap_or(from);
            let start = from + usize::from(self.typed.chars().count() == 1);
            let next = (0..count)
                .map(|offset| (start + offset) % count)
                .find(|&index| {
                    label(index).is_some_and(|label| fold_base(label).starts_with(&needle))
                });
            // A miss ends the search, so the next letter starts a new one.
            if next.is_none() {
                self.typed.clear();
            }
            found = next.or(found);
        }
        found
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

    // RC-CARD-5.1: across a grid a step passes over what cannot be used and stays in its column, also
    // above a short last row.
    #[test]
    fn strides_stay_in_the_column() {
        let usable = |index: usize| index != 4;
        let to = |step, from, stride| stride_target(step, from, stride, 8, &usable);
        assert_eq!(to(Step::Next, 3, 1), Some(5));
        assert_eq!(to(Step::Next, 1, 3), Some(7), "past the cell below");
        assert_eq!(to(Step::Previous, 7, 3), Some(1));
        assert_eq!(to(Step::Next, 5, 3), None, "nothing below in the column");
        assert_eq!(to(Step::Previous, 2, 3), None);
        assert_eq!(to(Step::Last, 0, 3), Some(7));
    }

    // RC-LIST-ROW-1.2: the nearest usable item, after its place first, then before it.
    #[test]
    fn focus_settles_on_the_nearest_remaining_item() {
        let keys = ["a", "b", "c", "d"];
        assert_eq!(
            nearest_remaining(&keys, &"b", &["a", "c"], |_| true),
            Some(1)
        );
        assert_eq!(
            nearest_remaining(&keys, &"c", &["a", "b"], |_| true),
            Some(1)
        );
        assert_eq!(
            nearest_remaining(&keys, &"c", &keys, |index| index != 2),
            Some(3)
        );
        assert_eq!(
            nearest_remaining(&keys, &"x", &["a", "d"], |index| index == 1),
            Some(1),
            "the first usable one for an item with no place"
        );
    }

    // RC-LIST-ROW-3.2: a letter moves to the next match, wrapping; letters within the pause add to
    // one search that may stay on the current item; after the pause a new search starts.
    #[test]
    fn typeahead_searches_forward_and_grows() {
        let labels = ["Apple", "Banana", "Blueberry", "avocado", "Cherry"];
        let label = |index: usize| labels.get(index).copied();
        let mut typeahead = Typeahead::default();
        assert_eq!(typeahead.search("b", 0.0, 1.0, 0, 5, &label), Some(1));
        assert_eq!(typeahead.search("l", 0.5, 1.0, 1, 5, &label), Some(2));
        assert_eq!(typeahead.search("a", 3.0, 1.0, 0, 5, &label), Some(3));
        assert_eq!(typeahead.search("a", 5.0, 1.0, 3, 5, &label), Some(0));
        // A disabled item is skipped.
        let some = |index: usize| (index != 1).then(|| labels[index]);
        let mut fresh = Typeahead::default();
        assert_eq!(fresh.search("b", 0.0, 1.0, 0, 5, &some), Some(2));
        assert_eq!(fresh.search("z", 9.0, 1.0, 0, 5, &some), None);
    }

    // RC-LIST-ROW-3.2: an accent or an emoji's selector after a miss is no letter to search for.
    #[test]
    fn typeahead_searches_for_no_mark_alone() {
        let labels = ["Alps", "Évora", "Trip", "Views"];
        let label = |index: usize| labels.get(index).copied();
        for typed in ["❤\u{fe0f}", "\u{301}"] {
            let mut typeahead = Typeahead::default();
            assert_eq!(typeahead.search(typed, 0.0, 1.0, 2, 4, &label), None);
        }
        let mut typeahead = Typeahead::default();
        assert_eq!(typeahead.search("e", 0.0, 1.0, 2, 4, &label), Some(1));
    }
}
