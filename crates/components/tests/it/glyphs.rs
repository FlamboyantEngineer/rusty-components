//! RC-GLYPH-1.5 and RC-GLYPH-1.6. Custom artwork fits the same slots as built-in glyphs.

use std::sync::Arc;

use egui::load::{
    BytesPoll, SizeHint, SizedTexture, TextureLoadResult, TextureLoader, TexturePoll,
};
use egui::{Color32, Context, Role, Shape, TextureId, TextureOptions, vec2};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{Button, Glyph, Tree, TreeNode, TreeState};

const SYMBOL: Glyph = Glyph::outline("peak", "M3 19 L12 4 L21 19");
const URI: &str = "bytes://stripe.test";
const STRIPE: Glyph = Glyph::image(URI, b"stripe");

struct Stripe;

impl TextureLoader for Stripe {
    fn id(&self) -> &'static str {
        "glyph-test-stripe"
    }

    fn load(&self, ctx: &Context, uri: &str, _: TextureOptions, _: SizeHint) -> TextureLoadResult {
        assert_eq!(uri, URI, "only the stripe is asked for");
        let BytesPoll::Ready { bytes, .. } = ctx.try_load_bytes(uri)? else {
            panic!("expected inline data");
        };
        assert_eq!(bytes.as_ref(), b"stripe", "the inline bytes arrive");
        Ok(TexturePoll::Ready {
            texture: SizedTexture::new(TextureId::User(42), vec2(32.0, 16.0)),
        })
    }

    fn forget(&self, _: &str) {}
    fn forget_all(&self) {}
    fn byte_size(&self) -> usize {
        0
    }
}

#[test]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's shapes: only the named ones change here, and epaint adds more"
)]
fn custom_button_and_tree_glyphs_are_decorative() {
    assert_eq!(SYMBOL.name(), "peak");
    assert_eq!(SYMBOL.path(), "M3 19 L12 4 L21 19");
    assert_eq!(STRIPE.name(), URI);
    assert_eq!(STRIPE.path(), "");
    assert!(!Glyph::ALL.contains(&STRIPE));
    let mut harness = Harness::new_ui_state(
        |ui, (tree, clicked): &mut (TreeState, bool)| {
            if !ui.ctx().is_loader_installed(Stripe.id()) {
                ui.ctx().add_texture_loader(Arc::new(Stripe));
            }
            *clicked |= ui.add(Button::new("Climb").start_glyph(SYMBOL)).clicked();
            let nodes = [TreeNode::new("marker", "Trail marker").icon(STRIPE)];
            let _ = Tree::new("trails", "Trails").show(ui, &nodes, tree, |_, _| {});
        },
        (TreeState::default(), false),
    );
    harness.run();
    harness.get_by_role_and_label(Role::TreeItem, "Trail marker");
    harness.get_by_role_and_label(Role::Button, "Climb").click();
    harness.run();
    assert!(harness.state().1);
    let mesh = harness
        .output()
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            Shape::Mesh(mesh) if mesh.texture_id == TextureId::User(42) => Some(mesh),
            _ => None,
        })
        .expect("expected a full-color stripe");
    let size = mesh.calc_bounds().size();
    assert!(size.y > 0.0 && (size.x - 2.0 * size.y).abs() < 0.01);
    assert!(mesh.vertices.iter().all(|v| v.color == Color32::WHITE));
}

/// RC-GLYPH-1.1: every source glyph is there once, under its export's name, with path data from
/// each of the five source files.
#[test]
fn the_set_holds_every_source_glyph_by_name() {
    let names: Vec<&str> = Glyph::ALL.iter().map(|glyph| glyph.name()).collect();
    let mut unique = names.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), names.len(), "each name is used once");
    for (glyph, name) in Glyph::ALL.iter().zip(&names) {
        assert!(
            name.chars().next().is_some_and(|c| c.is_ascii_lowercase())
                && name.chars().all(|c| c.is_ascii_alphanumeric()),
            "{name} is the export's camel-case name"
        );
        assert!(!glyph.path().is_empty(), "{name} has path data");
    }
    // One glyph from each source file.
    assert_eq!(Glyph::Check.name(), "check", "from checkPath");
    assert_eq!(Glyph::ArrowPath.name(), "arrowPath", "from arrowPathPath");
    assert_eq!(Glyph::Orbit.name(), "orbit", "from orbitStrokes");
    assert_eq!(Glyph::FileBadgeImage.name(), "fileBadgeImage");
    assert_eq!(Glyph::TextAlignLeft.name(), "textAlignLeft");
    assert!(
        Glyph::Orbit.strokes().len() > 1,
        "the orbit is several strokes"
    );
    assert!(
        !Glyph::BorderAll.strokes().is_empty(),
        "table borders are strokes"
    );
    let board = Glyph::CircuitBoard.strokes();
    assert!(
        board.iter().all(|stroke| stroke.color.is_some()),
        "the circuit board keeps its full colors"
    );
    // The Heroicons MIT notice travels with the generated paths.
    let source = include_str!("../../src/glyph/generated.rs");
    assert!(source.contains("MIT License") && source.contains("Tailwind Labs"));
}

/// The open strokes painted in `color`: each one's width and the width of the box its points span.
fn open_strokes(shapes: &[egui::epaint::ClippedShape], color: Color32) -> Vec<(f32, f32)> {
    fn walk(shape: &Shape, color: Color32, found: &mut Vec<(f32, f32)>) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|shape| walk(shape, color, found)),
            Shape::Path(path) => {
                if !path.closed && path.stroke.color == egui::epaint::ColorMode::Solid(color) {
                    let span = egui::Rect::from_points(&path.points);
                    found.push((path.stroke.width, span.width()));
                }
            }
            Shape::Noop
            | Shape::Circle(_)
            | Shape::Ellipse(_)
            | Shape::LineSegment { .. }
            | Shape::Rect(_)
            | Shape::Band(_)
            | Shape::Text(_)
            | Shape::Mesh(_)
            | Shape::QuadraticBezier(_)
            | Shape::CubicBezier(_)
            | Shape::Callback(_)
            | Shape::Clear(_) => {}
        }
    }
    let mut found = Vec::new();
    for clipped in shapes {
        walk(&clipped.shape, color, &mut found);
    }
    found
}

/// The stroke width of the glyph painted in `color`, on its 24 unit view box, from a glyph whose
/// strokes span `units` across.
fn view_box_width(shapes: &[egui::epaint::ClippedShape], color: Color32, units: f32) -> f32 {
    let strokes = open_strokes(shapes, color);
    assert_eq!(strokes.len(), 1, "one stroke: {strokes:?}");
    strokes
        .first()
        .map_or(0.0, |&(width, span)| width * units / span)
}

// RC-GLYPH-1.3: glyphs stroke at 1.5 on the view box; a checkbox draws its check and its dash at
// 2.5.
#[test]
fn rc_glyph_1_3_strokes_and_the_checkbox_mark() {
    let ink = Color32::from_rgb(1, 2, 3);
    let mut plain = Harness::new_ui(move |ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(48.0, 48.0), egui::Sense::hover());
        Glyph::Check.paint(ui.painter(), rect, ink);
    });
    plain.run();
    let width = view_box_width(&plain.output().shapes, ink, 15.0);
    assert!(
        (width - 1.5).abs() < 0.05,
        "a glyph strokes at 1.5: {width}"
    );

    for (indeterminate, units) in [(false, 15.0), (true, 14.0)] {
        let mut harness = Harness::new_ui_state(
            move |ui, on: &mut bool| {
                ui.add(
                    rusty_components::Checkbox::new(on, "Remember me").indeterminate(indeterminate),
                );
            },
            true,
        );
        harness.run();
        let on_fill = rusty_theme::Theme::of_ctx(&harness.ctx).on_fill();
        let width = view_box_width(&harness.output().shapes, on_fill, units);
        assert!(
            (width - 2.5).abs() < 0.05,
            "the mark strokes at 2.5 (indeterminate {indeterminate}): {width}"
        );
    }
}

fn animated(still: bool, motion: bool) -> Harness<'static> {
    let harness = Harness::builder()
        .with_size(vec2(120.0, 120.0))
        .with_step_dt(0.4)
        .build_ui(move |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(48.0, 48.0), egui::Sense::hover());
            if still {
                rusty_components::AnimatedGlyph::Book.paint_still(
                    ui.painter(),
                    rect,
                    Color32::BLACK,
                );
            } else {
                rusty_components::AnimatedGlyph::Book.paint(ui, rect, Color32::BLACK);
            }
        });
    let time = if motion {
        rusty_theme::Theme::of_ctx(&harness.ctx)
            .tokens
            .duration_fast
    } else {
        0.0
    };
    harness
        .ctx
        .all_styles_mut(|style| style.animation_time = time);
    harness
}

fn drawing(harness: &Harness<'_>) -> String {
    format!("{:?}", harness.output().shapes)
}

fn repaint_delay(harness: &Harness<'_>) -> std::time::Duration {
    harness
        .output()
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .map_or(std::time::Duration::MAX, |viewport| viewport.repaint_delay)
}

// RC-GLYPH-3.3: `paint` draws the current frame and asks for the next; under reduced motion it
// rests on its first frame, its still glyph's drawing, and asks for none.
#[test]
fn rc_glyph_3_3_paint_animates_unless_motion_is_reduced() {
    let mut still = animated(true, false);
    still.run_steps(2);
    let mut reduced = animated(false, false);
    reduced.run_steps(2);
    assert_eq!(
        drawing(&reduced),
        drawing(&still),
        "rests on the first frame"
    );
    assert!(
        repaint_delay(&reduced) > std::time::Duration::from_secs(1),
        "asks for no frame"
    );
    reduced.run_steps(3);
    assert_eq!(drawing(&reduced), drawing(&still), "and stays there");

    let mut moving = animated(false, true);
    moving.step();
    assert_eq!(
        repaint_delay(&moving),
        std::time::Duration::ZERO,
        "asks for the next frame"
    );
    let first = drawing(&moving);
    moving.step();
    assert_ne!(drawing(&moving), first, "the next frame differs");
}
