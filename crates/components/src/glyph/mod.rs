//! Built-in and custom glyphs (`specs/GLYPHS.md`).

#[rustfmt::skip]
mod generated;
pub(crate) mod path;

pub use generated::Glyph;

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2};

/// The stroke width of every glyph on its 24 pixel view box.
const STROKE: f32 = 1.5;

impl Glyph {
    /// A custom SVG path on a 24 by 24 view box. Uses the widget's ink and stroke width.
    pub const fn outline(name: &'static str, path: &'static str) -> Self {
        Self::Outline(name, path)
    }

    /// A full-color image. Supply a unique bytes URI with the file extension
    /// and install the matching egui image loader on the application context.
    pub const fn image(uri: &'static str, bytes: &'static [u8]) -> Self {
        Self::Image(uri, bytes)
    }

    /// Centers the glyph in the rectangle. Images retain their colors and aspect ratio.
    pub fn paint(self, painter: &Painter, rect: Rect, color: Color32) {
        self.paint_with_width(painter, rect, color, STROKE);
    }

    /// Paints the glyph with a stroke of `width` on the 24 pixel view box; checkboxes draw their
    /// check at 2.5 (RC-GLYPH-1.3).
    pub fn paint_with_width(self, painter: &Painter, rect: Rect, color: Color32, width: f32) {
        self.paint_stroked(painter, rect, color, width, 0.0);
    }

    /// Paints the glyph turned clockwise by `turns` of a full turn about its center, as a CSS
    /// `rotate` on the icon does (a chevron turned half a turn while its menu is open).
    pub fn paint_turned(self, painter: &Painter, rect: Rect, color: Color32, turns: f32) {
        self.paint_stroked(painter, rect, color, STROKE, turns);
    }

    fn paint_stroked(self, painter: &Painter, rect: Rect, color: Color32, width: f32, turns: f32) {
        let side = rect.width().min(rect.height());
        let scale = side / 24.0;
        let center = rect.center();
        let rotation = egui::emath::Rot2::from_angle(turns * std::f32::consts::TAU);
        if let Self::Image(uri, bytes) = self {
            let bounds = Vec2::splat(side);
            let image = egui::Image::from_bytes(uri, bytes).fit_to_exact_size(bounds);
            if let Ok(egui::load::TexturePoll::Ready { texture }) =
                image.load_for_size(painter.ctx(), bounds)
                && texture.size.min_elem() > 0.0
            {
                let fitted = texture.size * (side / texture.size.max_elem());
                let mut mesh = egui::Mesh::with_texture(texture.id);
                mesh.add_rect_with_uv(
                    Rect::from_center_size(center, fitted),
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
                mesh.rotate(rotation, center);
                painter.add(Shape::mesh(mesh));
            }
            return;
        }
        let stroke = Stroke::new(width * scale, color);
        for subpath in path::flatten(self.path(), 0.25) {
            let points: Vec<Pos2> = subpath
                .points
                .iter()
                .map(|point| center + rotation * ((point.to_vec2() - Vec2::splat(12.0)) * scale))
                .collect();
            if points.len() < 2 {
                continue;
            }
            // A lone dot (a tiny circle) is drawn as a filled dot the stroke's width across.
            let extent = Rect::from_points(&points).size();
            if extent.x < 1.0 * scale && extent.y < 1.0 * scale {
                painter.circle_filled(
                    Rect::from_points(&points).center(),
                    stroke.width * 0.6,
                    color,
                );
                continue;
            }
            if subpath.closed {
                painter.add(Shape::closed_line(points, stroke));
            } else {
                painter.add(Shape::line(points, stroke));
            }
        }
    }
}

impl Glyph {
    /// Paints the glyph's closed shapes filled in `color`, and its strokes over them, as an SVG
    /// with `fill: currentColor` draws it (a rating's filled star). Each closed shape is filled as
    /// a fan from its center, so it suits shapes that are star-shaped around their center: stars,
    /// circles, hearts.
    pub fn paint_filled(self, painter: &Painter, rect: Rect, color: Color32) {
        let side = rect.width().min(rect.height());
        let scale = side / 24.0;
        let origin = rect.center() - Vec2::splat(side / 2.0);
        for subpath in path::flatten(self.path(), 0.25) {
            if !subpath.closed || subpath.points.len() < 3 {
                continue;
            }
            let points: Vec<Pos2> = subpath
                .points
                .iter()
                .map(|point| origin + point.to_vec2() * scale)
                .collect();
            let center = Rect::from_points(&points).center();
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(center, color);
            for point in &points {
                mesh.colored_vertex(*point, color);
            }
            let count = u32::try_from(points.len()).unwrap_or(u32::MAX);
            for index in 0..count {
                mesh.add_triangle(0, 1 + index, 1 + (index + 1) % count);
            }
            painter.add(Shape::mesh(mesh));
        }
        self.paint(painter, rect, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-GLYPH-1.2: every glyph's path data parses into strokes inside its view box.
    #[test]
    fn every_glyph_parses_inside_its_view_box() {
        for glyph in Glyph::ALL {
            let subpaths = path::flatten(glyph.path(), 0.25);
            assert!(!subpaths.is_empty(), "{} drew nothing", glyph.name());
            for point in subpaths.iter().flat_map(|subpath| &subpath.points) {
                assert!(
                    (-0.5..=24.5).contains(&point.x) && (-0.5..=24.5).contains(&point.y),
                    "{} leaves its view box at {point:?}",
                    glyph.name()
                );
            }
        }
    }

    #[test]
    fn check_is_one_open_stroke_through_its_corners() {
        let subpaths = path::flatten(Glyph::Check.path(), 0.25);
        assert_eq!(subpaths.len(), 1);
        assert!(!subpaths[0].closed);
        assert_eq!(
            subpaths[0].points,
            vec![
                Pos2::new(4.5, 12.75),
                Pos2::new(10.5, 18.75),
                Pos2::new(19.5, 5.25)
            ]
        );
    }
}
