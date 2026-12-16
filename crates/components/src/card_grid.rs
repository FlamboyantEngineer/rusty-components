//! Card grid: cards as a navigable, selectable collection (`specs/CARD.md`, RC-CARD-5).

use std::collections::BTreeSet;

use egui::{
    Event, IdSalt, Key, Rect, Response, Role, Sense, Ui, UiBuilder, WidgetInfo, pos2, vec2,
};
use rusty_theme::Theme;

use crate::{CardSelection, SelectionMode, common::paint_focus_halo, fit::hold_arrows};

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
    typed: String,
    typed_at: f64,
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
        }
    }

    /// The grid's accessible name.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// How many cards the reader may select (RC-CARD-5.3).
    pub fn selection_mode(mut self, mode: SelectionMode) -> Self {
        self.selection_mode = mode;
        self
    }

    /// The narrowest card; the grid fits as many columns as allow it.
    pub fn min_item_width(mut self, width: f32) -> Self {
        self.min_item_width = width.max(1.0);
        self
    }

    /// The gap between cards.
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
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
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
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
    #[allow(clippy::too_many_lines)] // Layout, presses, then keys.
    fn show_dyn(
        self,
        ui: &mut Ui,
        items: &[CardGridItem],
        selection: &mut BTreeSet<String>,
        content: &mut dyn FnMut(&mut Ui, &CardGridItem, CardGridSlot),
    ) -> CardGridResponse {
        let theme = Theme::of(ui);
        let id = ui.make_persistent_id(self.id_salt);
        let mut memory: GridMemory = ui.data(|data| data.get_temp(id)).unwrap_or_default();
        let usable = |key: &str| !self.disabled_keys.iter().any(|disabled| disabled == key);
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
        let width = ui.available_width();
        let columns = self.columns(width);
        #[allow(clippy::cast_precision_loss)] // A small count.
        let cell_width = (width - self.gap * (columns as f32 - 1.0)) / columns as f32;
        let toggles = self.selection_mode != SelectionMode::None;
        let mut selection_changed = false;
        let mut action = None;
        let mut focused: Option<usize> = None;
        let mut step: Option<Key> = None;
        let mut typed = String::new();
        let top = ui.cursor().min;
        let mut y = top.y;
        let mut cell_rects = Vec::with_capacity(items.len());
        for (row_index, row) in items.chunks(columns).enumerate() {
            let mut row_height: f32 = 0.0;
            let heights_key = id.with(("row height", row_index));
            let last_height: f32 = ui.data(|data| data.get_temp(heights_key)).unwrap_or(0.0);
            for (column, item) in row.iter().enumerate() {
                let index = row_index * columns + column;
                #[allow(clippy::cast_precision_loss)] // A small count.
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
                let response = ui.interact(cell, item_id, sense);
                let selected = selection.contains(&item.key);
                let text = item.text_value.clone();
                crate::common::access::widget_info(&response, &|| {
                    if toggles {
                        WidgetInfo::selected(Role::Row, enabled, selected, &text)
                    } else {
                        WidgetInfo::labeled(Role::Row, enabled, &text)
                    }
                });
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
                    UiBuilder::new()
                        .id_salt(item_id.with("content"))
                        .max_rect(Rect::from_min_size(
                            pos2(x, y),
                            vec2(cell_width, f32::INFINITY),
                        ))
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                child.set_width(cell_width);
                content(&mut child, item, slot);
                let height = child.min_rect().height();
                row_height = row_height.max(height);
                let drawn = Rect::from_min_size(pos2(x, y), vec2(cell_width, height));
                cell_rects.push(drawn);
                if enabled {
                    let clicked = ui
                        .data_mut(|data| data.remove_temp::<bool>(check_id.with("clicked")))
                        .unwrap_or(false);
                    if clicked {
                        selection_changed |= self.toggle(selection, &item.key);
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
                        ui.ctx().request_repaint();
                    }
                    if memory.pending_focus.as_deref() == Some(item.key.as_str()) {
                        ui.memory_mut(|memory| memory.request_focus(item_id));
                        memory.pending_focus = None;
                    }
                }
                if response.has_focus() {
                    focused = Some(index);
                    hold_arrows(ui, &response);
                    let keys = ui.input(|input| {
                        let pressed = |key| input.key_pressed(key) && !input.modifiers.any();
                        [
                            Key::ArrowLeft,
                            Key::ArrowRight,
                            Key::ArrowUp,
                            Key::ArrowDown,
                            Key::Home,
                            Key::End,
                        ]
                        .into_iter()
                        .find(|key| pressed(*key))
                    });
                    step = keys;
                    let (enter, space) = ui.input(|input| {
                        (input.key_pressed(Key::Enter), input.key_pressed(Key::Space))
                    });
                    if enter {
                        self.press(selection, &item.key, &mut selection_changed, &mut action);
                    } else if space && toggles {
                        selection_changed |= self.toggle(selection, &item.key);
                    }
                    typed = ui.input(|input| {
                        input
                            .events
                            .iter()
                            .filter_map(|event| match event {
                                Event::Text(text) if !input.modifiers.command => {
                                    Some(text.as_str())
                                }
                                _ => None,
                            })
                            .collect()
                    });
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
            if (row_height - last_height).abs() > 0.5 {
                ui.data_mut(|data| data.insert_temp(heights_key, row_height));
                ui.ctx().request_repaint();
            }
            y += row_height + self.gap;
        }
        let used = Rect::from_min_max(top, pos2(top.x + width, (y - self.gap).max(top.y)));
        let response = ui.allocate_rect(used, Sense::hover());
        // Arrow keys in two dimensions, Home and End, typeahead (RC-CARD-5.1).
        if let Some(from) = focused {
            let count = items.len();
            let target = match step {
                Some(Key::ArrowRight) => (from + 1..count).find(|&i| usable(&items[i].key)),
                Some(Key::ArrowLeft) => (0..from).rev().find(|&i| usable(&items[i].key)),
                Some(Key::ArrowDown) => (from + columns..count)
                    .step_by(columns)
                    .find(|&i| usable(&items[i].key)),
                Some(Key::ArrowUp) => (0..=from.saturating_sub(columns))
                    .rev()
                    .step_by(columns)
                    .find(|&i| i < from && usable(&items[i].key)),
                Some(Key::Home) => (0..count).find(|&i| usable(&items[i].key)),
                Some(Key::End) => (0..count).rev().find(|&i| usable(&items[i].key)),
                _ => None,
            };
            let target = if typed.trim().is_empty() {
                target
            } else {
                let now = ui.input(|input| input.time);
                if now - memory.typed_at > 1.0 {
                    memory.typed.clear();
                }
                memory.typed.push_str(&typed.to_lowercase());
                memory.typed_at = now;
                let start = if memory.typed.chars().count() > 1 {
                    from
                } else {
                    from + 1
                };
                (0..count)
                    .map(|offset| (start + offset) % count)
                    .find(|&i| {
                        usable(&items[i].key)
                            && items[i]
                                .text_value
                                .to_lowercase()
                                .starts_with(&memory.typed)
                    })
            };
            if let Some(target) = target {
                let key = items[target].key.clone();
                ui.memory_mut(|m| m.request_focus(id.with(("item", &key))));
                memory.stop = Some(key);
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
        ui.data_mut(|data| data.insert_temp(id, memory));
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
            *changed |= self.toggle(selection, key);
        } else if self.actions {
            *action = Some(key.to_owned());
        }
    }

    fn toggle(&self, selection: &mut BTreeSet<String>, key: &str) -> bool {
        match self.selection_mode {
            SelectionMode::None => return false,
            SelectionMode::Single => {
                let was = selection.contains(key);
                selection.clear();
                if !was {
                    selection.insert(key.to_owned());
                }
            }
            SelectionMode::Multiple => {
                if !selection.remove(key) {
                    selection.insert(key.to_owned());
                }
            }
        }
        true
    }
}

/// Whether a click on `response` was really Enter or Space on the focused item.
fn keyed(ui: &Ui, response: &Response) -> bool {
    response.has_focus()
        && ui.input(|input| input.key_pressed(Key::Enter) || input.key_pressed(Key::Space))
}
