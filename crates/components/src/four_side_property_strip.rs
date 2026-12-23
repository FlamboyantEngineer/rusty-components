//! Four-side property strip: one property row holding a value for each side of a box, such as
//! margins or padding (`specs/FOUR-SIDE-PROPERTY-STRIP.md`, after ui-components'
//! `FourSidePropertyStrip`).

use std::fmt;

use egui::{
    Align, Id, Rect, Response, Sense, Shape, Stroke, StrokeKind, TextEdit, Ui, accesskit, pos2,
    vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::common::access::{accesskit_node, widget_info};
use crate::{
    Glyph, PropertyRow,
    common::{focus_visible, galley, live_region, paint_focus_halo},
    field::dashed_frame,
    input_group::{BareText, bare_edit},
    property_panel::{letter_size, paint_letter_at, panel_info},
    strings,
};

/// One side of a box: physical, or flow-relative, which follows the writing direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BoxSide {
    /// The top side.
    Top,
    /// The bottom side.
    Bottom,
    /// The left side.
    Left,
    /// The right side.
    Right,
    /// The block start (the top in horizontal writing).
    BlockStart,
    /// The block end.
    BlockEnd,
    /// The inline start.
    InlineStart,
    /// The inline end.
    InlineEnd,
}

impl BoxSide {
    /// The physical sides in the strip's order: top, bottom, left, right.
    pub const PHYSICAL: [Self; 4] = [Self::Top, Self::Bottom, Self::Left, Self::Right];
    /// The flow-relative sides in the strip's order: block start and end, inline start and end.
    pub const LOGICAL: [Self; 4] = [
        Self::BlockStart,
        Self::BlockEnd,
        Self::InlineStart,
        Self::InlineEnd,
    ];

    /// The side's name (`boxSide`, `logicalBoxSide`).
    pub fn name(self) -> &'static str {
        match self {
            Self::Top | Self::BlockStart => "Top",
            Self::Bottom | Self::BlockEnd => "Bottom",
            Self::Left => "Left",
            Self::Right => "Right",
            Self::InlineStart => "Start",
            Self::InlineEnd => "End",
        }
    }
}

/// Which sides a strip edits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FourSides {
    /// Top, bottom, left and right.
    #[default]
    Physical,
    /// Block start and end, then inline start and end.
    Logical,
}

impl FourSides {
    /// The sides, in the strip's order.
    pub fn sides(self) -> [BoxSide; 4] {
        match self {
            Self::Physical => BoxSide::PHYSICAL,
            Self::Logical => BoxSide::LOGICAL,
        }
    }
}

/// What linked sides share.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FourSideLink {
    /// One toggle links all four sides.
    All,
    /// One toggle for each opposite pair links the side and its opposite.
    Pairs,
}

/// Where the side boxes' values sit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FourSideValueAlign {
    /// At the start.
    Start,
    /// In the middle.
    Center,
    /// At the end.
    End,
}

/// What [`FourSidePropertyStrip::show`] reports.
#[derive(Debug)]
pub struct FourSideResponse {
    /// The row.
    pub response: Response,
    /// A side's value changed this frame, with the sides linked to it (`onChange`).
    pub changed: bool,
    /// The reader linked or unlinked sides this frame (`onLinkedChange`).
    pub linked_changed: bool,
    /// The reader pressed the row's reset button this frame.
    pub reset: bool,
}

/// Sides one toggle links, drawn as a bracket below their cells.
struct LinkGroup {
    /// The cells, as indexes into the sides.
    cells: std::ops::Range<usize>,
    /// The pairs it links: 0 the first two sides, 1 the last two.
    pairs: std::ops::Range<usize>,
    name: &'static str,
}

fn link_groups(link: Option<FourSideLink>, sides: FourSides) -> Vec<LinkGroup> {
    match (link, sides) {
        (None, _) => Vec::new(),
        (Some(FourSideLink::All), _) => vec![LinkGroup {
            cells: 0..4,
            pairs: 0..2,
            name: strings::LINK_ALL_SIDES,
        }],
        (Some(FourSideLink::Pairs), sides) => vec![
            LinkGroup {
                cells: 0..2,
                pairs: 0..1,
                name: strings::LINK_TOP_AND_BOTTOM,
            },
            LinkGroup {
                cells: 2..4,
                pairs: 1..2,
                name: match sides {
                    FourSides::Physical => strings::LINK_LEFT_AND_RIGHT,
                    FourSides::Logical => strings::LINK_START_AND_END,
                },
            },
        ],
    }
}

/// A property row holding a value for each side of a box, as ui-components'
/// `FourSidePropertyStrip`: each cell shows the first letter of its side's name, the names are
/// words a query matches, and the strip can link its sides so one edit sets all four or each
/// opposite pair (RC-FOUR-SIDE-1).
#[must_use = "show it with `.show(ui)`"]
pub struct FourSidePropertyStrip<'a> {
    label: String,
    values: &'a mut [String; 4],
    sides: FourSides,
    link: Option<FourSideLink>,
    linked: Option<&'a mut [bool; 2]>,
    errors: [Option<String>; 4],
    value_align: Option<FourSideValueAlign>,
    unit: Option<String>,
    row: Option<Box<dyn FnOnce(PropertyRow<'a>) -> PropertyRow<'a> + 'a>>,
}

impl fmt::Debug for FourSidePropertyStrip<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FourSidePropertyStrip")
            .field("label", &self.label)
            .field("values", &self.values)
            .field("sides", &self.sides)
            .field("link", &self.link)
            .finish_non_exhaustive()
    }
}

impl<'a> FourSidePropertyStrip<'a> {
    /// A strip labelled `label` editing `values`, one per side in the strip's order (see
    /// [`FourSides::sides`]); an empty value is unset.
    pub fn new(label: impl Into<String>, values: &'a mut [String; 4]) -> Self {
        Self {
            label: label.into(),
            values,
            sides: FourSides::Physical,
            link: None,
            linked: None,
            errors: Default::default(),
            value_align: None,
            unit: None,
            row: None,
        }
    }

    /// Which sides it edits; physical by default.
    pub fn sides(mut self, sides: FourSides) -> Self {
        self.sides = sides;
        self
    }

    /// Offers toggles that link the sides: one for all four, or one for each opposite pair
    /// (RC-FOUR-SIDE-2).
    pub fn link(mut self, link: FourSideLink) -> Self {
        self.link = Some(link);
        self
    }

    /// The linked pairs, held by the caller: the first two sides, then the last two. With
    /// [`FourSideLink::All`] the four sides are linked while both pairs are.
    pub fn linked(mut self, linked: &'a mut [bool; 2]) -> Self {
        self.linked = Some(linked);
        self
    }

    /// A message for each side whose value is wrong, in the strip's order: those cells take the
    /// danger border and the messages show once each, on a line across the strip
    /// (RC-FOUR-SIDE-3).
    pub fn errors(mut self, errors: [Option<String>; 4]) -> Self {
        self.errors = errors;
        self
    }

    /// Where each side box's value sits.
    pub fn value_align(mut self, align: FourSideValueAlign) -> Self {
        self.value_align = Some(align);
        self
    }

    /// The unit after the boxes, level with them, such as `px`.
    pub fn unit(mut self, unit: impl Into<String>) -> Self {
        self.unit = Some(unit.into());
        self
    }

    /// Sets the row's other options: a hint, a description, inheritance, actions.
    pub fn row(mut self, row: impl FnOnce(PropertyRow<'a>) -> PropertyRow<'a> + 'a) -> Self {
        self.row = Some(Box::new(row));
        self
    }

    /// Draws the strip as a property row.
    pub fn show(self, ui: &mut Ui) -> FourSideResponse {
        crate::common::upright(ui, |ui| self.show_upright(ui))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(self, ui: &mut Ui) -> FourSideResponse {
        let id = ui.make_persistent_id(("four-side-property-strip", &self.label));
        let sides = self.sides.sides();
        let mut row = PropertyRow::new(self.label.clone()).keywords(sides.map(BoxSide::name));
        if let Some(customize) = self.row {
            row = customize(row);
        }
        let linked_id = id.with("linked");
        let mut own_linked: [bool; 2] =
            ui.data(|data| data.get_temp(linked_id)).unwrap_or_default();
        let held_linked = self.linked.is_some();
        let linked = match self.linked {
            Some(linked) => linked,
            None => &mut own_linked,
        };
        let strip = Strip {
            id,
            label: &self.label,
            sides,
            groups: link_groups(self.link, self.sides),
            pairs: self.link == Some(FourSideLink::Pairs),
            errors: &self.errors,
            align: self.value_align,
            unit: self.unit.as_deref(),
        };
        let values = self.values;
        let shown = row.show(ui, |ui| strip.show(ui, values, linked));
        if !held_linked {
            ui.data_mut(|data| data.insert_temp(linked_id, own_linked));
        }
        let (changed, linked_changed) = shown.inner;
        FourSideResponse {
            response: shown.response,
            changed,
            linked_changed,
            reset: shown.reset,
        }
    }
}

/// What the strip inside the row draws from.
struct Strip<'s> {
    id: Id,
    label: &'s str,
    sides: [BoxSide; 4],
    groups: Vec<LinkGroup>,
    pairs: bool,
    errors: &'s [Option<String>; 4],
    align: Option<FourSideValueAlign>,
    unit: Option<&'s str>,
}

/// Whether the link toggle `pair` is on.
fn is_set(linked: [bool; 2], pair: usize) -> bool {
    linked.get(pair).copied().unwrap_or(false)
}

impl Strip<'_> {
    /// The linked group holding the cell at `index`, if any.
    fn linked_group(&self, index: usize, linked: [bool; 2]) -> Option<&LinkGroup> {
        self.groups.iter().find(|group| {
            group.cells.contains(&index) && group.pairs.clone().all(|pair| is_set(linked, pair))
        })
    }

    /// The cells, the brackets under them and the messages; returns whether a value and whether
    /// the links changed.
    fn show(&self, ui: &mut Ui, values: &mut [String; 4], linked: &mut [bool; 2]) -> (bool, bool) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let narrow = panel_info(ui).is_some_and(|panel| panel.stacked);
        let height = Size::Sm.control_height(tokens);
        // `column-gap: 4px`, between sides `margin-inline-start: 4px`, between pairs 12px; in a
        // narrow panel 2px, 2px and 8px.
        let (gap, side_gap, pair_gap) = if narrow {
            (2.0, 2.0, 8.0)
        } else {
            (4.0, 4.0, 12.0)
        };
        let mut changed = false;
        let mut boxes = [Rect::NOTHING; 4];
        let messages = message_lines(self.errors);
        let errors_id = self.id.with("errors");
        // The cells on one line: each a letter, then its box, the unit level with them.
        let origin = ui.cursor().min;
        let mut x = origin.x;
        for (index, (side, error)) in self.sides.iter().zip(self.errors).enumerate() {
            if index > 0 {
                x += gap
                    + if self.pairs && index == 2 {
                        pair_gap
                    } else {
                        side_gap
                    };
            }
            let letter = side.name().get(..1).unwrap_or_default();
            let size = letter_size(ui, letter);
            let letter_rect =
                Rect::from_min_size(pos2(x, origin.y + (height - size.y) / 2.0), size);
            paint_letter_at(ui, letter_rect.min, letter);
            let _ = ui
                .interact(letter_rect, self.id.with(("letter", index)), Sense::hover())
                .on_hover_text(side.name());
            x += size.x + gap;
            let is_linked = self.linked_group(index, *linked).is_some();
            let invalid = error.as_ref().is_some_and(|error| !error.is_empty());
            let Some(value) = values.get_mut(index) else {
                continue;
            };
            let response = self.side_box(
                ui,
                pos2(x, origin.y),
                index,
                value,
                is_linked,
                invalid,
                narrow,
            );
            if let Some(cell) = boxes.get_mut(index) {
                *cell = response.rect;
            }
            x = response.rect.max.x;
            if response.changed() {
                changed = true;
                if let Some(group) = self.linked_group(index, *linked) {
                    let value = values.get(index).cloned().unwrap_or_default();
                    for cell in values.get_mut(group.cells.clone()).unwrap_or_default() {
                        cell.clone_from(&value);
                    }
                }
            }
        }
        if let Some(unit) = self.unit {
            let text = galley(
                ui,
                egui::RichText::new(unit).color(theme.muted()),
                theme.font(tokens.font_size_sm, Weight::Regular),
            );
            let at = pos2(x + 4.0, origin.y + (height - text.size().y) / 2.0);
            x = at.x + text.size().x;
            ui.painter().galley(at, text, theme.muted());
        }
        ui.allocate_rect(
            Rect::from_min_max(origin, pos2(x, origin.y + height)),
            Sense::hover(),
        );
        let mut linked_changed = false;
        if !self.groups.is_empty() {
            // `row-gap: 2px`, then the brackets as tall as a small control.
            ui.add_space(2.0);
            let top = ui.cursor().min.y;
            for group in &self.groups {
                let cells = boxes.get(group.cells.clone()).unwrap_or_default();
                let (Some(first), Some(last)) = (cells.first(), cells.last()) else {
                    continue;
                };
                let rect =
                    Rect::from_min_max(pos2(first.min.x, top), pos2(last.max.x, top + height));
                let is_linked = group.pairs.clone().all(|pair| is_set(*linked, pair));
                if Self::bracket(ui, self.id.with(group.name), rect, group.name, is_linked) {
                    linked_changed = true;
                    for pair in linked.get_mut(group.pairs.clone()).unwrap_or_default() {
                        *pair = !is_linked;
                    }
                }
            }
            ui.allocate_rect(
                Rect::from_min_max(
                    pos2(boxes[0].min.x, top),
                    pos2(boxes[3].max.x, top + height),
                ),
                Sense::hover(),
            );
        }
        // The messages, one line each, across the strip; a live region while empty too.
        ui.scope_builder(egui::UiBuilder::new().id_salt(errors_id), |ui| {
            live_region(
                ui,
                ui.unique_id(),
                accesskit::Role::Group,
                accesskit::Live::Polite,
            );
            ui.spacing_mut().item_spacing.y = 0.0;
            let width = (boxes[3].max.x - boxes[0].min.x).max(0.0);
            ui.set_max_width(width);
            for message in &messages {
                ui.label(
                    egui::RichText::new(message)
                        .font(theme.font(tokens.font_size_sm, Weight::Regular))
                        .color(tokens.danger.color()),
                );
            }
        });
        (changed, linked_changed)
    }

    /// One side's text box: as wide as its value from 40 to 96 pixels, dashed while linked,
    /// danger while wrong.
    #[expect(
        clippy::too_many_arguments,
        reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
    )]
    fn side_box(
        &self,
        ui: &mut Ui,
        at: egui::Pos2,
        index: usize,
        value: &mut String,
        linked: bool,
        invalid: bool,
        narrow: bool,
    ) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let height = Size::Sm.control_height(tokens);
        let font = theme.control_font(Size::Sm, Weight::Regular);
        // `padding: 0 6px` (3px narrow), `min-width: 40px` (32px narrow), `max-width: 96px`,
        // `field-sizing: content`.
        let (pad, min) = if narrow { (3.0, 32.0) } else { (6.0, 40.0) };
        let text_width = galley(ui, value.as_str(), font.clone()).size().x;
        let width = (text_width + pad * 2.0 + 4.0).clamp(min, 96.0);
        let rect = Rect::from_min_size(at, vec2(width, height));
        let control_id = self.id.with(("side", index));
        let frame = ui.painter().add(Shape::Noop);
        let side = self
            .sides
            .get(index)
            .map_or_else(String::new, |side| side.name().to_lowercase());
        let name = format!("{} {side}", self.label);
        let align = match self.align {
            Some(FourSideValueAlign::Center) => Align::Center,
            Some(FourSideValueAlign::End) => Align::Max,
            _ => Align::Min,
        };
        let look = BareText {
            id: control_id,
            font: &font,
            color: theme.text(),
            width: rect.width() - pad * 2.0,
            hint: None,
            enabled: ui.is_enabled(),
        };
        // The line centred in the box, as the browser centres an input's line box.
        let text_rect = rect.shrink2(vec2(pad, 0.0));
        // The frame around the text focuses it when pressed.
        let frame_hit = ui.interact(rect, control_id.with("frame"), Sense::CLICK);
        if frame_hit.clicked() && ui.is_enabled() {
            ui.memory_mut(|memory| memory.request_focus(control_id));
        }
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(text_rect)
                .layout(egui::Layout::top_down(Align::Min)),
        );
        crate::common::typing::before_edit(ui, control_id, value);
        let response = bare_edit(TextEdit::singleline(value), &look)
            .align(egui::Align2([align, Align::Center]))
            .return_key(None)
            .min_size(text_rect.size())
            .show(&mut child)
            .response
            .response;
        crate::common::reveal_focus_at(&response, rect);
        accesskit_node(ui.ctx(), response.id, &mut |node| {
            node.set_label(name.as_str());
            if invalid {
                node.set_invalid(accesskit::Invalid::True);
            }
        });
        let focused = response.has_focus();
        let border = if invalid {
            tokens.danger.color()
        } else if focused {
            theme.focus()
        } else {
            tokens.field_border.color()
        };
        let corner = rusty_theme::radius(tokens.radius);
        let mut shapes = Vec::new();
        if focused {
            // `outline: var(--ref-focus-ring-thin)`.
            shapes.push(Shape::rect_stroke(
                rect.expand(1.0),
                corner,
                Stroke::new(1.0, theme.focus()),
                StrokeKind::Inside,
            ));
        }
        let fill = if ui.is_enabled() {
            tokens.field_fill.color()
        } else {
            theme.disabled(tokens.field_fill.color())
        };
        shapes.push(Shape::rect_filled(rect, corner, fill));
        let stroke = Stroke::new(1.0, border);
        if linked {
            dashed_frame(&mut shapes, rect, stroke);
        } else {
            shapes.push(Shape::rect_stroke(rect, corner, stroke, StrokeKind::Inside));
        }
        ui.painter().set(frame, Shape::Vec(shapes));
        let mut response = response;
        response.rect = rect;
        response
    }

    /// `|----icon----|`: ticks up to the linked boxes and a rule through the centred toggle;
    /// returns whether the toggle was pressed.
    fn bracket(ui: &Ui, id: Id, rect: Rect, name: &str, linked: bool) -> bool {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let button_size = Size::Sm.control_height(tokens);
        let button_rect = Rect::from_center_size(rect.center(), vec2(button_size, button_size));
        let color = if linked {
            theme.accent_ink()
        } else {
            // `color-mix(in srgb, var(--ref-muted) 60%, transparent)`.
            theme.muted().gamma_multiply(0.6)
        };
        let stroke = Stroke::new(1.0, color);
        let mid = rect.center().y;
        // `gap: 2px` between the rules and the toggle; each rule half the height, ticks at the
        // outer ends.
        let left = [
            pos2(rect.min.x + 0.5, rect.min.y),
            pos2(rect.min.x + 0.5, mid),
            pos2(button_rect.min.x - 2.0, mid),
        ];
        let right = [
            pos2(button_rect.max.x + 2.0, mid),
            pos2(rect.max.x - 0.5, mid),
            pos2(rect.max.x - 0.5, rect.min.y),
        ];
        let painter = ui.painter();
        for line in [left, right] {
            if linked {
                painter.add(Shape::line(line.to_vec(), stroke));
            } else {
                for pair in line.windows(2) {
                    painter.extend(Shape::dashed_line(pair, stroke, 3.0, 3.0));
                }
            }
        }
        // A bare glyph: muted while unlinked, the accent color while linked, the hover fill under
        // the pointer (`.ui-four-side-property-strip__link`).
        let response = crate::common::press::once(ui.interact(button_rect, id, Sense::click()));
        if response.hovered() {
            ui.painter().rect_filled(
                button_rect,
                rusty_theme::radius(tokens.radius),
                theme.hover(),
            );
        }
        if focus_visible(&response) {
            paint_focus_halo(
                ui.painter(),
                button_rect,
                rusty_theme::radius(tokens.radius),
                &theme,
            );
        }
        let glyph_color = if linked {
            theme.accent_ink()
        } else {
            theme.muted()
        };
        Glyph::Link.paint(
            ui.painter(),
            Rect::from_center_size(button_rect.center(), vec2(16.0, 16.0)),
            glyph_color,
        );
        widget_info(&response, &|| {
            egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), linked, name)
        });
        response.clicked()
    }
}

/// The distinct messages of `errors`, in side order: a text shared by sides shows once.
fn message_lines(errors: &[Option<String>; 4]) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for error in errors.iter().flatten() {
        if !error.is_empty() && !lines.contains(error) {
            lines.push(error.clone());
        }
    }
    lines
}
