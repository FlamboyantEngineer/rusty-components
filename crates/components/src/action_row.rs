//! Action row: actions described as data, drawn as icon buttons with tooltips after optional
//! lead content, collapsing into a "more" menu when they do not fit (`specs/ACTION-ROW.md`).

use egui::{Id, Rect, Response, Role, ScrollArea, Sense, Ui, UiBuilder, WidgetInfo, vec2};
use rusty_theme::{Size, Theme};

use crate::common::memory;
use crate::common::reveal::RevealingScroll as _;
use crate::{
    Button, DropdownMenu, Glyph, Menu, MenuEntry, Variant,
    common::rove,
    menu_entries::show_entries,
    overflow_list::{OverflowList, more_entry, more_menu},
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
        let Some(label) = self.toolbar.as_ref().filter(|_| rect.is_finite()) else {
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
        // `.ui-action-row__lead { color: var(--ref-muted) }`, scrolling or not.
        child.style_mut().visuals.override_text_color = Some(theme.muted());
        if self.lead_scroll {
            ScrollArea::horizontal()
                .id_salt(key.with("scroll"))
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show_revealing(&mut child, |ui| {
                    ui.horizontal(|ui| lead(ui)).response.rect.width()
                })
                .inner
        } else {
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
        let priorities: Vec<i32> = actions.iter().map(|action| action.priority).collect();
        let list = OverflowList::against_end(id.with("actions"), height)
            .priorities(priorities)
            .gap(gap)
            .min_visible(match self.overflow {
                ActionOverflow::Menu => 0,
                ActionOverflow::None => actions.len(),
            });
        let key = |action: &RowAction| action.id.clone();

        let row_rect = Rect::from_min_size(ui.cursor().min, vec2(available, height));
        let response = ui.allocate_rect(row_rect, Sense::hover());
        let mut actions_rect = row_rect;
        if let Some(lead) = lead {
            let all = list.natural_width(ui, actions, key, &mut |ui, action, _| {
                ui.add(action.button(size));
            });
            let lead_key = id.with("lead");
            let known: Option<f32> = memory::load(ui.ctx(), lead_key);
            let limit = self.lead_limit(available, all, row_gap);
            let room = self.lead_room(known, limit);
            let lead_rect = Rect::from_min_size(row_rect.min, vec2(room, height));
            let natural = self.show_lead(ui, lead_key, (lead_rect, limit), &theme, lead);
            let laid = known.unwrap_or(0.0);
            crate::common::keep_size(ui, lead_key, laid, natural, "an action row measured");
            actions_rect.min.x = (row_rect.min.x + room + row_gap).min(row_rect.max.x);
        }
        let mut strip = ui.new_child(
            UiBuilder::new()
                .id_salt(id.with("strip"))
                .max_rect(actions_rect),
        );
        let bar = self
            .toolbar
            .is_some()
            .then(|| rove::begin(&strip, id, rove::Rove::default()));

        let mut pressed = None;
        let mut chosen = None;
        let mut buttons = Buttons {
            ids: Vec::new(),
            area: Rect::NOTHING,
        };
        let mut picked = None;
        let mut more = None;
        let shown = list.show(
            &mut strip,
            actions,
            key,
            |ui, action, _| {
                let (response, item) = show_action(ui, action, size);
                if ui.is_sizing_pass() {
                    return;
                }
                if let Some(item) = item {
                    chosen = Some((action.id.clone(), item));
                } else if action.items.is_empty() && response.clicked() {
                    pressed = Some(action.id.clone());
                }
                buttons.add(id.with(&action.id), &response);
            },
            |ui, hidden| {
                let look = (size, true, true);
                let (response, inner) =
                    more_menu(ui, look, hidden.len(), |menu| hidden_entries(menu, hidden));
                picked = inner.flatten();
                more = Some(response);
            },
        );
        match picked {
            Some((action, None)) => pressed = Some(action),
            Some((action, Some(item))) => chosen = Some((action, item)),
            None => {}
        }
        let more_key = id.with("more-button");
        if let Some(more) = more {
            buttons.add(more_key, &more);
        }
        buttons.keep_focus(ui, id, more_key);
        if let Some(bar) = bar {
            bar.end(ui);
        }
        self.name_toolbar(ui, buttons.area, id);
        ActionRowResponse {
            response,
            pressed,
            chosen,
            hidden: shown
                .hidden
                .iter()
                .filter_map(|&index| actions.get(index))
                .map(|action| action.id.clone())
                .collect(),
        }
    }
}

/// Draws the button of `action`, or of its menu, and says which item of the menu was chosen.
fn show_action(ui: &mut Ui, action: &RowAction, size: Size) -> (Response, Option<String>) {
    let button = action.button(size);
    let (response, item) = if action.items.is_empty() || !action.enabled || action.pending {
        (ui.add(button), None)
    } else {
        let (response, item) = DropdownMenu::from_button(button)
            .size(if size == Size::Xs { Size::Sm } else { size })
            .show(ui, |menu| show_entries(menu, &action.items));
        (response, item.flatten())
    };
    if action.selected.is_some() {
        let on = action.selected == Some(true);
        crate::common::access::widget_info(&response, &|| {
            let mut info = WidgetInfo::labeled(Role::Button, action.enabled, &action.label);
            info.selected = Some(on);
            info
        });
    }
    (response, item)
}

/// The buttons a row drew, in order: those of its actions and the more button, each with the key
/// it keeps from pass to pass. egui's own ids change with the buttons before one.
struct Buttons {
    ids: Vec<(Id, Id)>,
    area: Rect,
}

/// The button of a row that had the focus, and the keys of the buttons around it.
#[derive(Clone, Default, PartialEq)]
struct Around {
    held: Option<Id>,
    /// The button itself, then those after it.
    after: Vec<Id>,
    /// Those before it, from the nearest on.
    before: Vec<Id>,
}

impl Buttons {
    fn add(&mut self, key: Id, button: &Response) {
        self.ids.push((key, button.id));
        self.area = self.area.union(button.rect);
    }

    /// Hands on the focus of an action that left the buttons: to the next one still there, else
    /// the more button, else the previous one (RC-ACTION-ROW-1.7).
    fn keep_focus(&self, ui: &Ui, id: Id, more: Id) {
        let Some(focused) = ui.memory(egui::Memory::focused) else {
            return;
        };
        let around_id = id.with("around-focus");
        let at = self.ids.iter().position(|&(_, button)| button == focused);
        let at = at.or_else(|| {
            let around: Around = crate::common::memory::load(ui.ctx(), around_id)?;
            let place = |key: &Id| self.ids.iter().position(|(drawn, _)| drawn == key);
            let heir = || {
                let after = around.after.iter().find_map(place);
                after
                    .or_else(|| place(&more))
                    .or_else(|| around.before.iter().find_map(place))
            };
            (around.held == Some(focused)).then(heir).flatten()
        });
        let Some((at, &(_, button))) = at.and_then(|at| Some((at, self.ids.get(at)?))) else {
            return;
        };
        if button != focused {
            ui.memory_mut(|memory| memory.request_focus(button));
        }
        let key = |&(key, _): &(Id, Id)| key;
        let around = Around {
            held: Some(button),
            after: self.ids.iter().skip(at).map(key).collect(),
            before: self.ids.iter().take(at).rev().map(key).collect(),
        };
        crate::common::memory::store_if_changed(ui.ctx(), around_id, around);
    }
}

/// The menu entries of the `hidden` actions: the one chosen, with the item of its own menu.
fn hidden_entries(menu: &mut Menu<'_>, hidden: &[&RowAction]) -> Option<(String, Option<String>)> {
    let mut result = None;
    for action in hidden {
        let usable = action.enabled && !action.pending;
        let has_menu = !action.items.is_empty();
        let selected = action.selected.filter(|_| !has_menu);
        let entry = more_entry(&action.label, action.glyph, usable, selected);
        if has_menu {
            let (_, item) = menu.submenu(entry, |menu| show_entries(menu, &action.items));
            if let Some(Some(item)) = item {
                result = Some((action.id.clone(), Some(item)));
            }
        } else if menu.add(entry).clicked() {
            result = Some((action.id.clone(), None));
        }
    }
    result
}
