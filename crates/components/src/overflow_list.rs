//! Overflow list: one row of items that keeps as many as fit (`specs/OVERFLOW-LIST.md`).

use std::hash::Hash;

use egui::{Align, Id, IdSalt, Layout, Rect, Response, Sense, Ui, UiBuilder, vec2};
use rusty_theme::Size;

use crate::{
    Button, DropdownMenu, Glyph, Menu, MenuItem, Variant,
    common::{memory, setters},
    fit::{TOLERANCE, Widths, kept_items},
};

/// The end of a row that items leave from when they do not fit (`data-collapse-from`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CollapseFrom {
    /// Keeps the first items and puts the indicator after them. The default.
    #[default]
    End,
    /// Keeps the last items and puts the indicator before them.
    Start,
}

/// One row of items that keeps as many as fit; the rest go to an indicator at one end, such as
/// a "+N" count or a "more" menu (RC-OVERFLOW-LIST-1).
///
/// The row measures each item the first time it sees its key, then from each frame's drawing,
/// and solves again when a size changes, before the frame is shown. Hidden items are not drawn.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// use rusty_components::{Badge, OverflowList};
/// let fruit = ["Apple", "Banana", "Cherry", "Damson"];
/// OverflowList::new("fruit").show(
///     ui,
///     &fruit,
///     |fruit| *fruit,
///     |ui, fruit, _| {
///         ui.add(Badge::new(*fruit));
///     },
///     |ui, hidden| {
///         ui.add(Badge::new(format!("+{}", hidden.len())));
///     },
/// );
/// # });
/// ```
#[must_use = "show it with `.show(ui, …)`"]
pub struct OverflowList {
    id_salt: IdSalt,
    collapse_from: CollapseFrom,
    priorities: Vec<i32>,
    min_visible: usize,
    gap: f32,
    /// The row's own id, where its owner gives one instead of a salt.
    id: Option<Id>,
    /// The height of a row whose items stand against its end.
    against_end: Option<f32>,
}

/// What an overflow list drew.
#[derive(Debug)]
pub struct OverflowResponse {
    /// The row.
    pub response: Response,
    /// The positions of the items drawn, in order.
    pub visible: Vec<usize>,
    /// The positions of the items left to the indicator, in order.
    pub hidden: Vec<usize>,
}

/// The "N more items" button of a row and its menu of the `hidden` items that `entries` adds
/// (RC-OVERFLOW-LIST-1).
pub(crate) fn more_menu<R>(
    ui: &mut Ui,
    (size, enabled, tab_stop): (Size, bool, bool),
    hidden: usize,
    entries: impl FnOnce(&mut Menu<'_>) -> R,
) -> (Response, Option<R>) {
    let trigger = Button::icon(
        Glyph::EllipsisHorizontal,
        crate::strings::more_items(hidden),
    )
    .variant(Variant::Ghost)
    .size(size)
    .enabled(enabled)
    .tab_stop(tab_stop);
    DropdownMenu::from_button(trigger)
        .size(if size == Size::Xs { Size::Sm } else { size })
        .show(ui, entries)
}

/// The entry of a hidden item in a [`more_menu`].
pub(crate) fn more_entry(
    label: &str,
    glyph: Option<Glyph>,
    enabled: bool,
    selected: Option<bool>,
) -> MenuItem {
    let mut entry = MenuItem::new(label).enabled(enabled);
    if let Some(glyph) = glyph {
        entry = entry.glyph(glyph);
    }
    if let Some(selected) = selected {
        entry = entry.checked(selected);
    }
    entry
}

impl OverflowList {
    /// A row identified by `id_salt` among its siblings.
    pub fn new(id_salt: impl Hash + std::fmt::Debug) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            collapse_from: CollapseFrom::End,
            priorities: Vec::new(),
            min_visible: 0,
            // .ui-overflow-list { gap: 6px }
            gap: 6.0,
            id: None,
            against_end: None,
        }
    }

    /// The row `id` of another widget, `height` tall, with its items against its end.
    pub(crate) fn against_end(id: Id, height: f32) -> Self {
        Self {
            id: Some(id),
            against_end: Some(height),
            ..Self::new("against-end")
        }
    }

    setters! {
        /// The end hidden items leave from (RC-OVERFLOW-LIST-1.2).
        collapse_from(collapse_from: CollapseFrom) = collapse_from;
        /// Each item's priority, by position: a lower priority is hidden first, and items of the
        /// same priority leave from the collapsing end (RC-OVERFLOW-LIST-1.5). Missing ones are 0.
        priorities(priorities: impl Into<Vec<i32>>) = priorities.into();
        /// Keeps this many items, the first in keep order, however little room there is.
        min_visible(min_visible: usize) = min_visible;
    }

    /// The gap between items, and between the last kept item and the indicator.
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = crate::layout::length_or(gap, self.gap);
        self
    }

    /// How wide the row is with every item, for an owner that shares its room with it. Measures the
    /// items not seen before.
    pub(crate) fn natural_width<T, K: Hash + std::fmt::Debug>(
        &self,
        ui: &mut Ui,
        items: &[T],
        key: impl Fn(&T) -> K,
        item: &mut dyn FnMut(&mut Ui, &T, usize),
    ) -> f32 {
        let id = self.row_id(ui);
        let keys: Vec<Id> = items.iter().map(|entry| id.with(key(entry))).collect();
        let mut widths = Widths::load(ui.ctx(), id);
        if measure_new(ui, &mut widths, &keys, &mut by_place(items, item)) {
            widths.clone().store(ui.ctx(), id);
        }
        let all: f32 = keys.iter().filter_map(|&key| widths.get(key)).sum();
        all + self.gap * keys.len().saturating_sub(1) as f32
    }

    fn row_id(&self, ui: &Ui) -> Id {
        self.id
            .unwrap_or_else(|| ui.make_persistent_id(self.id_salt))
    }

    /// Draws the items that fit through `item(ui, item, position)`, keyed by `key`, and
    /// `overflow(ui, hidden)` for the rest while any are hidden.
    pub fn show<T, K: Hash + std::fmt::Debug>(
        self,
        ui: &mut Ui,
        items: &[T],
        key: impl Fn(&T) -> K,
        mut item: impl FnMut(&mut Ui, &T, usize),
        overflow: impl FnOnce(&mut Ui, &[&T]),
    ) -> OverflowResponse {
        let keys = |id: Id| items.iter().map(|entry| id.with(key(entry))).collect();
        let mut overflow = Some(overflow);
        self.show_dyn(
            ui,
            &keys,
            &mut by_place(items, &mut item),
            &mut |ui, hidden| {
                let hidden: Vec<&T> = hidden.iter().filter_map(|&at| items.get(at)).collect();
                if let Some(overflow) = overflow.take() {
                    overflow(ui, &hidden);
                }
            },
        )
    }

    /// [`Self::show`] over the items' places, compiled once.
    fn show_dyn(
        self,
        ui: &mut Ui,
        keys: &dyn Fn(Id) -> Vec<Id>,
        item: &mut dyn FnMut(&mut Ui, usize),
        overflow: &mut dyn FnMut(&mut Ui, &[usize]),
    ) -> OverflowResponse {
        crate::common::upright(ui, |ui| self.show_upright(ui, keys, item, overflow))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(
        self,
        ui: &mut Ui,
        keys: &dyn Fn(Id) -> Vec<Id>,
        item: &mut dyn FnMut(&mut Ui, usize),
        overflow: &mut dyn FnMut(&mut Ui, &[usize]),
    ) -> OverflowResponse {
        let id = self.row_id(ui);
        let keys = keys(id);
        let indicator_key = id.with("indicator");
        let mut widths = Widths::load(ui.ctx(), id);
        let available = ui.available_width();
        measure_new(ui, &mut widths, &keys, item);
        let sizes: Vec<f32> = keys
            .iter()
            .map(|key| widths.get(*key).unwrap_or(0.0))
            .collect();
        let same_room = widths.solve(available, self.gap, &sizes);
        let indicator = widths.get(indicator_key).unwrap_or(0.0);
        let visible = kept_items(
            &sizes,
            &self.priorities,
            available,
            self.gap,
            indicator,
            self.collapse_from,
            self.min_visible,
        );
        let hidden: Vec<usize> = (0..keys.len())
            .filter(|index| !visible.contains(index))
            .collect();
        let layout = Layout::left_to_right(Align::Center);
        let mut remeasure = false;
        // The parts drawn, by key, with their places.
        let mut parts: Vec<(Id, Rect)> = Vec::with_capacity(visible.len() + 1);
        // The list asks for the height its parts take: in a row that centres them, a lower block
        // would start at the row's middle and hang down from there.
        let height = self.against_end.unwrap_or_else(|| {
            let parts = keys.iter().chain(std::iter::once(&indicator_key));
            parts
                .filter_map(|key| widths.get(height_key(*key)))
                .fold(0.0, f32::max)
        });
        let inner = ui.allocate_ui_with_layout(vec2(available, height), layout, |ui| {
            ui.spacing_mut().item_spacing.x = self.gap;
            if self.against_end.is_some() {
                let parts = visible.len() + usize::from(!hidden.is_empty());
                let kept: f32 = visible.iter().filter_map(|&index| sizes.get(index)).sum();
                let indicator = if hidden.is_empty() { 0.0 } else { indicator };
                let gaps = self.gap * parts.saturating_sub(1) as f32;
                ui.add_space(available - kept - indicator - gaps);
            }
            let mut draw_indicator = |ui: &mut Ui, widths: &mut Widths, parts: &mut Vec<_>| {
                if hidden.is_empty() {
                    return false;
                }
                let drawn = ui
                    .scope_builder(crate::common::keyed(ui, indicator_key), |ui| {
                        in_row(ui, height, |ui| overflow(ui, &hidden))
                    })
                    .inner;
                parts.push((indicator_key, drawn.rect));
                // An indicator may be wider for fewer hidden items: while nothing else
                // changed its width only grows, so the row comes to rest.
                let kept = if same_room { indicator } else { 0.0 };
                let taller = self.against_end.is_none()
                    && drawn.rect.height() > height + TOLERANCE
                    && widths.record(height_key(indicator_key), drawn.rect.height());
                widths.record(indicator_key, drawn.rect.width().max(kept)) || taller
            };
            if self.collapse_from == CollapseFrom::Start {
                remeasure |= draw_indicator(ui, &mut widths, &mut parts);
            }
            for &index in &visible {
                let Some(&key) = keys.get(index) else {
                    continue;
                };
                // A scope of its own: what an item holds (focus, an open menu) stays with it while
                // items before it come and go.
                let drawn = ui
                    .scope_builder(crate::common::keyed(ui, key), |ui| {
                        in_row(ui, height, |ui| item(ui, index))
                    })
                    .inner;
                parts.push((key, drawn.rect));
                remeasure |= widths.record(key, drawn.rect.width());
                if self.against_end.is_none() && drawn.rect.height() > height + TOLERANCE {
                    remeasure |= widths.record(height_key(key), drawn.rect.height());
                }
            }
            if self.collapse_from == CollapseFrom::End {
                remeasure |= draw_indicator(ui, &mut widths, &mut parts);
            }
        });
        remeasure |= self.against_end.is_none()
            && measure_tallest(ui, &mut widths, item, (&keys, &visible), height);
        hand_on_focus(ui, id, inner.response.rect, (&keys, indicator_key), &parts);
        let mut known: Vec<Id> = keys
            .iter()
            .flat_map(|&key| [key, height_key(key), natural_key(key)])
            .collect();
        known.extend([indicator_key, height_key(indicator_key)]);
        widths.retain(&known);
        widths.store(ui.ctx(), id);
        if remeasure {
            // A size changed since the row solved: solve again before this frame is shown.
            ui.ctx().request_discard("overflow list measured new sizes");
        }
        OverflowResponse {
            response: inner.response,
            visible,
            hidden,
        }
    }
}

/// `item` of an item asked by its place.
fn by_place<T>(
    items: &[T],
    item: &mut dyn FnMut(&mut Ui, &T, usize),
) -> impl FnMut(&mut Ui, usize) {
    move |ui, at| {
        if let Some(entry) = items.get(at) {
            item(ui, entry, at);
        }
    }
}

/// Where the height of the part `key` is kept beside its width.
fn height_key(key: Id) -> Id {
    key.with("height")
}

/// Where the height the item `key` last measured off screen is kept.
fn natural_key(key: Id) -> Id {
    key.with("natural-height")
}

/// Measures the tallest of the `visible` items off screen again, which the row it is drawn in
/// stretches to its own height, and says whether it got lower (RC-OVERFLOW-LIST-1.3).
fn measure_tallest(
    ui: &mut Ui,
    widths: &mut Widths,
    item: &mut dyn FnMut(&mut Ui, usize),
    (keys, visible): (&[Id], &[usize]),
    height: f32,
) -> bool {
    let tallest = visible.iter().find_map(|&index| {
        let &key = keys.get(index)?;
        let known = widths.get(height_key(key))?;
        (known >= height - TOLERANCE).then_some((key, index, known))
    });
    let Some((key, index, known)) = tallest else {
        return false;
    };
    let natural = measure(ui, key, |ui| item(ui, index)).y;
    // An item that is drawn taller than it measures keeps its height while it measures the same.
    widths.record(natural_key(key), natural)
        && natural < known - TOLERANCE
        && widths.record(height_key(key), natural)
}

/// Which part of the row held the focus last frame, and which were drawn.
#[derive(Clone)]
struct HeldPart {
    part: Id,
    drawn: Vec<Id>,
}

/// Hands the focus of an item that left the row to the next item, else the indicator, else the
/// item before it; that of an indicator that left to the first item that took its place
/// (RC-OVERFLOW-LIST-1.8). `row` is the row `id` and `keys` its items and indicator, of which
/// `parts` were drawn.
fn hand_on_focus(ui: &Ui, id: Id, row: Rect, keys: (&[Id], Id), parts: &[(Id, Rect)]) {
    let (items, indicator) = keys;
    let slot = id.with("held-part");
    let heir = memory::load::<HeldPart>(ui.ctx(), slot).and_then(|held| {
        let first = |key: Id| {
            let (_, rect) = parts.iter().find(|(part, _)| *part == key)?;
            crate::focus::first_in(ui, *rect)
        };
        if held.part == indicator {
            let mut new = items.iter().filter(|key| !held.drawn.contains(key));
            return new.find_map(|key| first(*key));
        }
        // An item the caller took out stood where the row last drew it.
        let order = if items.contains(&held.part) {
            items
        } else {
            &held.drawn
        };
        let at = order.iter().position(|key| *key == held.part)?;
        let mut after = order.iter().skip(at + 1);
        let mut before = order.iter().take(at).rev();
        after
            .find_map(|key| first(*key))
            .or_else(|| first(indicator))
            .or_else(|| before.find_map(|key| first(*key)))
    });
    crate::focus::recover(ui, id, row, heir);
    crate::focus::watch_area(ui, row, id);
    if let Some(focused) = ui.memory(egui::Memory::focused)
        && let Some(place) = ui.ctx().read_response(focused).map(|at| at.rect.center())
        && let Some((part, _)) = parts.iter().find(|(_, rect)| rect.contains(place))
    {
        let drawn = parts.iter().map(|(key, _)| *key).collect();
        memory::store(ui.ctx(), slot, HeldPart { part: *part, drawn });
    }
}

/// Draws a part of the row in a row of its own, `height` tall.
fn in_row(ui: &mut Ui, height: f32, content: impl FnOnce(&mut Ui)) -> Response {
    let size = vec2(ui.available_width(), height);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), content)
        .response
}

/// Measures the items seen for the first time off screen, at their natural size, and says whether
/// there were any.
fn measure_new(
    ui: &mut Ui,
    widths: &mut Widths,
    keys: &[Id],
    item: &mut dyn FnMut(&mut Ui, usize),
) -> bool {
    let mut measured = false;
    for (index, &key) in keys.iter().enumerate() {
        if widths.get(key).is_none() {
            let size = measure(ui, key, |ui| item(ui, index));
            measured |= widths.record(key, size.x);
            widths.record(height_key(key), size.y);
            widths.record(natural_key(key), size.y);
        }
    }
    measured
}

/// The natural size of what `content` draws, laid out in an invisible sizing pass that takes
/// no room in `ui`.
fn measure(ui: &mut Ui, key: Id, content: impl FnOnce(&mut Ui)) -> egui::Vec2 {
    /// The room an item is measured in: wider than any window, and finite, as every room a widget
    /// is given (RC-LAYOUT-1.5).
    const ROOM: f32 = 10_000.0;
    let mut child = ui.new_child(
        UiBuilder::new()
            .id_salt(key.with("measure"))
            .max_rect(egui::Rect::from_min_size(
                ui.cursor().min,
                egui::Vec2::splat(ROOM),
            ))
            .layout(Layout::left_to_right(Align::Center))
            .sense(Sense::hover())
            .invisible()
            .sizing_pass(),
    );
    // A row as low as its content, whose own controls keep their least height.
    let least = std::mem::take(&mut child.spacing_mut().interact_size.y);
    let row = child.horizontal(|ui| {
        ui.spacing_mut().interact_size.y = least;
        content(ui);
    });
    row.response.rect.size()
}
