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
