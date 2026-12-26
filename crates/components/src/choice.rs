//! Checkbox, radio, switch and segmented choice: picking among values (`specs/CHOICE.md`).

use std::sync::Arc;

use egui::{
    Align2, Color32, CornerRadius, CursorIcon, Galley, Id, Rect, Response, Role, Sense, Shape,
    Stroke, StrokeKind, Ui, Vec2, Widget, WidgetInfo, WidgetText, pos2, vec2,
};
use rusty_theme::{Flavor, Size, Theme, Weight};

use crate::common::rove::{Group, focus_clicked};
use crate::common::setters;
use crate::{
    Glyph,
    common::{
        access::accesskit_node, dashed_pill, focus_visible, galley, paint_focus_halo,
        paint_focus_inset, wrapping_galley,
    },
};

/// The outline ui-components draws 2 pixels off a focused mark (`outline-offset: 2px`).
pub(crate) fn paint_focus_outline(ui: &Ui, rect: Rect, corner: CornerRadius, theme: &Theme) {
    ui.painter().rect_stroke(
        rect.expand(4.0),
        CornerRadius::from(corner.nw.saturating_add(4)),
        Stroke::new(2.0, theme.focus()),
        StrokeKind::Inside,
    );
}

/// `--ref-shadcn-invalid-halo`: a 3 px ring of 20% danger round an invalid control.
fn paint_invalid_halo(painter: &egui::Painter, rect: Rect, corner: CornerRadius, theme: &Theme) {
    let halo = theme.tokens.danger_fill.color().gamma_multiply(0.2);
    painter.rect_stroke(rect, corner, Stroke::new(3.0, halo), StrokeKind::Outside);
}

/// `.ui-checkbox + .ui-checkbox, .ui-switch + .ui-switch { margin-inline-start: 16px }`: a
/// checkbox or switch placed straight after another of its kind on a row keeps 16 pixels more
/// from it. `kind` names the widget; the place after the last one is remembered per `Ui` for
/// the frame.
fn space_after_sibling(ui: &mut Ui, kind: &'static str) {
    let id = ui.scope_id().with(("rc-sibling", kind));
    let pass = ui.ctx().cumulative_pass_nr();
    let last: Option<(u64, egui::Pos2)> = crate::common::memory::recall_drawn(ui.ctx(), id);
    if ui.layout().main_dir() == egui::Direction::LeftToRight
        && last.is_some_and(|(at_pass, at)| at_pass == pass && at == ui.cursor().min)
    {
        ui.add_space(16.0);
    }
}

/// Remembers where the next sibling of `kind` would start (see [`space_after_sibling`]).
fn note_sibling(ui: &Ui, kind: &'static str) {
    let id = ui.scope_id().with(("rc-sibling", kind));
    let at = (ui.ctx().cumulative_pass_nr(), ui.cursor().min);
    crate::common::memory::keep_drawn(ui.ctx(), id, at);
}

/// What makes a mark-then-label row fill a list's width: its label ends in an ellipsis instead of
/// wrapping, before `trailing` in the muted small text at the row's end.
#[derive(Clone, Copy)]
pub(crate) struct FullRow<'a> {
    pub width: f32,
    pub trailing: Option<&'a str>,
}

/// `.ui-facet-list__count { padding-inline-start: 8px }`.
const TRAILING_GAP: f32 = 8.0;
/// `.ui-checkbox { gap: 6px }`.
pub(crate) const MARK_GAP: f32 = 6.0;

/// A mark before its label, in a row as tall as a control of `size` or as its wrapped label.
pub(crate) struct MarkRow<'l> {
    /// The id the row is pressed by, or `None` for the next one of the `Ui`.
    pub id: Option<Id>,
    pub size: Size,
    pub mark: Vec2,
    pub gap: f32,
    pub label: &'l WidgetText,
    pub weight: Weight,
    /// How the row fills a list's width, or `None` for one as wide as its parts.
    pub full: Option<FullRow<'l>>,
    pub sense: Sense,
    pub enabled: bool,
}

impl MarkRow<'_> {
    /// The text at the row's end, laid out.
    fn trailing(&self, ui: &Ui, theme: &Theme) -> Option<Arc<Galley>> {
        let text = self.full?.trailing?;
        let font = theme.font(theme.tokens.font_size_sm, Weight::Regular);
        Some(galley(ui, text, font))
    }

    /// Lays the label out in the room the row leaves beside the mark. `.ui-checkbox`: a label that
    /// wraps makes the row taller (RC-CHECKBOX-1.4).
    pub fn text(&self, ui: &Ui, theme: &Theme) -> Arc<Galley> {
        let font = theme.control_font(self.size, self.weight);
        let beside = self.mark.x + self.gap;
        let Some(full) = self.full else {
            let room = ui.available_width() - beside;
            return wrapping_galley(ui, self.label.clone(), font, room);
        };
        let end = self
            .trailing(ui, theme)
            .map_or(0.0, |text| text.size().x + TRAILING_GAP);
        self.label.clone().into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            (full.width - beside - end).max(0.0),
            egui::FontSelection::FontId(font),
        )
    }

    /// Allocates the row and paints its label, `text`; returns the mark's place and the row's
    /// response.
    pub fn show(&self, ui: &mut Ui, text: Arc<Galley>, theme: &Theme) -> (Rect, Response) {
        let has_label = !self.label.is_empty();
        let room = if has_label {
            self.gap + text.size().x
        } else {
            0.0
        };
        let height = self.size.control_height(theme.tokens).max(text.size().y);
        let width = self.full.map_or(self.mark.x + room, |full| full.width);
        let size = vec2(width, height);
        let (rect, response) = match self.id {
            Some(id) => {
                let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                (rect, ui.interact(rect, id, self.sense))
            }
            None => ui.allocate_exact_size(size, self.sense),
        };
        let response = crate::common::press::once(response);
        let mark = Rect::from_min_size(
            pos2(rect.min.x, rect.center().y - self.mark.y / 2.0),
            self.mark,
        );
        if ui.is_rect_visible(rect) {
            let fade = |color| theme.faded(color, self.enabled);
            if has_label {
                let pos = Align2::LEFT_CENTER
                    .anchor_size(pos2(mark.max.x + self.gap, rect.center().y), text.size())
                    .min;
                ui.painter().galley(pos, text, fade(theme.text()));
            }
            if let Some(text) = self.trailing(ui, theme) {
                let pos = Align2::RIGHT_CENTER
                    .anchor_size(rect.right_center(), text.size())
                    .min;
                ui.painter().galley(pos, text, fade(theme.muted()));
            }
        }
        (mark, response)
    }
}

/// The row of a checkbox, radio or switch on its own: its mark's place and its response.
fn mark_row(
    ui: &mut Ui,
    size: Size,
    mark: Vec2,
    gap: f32,
    (label, weight): (&WidgetText, Weight),
    theme: &Theme,
) -> (Rect, Response) {
    let enabled = ui.is_enabled();
    let row = MarkRow {
        weight,
        id: None,
        size,
        mark,
        gap,
        label,
        full: None,
        sense: crate::common::click_sense(enabled),
        enabled,
    };
    let text = row.text(ui, theme);
    row.show(ui, text, theme)
}

/// Paints a checkbox's `mark` in `state` with its focus outline.
pub(crate) fn paint_focused_mark(
    ui: &Ui,
    response: &Response,
    mark: Rect,
    state: CheckMark,
    theme: &Theme,
) {
    let corner = paint_checkbox_mark(ui, mark, state, theme);
    if focus_visible(response) {
        paint_focus_outline(ui, mark, corner, theme);
    }
}

/// The checkbox "Select `title`" of a list view's or a tree's row, drawn at `mark` in `state`.
/// It takes no focus: the row's keys select it.
pub(crate) fn row_check(
    ui: &Ui,
    id: egui::Id,
    mark: Rect,
    mut state: CheckMark,
    title: &str,
    theme: &Theme,
) -> Response {
    let sense = if state.enabled {
        Sense::CLICK
    } else {
        Sense::hover()
    };
    let check = ui.interact(mark.expand(2.0), id, sense);
    crate::common::access::widget_info(&check, &|| {
        let name = crate::strings::select_named(title);
        WidgetInfo::selected(Role::CheckBox, state.enabled, state.checked, name)
    });
    state.hovered = check.hovered();
    paint_checkbox_mark(ui, mark, state, theme);
    check
}

/// A checkbox before its label, flipping `checked` on click or Space (RC-CHECKBOX-1).
#[must_use = "add it with `ui.add(checkbox)`"]
pub struct Checkbox<'a> {
    checked: &'a mut bool,
    label: WidgetText,
    size: Size,
    indeterminate: bool,
    invalid: bool,
    read_only: bool,
}

impl<'a> Checkbox<'a> {
    /// A checkbox bound to `checked`.
    pub fn new(checked: &'a mut bool, label: impl Into<WidgetText>) -> Self {
        Self {
            checked,
            label: label.into(),
            size: Size::Md,
            indeterminate: false,
            invalid: false,
            read_only: false,
        }
    }

    /// Edges the box in dashes and leaves `checked` alone, for a set of answers shown again.
    pub(crate) fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    setters! {
        /// The control size.
        size(size: Size) = size;
        /// Shows a dash for a mixed state, such as a parent of checked and unchecked children. A
        /// click still flips `checked`.
        indeterminate(indeterminate: bool) = indeterminate;
        /// Draws the box in the danger color.
        invalid(invalid: bool) = invalid;
    }
}

impl Widget for Checkbox<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        space_after_sibling(ui, "checkbox");
        let response = self.draw(ui);
        note_sibling(ui, "checkbox");
        response
    }
}

impl Checkbox<'_> {
    fn draw(mut self, ui: &mut Ui) -> Response {
        self.read_only |= crate::form::read_only(ui);
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let side = self.size.mark_size(tokens);
        let (mark, mut response) = mark_row(
            ui,
            self.size,
            Vec2::splat(side),
            MARK_GAP,
            (&self.label, Weight::Regular),
            &theme,
        );
        if !self.read_only && crate::form::flips(ui, &response) {
            *self.checked = !*self.checked;
            response.mark_changed();
        }
        let checked = *self.checked;
        let enabled = ui.is_enabled();
        crate::common::access::widget_info(&response, &|| {
            WidgetInfo::selected(Role::CheckBox, enabled, checked, self.label.text())
        });
        if self.indeterminate || self.invalid {
            accesskit_node(ui.ctx(), response.id, &mut |node| {
                if self.indeterminate {
                    node.set_toggled(egui::accesskit::Toggled::Mixed);
                }
                if self.invalid {
                    node.set_invalid(egui::accesskit::Invalid::True);
                }
            });
        }
        if ui.is_rect_visible(mark) {
            let state = CheckMark {
                checked,
                indeterminate: self.indeterminate,
                edge: self.invalid.then(|| theme.tokens.danger.color()),
                hovered: response.hovered(),
                enabled,
                read_only: self.read_only,
            };
            paint_focused_mark(ui, &response, mark, state, &theme);
        }
        if self.read_only {
            return response;
        }
        response.on_hover_cursor(CursorIcon::PointingHand)
    }
}

/// What a checkbox mark shows.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CheckMark {
    pub checked: bool,
    pub indeterminate: bool,
    /// The border of an invalid or unsaved box, in place of its own.
    pub edge: Option<Color32>,
    pub hovered: bool,
    pub enabled: bool,
    pub read_only: bool,
}

/// Strokes the border of a control's `rect`, dashed while `dashed` (`border-style: dashed`).
pub(crate) fn paint_border(
    painter: &egui::Painter,
    rect: Rect,
    corner: CornerRadius,
    stroke: Stroke,
    dashed: bool,
) {
    if dashed {
        let mut shapes = Vec::new();
        crate::field::dashed_frame(&mut shapes, rect, corner, stroke);
        painter.extend(shapes);
    } else {
        painter.rect_stroke(rect, corner, stroke, StrokeKind::Inside);
    }
}

/// Paints the box of a checkbox or the track of a switch that is `on` or not: `rect` in
/// `fill` with the edge `stroke`, or with `dashes` along it where it is read-only.
fn paint_box(
    painter: &egui::Painter,
    (rect, corner): (Rect, CornerRadius),
    fill: egui::Color32,
    stroke: Stroke,
    on: bool,
    dashes: Option<Vec<Shape>>,
) {
    let Some(dashes) = dashes else {
        // One shape: the edge of a disabled box lies beside its see-through fill, not over it.
        painter.rect(rect, corner, fill, stroke, StrokeKind::Inside);
        return;
    };
    // The dashes share the fill's color while it is on: the fill keeps a pixel inside them, so
    // they show on either ground.
    let inset = if on { 2 } else { 0 };
    painter.rect_filled(rect.shrink(f32::from(inset)), corner - inset, fill);
    painter.extend(dashes);
}

/// Paints a checkbox's box and mark into `mark`, as [`Checkbox`] draws it, and returns its corner.
pub(crate) fn paint_checkbox_mark(
    ui: &Ui,
    mark: Rect,
    state: CheckMark,
    theme: &Theme,
) -> CornerRadius {
    let tokens = theme.tokens;
    let on = state.checked || state.indeterminate;
    let border = if let Some(edge) = state.edge {
        edge
    } else if on {
        theme.accent()
    } else if state.hovered && !state.read_only {
        theme.accent_ink()
    } else {
        theme.border_strong()
    };
    let fill = if on { theme.accent() } else { theme.canvas() };
    let fade = |color| theme.faded(color, state.enabled);
    let (fill, border) = (fade(fill), fade(border));
    let glyph = theme.faded_on(theme.on_fill(), state.enabled);
    // `border-radius: var(--ref-radius-sm)` (reference/checkbox.css), `var(--ref-radius-xs)`
    // (shadcn/checkbox.css), whose small radius would round the box to a radio.
    let corner = rusty_theme::radius(match theme.flavor {
        Flavor::Reference => tokens.radius_sm,
        Flavor::Shadcn => tokens.radius_xs,
    });
    let painter = ui.painter();
    let stroke = Stroke::new(1.0, border);
    let dashes = state.read_only.then(|| {
        let mut dashes = Vec::new();
        crate::field::dashed_frame(&mut dashes, mark, corner, stroke);
        dashes
    });
    paint_box(painter, (mark, corner), fill, stroke, on, dashes);
    let inner = mark.shrink(2.0);
    let marks = crate::common::mark_painter(ui);
    if state.indeterminate {
        Glyph::Minus.paint_with_width(&marks, inner, glyph, 2.5);
    } else if state.checked {
        Glyph::Check.paint_with_width(&marks, inner, glyph, 2.5);
    }
    corner
}

/// What a radio's mark shows.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct RadioMark {
    pub selected: bool,
    pub invalid: bool,
    pub hovered: bool,
    pub enabled: bool,
    pub read_only: bool,
}

/// Paints a radio's ring into `rect`, its transition named by the radio's `id`, and returns its
/// corner for the focus outline.
pub(crate) fn paint_radio_mark(
    ui: &Ui,
    id: Id,
    rect: Rect,
    look: RadioMark,
    theme: &Theme,
) -> CornerRadius {
    let side = rect.width();
    let fade = |color| theme.faded(color, look.enabled);
    let painter = ui.painter();
    // `transition: border-width var(--ref-duration-fast)`: the ring thickens from 1 px to
    // 30% of the mark as it is selected, and thins back; colors change at once
    // (RC-CHOICE-1.2).
    let thickness = crate::motion::toggle(
        ui.ctx(),
        id.with("ring"),
        look.selected,
        theme.tokens.duration_fast,
        crate::motion::Ease::Smooth,
    );
    // A browser cuts a border to whole pixels (RC-CHOICE-GROUP-1.5).
    let ppp = ui.pixels_per_point();
    let full = (side * 0.3 * ppp).floor() / ppp;
    let width = 1.0 + thickness * (full - 1.0);
    if look.selected {
        // `border: calc(size * 0.3) solid var(--ref-accent); background: var(--ref-on-fill)`.
        let accent = fade(theme.accent());
        let (mut disc, mut dot) = (side / 2.0, side / 2.0 - width);
        if look.read_only {
            // `border: 1px dashed var(--ref-accent)`, and the filled ring a pixel inside it
            // (`inset: 1px; border-width: calc(size * 0.3 - 1px)`): the edge and that pixel are
            // taken half from the ring and half from the dot.
            let stroke = Stroke::new(1.0, accent);
            painter.extend(dashed_pill(rect.shrink(0.5), stroke));
            disc -= 2.0;
            dot -= 1.0;
        }
        painter.circle_filled(rect.center(), disc, accent);
        let ink = theme.faded_on(theme.on_fill(), look.enabled);
        crate::common::mark_painter(ui).circle_filled(rect.center(), dot, ink);
    } else {
        let border = if look.invalid {
            theme.tokens.danger.color()
        } else if look.hovered {
            theme.accent_ink()
        } else {
            theme.border_strong()
        };
        painter.circle_filled(rect.center(), side / 2.0, fade(theme.canvas()));
        let stroke = Stroke::new(width, fade(border));
        if look.read_only {
            painter.extend(dashed_pill(rect.shrink(stroke.width / 2.0), stroke));
        } else {
            crate::common::paint_ring(
                painter,
                rect.center(),
                side / 2.0,
                Color32::TRANSPARENT,
                stroke,
            );
        }
    }
    CornerRadius::from((side / 2.0) as u8)
}

/// A radio button: picks `value` into `current` (RC-CHOICE-1). Lay several out in a row or a
/// column for a choice group.
#[must_use = "add it with `ui.add(radio)`"]
pub struct Radio<'a, T: PartialEq + Clone> {
    current: &'a mut T,
    value: T,
    label: WidgetText,
    size: Size,
    read_only: bool,
}

impl<'a, T: PartialEq + Clone> Radio<'a, T> {
    /// A radio that sets `current` to `value` when picked.
    pub fn new(current: &'a mut T, value: T, label: impl Into<WidgetText>) -> Self {
        Self {
            current,
            value,
            label: label.into(),
            size: Size::Md,
            read_only: false,
        }
    }

    /// The control size.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// Edges the ring in dashes and picks nothing (RC-CHOICE-1.3).
    pub(crate) fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }
}

impl<T: PartialEq + Clone> Widget for Radio<'_, T> {
    fn ui(self, ui: &mut Ui) -> Response {
        let locked = crate::form::read_only(ui);
        let look = RadioMark {
            selected: *self.current == self.value,
            read_only: self.read_only || locked,
            ..RadioMark::default()
        };
        let response = radio_core(ui, self.size, &self.label, look);
        if response.changed() {
            *self.current = self.value;
        }
        response
    }
}

/// The radio's drawing, shared by every value type: `look` says whether its value is the
/// current one and it is read-only; a pick of another value marks the response changed.
fn radio_core(ui: &mut Ui, size: Size, label: &WidgetText, look: RadioMark) -> Response {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let mark_side = size.mark_size(tokens);
    let label_look = (label, Weight::Regular);
    let (mark, mut response) = mark_row(
        ui,
        size,
        Vec2::splat(mark_side),
        MARK_GAP,
        label_look,
        &theme,
    );
    let picked = !look.read_only && crate::form::flips(ui, &response);
    if picked && !look.selected {
        response.mark_changed();
    }
    let selected = look.selected || picked;
    let enabled = ui.is_enabled();
    crate::common::access::widget_info(&response, &|| {
        WidgetInfo::selected(Role::RadioButton, enabled, selected, label.text())
    });
    if ui.is_rect_visible(mark) {
        let look = RadioMark {
            selected,
            hovered: response.hovered(),
            enabled,
            ..look
        };
        let corner = paint_radio_mark(ui, response.id, mark, look, &theme);
        if focus_visible(&response) {
            paint_focus_outline(ui, mark, corner, &theme);
        }
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// A switch's track width, track height and thumb, in pixels (RC-SWITCH-1.1).
pub(crate) fn switch_size(size: Size, flavor: Flavor) -> (f32, f32, f32) {
    if flavor == Flavor::Shadcn {
        // labs/shadcn/switch.css.
        return match size {
            Size::Xs => (24.0, 14.0, 12.0),
            Size::Sm => (28.0, 16.0, 14.0),
            Size::Md => (32.0, 18.4, 16.0),
            Size::Lg => (36.0, 20.0, 18.0),
        };
    }
    match size {
        Size::Xs => (22.0, 12.0, 6.0),
        Size::Sm => (26.0, 14.0, 8.0),
        Size::Md => (30.0, 18.0, 10.0),
        Size::Lg => (34.0, 20.0, 12.0),
    }
}

/// What a switch shows; `on` is `None` while its value is unset.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SwitchLook {
    pub size: Size,
    pub on: Option<bool>,
    /// The border of an invalid or unsaved track, in place of its own.
    pub edge: Option<Color32>,
    pub invalid: bool,
    pub read_only: bool,
    pub enabled: bool,
}

/// Paints a switch into `track`, with the ring of a press and the outline of keyboard focus on
/// `response`, which also names the thumb's slide.
pub(crate) fn paint_switch(
    ui: &Ui,
    track: Rect,
    response: &Response,
    look: SwitchLook,
    theme: &Theme,
) {
    let shadcn = theme.flavor == Flavor::Shadcn;
    let (_, _, thumb) = switch_size(look.size, theme.flavor);
    let fade = |color| theme.faded(color, look.enabled);
    let on = look.on == Some(true);
    let border = if let Some(edge) = look.edge {
        edge
    } else if shadcn && !look.read_only {
        Color32::TRANSPARENT
    } else if response.hovered() && !look.read_only {
        theme.accent_ink()
    } else if on {
        theme.accent()
    } else {
        theme.border_strong()
    };
    let input = theme.tokens.field_border.color();
    let fill = match (on, theme.flavor) {
        (true, _) => theme.accent(),
        (false, Flavor::Reference) => theme.surface(),
        // `background: var(--input)`, in the dark 80% of it.
        (false, Flavor::Shadcn) if theme.dark => input.gamma_multiply(0.8),
        (false, Flavor::Shadcn) => input,
    };
    let painter = ui.painter();
    let corner = rusty_theme::radius(track.height() / 2.0);
    let stroke = Stroke::new(1.0, fade(border));
    let dashes = look
        .read_only
        .then(|| dashed_pill(track.shrink(0.5), stroke));
    paint_box(painter, (track, corner), fade(fill), stroke, on, dashes);
    // `.ui-switch[data-pressed]`.
    if response.is_pointer_button_down_on() && !look.read_only {
        paint_focus_inset(painter, track, corner, theme);
    }
    if shadcn && look.invalid {
        paint_invalid_halo(painter, track, corner, theme);
    }
    let inset = (track.height() - 2.0 - thumb) / 2.0;
    let target = match look.on {
        Some(true) => 1.0,
        Some(false) => 0.0,
        None => 0.5,
    };
    // `.ui-switch__thumb { transition: inset-inline-start var(--ref-duration-fast) }`.
    let travel = crate::motion::tween(
        ui.ctx(),
        response.id.with("thumb"),
        target,
        theme.tokens.duration_fast,
        crate::motion::Ease::Smooth,
    );
    let left = track.min.x + 1.0 + inset + travel * (track.width() - 2.0 - thumb - 2.0 * inset);
    let middle = pos2(left + thumb / 2.0, track.center().y);
    // `[data-readonly] .ui-switch__thumb`: 4 px smaller in the same place.
    let thumb = if shadcn && look.read_only {
        thumb - 4.0
    } else {
        thumb
    };
    // The shadcn thumb is the page's color, but in the dark the text color off and the ink on.
    let ink = match (on, theme.flavor) {
        (true, Flavor::Reference) => theme.on_fill(),
        (false, Flavor::Reference) => theme.border_strong(),
        (true, Flavor::Shadcn) if theme.dark => theme.on_fill(),
        (false, Flavor::Shadcn) if theme.dark => theme.text(),
        (true | false, Flavor::Shadcn) => theme.canvas(),
    };
    if on {
        let ink = theme.faded_on(ink, look.enabled);
        crate::common::mark_painter(ui).circle_filled(middle, thumb / 2.0, ink);
    } else {
        painter.circle_filled(middle, thumb / 2.0, fade(ink));
    }
    if focus_visible(response) {
        match theme.flavor {
            Flavor::Reference => paint_focus_outline(ui, track, corner, theme),
            // `outline: none; box-shadow: var(--ref-focus-halo)`.
            Flavor::Shadcn => paint_focus_halo(painter, track, corner, theme),
        }
    }
}

/// A switch: a track with a sliding thumb before its label, flipping `on` (RC-SWITCH-1).
#[must_use = "add it with `ui.add(switch)`"]
pub struct Switch<'a> {
    on: &'a mut bool,
    label: WidgetText,
    size: Size,
    of_view: bool,
}

impl<'a> Switch<'a> {
    /// A switch bound to `on`.
    pub fn new(on: &'a mut bool, label: impl Into<WidgetText>) -> Self {
        Self {
            on,
            label: label.into(),
            size: Size::Md,
            of_view: false,
        }
    }

    /// Marks a switch that changes only what is shown: it stays usable in a locked form
    /// (RC-FORM-1.13).
    #[cfg(feature = "compare")]
    pub(crate) fn of_view(mut self) -> Self {
        self.of_view = true;
        self
    }

    /// The control size, which scales the track and thumb too.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }
}

impl Widget for Switch<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        space_after_sibling(ui, "switch");
        let response = self.draw(ui);
        note_sibling(ui, "switch");
        response
    }
}

impl Switch<'_> {
    fn draw(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let read_only = !self.of_view && crate::form::read_only(ui);
        let (track_width, track_height, _) = switch_size(self.size, theme.flavor);
        let weight = match theme.flavor {
            Flavor::Reference => Weight::Regular,
            Flavor::Shadcn => Weight::Medium, // `.ui-switch__label`
        };
        let (track, mut response) = mark_row(
            ui,
            self.size,
            vec2(track_width, track_height),
            8.0,
            (&self.label, weight),
            &theme,
        );
        if !read_only && crate::form::flips(ui, &response) {
            *self.on = !*self.on;
            response.mark_changed();
        }
        let on = *self.on;
        let enabled = ui.is_enabled();
        crate::common::access::widget_info(&response, &|| {
            WidgetInfo::selected(Role::Switch, enabled, on, self.label.text())
        });
        if ui.is_rect_visible(track) {
            let look = SwitchLook {
                size: self.size,
                on: Some(on),
                edge: None,
                invalid: false,
                read_only,
                enabled,
            };
            paint_switch(ui, track, &response, look, &theme);
        }
        if read_only {
            return response;
        }
        response.on_hover_cursor(CursorIcon::PointingHand)
    }
}

/// Segments inside one frame, one of them selected; arrow keys move the selection
/// (RC-SEGMENTED-1).
#[must_use = "add it with `ui.add(segmented)`"]
pub struct SegmentedChoice<'a, T: PartialEq + Clone> {
    current: &'a mut T,
    options: Vec<(T, WidgetText)>,
    label: String,
    size: Size,
    equal: bool,
    icons: Option<Vec<Glyph>>,
    invalid: bool,
    of_view: bool,
    read_only: bool,
}

impl<'a, T: PartialEq + Clone> SegmentedChoice<'a, T> {
    /// Segments for `options`, selecting into `current`.
    pub fn new<L: Into<WidgetText>>(
        current: &'a mut T,
        options: impl IntoIterator<Item = (T, L)>,
    ) -> Self {
        Self {
            current,
            options: options
                .into_iter()
                .map(|(value, label)| (value, label.into()))
                .collect(),
            label: String::new(),
            size: Size::Md,
            equal: true,
            icons: None,
            invalid: false,
            of_view: false,
            read_only: false,
        }
    }

    setters! {
        /// Names the group for assistive technology (`aria-label`, RC-SEGMENTED-1.8).
        label(label: impl Into<String>) = label.into();
        /// Draws each segment as a square holding `icons[i]`, named by its label, which shows as a
        /// tooltip on hover and keyboard focus (`iconOnly`, RC-SEGMENTED-1.5).
        icon_only(icons: Vec<Glyph>) => icons = Some(icons);
        /// The control size.
        size(size: Size) = size;
        /// Gives every segment one width (`sizing="equal"`, the default): in a column, an even
        /// share of the whole width, as the ui-components grid fills its block; in a row, the widest
        /// label's. `false` sizes each segment to its label (`sizing="content"`).
        equal(equal: bool) = equal;
    }

    /// Marks a choice of views, which changes only what is shown: it stays usable in a locked
    /// form (RC-FORM-1.13).
    #[cfg(any(feature = "canvas", feature = "data-views"))]
    pub(crate) fn of_view(mut self) -> Self {
        self.of_view = true;
        self
    }

    /// Borders the control in danger, as the field around it shows an error.
    pub(crate) fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    /// Keeps the segments in the tab order and leaves `current` alone.
    #[cfg(feature = "data-views")]
    pub(crate) fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }
}

impl<T: PartialEq + Clone> Widget for SegmentedChoice<'_, T> {
    fn ui(self, ui: &mut Ui) -> Response {
        let selected = self
            .options
            .iter()
            .position(|(value, _)| value == self.current);
        let labels: Vec<&WidgetText> = self.options.iter().map(|(_, label)| label).collect();
        let (mut group, pick) = segmented_core(
            ui,
            &self.label,
            &labels,
            self.icons.as_deref(),
            SegmentedLook {
                size: self.size,
                equal: self.equal,
                invalid: self.invalid,
                read_only: self.read_only || (!self.of_view && crate::form::read_only(ui)),
            },
            selected,
        );
        if let Some(index) = pick
            && let Some((value, _)) = self.options.get(index)
            && *self.current != *value
        {
            *self.current = value.clone();
            group.mark_changed();
        }
        group
    }
}

/// The labels of segments laid out in one font, `padding` from each side of their segment.
struct Segments<'l> {
    labels: &'l [&'l WidgetText],
    font: &'l egui::FontId,
    padding: f32,
}

impl Segments<'_> {
    /// Fits the segments in a column's `room`: `.ui-segmented-choice[data-sizing='equal']
    /// { display: grid }` takes its block's whole width, in shares of `minmax(0, 1fr)`; others
    /// shrink to it. A label longer than its share ends in an ellipsis; its name stays whole.
    fn fit(
        &self,
        ui: &Ui,
        room: f32,
        equal: bool,
        widths: &mut [f32],
        galleys: &mut [std::sync::Arc<egui::Galley>],
    ) {
        let sum: f32 = widths.iter().sum();
        if equal {
            let share = room / widths.len() as f32;
            widths.fill(share);
        } else if sum > room {
            for width in widths.iter_mut() {
                *width *= room / sum;
            }
        }
        for ((galley, label), width) in galleys.iter_mut().zip(self.labels).zip(&*widths) {
            if galley.size().x + self.padding * 2.0 > width + 0.5 {
                *galley = (*label).clone().into_galley(
                    ui,
                    Some(egui::TextWrapMode::Truncate),
                    (width - self.padding * 2.0).max(0.0),
                    egui::FontSelection::FontId(self.font.clone()),
                );
            }
        }
    }
}

/// How a segmented control draws.
#[derive(Clone, Copy)]
struct SegmentedLook {
    size: Size,
    equal: bool,
    invalid: bool,
    /// Presses and arrow keys pick nothing; the arrow keys still move the focus.
    read_only: bool,
}

/// What the segments lie on: a bordered frame, or in the shadcn look nothing but the ring of an
/// invalid group and, in dark, the fill of the fields beside it, so that the chosen segment is the
/// lightest part on any ground (RC-SEGMENTED-1.9).
fn paint_segments_frame(ui: &Ui, frame: Rect, corner: CornerRadius, invalid: bool, theme: &Theme) {
    let fade = |color| theme.faded(color, ui.is_enabled());
    let painter = ui.painter();
    match theme.flavor {
        Flavor::Reference => {
            let border = if invalid {
                theme.tokens.danger.color()
            } else {
                theme.border()
            };
            let stroke = Stroke::new(1.0, fade(border));
            painter.rect(
                frame,
                corner,
                fade(theme.canvas()),
                stroke,
                StrokeKind::Inside,
            );
        }
        Flavor::Shadcn => {
            if theme.dark {
                painter.rect_filled(frame, corner, fade(theme.tokens.field_fill.color()));
            }
            if invalid {
                paint_invalid_halo(painter, frame, corner, theme);
            }
        }
    }
}

/// The segments' drawing and keys, shared by every value type: reports the group's response and
/// the index picked this frame.
fn segmented_core(
    ui: &mut Ui,
    name: &str,
    labels: &[&WidgetText],
    icons: Option<&[Glyph]>,
    look: SegmentedLook,
    selected_index: Option<usize>,
) -> (Response, Option<usize>) {
    let SegmentedLook {
        size,
        equal,
        invalid,
        read_only,
    } = look;
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let height = size.control_height(tokens);
    // labs/shadcn/segmented-choice.css: no frame and no rules between the segments, which are as
    // tall as the control, 8 px padded (6 at xs) in medium type (RC-SEGMENTED-1.9).
    let shadcn = theme.flavor == Flavor::Shadcn;
    let edge = if shadcn { 0.0 } else { 1.0 };
    let padding = match size {
        Size::Xs => 6.0,
        Size::Sm => 8.0,
        Size::Md | Size::Lg if shadcn => 8.0,
        Size::Md => 10.0,
        Size::Lg => 12.0,
    };
    let weight = if shadcn {
        Weight::Medium
    } else {
        Weight::Regular
    };
    let font = theme.control_font(size, weight);
    let mut galleys: Vec<_> = labels
        .iter()
        .map(|label| galley(ui, (*label).clone(), font.clone()))
        .collect();
    let widest = galleys
        .iter()
        .map(|label| label.size().x)
        .fold(0.0, f32::max);
    let own = |content: f32| content + padding * 2.0;
    // `<Icon size={size === 'xs' ? 'sm' : size}>`, 16 px unless `sm` or `lg` (icon.css).
    let icon_side = match size {
        Size::Xs | Size::Sm => tokens.icon_size_sm,
        Size::Md => tokens.icon_size_lg,
        Size::Lg => tokens.icon_size_xl,
    };
    let mut widths: Vec<f32> = galleys
        .iter()
        .map(|label| {
            if icons.is_some() {
                own(icon_side)
            } else {
                own(if equal { widest } else { label.size().x })
            }
        })
        .collect();
    if icons.is_none() && !widths.is_empty() && ui.layout().is_vertical() && !ui.is_sizing_pass() {
        let room = (ui.available_width() - edge * 2.0).max(0.0);
        let segments = Segments {
            labels,
            font: &font,
            padding,
        };
        segments.fit(ui, room, equal, &mut widths, &mut galleys);
    }
    let total: f32 = widths.iter().sum::<f32>() + edge * 2.0;
    let (frame, group) = ui.allocate_exact_size(vec2(total, height), Sense::hover());
    crate::common::access::info_labeled(&group, Role::RadioGroup, ui.is_enabled(), name);
    // The segments are in the group for assistive technology as well (RC-SEGMENTED-1.8).
    let ui = &mut ui.new_child(
        egui::UiBuilder::new()
            .id_salt(group.id.with("segments"))
            .max_rect(frame)
            .accessibility_parent(group.id),
    );
    let radius = match size {
        // `border-radius: min(calc(var(--radius) * 0.8), 10px)`.
        Size::Xs | Size::Sm if shadcn => (tokens.radius * 0.8).min(10.0),
        Size::Xs | Size::Sm | Size::Md | Size::Lg => tokens.radius,
    };
    let corner = rusty_theme::radius(radius);
    let enabled = ui.is_enabled();
    let fade = |color| theme.faded(color, enabled);
    paint_segments_frame(ui, frame, corner, invalid, &theme);
    let count = labels.len();
    // The first and the last segment follow the frame's corners inside its border.
    let inner = if shadcn {
        corner
    } else {
        corner.at_least(1) - 1
    };
    let corner_at = |index: usize| CornerRadius {
        nw: if index == 0 { inner.nw } else { 0 },
        sw: if index == 0 { inner.sw } else { 0 },
        ne: if index + 1 == count { inner.ne } else { 0 },
        se: if index + 1 == count { inner.se } else { 0 },
    };
    // One thumb slides between the segments over `--ref-duration`
    // (`.ui-segmented-choice__indicator { transition: translate, width, height }`,
    // RC-SEGMENTED-1.6); it sits in its segment's layout, so a resize carries it at once.
    if let Some(index) = selected_index {
        let slots: Vec<Rect> = widths
            .iter()
            .scan(frame.min.x + edge, |left, width| {
                let slot = Rect::from_min_size(
                    pos2(*left, frame.min.y + edge),
                    vec2(*width, height - edge * 2.0),
                );
                *left += width;
                Some(slot)
            })
            .collect();
        if let Some(thumb) = crate::motion::slide_between(
            ui.ctx(),
            group.id.with("thumb"),
            &slots,
            index,
            tokens.duration,
            crate::motion::Ease::Smooth,
        ) {
            ui.painter()
                .rect_filled(thumb, corner_at(index), fade(theme.selected()));
        }
    }
    // Tab reaches the focused segment, else the selected one, else the first (RC-SEGMENTED-1.7).
    let tab_stop = ui
        .memory(egui::Memory::focused)
        .and_then(|focused| (0..count).find(|index| focused == group.id.with(*index)))
        .or(selected_index)
        .unwrap_or(0);
    let mut x = frame.min.x + edge;
    let mut pick = None;
    let mut moved = None;
    for (index, (label_text, (label, width))) in labels
        .iter()
        .zip(galleys.into_iter().zip(widths.iter().copied()))
        .enumerate()
    {
        let rect = Rect::from_min_size(
            pos2(x, frame.min.y + edge),
            vec2(width, height - edge * 2.0),
        );
        let id = group.id.with(index);
        let sense = if !enabled {
            Sense::hover()
        } else if index == tab_stop {
            Sense::click()
        } else {
            // Pressable, but not a Tab stop of its own.
            Sense::CLICK
        };
        let response = crate::common::press::once(ui.interact(rect, id, sense));
        let selected = selected_index == Some(index);
        crate::common::access::widget_info(&response, &|| {
            WidgetInfo::selected(Role::RadioButton, enabled, selected, label_text.text())
        });
        focus_clicked(&response);
        if response.clicked() && !read_only {
            pick = Some(index);
        }
        if response.has_focus() && pick.is_none() {
            // The segments take the arrow keys, which egui would otherwise use to move focus.
            if let Some(next) = Group::RADIOS.target(ui, id, index, count, |_| true) {
                pick = (!read_only).then_some(next);
                moved = Some(next);
            }
        }
        let segment_corner = corner_at(index);
        let painter = ui.painter();
        if !selected && response.hovered() && enabled && !read_only {
            painter.rect_filled(rect, segment_corner, theme.hover());
        }
        if index > 0 && !shadcn {
            painter.vline(
                rect.min.x - 0.5,
                rect.y_range(),
                Stroke::new(1.0, fade(theme.border())),
            );
        }
        if let Some(glyph) = icons.and_then(|icons| icons.get(index)) {
            glyph.paint(
                painter,
                Rect::from_center_size(rect.center(), vec2(icon_side, icon_side)),
                fade(theme.text()),
            );
            let _ = crate::tooltip::tooltip(response.clone(), label_text.text().to_owned());
        } else {
            let pos = Align2::CENTER_CENTER
                .anchor_size(rect.center(), label.size())
                .min;
            painter.galley(pos, label, fade(theme.text()));
        }
        let painter = ui.painter();
        if focus_visible(&response) {
            paint_focus_inset(painter, rect, segment_corner, &theme);
        }
        x += width;
    }
    // After the row: egui takes the focus from a segment drawn later that is not yet the stop.
    if let Some(next) = moved {
        ui.memory_mut(|memory| memory.request_focus(group.id.with(next)));
    }
    (group, pick)
}
