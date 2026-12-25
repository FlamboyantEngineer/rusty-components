//! Card grid: cards as a navigable, selectable collection (`specs/CARD.md`, RC-CARD-5).

use crate::common::{memory, setters};
use crate::fit::{Seat, TYPEAHEAD_PAUSE, Typeahead};
use std::collections::BTreeSet;

use egui::{IdSalt, Key, Rect, Response, Role, Sense, Ui, pos2, vec2};
use rusty_theme::Theme;

use crate::{
    CardSelection, SelectionMode,
    common::paint_focus_halo,
    fit::{grid_target, hold_arrows},
    list_view::AUTO_VIRTUALIZE_ROWS,
};

/// One card of a [`CardGrid`] (`CardGridItem`).
#[derive(Clone, Debug)]
pub struct CardGridItem {
    key: String,
    text_value: String,
}

impl CardGridItem {
    /// An item keyed by `key`, found by typing `text_value` (usually its title).
    pub fn new(key: impl Into<String>, text_value: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            text_value: text_value.into(),
        }
    }

    /// The item's key.
    pub fn key(&self) -> &str {
        &self.key
    }
}

/// What a card grid hands each item's content: its selection checkbox, for the card to draw
/// first in its header row.
#[derive(Clone, Debug)]
pub struct CardGridSlot {
    /// The checkbox, while the grid selects with toggles; pass it to
    /// [`crate::Card::grid_selection`].
    pub selection: Option<CardSelection>,
    /// Whether the item is selected.
    pub selected: bool,
}

/// What a card grid reported this frame.
#[derive(Debug)]
pub struct CardGridResponse {
    /// The whole grid.
    pub response: Response,
    /// The selection changed.
    pub selection_changed: bool,
    /// The key of the card opened, by Enter or a press while no card is selected
    /// (RC-CARD-5.4).
    pub action: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct GridMemory {
    stop: Option<String>,
    pending_focus: Option<String>,
    /// A card had focus last frame.
    focused: bool,
    /// Where the focus stood, to hand it on (RC-FOCUS-1.5).
    seat: Seat,
    typeahead: Typeahead,
    /// The card a focus move goes to, scrolled in until it shows.
    reveal: Option<String>,
    /// The first card of the row that holds the focused control of a card.
    held_row: Option<String>,
    /// The height taken for a row never drawn while windowed, for the number of columns it was
    /// measured with: kept as it is, so that the grid stands still while rows draw.
    estimate: Option<(usize, f32)>,
}

/// The rows of a windowed grid: which ones draw, and how high the others are taken to be.
struct Window {
    /// The estimate kept from the first pass, if any.
    kept: Option<f32>,
    /// The heights of the rows drawn this pass, added up, and their number.
    drawn: (f32, f32),
}

impl Window {
    fn estimate(&self) -> Option<f32> {
        let (sum, rows) = self.drawn;
        self.kept.or_else(|| (rows > 0.0).then(|| sum / rows))
    }

    /// The height of the row at `y`, `known` from when it drew, if it stands more than a row away
    /// from what shows of `ui`. A row of unknown height with nothing to judge it by draws.
    fn skips(&self, ui: &Ui, y: f32, known: Option<f32>, gap: f32) -> Option<f32> {
        let height = known.or_else(|| self.estimate())?;
        let near = ui.clip_rect().y_range().expand(height + gap);
        (y > near.max || y + height < near.min).then_some(height)
    }
}

/// Whether what shows of `ui` holds the card at `rect` from top to bottom, or lies within it.
fn shows(ui: &Ui, rect: Rect) -> bool {
    let view = ui.clip_rect().y_range().expand(0.5);
    let whole = view.contains(rect.min.y) && view.contains(rect.max.y);
    whole || (rect.min.y <= view.min && rect.max.y >= view.max)
}

/// Cards in a grid that the arrow keys move through in two dimensions, with selection and
/// actions (`CardGrid`, RC-CARD-5).
#[must_use = "show it with `grid.show(ui, ..)`"]
pub struct CardGrid {
    id_salt: IdSalt,
    label: String,
    selection_mode: SelectionMode,
    min_item_width: f32,
    gap: f32,
    actions: bool,
    disabled_keys: Vec<String>,
    virtualized: Option<bool>,
}

impl CardGrid {
    /// A grid keyed by `id_salt`.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            label: String::new(),
            selection_mode: SelectionMode::None,
            // minItemSize: 200 by 200 by default
            min_item_width: 200.0,
            gap: 16.0,
            actions: false,
            disabled_keys: Vec::new(),
            virtualized: None,
        }
    }

    setters! {
        /// The grid's accessible name.
        label(label: impl Into<String>) = label.into();
        /// How many cards the reader may select (RC-CARD-5.3).
        selection_mode(mode: SelectionMode) = mode;
        /// Forces drawing only the rows near the view on or off; by default past 100 cards
        /// (RC-CARD-5.5).
        virtualized(virtualized: Option<bool>) = virtualized;
    }

    /// The narrowest card; the grid fits as many columns as allow it.
    pub fn min_item_width(mut self, width: f32) -> Self {
        self.min_item_width =
            crate::layout::bound(width).map_or(self.min_item_width, |width| width.max(1.0));
        self
    }

    /// The gap between cards.
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = crate::layout::length_or(gap, self.gap);
        self
    }

    /// Reports Enter and presses as actions (RC-CARD-5.4).
    pub fn actions(mut self, actions: bool) -> Self {
        self.actions = actions;
        self
    }

    /// Cards that cannot be focused, selected or opened.
    pub fn disabled_keys(mut self, keys: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.disabled_keys = keys.into_iter().map(Into::into).collect();
        self
    }

    /// The number of columns for `width`.
    fn columns(&self, width: f32) -> usize {
        // A small positive count.
        let columns = ((width + self.gap) / (self.min_item_width + self.gap)).floor() as usize;
        columns.max(1)
    }

    /// Shows the cards of `items`; `content` draws one, usually a [`crate::Card`] given the
    /// slot's selection.
    pub fn show(
        self,
        ui: &mut Ui,
        items: &[CardGridItem],
        selection: &mut BTreeSet<String>,
        mut content: impl FnMut(&mut Ui, &CardGridItem, CardGridSlot),
    ) -> CardGridResponse {
        self.show_dyn(ui, items, selection, &mut content)
    }

    /// [`CardGrid::show`]'s body, compiled once for every caller's `content`.
    fn show_dyn(
        self,
        ui: &mut Ui,
        items: &[CardGridItem],
        selection: &mut BTreeSet<String>,
        content: &mut dyn FnMut(&mut Ui, &CardGridItem, CardGridSlot),
    ) -> CardGridResponse {
        crate::common::upright(ui, |ui| {
            self.show_dyn_upright(ui, items, selection, content)
        })
    }

    /// [`Self::show_dyn`] in a layout that runs down from the top left.
    fn show_dyn_upright(
        self,
        ui: &mut Ui,
        items: &[CardGridItem],
        selection: &mut BTreeSet<String>,
        content: &mut dyn FnMut(&mut Ui, &CardGridItem, CardGridSlot),
    ) -> CardGridResponse {
        let theme = Theme::of(ui);
        let id = ui.make_persistent_id(self.id_salt);
        let mut memory: GridMemory = memory::load(ui.ctx(), id).unwrap_or_default();
        let usable = |key: &str| !self.disabled_keys.iter().any(|disabled| disabled == key);
        let usable_at = |index: usize| items.get(index).is_some_and(|item| usable(&item.key));
        if let Some(heir) = memory.seat.heir(ui, items, |item| &item.key, usable_at)
            && let Some(item) = items.get(heir)
        {
            memory.stop = Some(item.key.clone());
            memory.pending_focus = Some(item.key.clone());
            memory.reveal = Some(item.key.clone());
            ui.ctx().request_repaint();
        }
        // The reader scrolls elsewhere.
        if ui.input(|input| input.smooth_scroll_delta.y != 0.0 || input.pointer.any_pressed()) {
            memory.reveal = None;
        }
        if memory
            .stop
            .as_ref()
            .is_none_or(|stop| !items.iter().any(|item| &item.key == stop && usable(stop)))
        {
            memory.stop = items
                .iter()
                .find(|item| usable(&item.key))
                .map(|item| item.key.clone());
        }
        if memory.focused {
            memory.typeahead.hold_space(ui, TYPEAHEAD_PAUSE);
        }
        let width = ui.available_width();
        let columns = self.columns(width);
        let cell_width = (width - self.gap * (columns as f32 - 1.0)) / columns as f32;
        let toggles = self.selection_mode != SelectionMode::None;
        let mut selection_changed = false;
        let mut action = None;
        let mut focused: Option<usize> = None;
        let top = ui.cursor().min;
        let mut y = top.y;
        let members = crate::common::access::Members::of(ui);
        let windowed = self
            .virtualized
            .unwrap_or(items.len() > AUTO_VIRTUALIZE_ROWS);
        let estimate = memory.estimate.filter(|(of, _)| windowed && *of == columns);
        let mut window = Window {
            kept: estimate.map(|(_, height)| height),
            drawn: (0.0, 0.0),
        };
        let mut held_row = None;
        for (row_index, row) in items.chunks(columns).enumerate() {
            let mut row_height: f32 = 0.0;
            let heights_key = id.with(("row height", columns, row_index));
            let known: Option<f32> = memory::load(ui.ctx(), heights_key);
            let held = |key: &Option<String>| {
                let key = key.as_ref();
                key.is_some_and(|key| row.iter().any(|item| item.key == *key))
            };
            // The tab stop, where the focus goes and the control that has it stay drawn.
            let stays = held(&memory.stop) || held(&memory.pending_focus) || held(&memory.held_row);
            if windowed
                && !stays
                && let Some(height) = window.skips(ui, y, known, self.gap)
            {
                y += height + self.gap;
                continue;
            }
            let last_height = known.or(window.kept).unwrap_or(0.0);
            for (column, item) in row.iter().enumerate() {
                let index = row_index * columns + column;
                let x = top.x + column as f32 * (cell_width + self.gap);
                let cell = Rect::from_min_size(pos2(x, y), vec2(cell_width, last_height.max(1.0)));
                let item_id = id.with(("item", &item.key));
                let enabled = usable(&item.key);
                let is_stop = enabled && memory.stop.as_deref() == Some(item.key.as_str());
                // The item senses under its card, so the card's own controls take their presses.
                let sense = match (enabled, is_stop) {
                    (false, _) => Sense::hover(),
                    (true, true) => Sense::click(),
                    (true, false) => Sense::CLICK,
                };
                let members = crate::common::access::Members::of(ui);
                let response = crate::common::press::once(ui.interact(cell, item_id, sense));
                let selected = self.selection_mode.holds(selection, &item.key);
                let text = item.text_value.clone();
                if toggles {
                    crate::common::access::info_chosen(
                        &response,
                        Role::Row,
                        enabled,
                        selected,
                        &text,
                    );
                } else {
                    crate::common::access::info_labeled(&response, Role::Row, enabled, &text);
                }
                let check_id = item_id.with("check");
                let slot = CardGridSlot {
                    selection: toggles.then_some(CardSelection {
                        id: check_id,
                        selected,
                        enabled,
                    }),
                    selected,
                };
                let mut child = ui.new_child(
                    crate::common::keyed(ui, item_id.with("content"))
                        .max_rect(Rect::from_min_size(
                            pos2(x, y),
                            vec2(cell_width, f32::INFINITY),
                        ))
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                child.set_width(cell_width);
                content(&mut child, item, slot);
                members.join_id(ui.ctx(), item_id);
                crate::common::access::place_in_set(ui.ctx(), item_id, index);
                let height = child.min_rect().height();
                row_height = row_height.max(height);
                let drawn = Rect::from_min_size(pos2(x, y), vec2(cell_width, height));
                if enabled {
                    let clicked = ui
                        .data_mut(|data| data.remove_temp::<bool>(check_id.with("clicked")))
                        .unwrap_or(false);
                    if clicked {
                        selection_changed |= self.selection_mode.toggle(selection, &item.key);
                    }
                    if response.clicked() && !keyed(ui, &response) {
                        self.press(selection, &item.key, &mut selection_changed, &mut action);
                        memory.stop = Some(item.key.clone());
                        memory.pending_focus = Some(item.key.clone());
                    }
                    let asked = ui.input(|input| {
                        input.has_accesskit_action_request(item_id, egui::accesskit::Action::Focus)
                    });
                    if asked && !is_stop {
                        memory.stop = Some(item.key.clone());
                        memory.pending_focus = Some(item.key.clone());
                        memory.reveal = Some(item.key.clone());
                        ui.ctx().request_repaint();
                    }
                    if memory.pending_focus.as_deref() == Some(item.key.as_str()) {
                        ui.memory_mut(|memory| memory.request_focus(item_id));
                        memory.pending_focus = None;
                    }
                }
                if memory.reveal.as_deref() == Some(item.key.as_str()) {
                    if shows(ui, drawn) {
                        memory.reveal = None;
                    } else {
                        ui.scroll_to_rect(drawn, None);
                    }
                }
                if response.has_focus() {
                    focused = Some(index);
                    hold_arrows(ui, &response);
                    let (enter, space) = ui.input(|input| {
                        (
                            crate::common::press::down(input, Key::Enter),
                            crate::common::press::down(input, Key::Space),
                        )
                    });
                    if enter {
                        self.press(selection, &item.key, &mut selection_changed, &mut action);
                    } else if space && toggles {
                        selection_changed |= self.selection_mode.toggle(selection, &item.key);
                    }
                    if crate::focus_visible(&response) {
                        paint_focus_halo(
                            ui.painter(),
                            drawn,
                            rusty_theme::radius(theme.tokens.radius_lg),
                            &theme,
                        );
                    }
                }
            }
            let reason = "a card grid row's height";
            crate::common::keep_size(ui, heights_key, last_height, row_height, reason);
            if known.is_none() {
                memory::store(ui.ctx(), heights_key, row_height);
            }
            window.drawn.0 += row_height;
            window.drawn.1 += 1.0;
            let place = Rect::from_min_size(pos2(top.x, y), vec2(width, row_height));
            if windowed && crate::focus::focused_in(ui, place).is_some() {
                held_row = row.first().map(|item| item.key.clone());
            }
            y += row_height + self.gap;
        }
        let used = Rect::from_min_max(top, pos2(top.x + width, (y - self.gap).max(top.y)));
        let response = ui.allocate_rect(used, Sense::hover());
        members.join(&response);
        crate::common::access::set_size(ui.ctx(), response.id, items.len());
        memory.held_row = held_row;
        memory.estimate = window.estimate().map(|height| (columns, height));
        memory.focused = focused.is_some();
        let held = focused.and_then(|index| items.get(index));
        let held = held.map(|item| (item.key.as_str(), id.with(("item", &item.key))));
        memory.seat.note(items, |item| &item.key, held);
        // Arrow keys in two dimensions, Home and End, typeahead (RC-CARD-5.1).
        if let Some(from) = focused {
            let count = items.len();
            let target = grid_target(ui, from, columns, count, usable_at);
            // Typeahead wins over a step pressed in the same pass.
            let target = memory
                .typeahead
                .step(ui, TYPEAHEAD_PAUSE, from, count, |i| {
                    items
                        .get(i)
                        .filter(|item| usable(&item.key))
                        .map(|item| &*item.text_value)
                })
                .or(target);
            if let Some(item) = target.and_then(|target| items.get(target)) {
                let key = item.key.clone();
                ui.memory_mut(|m| m.request_focus(id.with(("item", &key))));
                memory.stop = Some(key.clone());
                memory.reveal = Some(key);
                ui.ctx().request_repaint();
            }
        }
        let label = self.label.clone();
        let multiple = self.selection_mode == SelectionMode::Multiple;
        crate::common::access::accesskit_node(ui.ctx(), response.id, &mut |node| {
            node.set_role(Role::Grid);
            if !label.is_empty() {
                node.set_label(label.as_str());
            }
            if multiple {
                node.set_multiselectable();
            }
        });
        memory::store(ui.ctx(), id, memory);
        CardGridResponse {
            response,
            selection_changed,
            action,
        }
    }

    /// A press or Enter: opens the card while none is selected, selects once some are.
    fn press(
        &self,
        selection: &mut BTreeSet<String>,
        key: &str,
        changed: &mut bool,
        action: &mut Option<String>,
    ) {
        if self.selection_mode != SelectionMode::None && (!selection.is_empty() || !self.actions) {
            *changed |= self.selection_mode.toggle(selection, key);
        } else if self.actions {
            *action = Some(key.to_owned());
        }
    }
}

/// Whether a click on `response` was really Enter or Space on the focused item.
fn keyed(ui: &Ui, response: &Response) -> bool {
    response.has_focus()
        && ui.input(|input| input.key_pressed(Key::Enter) || input.key_pressed(Key::Space))
}
