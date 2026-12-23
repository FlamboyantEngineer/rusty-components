//! Action row: actions described as data, drawn as icon buttons with tooltips after optional
//! lead content, collapsing into a "more" menu when they do not fit (`specs/ACTION-ROW.md`).

use std::collections::HashMap;

use egui::{Id, Rect, Response, Role, ScrollArea, Sense, Ui, UiBuilder, WidgetInfo, vec2};
use rusty_theme::{Size, Theme};

use crate::{
    Button, DropdownMenu, Glyph, MenuEntry, MenuItem, Variant,
    fit::{Widths, hold_arrows, kept_items, step_pressed, step_target},
    menu_entries::show_entries,
    overflow_list::{CollapseFrom, measure},
};

/// Lead content drawn before the actions.
type Lead<'l> = Box<dyn FnOnce(&mut Ui) + 'l>;

/// An action of a row, described as data (RC-ACTION-ROW-1.1).
#[derive(Clone, Debug, PartialEq)]
pub struct RowAction {
    id: String,
    label: String,
    glyph: Option<Glyph>,
    tooltip: Option<String>,
    selected: Option<bool>,
    enabled: bool,
    pending: bool,
    items: Vec<MenuEntry>,
    priority: i32,
}

impl RowAction {
    /// An action identified by `id`, named by `label`.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            glyph: None,
            tooltip: None,
            selected: None,
            enabled: true,
            pending: false,
            items: Vec::new(),
            priority: 0,
        }
    }

    /// Its glyph; without one the button shows its label as text (RC-ACTION-ROW-1.2).
    #[must_use]
    pub fn glyph(mut self, glyph: Glyph) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// A tooltip other than the label (RC-ACTION-ROW-1.4). A disabled action with one stays
    /// focusable so the tooltip explaining it can be read.
    #[must_use]
    pub fn tooltip(mut self, tooltip: impl Into<String>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    /// Makes it a toggle, pressed while `selected` (RC-ACTION-ROW-1.2).
    #[must_use]
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = Some(selected);
        self
    }

    /// Whether it can be pressed (RC-ACTION-ROW-1.5).
    #[must_use]
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Shows the busy indicator and refuses presses (RC-ACTION-ROW-1.5).
    #[must_use]
    pub fn pending(mut self, pending: bool) -> Self {
        self.pending = pending;
        self
    }

    /// A menu the action opens instead of pressing (RC-ACTION-ROW-1.6).
    #[must_use]
    pub fn items(mut self, items: Vec<MenuEntry>) -> Self {
        self.items = items;
        self
    }

    /// Actions with a higher priority stay longest when the row collapses (RC-ACTION-ROW-2.5).
    #[must_use]
    pub fn priority(mut self, priority: i32) -> Self {
        self.priority = priority;
        self
    }

    /// The action's id.
    pub fn id(&self) -> &str {
        &self.id
    }

    fn button(&self, size: Size) -> Button {
        let mut button = match self.glyph {
            Some(glyph) => Button::icon(glyph, self.label.as_str()),
            None => Button::new(self.label.as_str()),
        }
        .variant(Variant::Ghost)
        .size(size)
        .pending(self.pending)
        .selected(self.selected == Some(true))
        .enabled(self.enabled)
        .focusable_when_disabled(self.tooltip.is_some());
        if let Some(tooltip) = &self.tooltip {
            button = button.tooltip(tooltip.as_str());
        }
        button
    }
}

/// What a row collapsing into a menu does (`data-overflow`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ActionOverflow {
    /// Keeps every action. The default.
    #[default]
    None,
    /// Shows the actions that fit and lists the rest in a "more" menu (RC-ACTION-ROW-2.5).
    Menu,
}

/// What an action row did this frame.
#[derive(Debug)]
pub struct ActionRowResponse {
    /// The row.
    pub response: Response,
    /// The id of the action pressed this frame, as a button or from the overflow menu.
    pub pressed: Option<String>,
    /// The action id and item id of a menu item chosen this frame (RC-ACTION-ROW-1.6).
    pub chosen: Option<(String, String)>,
    /// The ids of the actions left to the overflow menu.
    pub hidden: Vec<String>,
}

/// A row of actions described as data, each an icon button with a tooltip, after optional lead
/// content (RC-ACTION-ROW-1, RC-ACTION-ROW-2). Actions are drawn in the caller's order and
/// identified by their id.
#[must_use = "show it with `.show(ui, &actions)`"]
pub struct ActionRow {
    id_salt: egui::IdSalt,
    size: Size,
    toolbar: Option<String>,
    overflow: ActionOverflow,
    lead_scroll: bool,
}

impl ActionRow {
    /// A row identified by `id_salt` among its siblings.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            size: Size::Md,
            toolbar: None,
            overflow: ActionOverflow::None,
            lead_scroll: false,
        }
    }

    /// Sizes every action button (RC-ACTION-ROW-2.2).
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// Makes the actions one toolbar named `label`: one tab stop, the arrow keys moving between
    /// actions (RC-ACTION-ROW-2.4).
    pub fn toolbar(mut self, label: impl Into<String>) -> Self {
        self.toolbar = Some(label.into());
        self
    }

    /// What the row does when its actions do not fit.
    pub fn overflow(mut self, overflow: ActionOverflow) -> Self {
        self.overflow = overflow;
        self
    }

    /// Scrolls lead content wider than its room sideways (`leadOverflow="scroll"`).
    pub fn lead_scroll(mut self, scroll: bool) -> Self {
        self.lead_scroll = scroll;
        self
    }

    /// Draws the actions alone.
    pub fn show(self, ui: &mut Ui, actions: &[RowAction]) -> ActionRowResponse {
        self.show_inner(ui, actions, None)
    }

    /// Draws `lead` before the actions, in the room they leave (RC-ACTION-ROW-2.1).
    pub fn show_with_lead(
        self,
        ui: &mut Ui,
        actions: &[RowAction],
        lead: impl FnOnce(&mut Ui),
    ) -> ActionRowResponse {
        self.show_inner(ui, actions, Some(Box::new(lead)))
    }

    fn show_inner(
        self,
        ui: &mut Ui,
        actions: &[RowAction],
        lead: Option<Lead<'_>>,
    ) -> ActionRowResponse {
        crate::common::upright(ui, |ui| self.show_inner_upright(ui, actions, lead))
    }

    /// Names the buttons in `rect` a toolbar, when the row is one.
    fn name_toolbar(&self, ui: &Ui, rect: Rect, id: Id) {
        let Some(label) = &self.toolbar else {
            return;
        };
        let toolbar = ui.interact(rect, id.with("toolbar"), Sense::hover());
        crate::common::access::widget_info(&toolbar, &|| {
            WidgetInfo::labeled(Role::Toolbar, true, label)
        });
    }

    /// The most room the lead gets: with a menu for the actions that do not fit, up to half the row;
    /// else what the actions leave.
    fn lead_limit(&self, available: f32, actions: f32, row_gap: f32) -> f32 {
        if self.overflow == ActionOverflow::Menu {
            let limit = if self.lead_scroll {
                available - (available / 2.0).min(actions)
            } else {
                available / 2.0
            };
            limit.min(available - row_gap).max(0.0)
        } else {
            (available - actions - row_gap).max(0.0)
        }
    }

    /// The room of a lead that was `known` wide last frame, of the `limit` it may get.
    fn lead_room(&self, known: Option<f32>, limit: f32) -> f32 {
        match self.overflow {
            ActionOverflow::Menu => known.unwrap_or(0.0).min(limit),
            ActionOverflow::None => limit,
        }
    }

    /// Draws the lead in `rect`, scrolling sideways when it scrolls, and gives its natural width. It
    /// is laid out with the `limit` of its room, not the room it has by last frame's width: a text
    /// that cuts itself to its room would then never grow back.
    fn show_lead(
        &self,
        ui: &mut Ui,
        key: Id,
        (rect, limit): (Rect, f32),
        theme: &Theme,
        lead: Lead<'_>,
    ) -> f32 {
        let mut child = ui.new_child(
            UiBuilder::new()
                .id_salt(key)
                .max_rect(Rect::from_min_size(rect.min, vec2(limit, rect.height())))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        child.set_clip_rect(rect.intersect(ui.clip_rect()));
        if self.lead_scroll {
            ScrollArea::horizontal()
                .id_salt(key.with("scroll"))
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(&mut child, |ui| {
                    ui.horizontal(|ui| lead(ui)).response.rect.width()
                })
                .inner
        } else {
            child.style_mut().visuals.override_text_color = Some(theme.muted());
            child.horizontal(|ui| lead(ui)).response.rect.width()
        }
    }

    /// [`Self::show_inner`] in a layout that runs down from the top left.
    fn show_inner_upright(
        self,
        ui: &mut Ui,
        actions: &[RowAction],
        lead: Option<Lead<'_>>,
    ) -> ActionRowResponse {
        let theme = Theme::of(ui);
        let id = ui.make_persistent_id(self.id_salt);
        let size = self.size;
        let height = size.control_height(theme.tokens);
        let available = ui.available_width();
        // .ui-action-row { gap: 8px } .ui-action-row__actions { gap: 2px } (4px at lg)
        let row_gap = 8.0;
        let gap = if size == Size::Lg { 4.0 } else { 2.0 };
        let keys: Vec<Id> = actions.iter().map(|action| id.with(&action.id)).collect();
        let mut widths = Widths::load(ui.ctx(), id);
        for (action, &key) in actions.iter().zip(&keys) {
            if widths.get(key).is_none() {
                let button = action.button(size);
                let width = measure(ui, key, |ui| {
                    ui.add(button);
                });
                widths.record(key, width);
            }
        }
        let sizes: Vec<f32> = keys
            .iter()
            .map(|k| widths.get(*k).unwrap_or(height))
            .collect();
        let all: f32 = sizes.iter().sum::<f32>() + gap * sizes.len().saturating_sub(1) as f32;
        let lead_key = id.with("lead");
        let known_lead = widths.get(lead_key);
        let has_lead = lead.is_some();
        let lead_limit = self.lead_limit(available, all, row_gap);
        let lead_room = if has_lead {
            self.lead_room(known_lead, lead_limit)
        } else {
            0.0
        };
        // Whether a width changed that this frame was laid out by.
        let mut changed = false;
        let actions_room = (available - lead_room - if has_lead { row_gap } else { 0.0 }).max(0.0);
        let visible: Vec<usize> = if self.overflow == ActionOverflow::Menu {
            let priorities: Vec<i32> = actions.iter().map(|a| a.priority).collect();
            kept_items(
                &sizes,
                &priorities,
                actions_room,
                gap,
                height,
                CollapseFrom::End,
                0,
            )
        } else {
            (0..actions.len()).collect()
        };
        let hidden: Vec<usize> = (0..actions.len())
            .filter(|i| !visible.contains(i))
            .collect();

        // Roving focus for a toolbar: one tab stop, the last action focused.
        let stop_id = id.with("stop");
        let mut stop: Option<String> = ui
            .data(|data| data.get_temp::<Option<String>>(stop_id))
            .flatten();
        let drawn_ids: Vec<&str> = visible
            .iter()
            .filter_map(|&i| actions.get(i))
            .map(|action| action.id.as_str())
            .collect();
        if stop.as_deref().is_none_or(|s| !drawn_ids.contains(&s)) {
            stop = drawn_ids.first().map(|s| (*s).to_owned());
        }
        let buttons_id = id.with("buttons");
        let mut button_ids: HashMap<String, Id> = ui
            .data(|data| data.get_temp(buttons_id))
            .unwrap_or_default();
        let focused_id = id.with("focused");
        // The actions' order last frame, to place one that is gone (RC-ACTION-ROW-1.7).
        let order_id = id.with("order");
        let previous_order: Vec<String> =
            ui.data(|data| data.get_temp(order_id)).unwrap_or_default();
        let was_focused: Option<String> = ui
            .data(|data| data.get_temp::<Option<String>>(focused_id))
            .flatten();

        let mut pressed = None;
        let mut chosen = None;
        let mut focus_now: Option<String> = None;
        let mut step_to: Option<usize> = None;
        let start = ui.cursor().min;
        let row_rect = Rect::from_min_size(start, vec2(available, height));
        let response = ui.allocate_rect(row_rect, Sense::hover());
        if let Some(lead) = lead {
            let lead_rect = Rect::from_min_size(start, vec2(lead_room, height));
            let natural = self.show_lead(ui, lead_key, (lead_rect, lead_limit), &theme, lead);
            changed |= widths.record(lead_key, natural);
        }
        let actions_width: f32 = visible.iter().filter_map(|&i| sizes.get(i)).sum::<f32>()
            + gap * visible.len().saturating_sub(1) as f32
            + if hidden.is_empty() { 0.0 } else { gap + height };
        let actions_rect = Rect::from_min_size(
            egui::pos2(start.x + available - actions_width, start.y),
            vec2(actions_width, height),
        );
        let mut strip = ui.new_child(
            UiBuilder::new()
                .id_salt(id.with("actions"))
                .max_rect(actions_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        strip.spacing_mut().item_spacing.x = gap;
        let toolbar = self.toolbar.is_some();
        for (position, &index) in visible.iter().enumerate() {
            let (Some(action), Some(&key)) = (actions.get(index), keys.get(index)) else {
                continue;
            };
            let is_stop = !toolbar || stop.as_deref() == Some(action.id.as_str());
            let button = action.button(size).tab_stop(is_stop);
            let response = strip
                .push_id(key, |ui| {
                    if action.items.is_empty() {
                        (ui.add(button), None)
                    } else if action.enabled && !action.pending {
                        let (response, inner) = DropdownMenu::from_button(button)
                            .size(if size == Size::Xs { Size::Sm } else { size })
                            .show(ui, |menu| show_entries(menu, &action.items));
                        (response, inner.flatten())
                    } else {
                        (ui.add(button), None)
                    }
                })
                .inner;
            let (response, item) = response;
            if let Some(item) = item {
                chosen = Some((action.id.clone(), item));
            }
            changed |= widths.record(key, response.rect.width());
            button_ids.insert(action.id.clone(), response.id);
            if action.items.is_empty() && response.clicked() {
                pressed = Some(action.id.clone());
            }
            if action.selected.is_some() {
                let on = action.selected == Some(true);
                crate::common::access::widget_info(&response, &|| {
                    let mut info = WidgetInfo::labeled(Role::Button, action.enabled, &action.label);
                    info.selected = Some(on);
                    info
                });
            }
            if response.has_focus() {
                focus_now = Some(action.id.clone());
                if toolbar {
                    let count = visible.len() + usize::from(!hidden.is_empty());
                    step_to = toolbar_step(&strip, &response, position, count).or(step_to);
                }
            }
        }
        let more_id = id.with("more");
        if !hidden.is_empty() {
            let name = more_items(hidden.len());
            let is_stop = !toolbar || stop.as_deref() == Some("\u{0}more");
            let trigger = Button::icon(Glyph::EllipsisHorizontal, name)
                .variant(Variant::Ghost)
                .size(size)
                .tab_stop(is_stop);
            let (response, inner) = strip
                .push_id(more_id, |ui| {
                    DropdownMenu::from_button(trigger)
                        .size(if size == Size::Xs { Size::Sm } else { size })
                        .show(ui, |menu| {
                            let mut result = None;
                            for action in hidden.iter().filter_map(|&index| actions.get(index)) {
                                let blocked = !action.enabled || action.pending;
                                if action.items.is_empty() {
                                    let mut item =
                                        MenuItem::new(action.label.as_str()).enabled(!blocked);
                                    if let Some(glyph) = action.glyph {
                                        item = item.glyph(glyph);
                                    }
                                    if let Some(selected) = action.selected {
                                        item = item.checked(selected);
                                    }
                                    if menu.add(item).clicked() {
                                        result = Some((action.id.clone(), None));
                                    }
                                } else {
                                    let mut row =
                                        MenuItem::new(action.label.as_str()).enabled(!blocked);
                                    if let Some(glyph) = action.glyph {
                                        row = row.glyph(glyph);
                                    }
                                    let (_, item) =
                                        menu.submenu(row, |menu| show_entries(menu, &action.items));
                                    if let Some(Some(item)) = item {
                                        result = Some((action.id.clone(), Some(item)));
                                    }
                                }
                            }
                            result
                        })
                })
                .inner;
            match inner.flatten() {
                Some((action, None)) => pressed = Some(action),
                Some((action, Some(item))) => chosen = Some((action, item)),
                None => {}
            }
            button_ids.insert("\u{0}more".to_owned(), response.id);
            if response.has_focus() {
                focus_now = Some("\u{0}more".to_owned());
                if toolbar {
                    let count = visible.len() + 1;
                    step_to = toolbar_step(&strip, &response, visible.len(), count).or(step_to);
                }
            }
        }
        // Arrow keys in a toolbar move focus between its buttons and the more button.
        if let Some(target) = step_to {
            let key = visible
                .get(target)
        if changed {
            let first = has_lead && known_lead.is_none();
            crate::common::lay_out_again(ui.ctx(), first, "an action row measured");
        }
                .and_then(|&index| actions.get(index))
                .map_or_else(|| "\u{0}more".to_owned(), |action| action.id.clone());
            if let Some(&button) = button_ids.get(&key) {
                ui.memory_mut(|memory| memory.request_focus(button));
            }
            stop = Some(key);
        } else if let Some(focused) = &focus_now {
            stop = Some(focused.clone());
        }
        // Focus on an action that left the buttons moves to the next one still there, else the
        // more button, else the previous one (RC-ACTION-ROW-1.7).
        if focus_now.is_none()
            && let Some(lost) = &was_focused
            // egui keeps focus on a button that went away until the next frame.
            && ui
                .memory(egui::Memory::focused)
                .is_none_or(|focused| button_ids.get(lost) == Some(&focused))
            && !drawn_ids.contains(&lost.as_str())
        {
            let shown = Shown {
                actions,
                visible: &visible,
                more: !hidden.is_empty(),
            };
            if let Some(key) = shown.after_lost(lost, &previous_order)
                && let Some(&button) = button_ids.get(&key)
            {
                ui.memory_mut(|memory| memory.request_focus(button));
                focus_now = Some(key);
            }
        }
        let mut known = keys;
        known.push(lead_key);
        widths.retain(&known);
        widths.store(ui.ctx(), id);
        ui.data_mut(|data| {
            data.insert_temp(stop_id, stop);
            data.insert_temp(buttons_id, button_ids);
            data.insert_temp(focused_id, focus_now);
            data.insert_temp(
                order_id,
                actions
                    .iter()
                    .map(|action| action.id.clone())
                    .collect::<Vec<_>>(),
            );
        });
        self.name_toolbar(ui, strip.min_rect(), id);
        ActionRowResponse {
            response,
            pressed,
            chosen,
            hidden: hidden
                .iter()
                .filter_map(|&i| actions.get(i))
                .map(|action| action.id.clone())
                .collect(),
        }
    }
}

/// Moves focus between a toolbar's buttons by the arrow keys, from the button at `position` of
/// `count`: gives the button to focus.
fn toolbar_step(ui: &Ui, response: &Response, position: usize, count: usize) -> Option<usize> {
    hold_arrows(ui, response);
    step_target(step_pressed(ui, false, false)?, position, count, |_| true)
}

/// The actions drawn as buttons, and whether a more button holds the rest.
struct Shown<'s> {
    actions: &'s [RowAction],
    visible: &'s [usize],
    more: bool,
}

impl Shown<'_> {
    /// Where focus goes from the action `lost` when it left the buttons: the next one still there,
    /// else the more button, else the previous one (RC-ACTION-ROW-1.7).
    fn after_lost(&self, lost: &str, previous: &[String]) -> Option<String> {
        if lost == "\u{0}more" {
            return None;
        }
        let drawn = |id: &String| {
            self.visible
                .iter()
                .any(|&index| self.actions.get(index).is_some_and(|a| &a.id == id))
        };
        let (next, previous) = if let Some(old) = self.actions.iter().position(|a| a.id == lost) {
            // Still listed, in the more menu now.
            let at = |index: Option<&usize>| {
                index.and_then(|&index| self.actions.get(index).map(|action| action.id.clone()))
            };
            (
                at(self.visible.iter().find(|&&index| index > old)),
                at(self.visible.iter().rev().find(|&&index| index < old)),
            )
        } else {
            // Gone from the list: its neighbours in last frame's order.
            let old = previous.iter().position(|id| id == lost)?;
            let after = previous.get(old + 1..).unwrap_or_default();
            let before = previous.get(..old).unwrap_or_default();
            (
                after.iter().find(|id| drawn(id)).cloned(),
                before.iter().rev().find(|id| drawn(id)).cloned(),
            )
        };
        match (next, self.more, previous) {
            (Some(id), _, _) | (None, false, Some(id)) => Some(id),
            (None, true, _) => Some("\u{0}more".to_owned()),
            (None, false, None) => None,
        }
    }
}

/// The name of the button that holds `count` actions that do not fit.
fn more_items(count: usize) -> String {
    if count == 1 {
        "1 more item".to_owned()
    } else {
        format!("{count} more items")
    }
}
