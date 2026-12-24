//! Charts, canvases and drop zones inside a layer drawn at another scale (`egui::Scene`), where a
//! place on the screen is not the place in the layer.

use std::sync::Arc;

use egui::{
    Event, Modifiers, PointerButton, Pos2, Rect, Role, Scene, Sense, Ui, emath::TSTransform, vec2,
};
use egui_kittest::{Harness, kittest::Queryable as _};

/// Where the layer lies: half as large again, moved right and down.
fn layer() -> TSTransform {
    TSTransform::new(vec2(150.0, 75.0), 1.5)
}

fn scene<S: 'static>(
    state: S,
    mut draw: impl FnMut(&mut Ui, &mut S) + 'static,
) -> Harness<'static, S> {
    let mut harness = Harness::builder()
        .with_size(vec2(900.0, 700.0))
        .with_accessibility_check(false)
        .build_ui_state(
            move |ui, state: &mut S| {
                let mut shown = layer().inverse() * ui.max_rect();
                Scene::new()
                    .zoom_range(0.1..=4.0)
                    .sense(Sense::hover())
                    .max_inner_size(vec2(480.0, 380.0))
                    .show(ui, &mut shown, |ui| draw(ui, state));
            },
            state,
        );
    harness.run_steps(10);
    harness
}

/// Drags with the primary button between two places on the screen.
fn drag<S>(harness: &mut Harness<'_, S>, from: Pos2, to: Pos2, modifiers: Modifiers) {
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers,
    };
    harness.event(Event::ModifiersChanged(modifiers));
    harness.event(Event::PointerMoved(from));
    harness.run_steps(2);
    harness.event(button(from, true));
    harness.run_steps(2);
    for step in 1..=5_u8 {
        harness.event(Event::PointerMoved(from.lerp(to, f32::from(step) / 5.0)));
        harness.run_steps(2);
    }
    harness.event(button(to, false));
    harness.run_steps(3);
}

// RC-SIGNATURE-PAD-1.2: the pad takes strokes wherever its layer lies.
#[test]
fn a_scaled_signature_pad_takes_strokes() {
    use rusty_components::{SignaturePad, SignatureValue};
    let mut harness = scene(None, |ui, value: &mut Option<SignatureValue>| {
        let _ = SignaturePad::new("Signature", value).show(ui);
    });
    let pad = harness.get_by_role_and_label(Role::Image, "Signature");
    let area: Rect = layer() * pad.rect();
    drag(
        &mut harness,
        area.lerp_inside(vec2(0.2, 0.5)),
        area.lerp_inside(vec2(0.8, 0.5)),
        Modifiers::NONE,
    );
    assert!(harness.state().is_some(), "the stroke is drawn");
}

#[cfg(feature = "charts")]
fn capture() -> (Harness<'static, (f64, f64)>, Rect) {
    use rusty_components::{LinkedChannel, LinkedLineChart};
    let harness = scene((0.0, 0.0), |ui, range| {
        let values = (0..=100).map(|x| (f64::from(x), f64::from(x % 7)));
        *range = LinkedLineChart::new("c", "Capture")
            .show_readings(false)
            .default_cursors(Vec::new())
            .channel(LinkedChannel::new("a", "Alpha", values))
            .show(ui)
            .view
            .visible_range;
    });
    let plot = layer() * harness.get_by_role(Role::Pane).rect();
    (harness, plot)
}

// RC-CHART-14.2, RC-FOCUS-3.1: an interval begins where the drag began.
#[cfg(feature = "charts")]
#[test]
fn a_scaled_chart_selects_the_interval_dragged_over() {
    let (mut harness, plot) = capture();
    drag(
        &mut harness,
        plot.lerp_inside(vec2(0.2, 0.5)),
        plot.lerp_inside(vec2(0.8, 0.5)),
        Modifiers::SHIFT,
    );
    let (low, high) = *harness.state();
    assert!(
        (low - 20.0).abs() < 2.0 && (high - 80.0).abs() < 2.0,
        "{low} to {high}"
    );
}

// RC-CHART-14.2: the wheel zooms the chart under the pointer.
#[cfg(feature = "charts")]
#[test]
fn the_wheel_zooms_a_scaled_chart() {
    let (mut harness, plot) = capture();
    let before = *harness.state();
    harness.event(Event::PointerMoved(plot.center()));
    harness.run_steps(2);
    harness.event(Event::ModifiersChanged(Modifiers::CTRL));
    harness.event(Event::Zoom(1.5));
    harness.run_steps(10);
    let after = *harness.state();
    assert!(after.1 - after.0 < before.1 - before.0, "{after:?}");
}

/// A file dropped on the window, known by its path alone.
#[derive(Debug)]
struct Dropped(std::path::PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &std::path::Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        Ok(Vec::new())
    }
}

// RC-FILE-UPLOAD-2.9: of two zones the one under the pointer takes the file.
#[test]
fn a_scaled_drop_zone_takes_the_file_over_it() {
    use rusty_components::{FileUpload, FileUploadVariant};
    let mut harness = scene([0, 0], |ui, taken: &mut [usize; 2]| {
        for (label, taken) in ["Contract", "Photo"].into_iter().zip(taken) {
            *taken += FileUpload::new(label)
                .variant(FileUploadVariant::Dropzone)
                .width(300.0)
                .show(ui)
                .selected
                .len();
        }
    });
    let second = harness
        .get_all_by_role_and_label(Role::Button, "Browse")
        .last()
        .map(|browse| layer() * browse.rect().center());
    harness.event(Event::PointerMoved(second.unwrap_or_default()));
    harness.run_steps(2);
    harness
        .input_mut()
        .dropped_files
        .push(Arc::new(Dropped("/tmp/a.png".into())));
    harness.run_steps(3);
    assert_eq!(*harness.state(), [0, 1]);
}

// A row lights up under the pointer.
#[cfg(feature = "data-views")]
#[test]
fn a_scaled_table_row_lights_up_under_the_pointer() {
    use rusty_components::{Table, TableColumn, TableState};
    let mut harness = scene(TableState::default(), |ui, state| {
        let rows = ["apple", "pear"].map(str::to_owned);
        let name = TableColumn::new("name", "Name", |row: &String| row.as_str().into());
        let _ = Table::new("Fruit", &rows, &[name], |row: &String| row.clone()).show(ui, state);
    });
    let mut named = harness.query_all_by_label("pear");
    let row = layer() * named.next().expect("the row").rect().center();
    drop(named);
    let fills = |harness: &Harness<'_, TableState>| {
        let hover = rusty_components::Theme::of_ctx(&harness.ctx).hover();
        let shapes = harness.output().shapes.iter();
        shapes
            .filter(|shape| matches!(&shape.shape, egui::Shape::Rect(rect) if rect.fill == hover))
            .count()
    };
    let before = fills(&harness);
    harness.event(Event::PointerMoved(row));
    harness.run_steps(3);
    assert!(fills(&harness) > before, "the row under the pointer");
}
