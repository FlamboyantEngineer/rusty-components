//! Input group: an input or a textarea with text and actions along its edges, in one frame
//! (`specs/INPUT-GROUP.md`, after ui-components' `InputGroup`).

use std::fmt;

use egui::{
    Align, Frame, Id, IdSalt, Layout, Margin, Rect, Response, RichText, Sense, Shape, TextEdit, Ui,
    UiBuilder, Widget, WidgetText, accesskit, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    Button, Glyph, Variant,
    field::{FrameState, ValidationStatus, frame_shapes},
};

/// The edge an addon sits on (`align` in ui-components).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AddonAlign {
    /// Before the control on its row: the default.
    #[default]
    InlineStart,
    /// After the control on its row.
    InlineEnd,
    /// A full-width row above the control.
    BlockStart,
    /// A full-width row below the control.
    BlockEnd,
}

type Addon<'a> = (AddonAlign, Box<dyn FnMut(&mut Ui) + 'a>);

/// An input or a textarea and its adjoining text or actions, framed as one control
/// (RC-INPUT-GROUP-1). Name the control with [`InputGroup::label`]. Pressing plain addon content
/// focuses the control; buttons in an addon keep their own presses.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// # let mut amount = String::new();
/// use rusty_components::{AddonAlign, InputGroup, InputGroupText};
/// ui.add(
///     InputGroup::input(&mut amount)
///         .label("Amount")
///         .addon(AddonAlign::InlineStart, |ui| {
///             ui.add(InputGroupText::new("$"));
///         }),
/// );
/// # });
/// ```
#[must_use = "add it with `ui.add(group)`"]
pub struct InputGroup<'a> {
    value: &'a mut String,
    multiline: bool,
    rows: usize,
    label: Option<String>,
    placeholder: Option<String>,
    size: Size,
    width: Option<f32>,
    invalid: bool,
    read_only: bool,
    enabled: bool,
    addons: Vec<Addon<'a>>,
    id_salt: Option<IdSalt>,
}

impl<'a> InputGroup<'a> {
    fn new(value: &'a mut String, multiline: bool) -> Self {
        Self {
            value,
            multiline,
            rows: 2,
            label: None,
            placeholder: None,
            size: Size::Md,
            width: None,
            invalid: false,
            read_only: false,
            enabled: true,
            addons: Vec::new(),
            id_salt: None,
        }
    }

    /// A group around a single-line input editing `value` (`InputGroupInput`).
    pub fn input(value: &'a mut String) -> Self {
        Self::new(value, false)
    }

    /// A group around a textarea editing `value` (`InputGroupTextarea`); Enter inserts a line.
    pub fn textarea(value: &'a mut String) -> Self {
        Self::new(value, true)
    }

    /// Adds an addon on `align`'s edge. Addons on one edge keep the order they were added in,
    /// which is their reading and Tab order.
    pub fn addon(mut self, align: AddonAlign, add: impl FnMut(&mut Ui) + 'a) -> Self {
        self.addons.push((align, Box::new(add)));
        self
    }

    /// The name assistive technology reads for the control.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Muted text shown while the control is empty.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// The rows a textarea shows at least.
    pub fn rows(mut self, rows: usize) -> Self {
        self.rows = rows.max(1);
        self
    }

    /// The control size: the input's height and type.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// The group's width; the space available by default.
    pub fn width(mut self, width: f32) -> Self {
        self.width = crate::layout::bound(width);
        self
    }

    /// Draws the frame in the danger color and marks the control invalid.
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    /// Keeps the text selectable but refuses edits.
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// Disables the control (the group's addons stay as the caller draws them).
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Names the group's kept state; its label, else its place, by default.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + fmt::Debug) -> Self {
        self.id_salt = Some(IdSalt::new(id_salt));
        self
    }
}

/// `.ui-input-group__addon { padding: 4px; gap: 4px }`.
const ADDON_PAD: f32 = 4.0;

impl Widget for InputGroup<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        crate::common::upright(ui, |ui| self.show_upright(ui))
    }
}

impl InputGroup<'_> {
    /// Draws it from its top left corner down.
    fn show_upright(mut self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let id = match (&self.id_salt, &self.label) {
            (Some(salt), _) => ui.make_persistent_id(salt),
            (None, Some(label)) => ui.make_persistent_id(("input-group", label)),
            (None, None) => ui.next_auto_id(),
        };
        let control_id = id.with("control");
        let enabled = self.enabled && ui.is_enabled();
        let width = self.width.unwrap_or_else(|| ui.available_width());
        let top_left = ui.cursor().min;
        let background = ui.painter().add(Shape::Noop);
        let remembered: Option<Rect> = ui.data(|data| data.get_temp(id.with("rect")));
        // The group takes presses on its plain parts before its addons' controls register over
        // them (RC-INPUT-GROUP-1.2).
        let hit_rect =
            remembered.unwrap_or_else(|| Rect::from_min_size(top_left, vec2(width, 0.0)));
        let hit = ui.interact(hit_rect, id.with("hit"), Sense::CLICK);

        let mut addons = std::mem::take(&mut self.addons);
        let mut y = top_left.y;
        y = block_addons(
            ui,
            &mut addons,
            AddonAlign::BlockStart,
            top_left.x,
            y,
            width,
        );

        let row_height = self.size.control_height(theme.tokens);
        let end_width: f32 = ui
            .data(|data| data.get_temp(id.with("end-width")))
            .unwrap_or(0.0);
        let row_top = y;
        let row = |left: f32, right: f32| {
            Rect::from_min_max(pos2(left, row_top), pos2(right, row_top + row_height))
        };
        // Inline start addons, left to right.
        let mut left = top_left.x + 1.0;
        let mut start_height = row_height;
        for (_, add) in addons
            .iter_mut()
            .filter(|(align, _)| *align == AddonAlign::InlineStart)
        {
            let used = addon_child(ui, row(left, top_left.x + width), add);
            left = used.max.x;
            start_height = start_height.max(used.height());
        }
        // The control, between the addons; the end addons' width is the last frame's, so they
        // lay out left to right after it and keep their Tab order.
        let control_right = top_left.x + width - 1.0 - end_width;
        let control_rect = row(left, control_right.max(left));
        let response = ui
            .add_enabled_ui(enabled, |ui| {
                self.control(ui, control_id, control_rect, &theme)
            })
            .inner;
        // Focus moves once the text edit has run, so it does not take the press as one outside it.
        if hit.clicked() && enabled {
            ui.memory_mut(|memory| memory.request_focus(control_id));
        }
        let control_height = response.rect.height().max(row_height);
        // Inline end addons.
        let mut right = control_rect.max.x;
        let mut end_height = row_height;
        for (_, add) in addons
            .iter_mut()
            .filter(|(align, _)| *align == AddonAlign::InlineEnd)
        {
            let used = addon_child(ui, row(right, top_left.x + width), add);
            right = used.max.x;
            end_height = end_height.max(used.height());
        }
        let measured_end = right - control_rect.max.x;
        if (measured_end - end_width).abs() > 0.5 {
            ui.data_mut(|data| data.insert_temp(id.with("end-width"), measured_end));
            ui.ctx().request_discard("input group end addons measured");
        }
        y = row_top + control_height.max(start_height).max(end_height);
        y = block_addons(ui, &mut addons, AddonAlign::BlockEnd, top_left.x, y, width);

        let rect = Rect::from_min_max(top_left, pos2(top_left.x + width, y));
        ui.data_mut(|data| data.insert_temp(id.with("rect"), rect));
        ui.allocate_rect(rect, Sense::hover());
        let state = FrameState {
            // `:has(> .ui-input-group__control:focus)`: any focus in the control.
            focused: response.has_focus(),
            status: if self.invalid {
                ValidationStatus::Invalid
            } else {
                ValidationStatus::Valid
            },
            disabled: !enabled,
            ..FrameState::default()
        };
        let corner = rusty_theme::radius(theme.tokens.radius);
        ui.painter().set(
            background,
            Shape::Vec(frame_shapes(rect, corner, &theme, state)),
        );
        ui.ctx()
            .accesskit_node_builder(id.with("hit"), |node| node.set_role(accesskit::Role::Group));
        response
    }
}

impl InputGroup<'_> {
    /// The input or textarea, frameless inside the group (`border: 0; background: transparent`),
    /// keeping its own padding (`.ui-input { padding: 0 8px }`, `.ui-textarea { padding: 6px 8px }`).
    fn control(&mut self, ui: &mut Ui, control_id: Id, rect: Rect, theme: &Theme) -> Response {
        let font = theme.control_font(self.size, Weight::Regular);
        let enabled = ui.is_enabled();
        let color = if enabled { theme.text() } else { theme.muted() };
        let inner = rect.shrink2(vec2(8.0, if self.multiline { 6.0 } else { 0.0 }));
        let line = crate::common::edit_line(ui, &font);
        let text_rect = if self.multiline {
            Rect::from_min_size(inner.min, vec2(inner.width(), f32::INFINITY))
        } else {
            Rect::from_min_size(
                pos2(inner.min.x, rect.center().y - line / 2.0),
                vec2(inner.width(), line),
            )
        };
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(text_rect)
                .layout(Layout::top_down(Align::Min)),
        );
        let hint = self
            .placeholder
            .as_ref()
            .map(|text| crate::common::placeholder(ui, text, &font, theme.muted()));
        let look = BareText {
            id: control_id,
            font: &font,
            color,
            width: inner.width(),
            hint: hint.as_ref(),
            enabled,
        };
        let rows = self.rows;
        crate::common::typing::before_edit(ui, control_id, self.value);
        let mut response = match (self.multiline, self.read_only) {
            (true, true) => bare_edit(TextEdit::multiline(&mut self.value.as_str()), &look)
                .desired_rows(rows)
                .show(&mut child),
            (true, false) => bare_edit(TextEdit::multiline(self.value), &look)
                .desired_rows(rows)
                .show(&mut child),
            (false, true) => {
                bare_edit(TextEdit::singleline(&mut self.value.as_str()), &look).show(&mut child)
            }
            (false, false) => bare_edit(TextEdit::singleline(self.value), &look).show(&mut child),
        }
        .response
        .response;
        if self.read_only {
            response = unchanged(response);
        }
        let used = child.min_rect().height() + if self.multiline { 12.0 } else { 0.0 };
        response.rect = Rect::from_min_size(rect.min, vec2(rect.width(), used.max(rect.height())));
        crate::common::reveal_focus(&response);
        let label = self.label.clone();
        let invalid = self.invalid;
        let read_only = self.read_only;
        ui.ctx().accesskit_node_builder(control_id, |node| {
            if let Some(label) = label {
                node.set_label(label);
            }
            if invalid {
                node.set_invalid(accesskit::Invalid::True);
            }
            if read_only {
                node.set_read_only();
            }
        });
        response
    }
}

/// How a frameless text edit inside another control's frame looks.
pub(crate) struct BareText<'f> {
    pub id: Id,
    pub font: &'f egui::FontId,
    pub color: egui::Color32,
    pub width: f32,
    pub hint: Option<&'f RichText>,
    pub enabled: bool,
}

/// Sets an egui text edit up without a frame or margin of its own, for a control that draws the
/// frame around it.
pub(crate) fn bare_edit<'t>(edit: TextEdit<'t>, look: &BareText<'_>) -> TextEdit<'t> {
    let edit = edit
        .id(look.id)
        .frame(Frame::NONE)
        .margin(Margin::ZERO)
        .font(look.font.clone())
        .text_color(look.color)
        .desired_width(look.width)
        .interactive(look.enabled);
    match look.hint {
        Some(hint) => edit.hint_text(hint.clone()),
        None => edit,
    }
}

/// The response of a read-only text edit: egui says a refused key changed its text, though nothing
/// did.
pub(crate) fn unchanged(mut response: Response) -> Response {
    response.flags.remove(egui::response::Flags::CHANGED);
    response
}

/// Lays the addons of a block edge out as full-width rows from `y`, returning where they end.
fn block_addons(
    ui: &mut Ui,
    addons: &mut [Addon<'_>],
    align: AddonAlign,
    x: f32,
    mut y: f32,
    width: f32,
) -> f32 {
    let height = Size::Md.control_height(Theme::of(ui).tokens);
    for (_, add) in addons.iter_mut().filter(|(edge, _)| *edge == align) {
        // A row as tall as a control, growing with what it holds.
        let rect = Rect::from_min_size(pos2(x + 1.0, y), vec2(width - 2.0, height));
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(rect.shrink(ADDON_PAD))
                .layout(Layout::left_to_right(Align::Center)),
        );
        child.spacing_mut().item_spacing = vec2(ADDON_PAD, 0.0);
        add(&mut child);
        y = child.min_rect().max.y.max(rect.max.y - ADDON_PAD) + ADDON_PAD;
    }
    y
}

/// One inline addon from the left of `rect`, centered on its row; returns the rect it used,
/// padding included.
fn addon_child(ui: &mut Ui, rect: Rect, add: &mut Box<dyn FnMut(&mut Ui) + '_>) -> Rect {
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect.shrink(ADDON_PAD))
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.spacing_mut().item_spacing = vec2(ADDON_PAD, 0.0);
    add(&mut child);
    let used = child.min_rect();
    Rect::from_min_max(
        rect.min,
        pos2(
            used.max.x + ADDON_PAD,
            rect.max.y.max(used.max.y + ADDON_PAD),
        ),
    )
}

/// Static text in an addon, such as a prefix or a unit (`InputGroupText`): muted, 0.875 of the
/// control's type.
#[must_use = "add it with `ui.add(text)`"]
pub struct InputGroupText {
    text: WidgetText,
}

impl InputGroupText {
    /// Addon text.
    pub fn new(text: impl Into<WidgetText>) -> Self {
        Self { text: text.into() }
    }
}

impl Widget for InputGroupText {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        // `.ui-input-group__text { color: var(--ref-muted); font-size: 0.875em }`.
        let font = theme.font(theme.tokens.font_size_md * 0.875, Weight::Regular);
        let text = RichText::new(self.text.text())
            .font(font)
            .color(theme.muted());
        ui.add(egui::Label::new(text).selectable(false))
    }
}

/// The compact buttons of an addon (`InputGroupButton`): ghost buttons, `xs` unless given `sm`.
pub struct InputGroupButton;

impl InputGroupButton {
    /// A text button.
    pub fn text(label: impl Into<WidgetText>) -> Button {
        Button::new(label).variant(Variant::Ghost).size(Size::Xs)
    }

    /// A square icon button named by `label`.
    pub fn icon(glyph: Glyph, label: impl Into<WidgetText>) -> Button {
        Button::icon(glyph, label)
            .variant(Variant::Ghost)
            .size(Size::Xs)
    }
}
