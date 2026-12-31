//! The built-in glyphs of ui-components, drawn from their SVG path data (`specs/GLYPHS.md`).

pub mod animated;
mod draw;
#[rustfmt::skip]
mod generated;
pub(crate) mod path;

pub use animated::AnimatedGlyph;
pub use generated::Glyph;

use egui::{Color32, Painter, Rect};

use draw::ViewBox;

/// The stroke width of every glyph on its 24 pixel view box.
const STROKE: f32 = 1.5;

/// One stroke of a glyph drawn from several (RC-GLYPH-1.4): its path data on the 24 by 24 view
/// box, its own width, dash pattern, fixed colors and opacity, as ui-components' `GlyphStroke`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlyphStroke {
    /// The path data on the 24 by 24 view box.
    pub d: &'static str,
    /// The stroke width on the view box; the glyph's own (1.5) when `None`.
    pub width: Option<f32>,
    /// Dash and gap lengths in turn, on the view box; solid when empty.
    pub dashes: &'static [f32],
    /// How far into the dash pattern the stroke starts.
    pub dash_offset: f32,
    /// A fixed stroke color (the full-color file glyphs); the drawing color when `None`.
    pub color: Option<Color32>,
    /// A fixed fill color (the full-color file glyphs); no fill when `None`.
    pub fill: Option<Color32>,
    /// How opaque the stroke is, from 0 to 1: below 1 it is faded, as the wireframe sphere's
    /// hidden rear edges are. Its fill keeps its own color.
    pub opacity: f32,
}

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

    /// The chevron of something that opens downwards: down while `open`, else to the right.
    pub(crate) const fn disclosure(open: bool) -> Self {
        if open {
            Self::ChevronDown
        } else {
            Self::ChevronRight
        }
    }

    /// The glyph ui-components' provider name `name` stands for, such as `"file-pdf"`
    /// (RC-GLYPH-2.1).
    pub fn named(name: &str) -> Option<Self> {
        Self::NAMED
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, glyph)| *glyph)
    }

    /// The SVG path data of all the glyph's strokes, on a 24 by 24 view box.
    pub fn path(self) -> String {
        if let Self::Outline(_, path) = self {
            return path.to_owned();
        }
        self.strokes().iter().map(|stroke| stroke.d).collect()
    }

    fn paint_image(
        painter: &Painter,
        rect: Rect,
        turns: f32,
        uri: &'static str,
        bytes: &'static [u8],
    ) {
        use egui::{Pos2, Vec2};
        let side = rect.width().min(rect.height());
        let center = rect.center();
        let rotation = egui::emath::Rot2::from_angle(turns * std::f32::consts::TAU);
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
            painter.add(egui::Shape::mesh(mesh));
        }
    }

    fn drawing_strokes(self) -> impl Iterator<Item = GlyphStroke> {
        let custom = if let Self::Outline(_, d) = self {
            Some(GlyphStroke {
                d,
                width: None,
                dashes: &[],
                dash_offset: 0.0,
                color: None,
                fill: None,
                opacity: 1.0,
            })
        } else {
            None
        };
        self.strokes().iter().copied().chain(custom)
    }

    /// Paints the glyph into `rect` (square, or centered in it), stroked in `color`. Strokes of a
    /// fixed color keep it (RC-GLYPH-1.4).
    pub fn paint(self, painter: &Painter, rect: Rect, color: Color32) {
        self.paint_with_width(painter, rect, color, STROKE);
    }

    /// Paints the glyph with a stroke of `width` on the 24 pixel view box; checkboxes draw their
    /// check at 2.5 (RC-GLYPH-1.3). Strokes of their own width keep it.
    pub fn paint_with_width(self, painter: &Painter, rect: Rect, color: Color32, width: f32) {
        self.paint_stroked(painter, rect, color, width, 0.0);
    }

    /// Paints the glyph turned clockwise by `turns` of a full turn about its center, as a CSS
    /// `rotate` on the icon does (a chevron turned half a turn while its menu is open).
    pub fn paint_turned(self, painter: &Painter, rect: Rect, color: Color32, turns: f32) {
        self.paint_stroked(painter, rect, color, STROKE, turns);
    }

    fn paint_stroked(self, painter: &Painter, rect: Rect, color: Color32, width: f32, turns: f32) {
        if let Self::Image(uri, bytes) = self {
            Self::paint_image(painter, rect, turns, uri, bytes);
            return;
        }
        let view = ViewBox::new(rect).turned(turns);
        let caps = !self.has_butt_caps();
        for stroke in self.drawing_strokes() {
            let stroke_color = stroke.color.unwrap_or(color).gamma_multiply(stroke.opacity);
            let stroke_width = stroke.width.unwrap_or(width);
            for subpath in path::flattened(stroke.d).iter() {
                let points = view.points(&subpath.points);
                if let Some(fill) = stroke.fill {
                    draw::fill(painter, &points, fill);
                }
                if stroke.dashes.is_empty() {
                    draw::polyline(
                        painter,
                        &points,
                        subpath.closed,
                        view.width(stroke_width),
                        stroke_color,
                        caps,
                    );
                } else {
                    let dashes: Vec<f32> =
                        stroke.dashes.iter().map(|dash| dash * view.scale).collect();
                    draw::dashed(
                        painter,
                        &points,
                        subpath.closed,
                        &dashes,
                        stroke.dash_offset * view.scale,
                        view.width(stroke_width),
                        stroke_color,
                    );
                }
            }
        }
    }

    /// Paints the glyph's shapes filled in `color`, and its strokes over them, as an SVG with
    /// `fill: currentColor` draws it (a rating's filled star): an open shape, such as the hand of
    /// a thumbs-up, is closed by the line between its ends.
    pub fn paint_filled(self, painter: &Painter, rect: Rect, color: Color32) {
        let view = ViewBox::new(rect);
        for stroke in self.drawing_strokes() {
            let subpaths = path::flattened(stroke.d);
            for (subpath, triangles) in subpaths.iter().zip(path::filled(stroke.d).iter()) {
                draw::triangles(painter, &view.points(&subpath.points), triangles, color);
            }
        }
        self.paint(painter, rect, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Pos2;

    // RC-GLYPH-1.2: the points kept for painting are the path data's own, flattened once.
    #[test]
    fn kept_points_equal_the_flattened_path() {
        for glyph in Glyph::ALL {
            for stroke in glyph.strokes() {
                let kept = path::flattened(stroke.d);
                assert_eq!(&*kept, path::flatten(stroke.d, 0.25).as_slice());
                assert!(
                    std::sync::Arc::ptr_eq(&kept, &path::flattened(stroke.d)),
                    "{} is flattened again",
                    glyph.name()
                );
            }
        }
    }

    // RC-GLYPH-1.2: every glyph's path data parses into strokes inside its view box.
    #[test]
    fn every_glyph_parses_inside_its_view_box() {
        for glyph in Glyph::ALL {
            let subpaths = path::flatten(&glyph.path(), 0.25);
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
        let subpaths = path::flatten(&Glyph::Check.path(), 0.25);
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

    // RC-RATING-FIELD-1.2: a filled glyph covers its whole shape and nothing beside it, where its
    // path is open and where it has dents too: what a browser's `isPointInFill` says of the same
    // paths, which leaves a gap between the thumb and the fingers.
    #[test]
    fn filled_glyphs_cover_their_shapes() {
        let twice = |[a, b, c]: [Pos2; 3]| (b - a).rot90().dot(c - a).abs();
        let middle = Pos2::new(12.0, 12.0);
        for (glyph, inside, outside) in [
            (Glyph::Star, middle, Pos2::new(12.0, 19.0)),
            (Glyph::HandThumbUp, Pos2::new(17.5, 13.0), middle),
            (Glyph::HandThumbDown, Pos2::new(6.5, 13.0), middle),
            (Glyph::FaceSmile, middle, Pos2::new(2.0, 2.0)),
        ] {
            let mut covered = Vec::new();
            for stroke in glyph.strokes() {
                let subpaths = path::flattened(stroke.d);
                for (subpath, triangles) in subpaths.iter().zip(path::filled(stroke.d).iter()) {
                    let points = &subpath.points;
                    let corners = triangles
                        .iter()
                        .map(|corners| corners.map(|at| points[at as usize]));
                    covered.extend(corners.clone());
                    let filled: f32 = corners.map(twice).sum();
                    let next = points.iter().cycle().skip(1);
                    let outline: f32 = points
                        .iter()
                        .zip(next)
                        .map(|(a, b)| a.x * b.y - a.y * b.x)
                        .sum();
                    let name = glyph.name();
                    // The thumb's outline touches itself, where two triangles share a sliver.
                    assert!(
                        (filled - outline.abs()).abs() <= 0.005 * outline.abs() + 1e-4,
                        "{name}: {filled} of {outline}"
                    );
                }
            }
            let covers = |point: Pos2| {
                covered.iter().any(|&[a, b, c]| {
                    let parts = twice([point, b, c]) + twice([a, point, c]) + twice([a, b, point]);
                    parts - twice([a, b, c]) < 1e-3
                })
            };
            assert!(covers(inside), "{} at {inside:?}", glyph.name());
            assert!(!covers(outside), "{} at {outside:?}", glyph.name());
        }
    }

    // RC-GLYPH-2.1: every provider name has a glyph, once.
    #[test]
    fn provider_names_find_their_glyphs() {
        assert_eq!(Glyph::NAMED.len(), 222);
        for (name, glyph) in [
            ("compaction", Glyph::Compaction),
            ("source", Glyph::AcSource),
            ("boundary", Glyph::BoundaryWall),
            ("probe", Glyph::TestProbe),
            ("results", Glyph::Plot),
            ("thermal", Glyph::Thermometer),
            ("electrical", Glyph::Resistor),
            ("electromagnetic", Glyph::HorseshoeMagnet),
            ("backward", Glyph::Backward),
            ("forward", Glyph::Forward),
            ("arrow-path-rounded-square", Glyph::ArrowPathRoundedSquare),
            ("wrench-screwdriver", Glyph::WrenchScrewdriver),
            ("play-circle", Glyph::PlayCircle),
            ("cube", Glyph::Cube),
            ("cpu-chip", Glyph::CpuChip),
            ("lock-open", Glyph::LockOpen),
            ("cursor-arrow-rays", Glyph::CursorArrowRays),
            ("microphone", Glyph::Microphone),
            ("git-branch", Glyph::GitBranch),
        ] {
            assert_eq!(Glyph::named(name), Some(glyph));
        }
        for (index, (name, _)) in Glyph::NAMED.iter().enumerate() {
            assert!(
                !Glyph::NAMED[..index].iter().any(|(other, _)| other == name),
                "{name} twice"
            );
        }
        assert_ne!(Glyph::WrenchScrewdriver.path(), Glyph::Wrench.path());
        assert_eq!(Glyph::PlayCircle.path().matches('M').count(), 2);
        assert_eq!(Glyph::named("file-pdf"), Some(Glyph::DocumentPdf));
        assert_eq!(Glyph::named("map-pin"), Some(Glyph::MapPin));
        assert_eq!(Glyph::named("unit"), Some(Glyph::Ruler));
        assert_eq!(Glyph::named("zoom-fit"), Some(Glyph::ZoomFit));
        assert_eq!(Glyph::named("cutaway"), Some(Glyph::Cutaway));
        assert_eq!(Glyph::named("sphere-faceted"), Some(Glyph::SphereFaceted));
        assert_eq!(
            Glyph::named("sphere-wireframe"),
            Some(Glyph::SphereWireframe)
        );
        assert_eq!(
            Glyph::named("cube-perspective"),
            Some(Glyph::CubePerspective)
        );
        assert_eq!(
            Glyph::named("align-vertical-centers"),
            Some(Glyph::AlignVerticalCenters)
        );
        assert_eq!(
            Glyph::named("sign-out"),
            Some(Glyph::ArrowRightStartOnRectangle)
        );
        assert_eq!(
            Glyph::named("file-circuit-board"),
            Some(Glyph::CircuitBoard)
        );
        assert_eq!(
            Glyph::named("file-symbol-library"),
            Some(Glyph::SymbolLibrary)
        );
        assert_eq!(
            Glyph::named("file-footprint-library"),
            Some(Glyph::FootprintLibrary)
        );
        assert_eq!(Glyph::named("table-border-top"), Some(Glyph::BorderTop));
        assert_eq!(
            Glyph::named("text-align-justify"),
            Some(Glyph::TextAlignJustify)
        );
        assert_eq!(Glyph::named("orbit"), Some(Glyph::Orbit));
        assert_eq!(Glyph::named("no-such-glyph"), None);
    }

    /// The shapes `glyph` paints in `color` into a 24 point rect.
    fn painted(glyph: Glyph, color: Color32) -> Vec<egui::Shape> {
        let ctx = egui::Context::default();
        let mut output = ctx.run_pass(egui::RawInput::default(), |ctx| {
            let painter = ctx.layer_painter(egui::LayerId::background());
            glyph.paint(
                &painter,
                Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::splat(24.0)),
                color,
            );
        });
        output.textures_delta.clear();
        output
            .shapes
            .into_iter()
            .map(|clipped| clipped.shape)
            .collect()
    }

    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "an egui enum: only the named variants act here, and egui adds more"
    )]
    fn colors(shapes: &[egui::Shape]) -> Vec<Color32> {
        let mut found = Vec::new();
        for shape in shapes {
            match shape {
                egui::Shape::Path(path) => {
                    found.push(path.fill);
                    if let egui::epaint::ColorMode::Solid(color) = path.stroke.color {
                        found.push(color);
                    }
                }
                egui::Shape::Circle(circle) => found.push(circle.fill),
                _ => {}
            }
        }
        found
    }

    // RC-GLYPH-1.4: the full-color file glyphs keep their colors whatever the drawing color.
    #[test]
    fn full_color_glyphs_keep_their_colors() {
        let board = colors(&painted(Glyph::CircuitBoard, Color32::WHITE));
        assert!(
            board.contains(&Color32::from_rgb(0x2e, 0x7d, 0x32)),
            "the green board"
        );
        assert!(
            board.contains(&Color32::from_rgb(0xf5, 0xc0, 0x4a)),
            "the gold pads"
        );
        assert!(!board.contains(&Color32::WHITE));
        let sheet = colors(&painted(Glyph::Schematic, Color32::WHITE));
        assert!(
            sheet.contains(&Color32::from_rgb(0xec, 0xe3, 0xd0)),
            "the cream sheet"
        );
        assert!(
            sheet.contains(&Color32::from_rgb(0xc6, 0x28, 0x39)),
            "the red pins"
        );
        for library in [Glyph::SymbolLibrary, Glyph::FootprintLibrary] {
            let book = colors(&painted(library, Color32::WHITE));
            assert!(
                book.contains(&Color32::from_rgb(0xf4, 0xb8, 0x62)),
                "the orange cover"
            );
            assert!(library.is_full_color() && !book.contains(&Color32::WHITE));
        }
        assert!(Glyph::CircuitBoard.is_full_color() && !Glyph::DocumentPdf.is_full_color());
        // Other glyphs take the drawing color.
        assert!(colors(&painted(Glyph::Check, Color32::RED)).contains(&Color32::RED));
    }

    // RC-GLYPH-1.4: the spheres draw thin lines; the faceted one fades its facet edges and the
    // wireframe its rear edges.
    #[test]
    fn spheres_fade_their_minor_edges() {
        let look = |glyph: Glyph| -> Vec<(&str, Option<f32>, f32)> {
            glyph
                .strokes()
                .iter()
                .map(|stroke| (stroke.d, stroke.width, stroke.opacity))
                .collect()
        };
        let faceted = look(Glyph::SphereFaceted);
        let wireframe = look(Glyph::SphereWireframe);
        let widths = |strokes: &[(&str, Option<f32>, f32)]| {
            strokes.iter().all(|stroke| stroke.1 == Some(0.5))
        };
        assert!(widths(&faceted) && widths(&wireframe));
        let opacities = |strokes: &[(&str, Option<f32>, f32)]| -> Vec<f32> {
            strokes.iter().map(|stroke| stroke.2).collect()
        };
        assert_eq!(opacities(&faceted), [1.0, 0.25]);
        assert_eq!(opacities(&wireframe), [1.0, 1.0, 0.35]);
        let paths = |strokes: &[(&str, Option<f32>, f32)]| -> Vec<String> {
            strokes.iter().map(|stroke| stroke.0.to_owned()).collect()
        };
        assert_eq!(
            paths(&faceted),
            paths(wireframe.get(..2).unwrap_or_default())
        );
        let faded = colors(&painted(Glyph::SphereFaceted, Color32::WHITE));
        assert!(faded.contains(&Color32::WHITE), "the solid outline");
        assert!(
            faded.contains(&Color32::WHITE.gamma_multiply(0.25)),
            "the faded facets"
        );
        let rear = colors(&painted(Glyph::SphereWireframe, Color32::WHITE));
        assert!(
            rear.contains(&Color32::WHITE.gamma_multiply(0.35)),
            "the faded rear edges"
        );
    }

    // RC-GLYPH-1.4: a dashed stroke draws many short dashes, a solid one a single line.
    #[test]
    fn border_glyphs_draw_their_dotted_grid() {
        let none = painted(Glyph::BorderNone, Color32::RED);
        let top = painted(Glyph::BorderTop, Color32::RED);
        assert!(none.len() > 20, "dots, got {}", none.len());
        assert!(top.len() > none.len());
    }
}
