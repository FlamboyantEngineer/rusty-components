//! Paints canvist's display list with egui: text runs as galleys at the positions layout gave
//! them, backgrounds, borders, rules, decorations, the selection and the caret.

use canvist::layout::{DecorationKind, DisplayItem, DisplayList, RectKind, SlotKind};
use canvist::model::BlockId;
use egui::epaint::text::FontsView;
use egui::{Color32, CornerRadius, Pos2, Rect, Shape, Stroke, pos2, vec2};

use super::measure::job;
use super::style::EditorLook;

/// What to draw besides the document.
#[derive(Clone, Debug, Default)]
pub(crate) struct PaintOptions {
    /// The visible part of the document, in document coordinates.
    pub top: f32,
    pub bottom: f32,
    /// Draw the selected range (the editor or its chrome has focus, or it is read-only).
    pub show_selection: bool,
    /// Draw the caret (the editor has focus and is editable).
    pub show_caret: bool,
    /// The placeholder an empty document shows.
    pub placeholder: Option<String>,
}

/// A place layout keeps for the host to draw: a task item's checkbox.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Slot {
    /// The task item block.
    pub block: BlockId,
    /// Where it lies on screen.
    pub rect: Rect,
    /// Whether the task is done.
    pub checked: bool,
}

/// A canvist rectangle as an egui one.
pub(crate) fn rect(rect: canvist::layout::Rect) -> Rect {
    Rect::from_min_size(pos2(rect.x, rect.y), vec2(rect.width, rect.height))
}

fn color(color: canvist::layout::Color) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r, color.g, color.b, color.a)
}

/// Paints `list` with the document's top-left corner at `origin` and returns the checkbox slots.
pub(super) fn paint(
    painter: &mut Vec<Shape>,
    fonts: &mut FontsView<'_>,
    origin: Pos2,
    list: &DisplayList,
    look: &EditorLook,
) -> Vec<Slot> {
    let offset = origin.to_vec2();
    let mut slots = Vec::new();
    let mut caret = None;
    for item in &list.items {
        match item {
            DisplayItem::Rect {
                rect: area,
                color: fill,
                radius,
                kind,
                ..
            } => {
                let area = rect(*area).translate(offset);
                if *kind == RectKind::Caret {
                    caret = Some((area, color(*fill)));
                    continue;
                }
                painter.push(Shape::rect_filled(
                    area,
                    CornerRadius::from(*radius),
                    color(*fill),
                ));
                if *kind == RectKind::Background
                    && let Some(stroke) = look.code_border(color(*fill))
                {
                    painter.push(Shape::rect_stroke(
                        area,
                        CornerRadius::from(*radius),
                        stroke,
                        egui::StrokeKind::Inside,
                    ));
                }
            }
            DisplayItem::Text(run) => {
                let Some(spec) = list.fonts.get(run.font.index()) else {
                    continue;
                };
                let galley = fonts.layout_job(job(
                    run.text(),
                    spec,
                    look.weights,
                    color(run.color),
                    run.letter_spacing,
                ));
                let baseline = galley
                    .rows
                    .first()
                    .and_then(|row| row.glyphs.first().map(|glyph| row.pos.y + glyph.pos.y))
                    .unwrap_or(0.0);
                let at = pos2(run.x, run.baseline - baseline) + offset;
                painter.push(Shape::galley(at, galley, color(run.color)));
            }
            DisplayItem::Decoration {
                kind,
                x,
                y,
                width,
                thickness,
                color: line,
                ..
            } => {
                let stroke = Stroke::new(thickness.max(1.0), color(*line));
                let from = pos2(*x, *y) + offset;
                let to = pos2(x + width, *y) + offset;
                if *kind == DecorationKind::Squiggle {
                    paint_squiggle(painter, from, to, stroke);
                } else {
                    painter.push(Shape::line_segment([from, to], stroke));
                }
            }
            DisplayItem::Slot {
                kind: SlotKind::Checkbox { checked },
                block,
                rect: area,
                ..
            } => slots.push(Slot {
                block: *block,
                rect: rect(*area).translate(offset),
                checked: *checked,
            }),
            DisplayItem::Slot { .. } | DisplayItem::Stroke { .. } => {}
        }
    }
    // The caret goes over the text it stands in.
    if let Some((area, fill)) = caret {
        painter.push(Shape::rect_filled(area, CornerRadius::ZERO, fill));
    }
    slots
}

/// A wavy line from `from` to `to`.
fn paint_squiggle(painter: &mut Vec<Shape>, from: Pos2, to: Pos2, stroke: Stroke) {
    let step = 2.0;
    let mut points = Vec::new();
    let mut x = from.x;
    let mut up = true;
    while x <= to.x {
        points.push(pos2(x, from.y + if up { -1.0 } else { 1.0 }));
        up = !up;
        x += step;
    }
    painter.push(Shape::line(points, stroke));
}
