//! Color keys are named images, including in constrained views.
use egui::{Color32, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::ColorLegend;

use super::chart_view::painted;

// RC-CHART-19.1, RC-CHART-19.2: the host's stops, ticks and keys stay in order, with
// a complete readout even in a box too small for the title or every tick.
#[test]
fn a_dense_key_preserves_its_ends_and_readout() {
    for horizontal in [false, true] {
        let harness = Harness::new_ui(move |ui| {
            let key = ColorLegend::new(
                "Levels",
                [
                    (2.0, Color32::BLUE),
                    (f32::NAN, Color32::GREEN),
                    (-0.1, Color32::RED),
                    (0.5, Color32::YELLOW),
                ],
            )
            .unit("parts per million")
            .ticks([
                (1.0, "10"),
                (0.99, "9.9"),
                (f32::INFINITY, "bad"),
                (-2.0, "1"),
                (0.0, "repeat"),
            ])
            .lines([f32::NAN, 0.5])
            .swatch("Missing", Color32::GRAY)
            .size(92.0, 116.0);
            let _ = ui.add(if horizontal { key.horizontal() } else { key });
        });
        let image = harness.get_by_role_and_label(Role::Image, "Levels [parts per million]");
        assert_eq!(
            image.accesskit_node().description().as_deref(),
            Some("1, 9.9, 10, Missing"),
            "the description must keep even the hidden positions"
        );
        let labels: Vec<_> = painted(&harness)
            .into_iter()
            .map(|(text, _)| text)
            .collect();
        assert!(labels.iter().any(|text| text == "1"), "low label was lost");
        assert!(
            labels.iter().any(|text| text == "10"),
            "high label was lost"
        );
        assert!(
            !labels.iter().any(|text| text == "9.9"),
            "tick collides with high label"
        );
        let mesh = harness.output().shapes.iter().find_map(|shape| {
            let egui::Shape::Mesh(mesh) = &shape.shape else {
                return None;
            };
            (mesh.vertices.len() == 6).then_some(mesh)
        });
        let mesh = mesh.expect("three clamped stops must make one three-pair mesh");
        assert!(
            mesh.vertices.iter().all(|v| v.pos.is_finite()),
            "invalid stop reached the painter"
        );
        assert_eq!(
            mesh.vertices.first().map(|v| v.color),
            Some(Color32::RED),
            "low end first"
        );
        assert_eq!(
            mesh.vertices.last().map(|v| v.color),
            Some(Color32::BLUE),
            "high end last"
        );
    }
}

// RC-CHART-19.2: a low box grows for its swatches, and the available space still limits it.
#[test]
fn a_low_key_keeps_the_names_of_its_swatches() {
    let shown = |room: f32| {
        let harness = Harness::new_ui(move |ui| {
            ui.set_max_height(room);
            let stops = [(0.0, Color32::RED), (1.0, Color32::BLUE)];
            let key = ColorLegend::new("Levels", stops)
                .ticks([(0.0, "1"), (1.0, "10")])
                .swatch("Below", Color32::GRAY)
                .swatch("Missing", Color32::BLACK)
                .size(112.0, 40.0);
            let _ = ui.add(key);
        });
        let image = harness.get_by_role_and_label(Role::Image, "Levels");
        let height = image.rect().height();
        let texts: Vec<_> = painted(&harness).into_iter().map(|(t, _)| t).collect();
        (height, texts)
    };
    let (height, texts) = shown(400.0);
    for name in ["Levels", "1", "10", "Below", "Missing"] {
        assert!(texts.iter().any(|t| t == name), "{name} in {texts:?}");
    }
    assert!((40.0..160.0).contains(&height), "{height}");
    let (height, _) = shown(50.0);
    assert!(height <= 50.0, "{height}");
}

// RC-CHART-19.3: a constant stop position, absent ticks or no stops gives a named empty state.
#[test]
fn an_incomplete_key_names_the_missing_data() {
    let harness = Harness::new_ui(|ui| {
        let _ = ui.add(ColorLegend::new("Empty", []).size(f32::NAN, f32::INFINITY));
        let _ = ui.add(ColorLegend::new("Repeated", [(0.7, Color32::RED); 2]).ticks([(0.7, "7")]));
        let _ = ui.add(ColorLegend::new(
            "Unnamed",
            [(0.0, Color32::RED), (1.0, Color32::BLUE)],
        ));
    });
    for name in ["Empty", "Repeated", "Unnamed"] {
        let image = harness.get_by_role_and_label(Role::Image, name);
        assert_eq!(
            image.accesskit_node().description().as_deref(),
            Some("No data"),
            "no numeric range should be implied"
        );
    }
    assert_eq!(
        painted(&harness)
            .iter()
            .filter(|(text, _)| text == "No data")
            .count(),
        3,
        "each key shows its empty state"
    );
}
