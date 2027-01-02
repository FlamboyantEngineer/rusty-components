//! Menu items, dropdown menu, context menu, menubar and select (`specs/MENU.md`).

mod context;

pub use context::{ContextMenu, ContextMenuRequest};

use crate::common::memory;
use crate::common::{
    access::{accesskit_node, info_labeled, widget_info},
    setters,
};
use egui::{
    Align2, Color32, FocusDirection, Galley, Id, Key, LayerId, Modifiers, Popup,
    PopupCloseBehavior, Rect, Response, Role, Sense, Ui, UiKind, UiStackInfo, Vec2, Widget,
    WidgetInfo, WidgetText,
    containers::menu::{MenuConfig, MenuState, SubMenu},
    pos2,
    text::LayoutJob,
    vec2,
};
use rusty_theme::{Size, Theme, Weight};
use std::sync::Arc;

use crate::{
    Button, Glyph, Tone, Variant,
    common::{focus_visible, galley, overlay_frame, paint_focus_inset, rove},
    fit::{TYPEAHEAD_PAUSE, Typeahead},
    overlay::keeper,
    overlay::{focus_moved_out, keep_over, out_of_sight},
};

/// The width of the leading check or glyph column, with its gap.
const LEAD: f32 = 16.0 + 8.0;

/// One row of a menu: a command, a checkable option or a submenu trigger (RC-MENU-2).
#[must_use = "add it with `ui.add(item)` inside a menu"]
pub struct MenuItem {
    label: WidgetText,
    description: Option<String>,
    glyph: Option<Glyph>,
    shortcut: Option<String>,
    checked: Option<bool>,
    /// An option of a list one is chosen from, whose check says which: not a checkbox of a menu.
    option: bool,
    tone: Tone,
    submenu: bool,
    inset: bool,
    enabled: bool,
    size: Size,
    trailing: Option<String>,
    highlight: bool,
    chips: Vec<crate::Badge>,
    end_badge: Option<crate::Badge>,
    focusable_disabled: bool,
    check_at_end: bool,
}

impl MenuItem {
    /// A command row.
    pub fn new(label: impl Into<WidgetText>) -> Self {
        Self {
            label: label.into(),
            description: None,
            glyph: None,
            shortcut: None,
            checked: None,
            tone: Tone::Neutral,
            submenu: false,
            inset: false,
            enabled: true,
            size: Size::Md,
            trailing: None,
            highlight: false,
            chips: Vec::new(),
            end_badge: None,
            focusable_disabled: false,
            check_at_end: false,
            option: false,
        }
    }

    /// A small info badge after the label, such as "New" (RC-MENU-2.5).
    pub fn badge(mut self, badge: impl Into<String>) -> Self {
        self.chips.push(crate::Badge::new(badge).tone(Tone::Info));
        self
    }

    /// A chip after the label, drawn small: a badge of any tone, with its glyph, such as
    /// "Recommended" or a usage warning (RC-MENU-2.7). Chips follow one another.
    pub fn chip(mut self, chip: crate::Badge) -> Self {
        self.chips.push(chip.size(Size::Sm));
        self
    }

    setters! {
        /// Draws the check at the row's end instead of before the label, so a menu mixing checkable
        /// rows and plain ones starts every label at the same place (RC-MENU-2.8).
        check_at_end(at_end: bool) = at_end;
        /// Keeps a disabled row reachable by keyboard, so its description can be read
        /// (`focusableWhenDisabled`, RC-MENU-2.6); it still refuses presses.
        focusable_when_disabled(focusable: bool) => focusable_disabled = focusable;
    }

    /// The glyph, the description and the shortcut of an entry that may lack them.
    pub(crate) fn details(
        mut self,
        glyph: Option<Glyph>,
        description: Option<&str>,
        shortcut: Option<&str>,
    ) -> Self {
        self.glyph = glyph;
        self.description = description.map(str::to_owned);
        self.shortcut = shortcut.map(str::to_owned);
        self
    }

    /// Draws the row highlighted whatever the pointer and focus, for a list whose focus stays
    /// elsewhere (a command palette's search field).
    pub(crate) fn highlighted(mut self, highlight: bool) -> Self {
        self.highlight = highlight;
        self
    }

    setters! {
        /// A muted second line under the label.
        description(description: impl Into<String>) = Some(description.into());
        /// A glyph before the label.
        glyph(glyph: Glyph) = Some(glyph);
        /// The keys that run the command, shown muted at the row's end, such as `"Ctrl+C"`.
        shortcut(shortcut: impl Into<String>) = Some(shortcut.into());
        /// Makes the row checkable: an accent check before the label while `checked`.
        checked(checked: bool) = Some(checked);
        /// Danger draws the row in the danger color, for destructive commands.
        tone(tone: Tone) = tone;
        /// Starts the label where a glyph row's label starts, in a menu where other rows have one.
        inset(inset: bool) = inset;
        /// Disables the row: dimmed, skipped by clicks.
        enabled(enabled: bool) = enabled;
        /// The row height: a control of `size`.
        size(size: Size) = size;
        /// A badge at the row's end, such as a solid count (`trailing={<Badge …/>}`, RC-MENU-2.5).
        trailing_badge(badge: crate::Badge) => end_badge = Some(badge);
        /// Muted trailing text at the row's end, such as a count.
        trailing(trailing: impl Into<String>) = Some(trailing.into());
    }

    fn submenu(mut self) -> Self {
        self.submenu = true;
        self
    }

    /// The row of a [`Select`]'s list, whose current one is `chosen`.
    fn option(mut self, chosen: bool) -> Self {
        self.option = true;
        self.checked(chosen)
    }
}

#[cfg(feature = "conversation")]
/// What an entry says under its label: its description, or while it is disabled the reason.
pub(crate) fn entry_note<'a>(
    enabled: bool,
    description: Option<&'a str>,
    reason: Option<&'a str>,
) -> Option<&'a str> {
    reason.filter(|_| !enabled).or(description)
}

impl Widget for MenuItem {
    fn ui(self, ui: &mut Ui) -> Response {
        self.show(ui)
    }
}

/// A submenu's 14 px arrow and the row's 8 px gap.
const ARROW: f32 = 14.0 + 8.0;
/// A check at the end: 16 px and the row's 8 px gap.
const END_CHECK: f32 = 16.0 + 8.0;

impl MenuItem {
    /// The room before the label: a checkable row with a glyph keeps both, the check then the
    /// glyph (RC-MENU-2.4); an inset row keeps one's room.
    fn lead_width(&self) -> f32 {
        let lead_check = self.checked.is_some() && !self.check_at_end;
        if self.glyph.is_some() && lead_check {
            LEAD * 2.0
        } else if self.glyph.is_some() || lead_check || self.inset {
            LEAD
        } else {
            0.0
        }
    }

    /// The room after the end text for a submenu's arrow and a check at the end
    /// (`.ui-menu-item__check { order: 1 }`: a 16 px check and the row's 8 px gap).
    fn end_marks_width(&self) -> f32 {
        let arrow = if self.submenu { ARROW } else { 0.0 };
        let check = if self.checked.is_some() && self.check_at_end {
            END_CHECK
        } else {
            0.0
        };
        arrow + check
    }

    /// A disabled row takes focus only when it says so.
    fn sense(&self, enabled: bool) -> Sense {
        if enabled {
            Sense::click()
        } else if self.focusable_disabled {
            Sense::FOCUSABLE | Sense::HOVER
        } else {
            Sense::hover()
        }
    }

    fn show(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let enabled = self.enabled && ui.is_enabled();
        let (padding_x, padding_y) = match self.size {
            Size::Xs | Size::Sm => (6.0, 1.0),
            Size::Md => (8.0, 2.0),
            Size::Lg => (10.0, 4.0),
        };
        let font = theme.control_font(self.size, Weight::Regular);
        let label = galley(ui, self.label.clone(), font);
        let description = self.description.as_ref().map(|text| {
            galley(
                ui,
                text.as_str(),
                theme.font(tokens.font_size_sm, Weight::Regular),
            )
        });
        let shortcut = self
            .shortcut
            .as_ref()
            .map(|written| crate::common::chord::chord_text(ui.ctx(), written));
        let trailing = self.trailing.as_ref().filter(|_| shortcut.is_none());
        let end_text = shortcut.as_ref().or(trailing).map(|text| {
            galley(
                ui,
                text.as_str(),
                theme.font(tokens.font_size_xs, Weight::Regular),
            )
        });
        // A checkable row with a glyph keeps both: the check, then the glyph (RC-MENU-2.4).
        let lead_check = self.checked.is_some() && !self.check_at_end;
        let lead = self.lead_width();
        // `<Badge size="sm">` chips after the label, each after a space.
        let chip_sizes: Vec<Vec2> = self
            .chips
            .iter()
            .map(|chip| chip.desired_size(ui))
            .collect();
        let badge_width: f32 = chip_sizes.iter().map(|size| size.x + 6.0).sum();
        let end_badge_size = self.end_badge.as_ref().map(|badge| badge.desired_size(ui));
        let end_width = end_text.as_ref().map_or(0.0, |text| text.size().x + 24.0)
            + end_badge_size.map_or(0.0, |size| size.x + 24.0);
        let text_height = label.size().y
            + description
                .as_ref()
                .map_or(0.0, |description| description.size().y + 1.0);
        let height = self
            .size
            .control_height(tokens)
            .max(text_height + padding_y * 2.0);
        let content_width =
            lead + (label.size().x + badge_width).max(
                description
                    .as_ref()
                    .map_or(0.0, |description| description.size().x),
            ) + end_width
                + self.end_marks_width();
        let width = content_width + padding_x * 2.0;
        let sense = self.sense(enabled);
        // A justified menu layout stretches the row to the menu's width.
        let response = crate::common::press::once(ui.allocate_response(vec2(width, height), sense));
        let rect = response.rect;
        widget_info(&response, &|| {
            let role = match self.checked {
                Some(_) if self.option => Role::ListBoxOption,
                Some(_) => Role::MenuItemCheckBox,
                None => Role::MenuItem,
            };
            let mut info = WidgetInfo::labeled(role, enabled, self.label.text());
            info.selected = self.checked.filter(|_| !self.option);
            info
        });
        if self.option {
            accesskit_node(ui.ctx(), response.id, &mut |node| {
                node.set_selected(self.checked == Some(true));
            });
        }
        let described: Vec<&str> = self
            .description
            .iter()
            .chain(trailing)
            .map(String::as_str)
            .collect();
        if shortcut.is_some() || !described.is_empty() {
            accesskit_node(ui.ctx(), response.id, &mut |node| {
                if let Some(shortcut) = &shortcut {
                    node.set_keyboard_shortcut(shortcut.as_str());
                }
                if !described.is_empty() {
                    node.set_description(described.join(" "));
                }
            });
        }
        let level = Level::of(ui);
        if let Some(level) = &level {
            // The row closes its menu itself: egui's own closing on a click knows the pointer only,
            // and closes on a press that chooses nothing as well (RC-MENU-3.2).
            if response.clicked() && !self.submenu && level.close_on_select {
                ui.close();
            }
            level.row(
                ui,
                &response,
                Row {
                    id: response.id,
                    label: self.label.text().to_owned(),
                    checked: self.checked == Some(true),
                    submenu: self.submenu,
                    hovered: enabled && response.hovered(),
                    focusable: enabled || self.focusable_disabled,
                },
            );
        }
        if !ui.is_rect_visible(rect) {
            return response;
        }
        let painter = ui.painter();
        let corner = rusty_theme::radius(tokens.radius_sm);
        // The highlight goes with the keys once they moved into the menu (RC-MENU-2.10).
        let keyed = level.is_some_and(|level| level.focus == MenuFocus::Row);
        let highlighted =
            enabled && (self.highlight || response.has_focus() || (response.hovered() && !keyed));
        if response.is_pointer_button_down_on() && enabled {
            painter.rect_filled(rect, corner, theme.pressed());
        } else if highlighted {
            painter.rect_filled(rect, corner, theme.hover());
        }
        if focus_visible(&response) {
            paint_focus_inset(painter, rect, corner, &theme);
        }
        let base = if self.tone == Tone::Danger {
            tokens.danger.color()
        } else {
            theme.text()
        };
        let fade = |color| theme.faded(color, enabled);
        let mut x = rect.min.x + padding_x;
        let top = rect.center().y - text_height / 2.0;
        let label_center_y = top + label.size().y / 2.0;
        let slot = |x: f32, side: f32| {
            Rect::from_center_size(pos2(x + 8.0, label_center_y), Vec2::splat(side))
        };
        if lead_check && self.checked == Some(true) {
            Glyph::Check.paint(painter, slot(x, 16.0), fade(theme.accent_ink()));
        }
        if let Some(glyph) = self.glyph {
            let x = if lead_check { x + LEAD } else { x };
            glyph.paint(painter, slot(x, 16.0), fade(base));
        }
        x += lead;
        let label_width = label.size().x;
        painter.galley(pos2(x, top), label.clone(), fade(base));
        let mut chip_x = x + label_width + 6.0;
        for (chip, size) in self.chips.iter().zip(&chip_sizes) {
            let rect = Rect::from_min_size(pos2(chip_x, label_center_y - size.y / 2.0), *size);
            chip.paint(ui, rect);
            chip_x += size.x + 6.0;
        }
        if let Some(description) = description {
            let color = if highlighted { base } else { theme.muted() };
            painter.galley(
                pos2(x, top + label.size().y + 1.0),
                description,
                fade(color),
            );
        }
        let mut end = rect.max.x - padding_x;
        if self.checked.is_some() && self.check_at_end {
            if self.checked == Some(true) {
                let check =
                    Rect::from_center_size(pos2(end - 8.0, label_center_y), Vec2::splat(16.0));
                Glyph::Check.paint(painter, check, fade(theme.accent_ink()));
            }
            end -= END_CHECK;
        }
        if self.submenu {
            let glyph_rect =
                Rect::from_center_size(pos2(end - 7.0, label_center_y), Vec2::splat(14.0));
            Glyph::ChevronRight.paint(painter, glyph_rect, fade(theme.muted()));
            end -= ARROW;
        }
        if let (Some(badge), Some(size)) = (self.end_badge, end_badge_size) {
            let badge_rect =
                Rect::from_min_size(pos2(end - size.x, label_center_y - size.y / 2.0), size);
            badge.paint(ui, badge_rect);
            end -= size.x + 8.0;
        }
        if let Some(text) = end_text {
            let color = if highlighted { base } else { theme.muted() };
            let pos = Align2::RIGHT_CENTER
                .anchor_size(pos2(end, label_center_y), text.size())
                .min;
            painter.galley(pos, text, fade(color));
        }
        response
    }
}

/// Where keyboard focus is, as an open menu sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum MenuFocus {
    /// Nowhere.
    #[default]
    None,
    /// On the widget that opened the menu.
    Trigger,
    /// On a row of the menu, or of one opened from it.
    Row,
    /// Elsewhere: the menu's keys are not for it.
    Elsewhere,
}

/// What an open menu or submenu knows of itself while its rows are drawn, kept under its layer: a
/// row learns here that it is in a menu, and what choosing it does.
#[derive(Clone, Copy, Debug, Default)]
struct Level {
    /// Choosing a row closes the menu, with every menu it opened from (RC-MENU-3.2).
    close_on_select: bool,
    /// The widget that opened the first of the menus.
    trigger: Option<Id>,
    /// The menubar a menu belongs to; its submenus do not.
    bar: Option<Id>,
    focus: MenuFocus,
    /// The row to scroll to in this pass: the one a key moved focus to in the last one.
    reveal: Option<Id>,
}

/// A row as the keys see it.
#[derive(Clone, Debug)]
struct Row {
    id: Id,
    label: String,
    checked: bool,
    submenu: bool,
    hovered: bool,
    focusable: bool,
}

/// Lets the menu whose content `ui` draws move its keys to `response` as to a row of its own: an
/// item that draws itself, found by typing `label`.
pub(crate) fn note_item(ui: &Ui, response: &Response, label: &str, checked: bool) {
    if let Some(level) = Level::of(ui) {
        let row = Row {
            id: response.id,
            label: label.to_owned(),
            checked,
            submenu: false,
            hovered: response.hovered(),
            focusable: true,
        };
        level.row(ui, response, row);
    }
}

/// The row an opening menu starts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Start {
    First,
    Last,
    /// The checked row; without one the first, if `keyed`.
    Checked {
        keyed: bool,
    },
}

/// What a menu remembers from its opening to its closing, under its popup's id.
#[derive(Clone, Debug, Default)]
struct Opening {
    /// The last pass it showed in.
    seen: u64,
    /// What focus goes back to when it closes (RC-MENU-3.8).
    back: Option<Id>,
    /// The row to start on, once the rows can take focus.
    start: Option<Start>,
    reveal: Option<Id>,
    /// The row that had focus last, which a search moves on from.
    row: Option<Id>,
    typeahead: Typeahead,
}

impl Opening {
    fn id(popup: Id) -> Id {
        popup.with("rusty-components/menu-opening")
    }

    /// The opening of the menu `popup`, while it is open.
    fn get(ctx: &egui::Context, popup: Id) -> Option<Self> {
        let pass = ctx.cumulative_pass_nr();
        memory::load::<Self>(ctx, Self::id(popup)).filter(|opening| opening.seen + 1 >= pass)
    }

    fn change(ctx: &egui::Context, popup: Id, change: impl FnOnce(&mut Self)) {
        let pass = ctx.cumulative_pass_nr();
        let mut opening = Self::get(ctx, popup).unwrap_or_default();
        opening.seen = pass;
        change(&mut opening);
        memory::store(ctx, Self::id(popup), opening);
    }

    /// Whether `widget` is a row of an open menu.
    fn holds(ctx: &egui::Context, widget: Id) -> bool {
        ctx.read_response(widget)
            .is_some_and(|response| Self::get(ctx, response.layer_id.id).is_some())
    }

    /// Ends the opening of `popup` when it closed: focus that was in the menu, on its trigger or
    /// nowhere goes back, unless another menu opened instead (RC-MENU-3.8).
    fn end(ctx: &egui::Context, popup: Id) {
        let Some(opening) = Self::get(ctx, popup) else {
            return;
        };
        let focused = ctx.memory(egui::Memory::focused);
        let inside = focused
            .is_none_or(|focused| Some(focused) == opening.back || Self::holds(ctx, focused));
        let clicked = ctx.viewport(|viewport| viewport.interact_widgets.clicked);
        if let Some(clicked) = clicked.filter(|clicked| Self::holds(ctx, *clicked)) {
            keeper::ignore_click(ctx, clicked);
        }
        ctx.data_mut(|data| data.remove::<Self>(Self::id(popup)));
        if inside
            && !Popup::is_any_open(ctx)
            && let Some(back) = opening.back
        {
            keeper::give_back(ctx, back);
        }
    }
}

impl Level {
    fn new(close: PopupCloseBehavior, trigger: &Trigger<'_>) -> Self {
        Self {
            close_on_select: close == PopupCloseBehavior::CloseOnClick,
            trigger: Some(trigger.response.id),
            bar: trigger.bar,
            ..Self::default()
        }
    }

    fn id(layer: LayerId) -> Id {
        layer.id.with("rusty-components/menu-level")
    }

    fn rows_id(layer: LayerId) -> Id {
        layer.id.with("rusty-components/menu-rows")
    }

    /// The menu whose rows `ui` draws, if any.
    fn of(ui: &Ui) -> Option<Self> {
        memory::load(ui.ctx(), Self::id(ui.layer_id()))
    }

    /// Draws the rows of a menu's popup, then answers the keys that move among them.
    fn show(mut self, ui: &mut Ui, size: Size, content: &mut dyn FnMut(&mut Menu<'_>)) {
        let layer = ui.layer_id();
        let focused = ui.memory(egui::Memory::focused);
        self.focus = match focused {
            None => MenuFocus::None,
            focused if focused == self.trigger => MenuFocus::Trigger,
            Some(focused) if Opening::holds(ui.ctx(), focused) => MenuFocus::Row,
            Some(_) => MenuFocus::Elsewhere,
        };
        Opening::change(ui.ctx(), layer.id, |opening| {
            self.reveal = opening.reveal.take();
        });
        // A space typed during a search is a letter of it, not a press on the focused row.
        if focused.is_some()
            && let Some(opening) = Opening::get(ui.ctx(), layer.id)
            && opening.row == focused
        {
            opening.typeahead.hold_space(ui, TYPEAHEAD_PAUSE);
        }
        let id = Self::id(layer);
        memory::store(ui.ctx(), id, self);
        Menu::draw(ui, size, content);
        let rows = ui.data_mut(|data| {
            data.remove::<Self>(id);
            data.remove_temp::<Vec<Row>>(Self::rows_id(layer))
        });
        // The rows take focus once the popup knows its size.
        if !ui.is_sizing_pass()
            && ui.memory(|memory| memory.allows_interaction(layer))
            && let Some(rows) = rows
        {
            self.keys(ui, &rows);
        }
    }

    /// Notes `row` for the keys, and moves focus and the list with the pointer and the keys.
    fn row(&self, ui: &Ui, response: &Response, row: Row) {
        if response.gained_focus() || self.reveal == Some(row.id) {
            response.scroll_to_me_animation(None, egui::style::ScrollAnimation::none());
        }
        // The pointer takes focus along once the keys are in use, so one row is lit and the keys go
        // on from it (RC-MENU-2.10).
        if row.hovered
            && matches!(self.focus, MenuFocus::Row | MenuFocus::Trigger)
            && !response.has_focus()
            && ui.input(|input| {
                input
                    .events
                    .iter()
                    .any(|event| matches!(event, egui::Event::PointerMoved(_)))
            })
        {
            response.request_focus();
            ui.ctx().request_repaint();
        }
        if row.focusable {
            let id = Self::rows_id(ui.layer_id());
            ui.data_mut(|data| data.get_temp_mut_or_default::<Vec<Row>>(id).push(row));
        }
    }

    /// Moves focus among `rows` by Home, End, typed text and, from the row under the pointer, the
    /// arrows; egui answers the arrows from a focused row (RC-MENU-3.6, 3.7).
    fn keys(&self, ui: &Ui, rows: &[Row]) {
        let ctx = ui.ctx();
        let popup = ui.layer_id().id;
        let mut opening = Opening::get(ctx, popup).unwrap_or_default();
        let focused = ctx.memory(egui::Memory::focused);
        let at = rows.iter().position(|row| Some(row.id) == focused);
        let target = if let Some(start) = opening.start.take() {
            let checked = rows.iter().position(|row| row.checked);
            match start {
                Start::First => Some(0),
                Start::Last => Some(rows.len() - 1),
                Start::Checked { keyed } => checked.or(keyed.then_some(0)),
            }
        } else {
            let deepest = MenuState::is_deepest_open_sub_menu(ctx, popup);
            if at.is_none()
                && !(deepest && matches!(self.focus, MenuFocus::None | MenuFocus::Trigger))
            {
                return;
            }
            self.step(ui, rows, at, &mut opening.typeahead)
        };
        opening.row = target.or(at).and_then(|at| rows.get(at)).map(|row| row.id);
        if let Some(row) = target.and_then(|target| rows.get(target)) {
            opening.reveal = Some(row.id);
            ctx.memory_mut(|memory| {
                memory.move_focus(FocusDirection::None);
                memory.request_focus(row.id);
            });
            ctx.request_repaint();
        }
        memory::store(ctx, Opening::id(popup), opening);
    }

    /// The row a key of this pass moves to from `at`, or from nowhere.
    fn step(
        &self,
        ui: &Ui,
        rows: &[Row],
        at: Option<usize>,
        typeahead: &mut Typeahead,
    ) -> Option<usize> {
        let count = rows.len();
        let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        if pressed(Key::Home) {
            return Some(0);
        }
        if pressed(Key::End) {
            return Some(count - 1);
        }
        let hovered = rows.iter().position(|row| row.hovered);
        if at.is_none()
            && let Some(hovered) = hovered
        {
            if pressed(Key::ArrowDown) {
                return Some((hovered + 1) % count);
            }
            if pressed(Key::ArrowUp) {
                return Some((hovered + count - 1) % count);
            }
        }
        if let Some(bar) = self.bar {
            let on_submenu = at
                .and_then(|at| rows.get(at))
                .is_some_and(|row| row.submenu);
            let step = if pressed(Key::ArrowLeft) {
                Some(BarStep::Back)
            } else if !on_submenu && pressed(Key::ArrowRight) {
                Some(BarStep::On)
            } else {
                None
            };
            if let Some(step) = step {
                ui.memory_mut(|memory| memory.move_focus(FocusDirection::None));
                memory::store(ui.ctx(), bar.with("step"), step);
                return None;
            }
        }
        typeahead.step(
            ui,
            TYPEAHEAD_PAUSE,
            at.or(hovered).unwrap_or(count - 1),
            count,
            |index| rows.get(index).map(|row| row.label.as_str()),
        )
    }
}

/// The widget that opens a menu.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Trigger<'a> {
    response: &'a Response,
    /// Whether Arrow Down and Arrow Up on it open the menu.
    arrows: bool,
    /// Whether the menu starts on its checked row.
    checked: bool,
    bar: Option<Id>,
}

impl<'a> Trigger<'a> {
    /// A button that opens a menu by a press, Arrow Down or Arrow Up.
    pub(crate) fn new(response: &'a Response) -> Self {
        Self {
            response,
            arrows: true,
            checked: false,
            bar: None,
        }
    }

    /// Something else that has a menu, which the arrows leave alone.
    pub(crate) fn target(response: &'a Response) -> Self {
        Self {
            arrows: false,
            ..Self::new(response)
        }
    }

    /// The row a key opening the menu in this pass starts it on, and whether an arrow opens it
    /// (RC-MENU-3.7).
    fn opening(&self, open: bool) -> Option<(Start, bool)> {
        let response = self.response;
        if open || !response.enabled() {
            return None;
        }
        let first = if self.checked {
            Start::Checked { keyed: true }
        } else {
            Start::First
        };
        if response.clicked() {
            let by_pointer = response.clicked_by(egui::PointerButton::Primary);
            return match (by_pointer, self.checked) {
                (false, _) => Some((first, false)),
                (true, true) => Some((Start::Checked { keyed: false }, false)),
                (true, false) => None,
            };
        }
        if !self.arrows || !response.has_focus() {
            return None;
        }
        let ctx = &response.ctx;
        let pressed = |key| ctx.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        let start = if pressed(Key::ArrowDown) {
            first
        } else if pressed(Key::ArrowUp) {
            if self.checked { first } else { Start::Last }
        } else {
            return None;
        };
        ctx.memory_mut(|memory| memory.move_focus(FocusDirection::None));
        Some((start, true))
    }

    /// Tells assistive technology that it opens a menu and whether that is open: it is no toggle,
    /// though it draws pressed meanwhile (RC-MENU-3.10).
    fn describe(&self, popup: Id) {
        let ctx = &self.response.ctx;
        let open = Popup::is_id_open(ctx, popup);
        accesskit_node(ctx, self.response.id, &mut |node| {
            node.clear_toggled();
            node.set_expanded(open);
            node.set_has_popup(egui::accesskit::HasPopup::Menu);
        });
    }
}

/// What a menu's content draws into: rows, separators, section headers and submenus. Every
/// method adds to the menu's [`Ui`], which [`Menu::ui`] gives for anything else.
pub struct Menu<'u> {
    ui: &'u mut Ui,
    size: Size,
    lead: Lead,
}

/// Whether the rows of a menu keep room for a glyph or a check before their labels.
#[derive(Clone, Copy)]
struct Lead {
    /// What the last layout found.
    kept: bool,
    /// Whether a row of this layout has a mark there, or asks for its room.
    found: bool,
}

impl Lead {
    fn id(ui: &Ui) -> Id {
        ui.unique_id().with("rusty-components/menu-lead")
    }
}

impl<'u> Menu<'u> {
    fn new(ui: &'u mut Ui, size: Size) -> Self {
        ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
        let lead = Lead {
            kept: memory::load(ui.ctx(), Lead::id(ui)).unwrap_or(false),
            found: false,
        };
        Self { ui, size, lead }
    }

    /// Draws a menu's rows. One text edge for all of them: a row learns only from the last layout
    /// that another has a mark, so the menu is laid out again when that changes (RC-MENU-2.11).
    fn draw<R>(ui: &mut Ui, size: Size, content: impl FnOnce(&mut Menu<'_>) -> R) -> R {
        let mut menu = Menu::new(ui, size);
        let inner = content(&mut menu);
        let Lead { kept, found } = menu.lead;
        if kept != found {
            memory::store(ui.ctx(), Lead::id(ui), found);
            crate::common::lay_out_again(ui.ctx(), true, "a menu's mark column");
        }
        inner
    }

    /// `item` as a row of this menu, its label at the menu's text edge.
    fn row(&mut self, item: MenuItem) -> MenuItem {
        let mut item = item.size(self.size);
        if item.lead_width() > 0.0 {
            // Also an inset row, which asks for the room without a mark of its own.
            self.lead.found = true;
        } else {
            item.inset = self.lead.kept;
        }
        item
    }

    /// Draws a menu in place, in its overlay frame, rather than in a popup: for menus that are
    /// always open, such as a lab or a pinned palette.
    pub fn show_inline<R>(ui: &mut Ui, size: Size, content: impl FnOnce(&mut Menu<'_>) -> R) -> R {
        let theme = Theme::of(ui);
        overlay_frame(&theme)
            .show(ui, |ui| {
                ui.set_width(220.0);
                ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
                    Menu::draw(ui, size, content)
                })
                .inner
            })
            .inner
    }

    /// A menu's rows drawn in place without its frame, filling the width of `ui`.
    pub(crate) fn rows<R>(ui: &mut Ui, size: Size, content: impl FnOnce(&mut Menu<'_>) -> R) -> R {
        ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
            Menu::draw(ui, size, content)
        })
        .inner
    }

    /// The menu's ui.
    pub fn ui(&mut self) -> &mut Ui {
        self.ui
    }

    /// Adds a row; returns its response, which reports the click that also closes the menu.
    pub fn add(&mut self, item: MenuItem) -> Response {
        let item = self.row(item);
        self.ui.add(item)
    }

    /// Adds a command row.
    pub fn item(&mut self, label: impl Into<WidgetText>) -> Response {
        self.add(MenuItem::new(label))
    }

    /// Adds a checkable row bound to `checked`, which flips on click.
    pub fn checkbox(&mut self, checked: &mut bool, label: impl Into<WidgetText>) -> Response {
        let mut response = self.add(MenuItem::new(label).checked(*checked));
        if response.clicked() {
            *checked = !*checked;
            response.mark_changed();
        }
        response
    }

    /// Adds a row that picks `value` into `current`, checked while it is the current value.
    pub fn radio<T: PartialEq>(
        &mut self,
        current: &mut T,
        value: T,
        label: impl Into<WidgetText>,
    ) -> Response {
        let mut response = self.add(MenuItem::new(label).checked(*current == value));
        if response.clicked() && *current != value {
            *current = value;
            response.mark_changed();
        }
        response
    }

    /// A one-pixel border line between groups of rows.
    pub fn separator(&mut self) {
        let theme = Theme::of(self.ui);
        let rect = self
            .ui
            .allocate_response(vec2(0.0, 9.0), Sense::hover())
            .rect;
        self.ui.painter().hline(
            rect.x_range(),
            rect.center().y,
            egui::Stroke::new(1.0, theme.border()),
        );
    }

    /// A muted, strong header over a section of rows.
    pub fn section(&mut self, title: impl Into<String>) {
        let theme = Theme::of(self.ui);
        let text = galley(
            self.ui,
            title.into(),
            theme.font(theme.tokens.font_size_xs, Weight::Strong),
        );
        self.head_text(text, Role::Heading, 4.0, 6.0);
    }

    /// A muted `text` at the head of a section, `above` pixels down in a row `room` taller than it.
    fn head_text(&mut self, text: Arc<Galley>, role: Role, above: f32, room: f32) {
        let response = self.ui.allocate_response(
            vec2(text.size().x + 16.0, text.size().y + room),
            Sense::hover(),
        );
        info_labeled(&response, role, true, text.text());
        self.ui.painter().galley(
            response.rect.min + vec2(8.0, above),
            text,
            Theme::of(self.ui).muted(),
        );
    }

    /// Info text at the head of a section, after its title or alone, such as what the section's
    /// choices trade: muted, wrapping at a reading width instead of widening the menu, and read
    /// as a label (`MenuSection` `description`, RC-MENU-2.9).
    pub fn description(&mut self, text: impl Into<String>) {
        let theme = Theme::of(self.ui);
        // `.ui-menu-section__description { max-width: 34ch }` at the xs size.
        let wrap = (self.ui.available_width() - 16.0).clamp(120.0, 240.0);
        let job = LayoutJob::simple(
            text.into(),
            theme.font(theme.tokens.font_size_xs, Weight::Regular),
            theme.muted(),
            wrap,
        );
        let text = self.ui.fonts_mut(|fonts| fonts.layout_job(job));
        // `.ui-menu-section__header { padding: 4px 8px 2px }`, 6px above a leading description.
        self.head_text(text, Role::Label, 5.0, 8.0);
    }

    /// A row that opens a submenu to its side while hovered or chosen.
    pub fn submenu<R>(
        &mut self,
        item: MenuItem,
        content: impl FnOnce(&mut Menu<'_>) -> R,
    ) -> (Response, Option<R>) {
        let mut content = Some(content);
        let mut inner = None;
        let response = self.submenu_dyn(item, &mut |menu| {
            inner = content.take().map(|content| content(menu));
        });
        (response, inner)
    }

    /// [`Menu::submenu`]'s body, compiled once.
    fn submenu_dyn(&mut self, item: MenuItem, content: &mut dyn FnMut(&mut Menu<'_>)) -> Response {
        let size = self.size;
        let enabled = item.enabled;
        let item = self.row(item).submenu();
        let response = self.ui.add(item);
        // egui asks the response, which knows the ui's state but not the row's own.
        if !enabled {
            return response;
        }
        let theme = Theme::of(self.ui);
        let level = Level {
            bar: None,
            ..Level::of(self.ui).unwrap_or(Level {
                close_on_select: true,
                ..Level::default()
            })
        };
        SubMenu::new()
            .config(menu_config(theme))
            .show(self.ui, &response, |ui| {
                // A submenu aligns either its first or its last row with the trigger.
                // Fit the larger of those spans so the popup can flip to either side
                // without falling back over the parent. As for .ui-menu-popover, keep
                // 8 px clear of the window edge. Only the far side's 4 px padding and
                // border add to the rows: the near side's sits beside the trigger row.
                let window = ui.ctx().content_rect();
                let row = crate::common::layer::on_screen(
                    &response.ctx,
                    response.layer_id,
                    response.rect,
                );
                let span = (window.bottom() - row.top()).max(row.bottom() - window.top());
                let room = (span - 8.0 - 5.0).max(ui.spacing().interact_size.y);
                // The popup's first pass is capped at egui's default area height (400).
                ui.set_max_height(room);
                egui::ScrollArea::vertical()
                    .max_height(room)
                    .show(ui, |ui| level.show(ui, size, content));
            });
        response
    }
}

/// The style menus open with: egui's popup frame drawn as an overlay frame.
fn menu_style(theme: Theme) -> impl Fn(&mut egui::Style) + Send + Sync + 'static {
    move |style: &mut egui::Style| {
        egui::containers::menu::menu_style(style);
        style.spacing.menu_margin = egui::Margin::same(4);
        style.visuals.window_fill = theme.raised();
        style.visuals.window_stroke = egui::Stroke::new(1.0, theme.border());
        style.visuals.menu_corner_radius = rusty_theme::radius(theme.tokens.radius);
        style.visuals.popup_shadow = rusty_theme::shadow(&theme);
        crate::common::keep_bars_shown(&mut style.spacing.scroll);
    }
}

/// Shows the menu `popup` of `trigger` if it is open, or opened by the trigger in this pass.
fn show_menu<R>(
    ui: &Ui,
    trigger: Trigger<'_>,
    popup: Popup<'_>,
    size: Size,
    min_width: f32,
    content: impl FnOnce(&mut Menu<'_>) -> R,
) -> Option<R> {
    show_menu_closing(
        ui,
        trigger,
        popup,
        (size, min_width),
        PopupCloseBehavior::CloseOnClick,
        content,
    )
}

/// [`show_menu`] with what closes it: choosing a row as well as a click outside
/// ([`PopupCloseBehavior::CloseOnClick`]), or a click outside alone.
pub(crate) fn show_menu_closing<R>(
    ui: &Ui,
    trigger: Trigger<'_>,
    popup: Popup<'_>,
    sizes: (Size, f32),
    close: PopupCloseBehavior,
    content: impl FnOnce(&mut Menu<'_>) -> R,
) -> Option<R> {
    show_menu_placed(ui, trigger, popup, sizes, close, (4.0, 1.0), content)
}

/// [`show_menu_closing`] `gap` pixels from its anchor, its frame and rows at `opacity`.
pub(crate) fn show_menu_placed<R>(
    ui: &Ui,
    trigger: Trigger<'_>,
    popup: Popup<'_>,
    sizes: (Size, f32),
    close: PopupCloseBehavior,
    look: (f32, f32),
    content: impl FnOnce(&mut Menu<'_>) -> R,
) -> Option<R> {
    let mut content = Some(content);
    let mut inner = None;
    show_menu_placed_dyn(ui, trigger, popup, sizes, close, look, &mut |menu| {
        inner = content.take().map(|content| content(menu));
    })?;
    inner
}

/// [`show_menu_placed`]'s body, compiled once: egui's generic popup and scroll area are not
/// copied per menu.
fn show_menu_placed_dyn(
    ui: &Ui,
    trigger: Trigger<'_>,
    popup: Popup<'_>,
    (size, min_width): (Size, f32),
    close: PopupCloseBehavior,
    (gap, opacity): (f32, f32),
    content: &mut dyn FnMut(&mut Menu<'_>),
) -> Option<Response> {
    let theme = Theme::of(ui);
    close_when_left(&popup);
    // The popover scrolls a menu taller than the room on the side it opens
    // (`.ui-menu-popover { overflow: auto }`): the side of its anchor with more room, 8 px clear of
    // the window's edge, less the frame's 4 px padding and border. Measured from the anchor, not
    // from where the menu stands, which depends on its height in turn (RC-MENU-1.2).
    let window = ui.ctx().content_rect();
    let reach = popup.get_anchor_rect().map_or(window.height(), |anchor| {
        (window.bottom() - anchor.bottom()).max(anchor.top() - window.top()) - gap
    });
    let room = (reach - 8.0 - 10.0).max(ui.spacing().interact_size.y * 3.0);
    let popup = menu_popup(
        popup,
        overlay_frame(&theme).multiply_with_opacity(opacity),
        theme,
    )
    .close_behavior(outside(close))
    .gap(gap);
    show_popup(trigger, ui.is_enabled(), popup, &mut |ui| {
        ui.multiply_opacity(opacity);
        ui.set_min_width(min_width);
        // The popup's first pass is capped at egui's default area height (400).
        ui.set_max_height(room);
        let level = Level::new(close, &trigger);
        scrolling_rows(ui, (room, min_width), Some(level), size, content);
    })
}

/// The rows of a menu, at least `min_width` wide, scrolling past `room`: those of a popup's
/// `level`, or without one those of a menu drawn in place.
fn scrolling_rows(
    ui: &mut Ui,
    (room, min_width): (f32, f32),
    level: Option<Level>,
    size: Size,
    content: &mut dyn FnMut(&mut Menu<'_>),
) {
    egui::ScrollArea::vertical()
        .max_height(room)
        .auto_shrink([true, true])
        .show(ui, |ui| {
            ui.set_min_width(min_width);
            match level {
                Some(level) => level.show(ui, size, content),
                None => Menu::draw(ui, size, content),
            }
        });
}

/// Where a menu that grows its anchor's band draws: ui-components' dock user menu over a panel
/// that holds it (`.ui-dock-panel-user-menu__popover:not([data-compact])`).
pub(crate) struct Band {
    /// What it may draw in: the panel above the anchor, so it never covers the anchor.
    pub(crate) clip: Rect,
    /// Its rows' height at most before they scroll: the room left in the panel.
    pub(crate) room: f32,
    /// How far it is open, from 0 to 1; it fades with it.
    pub(crate) openness: f32,
}

/// A menu popup drawn as the band above its anchor grown upward: the panel's surface, a top
/// line and no corners or shadow, clipped to `band.clip` and faded to `band.openness`. The
/// caller places it (`gap`) to make it rise.
pub(crate) fn show_menu_band(
    ui: &Ui,
    trigger: Trigger<'_>,
    popup: Popup<'_>,
    (size, min_width): (Size, f32),
    band: &Band,
    content: &mut dyn FnMut(&mut Menu<'_>),
) -> Option<Response> {
    let theme = Theme::of(ui);
    let popup = menu_popup(popup, egui::Frame::NONE, theme)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside);
    let level = Level::new(PopupCloseBehavior::CloseOnClick, &trigger);
    show_popup(trigger, ui.is_enabled(), popup, &mut |ui| {
        band_body(ui, theme, (size, min_width), band, Some(level), content);
    })
}

/// A band menu leaving: drawn at `top_left` without taking input, as the popover still draws
/// while `[data-exiting]` plays.
pub(crate) fn show_menu_band_leaving(
    ctx: &egui::Context,
    id: Id,
    top_left: egui::Pos2,
    (size, min_width): (Size, f32),
    band: &Band,
    content: &mut dyn FnMut(&mut Menu<'_>),
) {
    let theme = Theme::of_ctx(ctx);
    egui::Area::new(id)
        .order(egui::Order::Foreground)
        .fixed_pos(top_left)
        .interactable(false)
        .sizing_pass(false)
        .fade_in(false)
        .show(ctx, |ui| {
            menu_style(theme)(ui.style_mut());
            band_body(ui, theme, (size, min_width), band, None, content);
        });
}

/// The band's surface, rows and top line.
fn band_body(
    ui: &mut Ui,
    theme: Theme,
    (size, min_width): (Size, f32),
    band: &Band,
    level: Option<Level>,
    content: &mut dyn FnMut(&mut Menu<'_>),
) {
    ui.shrink_clip_rect(band.clip);
    ui.multiply_opacity(band.openness);
    // `border-block-start: 1px` over the menu's 4 px padding.
    let margin = egui::Margin {
        left: 4,
        right: 4,
        top: 5,
        bottom: 4,
    };
    let rect = egui::Frame::new()
        .fill(theme.surface())
        .inner_margin(margin)
        .show(ui, |ui| {
            ui.set_min_width(min_width);
            ui.set_max_width(min_width);
            let room = band.room.max(ui.spacing().interact_size.y);
            scrolling_rows(ui, (room, min_width), level, size, content);
        })
        .response
        .rect;
    ui.painter().hline(
        rect.x_range(),
        rect.top() + 0.5,
        egui::Stroke::new(1.0, theme.border()),
    );
}

/// A menu popup's frame, style and the menu tag egui's menus read.
fn menu_popup(popup: Popup<'_>, frame: egui::Frame, theme: Theme) -> Popup<'_> {
    popup.frame(frame).style(menu_style(theme)).info(
        UiStackInfo::new(UiKind::Menu)
            .with_tag_value(MenuConfig::MENU_CONFIG_TAG, menu_config(theme)),
    )
}

/// Shows the menu `popup` of `trigger`, drawn by `body`: every menu but a submenu opens, closes and
/// gives focus back here.
///
/// An open menu closes on Escape before it draws, and takes the key: egui's popup would leave it
/// for the dialog around the menu, which then closed as well (RC-OVERLAY-2.1). It also closes when
/// its trigger, or the ui around it, is disabled (RC-MENU-3.9).
fn show_popup(
    trigger: Trigger<'_>,
    enabled: bool,
    popup: Popup<'_>,
    body: &mut dyn FnMut(&mut Ui),
) -> Option<Response> {
    let ctx = popup.ctx().clone();
    let id = popup.get_id();
    let open = popup.is_open();
    let enabled = enabled && trigger.response.enabled();
    if open && (!enabled || ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)))
    {
        Popup::close_id(&ctx, id);
        Opening::end(&ctx, id);
        ctx.request_repaint();
        return None;
    }
    let opening = trigger.opening(open);
    let popup = match opening {
        Some((_, true)) => popup.open_memory(Some(egui::SetOpenCommand::Bool(true))),
        _ => popup,
    };
    let focused = ctx.memory(egui::Memory::focused);
    #[cfg(feature = "conversation")]
    let opens = Opening::get(&ctx, id).is_none();
    let shown = popup.show(|ui| {
        Opening::change(&ctx, id, |state| {
            // The trigger, if it can take focus; else what had it.
            if state.back.is_none() {
                let trigger = trigger.response;
                state.back = trigger
                    .sense
                    .is_focusable()
                    .then_some(trigger.id)
                    .or(focused);
            }
            if let Some((start, _)) = opening {
                state.start = Some(start);
            }
        });
        body(ui);
    });
    let shown = shown.map(|inner| inner.response);
    if let Some(menu) = &shown {
        keep_over(&ctx, menu.layer_id, trigger.response.layer_id);
    }
    #[cfg(feature = "conversation")]
    if opens && shown.is_some() {
        memory::store(&ctx, opened_id(), Opened(ctx.cumulative_frame_nr()));
    }
    if shown.as_ref().is_none_or(Response::should_close) {
        Opening::end(&ctx, id);
    }
    shown
}

/// The frame in which a menu opened last.
#[cfg(feature = "conversation")]
#[derive(Clone, Copy)]
struct Opened(u64);

#[cfg(feature = "conversation")]
fn opened_id() -> Id {
    Id::unique("rusty-components/menu-opened")
}

/// `target`, or where a secondary click of this frame landed on what stands inside it, such as its
/// text, `target` as clicked itself: for a part of a page whose menu opens anywhere on it. A click
/// that opened the menu of something inside, or that a text field took, is not its own.
#[cfg(feature = "conversation")]
pub(crate) fn clicked_within(target: &Response) -> Response {
    let ctx = &target.ctx;
    let mut target = target.clone();
    let inside = target.contains_pointer() && ctx.input(|input| input.pointer.secondary_clicked());
    if inside {
        let opened = memory::load::<Opened>(ctx, opened_id())
            .is_some_and(|Opened(frame)| frame == ctx.cumulative_frame_nr());
        let in_field = ctx
            .interaction_snapshot(|snapshot| snapshot.clicked)
            .filter(|clicked| *clicked != target.id)
            .and_then(|clicked| ctx.read_response(clicked))
            .is_some_and(|clicked| clicked.sense.is_focusable() && clicked.sense.senses_drag());
        target
            .flags
            .set(egui::response::Flags::CLICKED, !opened && !in_field);
    }
    target
}

/// The style of our menus, closed by egui on a click outside only: a chosen row closes its menu.
fn menu_config(theme: Theme) -> MenuConfig {
    MenuConfig::new()
        .style(menu_style(theme))
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
}

/// The clicks egui closes a menu on: never one on the menu itself, whose rows decide.
fn outside(close: PopupCloseBehavior) -> PopupCloseBehavior {
    match close {
        PopupCloseBehavior::CloseOnClick => PopupCloseBehavior::CloseOnClickOutside,
        other @ (PopupCloseBehavior::CloseOnClickOutside | PopupCloseBehavior::IgnoreClicks) => {
            other
        }
    }
}

/// Closes the menu once Tab took the keyboard out of it and its submenus to another widget
/// (RC-MENU-3.2). Tab still walks its rows.
fn close_when_left(popup: &Popup<'_>) {
    if !popup.is_open() {
        return;
    }
    let ctx = popup.ctx();
    let mut layers = vec![popup.get_id()];
    while let Some(open) = layers
        .last()
        .and_then(|menu| MenuState::from_id(ctx, *menu, |state| state.open_item))
    {
        layers.push(open);
    }
    if focus_moved_out(ctx, &layers, &[], true) {
        Popup::close_id(ctx, popup.get_id());
        ctx.request_repaint();
    }
}

/// Closes the menu of a trigger that has scrolled out of sight (RC-OVERLAY-1.7).
fn close_out_of_sight(trigger: &Response) {
    let popup_id = Popup::default_response_id(trigger);
    if Popup::is_id_open(&trigger.ctx, popup_id) && out_of_sight(trigger) {
        Popup::close_id(&trigger.ctx, popup_id);
        trigger.ctx.request_repaint();
    }
}

/// A context menu popup (by pointer or keys), at least 180 px wide, compiled once. It stands over
/// its target, so it has the window's height, 8 px clear of its edges, before it scrolls
/// (RC-MENU-4.1).
fn show_context_dyn(
    response: &Response,
    popup: Popup<'_>,
    size: Size,
    content: &mut dyn FnMut(&mut Menu<'_>),
) -> Option<Response> {
    let ctx = &response.ctx;
    let theme = Theme::of_ctx(ctx);
    close_when_left(&popup);
    let trigger = Trigger::target(response);
    let level = Level::new(PopupCloseBehavior::CloseOnClick, &trigger);
    let room = ctx.content_rect().height() - 16.0 - 10.0;
    let popup = menu_popup(popup, overlay_frame(&theme), theme)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside);
    show_popup(trigger, true, popup, &mut |ui| {
        ui.set_min_width(180.0);
        ui.set_max_height(room);
        scrolling_rows(ui, (room, 180.0), Some(level), size, &mut |menu| {
            // Until its rows' owner names it.
            name_menu(menu, crate::strings::CONTEXT_MENU);
            content(menu);
        });
    })
}

/// A button that opens a menu under it (RC-MENU-3). The trigger shows as selected while the
/// menu is open.
#[must_use = "show it with `.show(ui, |menu| ...)`"]
pub struct DropdownMenu {
    trigger: Button,
    size: Size,
    chevron: bool,
    close_on_select: bool,
}

impl DropdownMenu {
    /// A menu opened by a secondary button labelled `label`, with a chevron.
    pub fn new(label: impl Into<WidgetText>) -> Self {
        Self::from_button(Button::new(label))
    }

    /// A menu opened by `trigger`, drawn as given; an icon button makes a "more" menu.
    pub fn from_button(trigger: Button) -> Self {
        Self {
            trigger,
            size: Size::Md,
            chevron: true,
            close_on_select: true,
        }
    }

    setters! {
        /// The size of the menu's rows.
        size(size: Size) = size;
        /// Whether a labelled trigger ends in a chevron; on by default.
        chevron(chevron: bool) = chevron;
        /// Whether choosing a row closes the menu (`shouldCloseOnSelect`); on by default. Turn it
        /// off for a menu of options the reader turns on and off one after another (RC-MENU-3.4).
        close_on_select(close_on_select: bool) = close_on_select;
    }

    /// Shows the trigger, and the menu while open. Returns the trigger's response and, while the
    /// menu is open, what `content` returned.
    pub fn show<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut Menu<'_>) -> R,
    ) -> (Response, Option<R>) {
        let popup_id = ui.next_auto_id().with("popup");
        let open = Popup::is_id_open(ui.ctx(), popup_id);
        let mut trigger = self.trigger.selected(open);
        if self.chevron && !trigger.is_icon_only() {
            // `.ui-dropdown-menu__caret` turns half a turn while open (RC-MENU-3.5).
            trigger = trigger.end_glyph(Glyph::ChevronDown).turned(open);
        }
        let enabled = trigger.is_enabled();
        let mut response = ui.add(trigger);
        // A button's own disabled state is not the ui's, which its response tells.
        if !enabled {
            response.flags.remove(egui::response::Flags::ENABLED);
        }
        close_out_of_sight(&response);
        let close = if self.close_on_select {
            PopupCloseBehavior::CloseOnClick
        } else {
            PopupCloseBehavior::CloseOnClickOutside
        };
        let trigger = Trigger::new(&response);
        let inner = show_menu_closing(
            ui,
            trigger,
            Popup::menu(&response),
            (self.size, 180.0),
            close,
            content,
        );
        trigger.describe(popup_id);
        (response, inner)
    }
}

/// Opens a menu when `response` is right-clicked, at the pointer, or, while it has focus, by
/// Shift+F10 or the Context Menu key, below it (RC-MENU-4).
pub fn context_menu<R>(response: &Response, content: impl FnOnce(&mut Menu<'_>) -> R) -> Option<R> {
    context_menu_keyed(response, response.has_focus(), content)
}

/// The context menu of `response` by the pointer alone, for a widget that reads the keys itself.
/// With `on_first_row` the focus starts on its first row, as in one the keys open.
pub(crate) fn pointer_context_menu<R>(
    response: &Response,
    on_first_row: bool,
    content: impl FnOnce(&mut Menu<'_>) -> R,
) -> Option<R> {
    let mut content = Some(content);
    let mut inner = None;
    if on_first_row && response.secondary_clicked() {
        Opening::change(
            &response.ctx,
            Popup::default_response_id(response),
            |opening| opening.start = Some(Start::First),
        );
    }
    let popup = Popup::context_menu(response);
    show_context_dyn(response, popup, Size::Md, &mut |menu| {
        inner = content.take().map(|content| content(menu));
    })?;
    inner
}

/// Makes the open menu `popup` give the focus back to `widget` as it closes, for one that takes the
/// focus only once its menu is open.
pub(crate) fn give_back_to(ctx: &egui::Context, popup: Id, widget: Id) {
    Opening::change(ctx, popup, |opening| opening.back = Some(widget));
}

/// Names a menu for assistive technology; called while its rows are drawn.
pub(crate) fn name_menu(menu: &mut Menu<'_>, label: &str) {
    describe_menu(menu, &mut |node| node.set_label(label));
}

/// Writes on a menu's own node: the popup's, around the frame and the scroll area its rows are in.
fn describe_menu(menu: &mut Menu<'_>, write: &mut dyn FnMut(&mut egui::accesskit::Node)) {
    let ui = menu.ui();
    if let Some(menu) = ui.stack().iter().find(|ui| ui.kind() == Some(UiKind::Menu)) {
        accesskit_node(ui.ctx(), menu.unique_id, write);
    }
}

/// Consumes either keyboard shortcut for the focused item's context menu.
pub(crate) fn context_menu_shortcut(ctx: &egui::Context, focused: bool) -> bool {
    focused
        && ctx.input_mut(|input| {
            input.consume_key(Modifiers::SHIFT, Key::F10)
                || input.consume_key(Modifiers::NONE, Key::Menu)
        })
}

pub(crate) fn keyed_context_menu_id(response: &Response) -> egui::Id {
    response.id.with("keyed-menu")
}

/// The context menu of `response` opened from the keyboard (Shift+F10): below it rather than at
/// the pointer; `open` opens it this pass (RC-MENU-4).
pub(crate) fn keyed_context_menu<R>(
    response: &Response,
    open: bool,
    content: impl FnOnce(&mut Menu<'_>) -> R,
) -> Option<R> {
    let mut content = Some(content);
    let mut inner = None;
    let popup = Popup::menu(response)
        .id(keyed_context_menu_id(response))
        .open_memory(open.then_some(egui::containers::SetOpenCommand::Bool(true)));
    if open {
        Opening::change(&response.ctx, keyed_context_menu_id(response), |opening| {
            opening.start = Some(Start::First);
        });
    }
    show_context_dyn(response, popup, Size::Md, &mut |menu| {
        inner = content.take().map(|content| content(menu));
    })?;
    inner
}

/// The context menu of `response`, opened by the pointer (a secondary click, at the pointer) or,
/// while `focused`, by Shift+F10 or the Context Menu key (below it), which it consumes
/// (RC-MENU-4). While neither menu is open and nothing opens one it returns at once. Returns what
/// `content` returned while a menu is open.
pub(crate) fn context_menu_keyed<R>(
    response: &Response,
    focused: bool,
    content: impl FnOnce(&mut Menu<'_>) -> R,
) -> Option<R> {
    let open_keys = context_menu_shortcut(&response.ctx, focused);
    context_menu_opened(response, open_keys, content)
}

/// The context menu of `response` for a widget that reads the keys itself: by the pointer, or below
/// it when `open_keys` opens it this pass. While neither menu is open and nothing opens one it
/// returns at once (RC-MENU-4).
pub(crate) fn context_menu_opened<R>(
    response: &Response,
    open_keys: bool,
    content: impl FnOnce(&mut Menu<'_>) -> R,
) -> Option<R> {
    let ctx = &response.ctx;
    // One that closed since it last drew still has its focus to give back.
    let open = |popup| Popup::is_id_open(ctx, popup) || Opening::get(ctx, popup).is_some();
    let by_pointer = response.secondary_clicked();
    if open_keys || (!by_pointer && open(keyed_context_menu_id(response))) {
        keyed_context_menu(response, open_keys, content)
    } else if by_pointer || open(Popup::default_response_id(response)) {
        pointer_context_menu(response, false, content)
    } else {
        None
    }
}

/// A row of menus, as at the top of a window: hovering another title while one menu is open
/// switches to it (RC-MENU-5).
#[derive(Default)]
#[must_use = "show it with `.show(ui, |bar| ...)`"]
pub struct Menubar {}

impl Menubar {
    /// An empty bar.
    pub fn new() -> Self {
        Self::default()
    }

    /// Shows the bar; `content` adds its menus with [`MenubarUi::menu`].
    pub fn show<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut MenubarUi<'_>) -> R,
    ) -> egui::InnerResponse<R> {
        let bar_id = ui.next_auto_id().with("menubar");
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            accesskit_node(ui.ctx(), ui.unique_id(), &mut |node| {
                node.set_role(Role::MenuBar);
            });
            let roves = rove::begin(ui, bar_id, rove::Rove { wraps: true });
            let mut bar = MenubarUi {
                ui,
                bar_id,
                menus: Vec::new(),
            };
            let inner = content(&mut bar);
            bar.step();
            roves.end(ui);
            inner
        })
    }
}

/// Left or Right in an open menu of a bar: to the title before or after (RC-MENU-5.2).
#[derive(Clone, Copy, Debug, Default)]
enum BarStep {
    Back,
    #[default]
    On,
}

/// What a [`Menubar`]'s content adds its menus to.
pub struct MenubarUi<'u> {
    ui: &'u mut Ui,
    bar_id: Id,
    /// The menus of the bar, in order.
    menus: Vec<Id>,
}

impl MenubarUi<'_> {
    /// Opens the menu beside the open one when a key asked for it, with the next pass.
    fn step(&self) {
        let ui = &*self.ui;
        let step = ui.data_mut(|data| data.remove_temp::<BarStep>(self.bar_id.with("step")));
        let open: Option<Id> = memory::load(ui.ctx(), self.bar_id);
        let count = self.menus.len();
        let at = self.menus.iter().position(|menu| Some(*menu) == open);
        if let (Some(step), Some(at)) = (step, at) {
            let next = match step {
                BarStep::Back => (at + count - 1) % count,
                BarStep::On => (at + 1) % count,
            };
            let Some(&next) = self.menus.get(next) else {
                return;
            };
            memory::store(ui.ctx(), self.bar_id.with("next"), next);
            ui.ctx().request_repaint();
        }
    }

    /// A menu titled `title`.
    pub fn menu<R>(
        &mut self,
        title: impl Into<WidgetText>,
        content: impl FnOnce(&mut Menu<'_>) -> R,
    ) -> Option<R> {
        let ui = &mut *self.ui;
        let popup_id = ui.next_auto_id().with("popup");
        let open = Popup::is_id_open(ui.ctx(), popup_id);
        let response = ui.add(
            Button::new(title)
                .variant(Variant::Ghost)
                .size(Size::Sm)
                .selected(open),
        );
        self.menus.push(popup_id);
        let trigger = Trigger {
            bar: Some(self.bar_id),
            ..Trigger::new(&response)
        };
        let mut popup = Popup::menu(&response);
        let next_id = self.bar_id.with("next");
        if memory::load::<Id>(ui.ctx(), next_id) == Some(popup_id) {
            ui.data_mut(|data| data.remove::<Id>(next_id));
            popup = popup.open_memory(Some(egui::SetOpenCommand::Bool(true)));
            Opening::change(ui.ctx(), popup_id, |opening| {
                opening.start = Some(Start::First);
            });
        }
        let open_in_bar: Option<Id> = memory::load(ui.ctx(), self.bar_id);
        if response.hovered()
            && !response.clicked()
            && let Some(other) = open_in_bar
            && other != popup_id
            && Popup::is_id_open(ui.ctx(), other)
        {
            Popup::close_id(ui.ctx(), other);
            popup = popup.open_memory(Some(egui::SetOpenCommand::Bool(true)));
        }
        let inner = show_menu(ui, trigger, popup, Size::Md, 180.0, content);
        trigger.describe(popup_id);
        accesskit_node(ui.ctx(), response.id, &mut |node| {
            node.set_role(Role::MenuItem);
        });
        if inner.is_some() {
            memory::store(ui.ctx(), self.bar_id, popup_id);
        }
        inner
    }
}

/// A dropdown that picks one of `options` into `current`: a button showing the current option's
/// label, and a list of the options with a check on the current one (RC-SELECT-1).
#[must_use = "add it with `ui.add(select)`"]
pub struct Select<'a, T: PartialEq + Clone> {
    current: &'a mut T,
    options: Vec<(T, String)>,
    size: Size,
    width: Option<f32>,
    placeholder: String,
    label: Option<String>,
    edge: Option<Color32>,
    read_only: bool,
}

impl<'a, T: PartialEq + Clone> Select<'a, T> {
    /// A dropdown over `options`, picking into `current`.
    pub fn new<L: Into<String>>(
        current: &'a mut T,
        options: impl IntoIterator<Item = (T, L)>,
    ) -> Self {
        Self {
            current,
            options: options
                .into_iter()
                .map(|(value, label)| (value, label.into()))
                .collect(),
            size: Size::Md,
            width: None,
            placeholder: "Select…".to_owned(),
            label: None,
            edge: None,
            read_only: false,
        }
    }

    setters! {
        /// The control size.
        size(size: Size) = size;
        /// The button's width; the widest option's by default, so picking never resizes it.
        width(width: f32) = crate::layout::bound(width);
        /// Names the dropdown for assistive technology, which reads the current option as its value; by
        /// default the option is the name too (RC-SELECT-1.5).
        label(label: impl Into<String>) = Some(label.into());
        /// What the button shows when `current` is none of the options.
        placeholder(placeholder: impl Into<String>) = placeholder.into();
    }

    /// Borders the button in the tone of the field around it, instead of its own.
    pub(crate) fn edge(mut self, edge: Option<Color32>) -> Self {
        self.edge = edge;
        self
    }

    /// Keeps the button focusable, dashed, and its list closed.
    pub(crate) fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }
}

impl<T: PartialEq + Clone> Widget for Select<'_, T> {
    fn ui(mut self, ui: &mut Ui) -> Response {
        self.read_only |= crate::form::read_only(ui);
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let popup_id = ui.next_auto_id().with("popup");
        let open = Popup::is_id_open(ui.ctx(), popup_id);
        let selected = self.options.iter().find(|(value, _)| value == self.current);
        let shown = selected.map_or(self.placeholder.as_str(), |(_, label)| label.as_str());
        let font = theme.control_font(self.size, Weight::Regular);
        let widest = self
            .options
            .iter()
            .map(|(_, label)| label.as_str())
            .chain([self.placeholder.as_str()])
            .map(|label| galley(ui, label, font.clone()).size().x)
            .fold(0.0, f32::max);
        let icon = self.size.icon_size(tokens);
        let padding = 10.0;
        let width = self.width.unwrap_or(widest + 6.0 + icon + padding * 2.0);
        let height = self.size.control_height(tokens);
        let (rect, response) = ui.allocate_exact_size(
            vec2(width, height),
            crate::common::click_sense(ui.is_enabled()),
        );
        let mut response = crate::common::press::once(response);
        let mut cut = false;
        widget_info(&response, &|| {
            let mut info = WidgetInfo::labeled(
                Role::ComboBox,
                ui.is_enabled(),
                self.label.as_deref().unwrap_or(shown),
            );
            info.current_text_value = Some(shown.to_owned());
            info
        });
        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            let corner = rusty_theme::radius(tokens.radius);
            let enabled = ui.is_enabled();
            let fill = if open || response.hovered() && !self.read_only {
                Theme::mix(theme.surface(), theme.text(), tokens.tint_subtle)
            } else {
                theme.surface()
            };
            let fade = |color| theme.faded(color, enabled);
            let border = if let Some(edge) = self.edge {
                edge
            } else if open {
                theme.focus()
            } else {
                theme.border()
            };
            painter.rect_filled(rect, corner, fade(fill));
            let stroke = egui::Stroke::new(1.0, fade(border));
            crate::choice::paint_border(painter, rect, corner, stroke, self.read_only);
            // Up to the arrow, with the 6 px of its widest text before it (RC-SELECT-1.6).
            let room = (rect.width() - padding * 2.0 - icon - 6.0).max(0.0);
            let text = WidgetText::from(shown).into_galley(
                ui,
                Some(egui::TextWrapMode::Truncate),
                room,
                egui::FontSelection::FontId(font),
            );
            cut = text.elided;
            let color = if selected.is_some() {
                theme.text()
            } else {
                theme.muted()
            };
            let pos = Align2::LEFT_CENTER
                .anchor_size(pos2(rect.min.x + padding, rect.center().y), text.size())
                .min;
            painter.galley(pos, text, fade(color));
            let glyph_rect = Rect::from_center_size(
                pos2(rect.max.x - padding - icon / 2.0, rect.center().y),
                Vec2::splat(icon),
            );
            Glyph::ChevronDown.paint(painter, glyph_rect, fade(theme.muted()));
            if focus_visible(&response) {
                crate::common::paint_focus_halo(painter, rect, corner, &theme);
            }
        }
        if self.read_only {
            accesskit_node(ui.ctx(), response.id, &mut |node| node.set_read_only());
            Popup::close_id(ui.ctx(), popup_id);
            return response;
        }
        close_out_of_sight(&response);
        if cut && !open {
            response = crate::tooltip(response, shown);
        }
        let size = self.size;
        let trigger = Trigger {
            checked: true,
            ..Trigger::new(&response)
        };
        let popup = Popup::menu(&response);
        let picked = show_menu(ui, trigger, popup, size, rect.width(), |menu| {
            let mut picked = None;
            describe_menu(menu, &mut |node| {
                node.set_role(Role::ListBox);
                node.set_label(self.label.as_deref().unwrap_or(shown));
            });
            for (value, label) in &self.options {
                let row = menu.add(MenuItem::new(label.as_str()).option(value == self.current));
                if row.clicked() {
                    picked = Some(value.clone());
                }
            }
            picked
        })
        .flatten();
        trigger.describe(popup_id);
        accesskit_node(ui.ctx(), response.id, &mut |node| {
            node.set_has_popup(egui::accesskit::HasPopup::Listbox);
        });
        if let Some(value) = picked
            && *self.current != value
        {
            *self.current = value;
            response.mark_changed();
        }
        response
    }
}

#[cfg(all(test, feature = "data-views"))]
mod tests {
    use std::cell::Cell;

    use egui::Key;
    use egui_kittest::{Harness, kittest::Queryable as _};

    use super::*;

    // RC-MENU-4.1: a closed context menu makes no popup, however many widgets hang one on
    // themselves, and one its host closed gives the focus back.
    #[test]
    fn a_closed_context_menu_keeps_nothing() {
        let mut harness = Harness::new_ui(|ui| {
            for index in 0..3 {
                let row = ui.button(format!("Row {index}"));
                context_menu(&row, |menu| menu.item("Rename"));
            }
        });
        harness.run();
        harness.get_by_label("Row 1").focus();
        harness.key_press_modifiers(egui::Modifiers::SHIFT, Key::F10);
        harness.run();
        assert!(harness.get_by_label("Rename").is_focused());
        Popup::close_all(&harness.ctx);
        harness.run();
        assert!(harness.query_by_label("Rename").is_none());
        assert!(harness.get_by_label("Row 1").is_focused());
    }

    // RC-MENU-4: Shift+F10 on the focused widget opens its menu; while no menu is open the
    // entries are never built.
    #[test]
    fn keyed_context_menu_builds_entries_only_while_open() {
        let built = Cell::new(0);
        let mut harness = Harness::new_ui(|ui| {
            let target = ui.button("Target");
            context_menu_keyed(&target, target.has_focus(), |menu| {
                built.set(built.get() + 1);
                menu.item("Rename");
            });
        });
        harness.run();
        assert_eq!(built.get(), 0, "a closed menu builds nothing");
        harness.get_by_label("Target").focus();
        harness.run();
        assert_eq!(built.get(), 0);
        harness.key_press_modifiers(egui::Modifiers::SHIFT, Key::F10);
        harness.run();
        assert!(built.get() > 0);
        assert!(harness.query_by_label("Rename").is_some());
    }
}
