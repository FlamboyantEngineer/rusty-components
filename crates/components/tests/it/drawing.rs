//! Readers of what egui painted, shared by the drawing tests: the outline of a glyph wherever it
//! is drawn, and the painted text.

use egui::{
    Color32, Pos2, Rect, Shape, Vec2, epaint::ClippedShape, epaint::ColorMode, epaint::RectShape,
    pos2,
};
use egui_kittest::Harness;
use rusty_components::Glyph;

/// Every shape painted, in painting order, those inside a list of shapes in the list's place.
pub(crate) fn flat(shapes: &[ClippedShape]) -> impl DoubleEndedIterator<Item = &Shape> {
    fn walk<'s>(shape: &'s Shape, found: &mut Vec<&'s Shape>) {
        if let Shape::Vec(shapes) = shape {
            for shape in shapes {
                walk(shape, found);
            }
        } else {
            found.push(shape);
        }
    }
    let mut found = Vec::new();
    for clipped in shapes {
        walk(&clipped.shape, &mut found);
    }
    found.into_iter()
}

/// Readers of the painted shapes of one kind, in the order of `flat`.
macro_rules! readers {
    ($($reader:ident: $kind:ident($shape:ty);)*) => {$(
        pub(crate) fn $reader(shapes: &[ClippedShape]) -> impl DoubleEndedIterator<Item = &$shape> {
            flat(shapes).filter_map(|shape| {
                if let Shape::$kind(shape) = shape { Some(shape) } else { None }
            })
        }
    )*};
}

readers! {
    rects: Rect(RectShape);
    texts: Text(egui::epaint::TextShape);
    circles: Circle(egui::epaint::CircleShape);
    paths: Path(egui::epaint::PathShape);
    meshes: Mesh(std::sync::Arc<egui::Mesh>);
}

/// The origin, size and first section color of each galley, before fading.
pub(crate) fn text_boxes(shapes: &[ClippedShape]) -> impl Iterator<Item = (&str, Color32, Rect)> {
    texts(shapes).map(|text| {
        let color = text
            .galley
            .job
            .sections
            .first()
            .map(|section| section.format.color)
            .filter(|color| *color != Color32::PLACEHOLDER)
            .unwrap_or(text.fallback_color);
        let rect = Rect::from_min_size(text.pos, text.galley.size());
        (text.galley.text(), color, rect)
    })
}

/// The straight lines painted, in the order of `flat`: their ends and stroke.
pub(crate) fn segments(
    shapes: &[ClippedShape],
) -> impl DoubleEndedIterator<Item = (&[Pos2; 2], &egui::Stroke)> {
    flat(shapes).filter_map(|shape| {
        if let Shape::LineSegment { points, stroke } = shape {
            Some((points, stroke))
        } else {
            None
        }
    })
}

/// The points of every shape but text painted in `color`, moved so that their box starts at
/// the origin: one glyph drawn anywhere gives the same points.
pub(crate) fn outline(shapes: &[ClippedShape], color: Color32) -> Vec<Pos2> {
    let mut points = Vec::new();
    for clipped in shapes {
        collect_points(&clipped.shape, color, &mut points);
    }
    let min = points
        .iter()
        .fold(pos2(f32::INFINITY, f32::INFINITY), |min, point| {
            min.min(*point)
        });
    points
        .into_iter()
        .map(|point| (point - min).to_pos2())
        .collect()
}

/// The points of every shape but text painted in `color`, where they are painted.
pub(crate) fn points_in(shapes: &[ClippedShape], color: Color32) -> Vec<Pos2> {
    let mut points = Vec::new();
    for clipped in shapes {
        collect_points(&clipped.shape, color, &mut points);
    }
    points
}

fn collect_points(shape: &Shape, color: Color32, points: &mut Vec<Pos2>) {
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "an egui enum: only the shapes a glyph paints carry its points, and egui adds more"
    )]
    match shape {
        Shape::Vec(shapes) => {
            for shape in shapes {
                collect_points(shape, color, points);
            }
        }
        Shape::Path(path) => {
            if path.fill == color || path.stroke.color == ColorMode::Solid(color) {
                points.extend(&path.points);
            }
        }
        Shape::Circle(circle) => {
            if circle.fill == color || circle.stroke.color == color {
                let radius = Vec2::splat(circle.radius);
                points.push(circle.center - radius);
                points.push(circle.center + radius);
            }
        }
        Shape::Mesh(mesh) if mesh.vertices.iter().all(|vertex| vertex.color == color) => {
            points.extend(mesh.vertices.iter().map(|vertex| vertex.pos));
        }
        _ => {}
    }
}

/// The points of `glyph` painted `size` pixels square in `color`, alone.
pub(crate) fn glyph_outline(glyph: Glyph, size: f32, color: Color32, turns: f32) -> Vec<Pos2> {
    let mut harness = Harness::new_ui(move |ui| {
        let rect = Rect::from_min_size(pos2(10.0, 10.0), Vec2::splat(size));
        glyph.paint_turned(ui.painter(), rect, color, turns);
    });
    harness.run();
    outline(&harness.output().shapes, color)
}

/// Asserts that `drawn` is the outline of `glyph` at `size` pixels in `color`.
pub(crate) fn assert_draws_glyph(
    drawn: &[Pos2],
    glyph: Glyph,
    size: f32,
    color: Color32,
    what: &str,
) {
    assert_draws_turned_glyph(drawn, (glyph, 0.0), size, color, what);
}

/// Asserts that `drawn` is the outline of `glyph` turned by `turns` of a turn.
pub(crate) fn assert_draws_turned_glyph(
    drawn: &[Pos2],
    (glyph, turns): (Glyph, f32),
    size: f32,
    color: Color32,
    what: &str,
) {
    let expected = glyph_outline(glyph, size, color, turns);
    assert!(!expected.is_empty(), "{what}: the glyph paints");
    assert_eq!(drawn.len(), expected.len(), "{what}: {glyph:?} at {size}");
    for (drawn, expected) in drawn.iter().zip(&expected) {
        assert!(
            (*drawn - *expected).length() < 0.05,
            "{what}: {glyph:?} at {size}: {drawn:?} vs {expected:?}"
        );
    }
}

/// A run of painted text: its string, its color as drawn (faded by the text's opacity), its first
/// section's format and its box.
pub(crate) struct Painted {
    pub(crate) text: String,
    /// The characters the galley lays out, with the ellipsis of a cut line.
    pub(crate) shown: String,
    pub(crate) color: Color32,
    pub(crate) format: egui::TextFormat,
    pub(crate) rect: Rect,
}

/// Every run of text painted in the last frame.
pub(crate) fn painted_texts<S>(harness: &Harness<'_, S>) -> Vec<Painted> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let Shape::Text(text) = &clipped.shape {
                let format = text.galley.job.sections.first()?.format.clone();
                // A faded ui fades the laid-out glyphs' vertices, not the job's formats.
                let drawn = text
                    .galley
                    .rows
                    .iter()
                    .filter_map(|row| row.visuals.mesh.vertices.first())
                    .map(|vertex| vertex.color)
                    .next()
                    .unwrap_or(format.color);
                let color = if drawn == Color32::PLACEHOLDER {
                    text.fallback_color
                } else {
                    drawn
                }
                .gamma_multiply(text.opacity_factor);
                let shown = text
                    .galley
                    .rows
                    .iter()
                    .flat_map(|row| row.glyphs.iter().map(|glyph| glyph.chr))
                    .collect();
                Some(Painted {
                    text: text.galley.text().to_owned(),
                    shown,
                    color,
                    format,
                    // A right-aligned galley lays out to the left of its position.
                    rect: text.galley.rect.translate(text.pos.to_vec2()),
                })
            } else {
                None
            }
        })
        .collect()
}

/// The one run of `text` painted in the last frame.
pub(crate) fn painted_text<S>(harness: &Harness<'_, S>, text: &str) -> Painted {
    let mut found: Vec<Painted> = painted_texts(harness)
        .into_iter()
        .filter(|painted| painted.text == text)
        .collect();
    assert_eq!(found.len(), 1, "{text:?} is painted once");
    found.pop().unwrap_or(Painted {
        text: String::new(),
        shown: String::new(),
        color: Color32::TRANSPARENT,
        format: egui::TextFormat::default(),
        rect: Rect::NOTHING,
    })
}

/// The fill and stroke of the last rectangle painted exactly over `rect`.
pub(crate) fn frame_over(shapes: &[ClippedShape], rect: Rect) -> Option<(Color32, egui::Stroke)> {
    rects(shapes)
        .filter(|frame| frame.rect == rect)
        .map(|frame| (frame.fill, frame.stroke))
        .next_back()
}

/// The stroked rectangles painted in `color`: their outer box and stroke width.
pub(crate) fn rings_in(shapes: &[ClippedShape], color: Color32) -> Vec<(Rect, f32)> {
    rects(shapes)
        .filter(|ring| ring.stroke.color == color && ring.stroke.width > 0.0)
        .map(|ring| (ring.rect, ring.stroke.width))
        .collect()
}

/// Every stroked rectangle painted, in any color, also those inside a list of shapes.
#[cfg(feature = "conversation")]
pub(crate) fn outlines(shapes: &[ClippedShape]) -> Vec<Rect> {
    rects(shapes)
        .filter(|rect| rect.stroke.width > 0.0)
        .map(|rect| rect.rect)
        .collect()
}

/// Where the first run of `text` was painted in the last frame.
#[track_caller]
pub(crate) fn assert_painted<S>(harness: &Harness<'_, S>, text: &str) -> Rect {
    let mut texts = painted_texts(harness).into_iter();
    let found = texts.find(|painted| painted.text == text);
    assert!(found.is_some(), "{text} is not painted");
    found.map_or(Rect::NOTHING, |painted| painted.rect)
}

/// Every rectangle painted, in painting order, inside shape lists too.
pub(crate) fn painted_rects(shapes: &[ClippedShape]) -> Vec<RectShape> {
    rects(shapes).cloned().collect()
}

/// The boxes of the rectangles filled with `color` in the last frame.
pub(crate) fn fills_in<S>(harness: &Harness<'_, S>, color: Color32) -> Vec<Rect> {
    rects(&harness.output().shapes)
        .filter(|rect| rect.fill == color)
        .map(|rect| rect.rect)
        .collect()
}

/// The center and radius of the circles filled with `color` in the last frame.
pub(crate) fn circles_in<S>(harness: &Harness<'_, S>, color: Color32) -> Vec<(Pos2, f32)> {
    circles(&harness.output().shapes)
        .filter(|circle| circle.fill == color)
        .map(|circle| (circle.center, circle.radius))
        .collect()
}

/// The ends of the one-pixel lines painted in `color`.
pub(crate) fn dash_ends_in<S>(harness: &Harness<'_, S>, color: Color32) -> Vec<Pos2> {
    segments(&harness.output().shapes)
        .filter(|(_, stroke)| stroke.color == color)
        .flat_map(|(ends, _)| *ends)
        .collect()
}

/// The parts of the painted `text` drawn on a background, its marks, each with that color.
pub(crate) fn marks_in<S>(harness: &Harness<'_, S>, text: &str) -> Vec<(String, Color32)> {
    let mut marks = Vec::new();
    for clipped in &harness.output().shapes {
        if let Shape::Text(shape) = &clipped.shape
            && shape.galley.text() == text
        {
            for section in &shape.galley.job.sections {
                let color = section.format.background;
                let part = text.get(section.byte_range.start.0..section.byte_range.end.0);
                if let Some(part) = part.filter(|_| color != Color32::TRANSPARENT) {
                    marks.push((part.to_owned(), color));
                }
            }
        }
    }
    marks
}

/// The smallest filled rectangle painted around `at`.
#[cfg(feature = "conversation")]
pub(crate) fn fill_around<S>(harness: &Harness<'_, S>, at: Pos2) -> Option<(Rect, Color32)> {
    rects(&harness.output().shapes)
        .filter(|rect| rect.fill.a() > 0 && rect.rect.contains(at))
        .map(|rect| (rect.rect, rect.fill))
        .min_by(|a, b| a.0.area().total_cmp(&b.0.area()))
}
