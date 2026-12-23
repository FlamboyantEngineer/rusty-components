//! What assistive technology reads of an adjustable control, and moves it with (specs/FOCUS.md).

use egui::{
    Role, Ui,
    accesskit::{Action, ActionData, ActionRequest},
    vec2,
};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    ColorField, DockPane, DockPanel, Orientation, Pane, ResizeHandle, SplitView, ZoomControl,
};

/// Asks `action` of the named control as assistive technology does, and shows the frames after.
pub(super) fn ask<S>(
    harness: &mut Harness<'_, S>,
    role: Role,
    label: &str,
    action: Action,
    value: Option<f64>,
) {
    let (target_node, target_tree) = harness
        .get_by_role_and_label(role, label)
        .accesskit_node()
        .locate();
    harness.event(egui::Event::AccessKitActionRequest(ActionRequest {
        action,
        target_tree,
        target_node,
        data: value.map(ActionData::NumericValue),
    }));
    harness.run_steps(3);
}

/// The control's number, bounds and step.
pub(super) fn reach<S>(harness: &Harness<'_, S>, role: Role, label: &str) -> [Option<f64>; 4] {
    let node = harness.get_by_role_and_label(role, label);
    let node = node.accesskit_node();
    [
        node.numeric_value(),
        node.min_numeric_value(),
        node.max_numeric_value(),
        node.numeric_value_step(),
    ]
}

/// The control starts at `now`, steps by `step` and takes `set`; nothing gives it focus.
#[track_caller]
fn adjusts<S>(harness: &mut Harness<'_, S>, role: Role, label: &str, [now, step, set]: [f64; 3]) {
    let near = |harness: &Harness<'_, S>, expected: f64, when: &str| {
        let value = reach(harness, role, label)[0].unwrap_or(f64::NAN);
        assert!(
            (value - expected).abs() < 0.7,
            "{label} {when}: {value}, not {expected}"
        );
    };
    near(harness, now, "at first");
    let [_, min, max, by] = reach(harness, role, label);
    assert!(min.is_some_and(|min| min < now), "{label} min {min:?}");
    assert!(max.is_some_and(|max| max > now), "{label} max {max:?}");
    assert!(
        by.is_some_and(|by| (by - step).abs() < 0.7),
        "{label} step {by:?}"
    );
    ask(harness, role, label, Action::Increment, None);
    near(harness, now + step, "after Increment");
    ask(harness, role, label, Action::Decrement, None);
    near(harness, now, "after Decrement");
    ask(harness, role, label, Action::SetValue, Some(set));
    near(harness, set, "after SetValue");
    ask(harness, role, label, Action::SetValue, Some(1e9));
    near(
        harness,
        max.unwrap_or(f64::NAN),
        "after SetValue past the end",
    );
}

fn page<S: 'static>(state: S, show: fn(&mut Ui, &mut S)) -> Harness<'static, S> {
    let mut harness = Harness::builder()
        .with_size(vec2(800.0, 500.0))
        .build_ui_state(show, state);
    harness.run();
    harness
}

// RC-FOCUS-2.1: a zoom slider counts its levels.
#[test]
fn moves_a_zoom_slider() {
    let mut harness = page(100.0, |ui, zoom| {
        ZoomControl::new(zoom).show(ui);
    });
    adjusts(&mut harness, Role::Slider, "Zoom level", [3.0, 1.0, 1.0]);
    assert!((*harness.state() - 400.0).abs() < 1e-9);
}

// RC-FOCUS-2.1: a disabled slider offers nothing and refuses what is asked.
#[test]
fn leaves_a_disabled_slider() {
    let mut harness = page(100.0, |ui, zoom| {
        ZoomControl::new(zoom).enabled(false).show(ui);
    });
    ask(
        &mut harness,
        Role::Slider,
        "Zoom level",
        Action::Increment,
        None,
    );
    assert!((*harness.state() - 100.0).abs() < 1e-9);
}

// RC-FOCUS-2.1: a resize handle and a split's separators.
#[test]
fn moves_a_splitter() {
    let mut harness = page(200.0_f32, |ui, value| {
        ui.add(
            ResizeHandle::new(value, Orientation::Horizontal)
                .range(100.0..=400.0)
                .extent(400.0),
        );
    });
    adjusts(&mut harness, Role::Splitter, "Resize", [200.0, 20.0, 150.0]);

    let mut harness = page((), |ui, ()| {
        SplitView::new("assistive")
            .pane(Pane::percent("nav").default_size(30.0))
            .pane(Pane::percent("main"))
            .pane(
                Pane::pixel("side")
                    .default_size(200.0)
                    .min(100.0)
                    .max(300.0),
            )
            .show(ui, |ui, pane| {
                ui.label(pane);
            });
    });
    let nav = "Resize nav and main";
    adjusts(&mut harness, Role::Splitter, nav, [30.0, 5.0, 50.0]);
    let step = reach(&harness, Role::Splitter, "Resize main and side")[3].unwrap_or_default();
    let side = "Resize main and side";
    adjusts(&mut harness, Role::Splitter, side, [200.0, step, 150.0]);
}

// RC-FOCUS-2.1: a dock panel's separator.
#[test]
fn moves_a_dock_panel() {
    let mut harness = page((), |ui, ()| {
        DockPanel::new("assistive", "Details")
            .pane(DockPane::new("properties", "Properties"))
            .show(ui, |_| ());
    });
    let label = "Resize Details";
    let now = reach(&harness, Role::Splitter, label)[0].unwrap_or_default();
    adjusts(&mut harness, Role::Splitter, label, [now, 10.0, 250.0]);
}

// RC-FOCUS-2.1: a color's area moves its saturation, a track its channel.
#[test]
fn moves_a_color() {
    let mut harness = page(Some("#4d79ff".to_owned()), |ui, color| {
        ColorField::new("Accent", color).show(ui);
    });
    harness
        .get_by_role_and_label(Role::Button, "Accent")
        .click();
    harness.run_steps(3);
    adjusts(&mut harness, Role::Slider, "Hue", [225.0, 1.0, 120.0]);
    let area = harness
        .get_all_by_role(Role::Slider)
        .find_map(|node| {
            let node = node.accesskit_node();
            node.label().filter(|label| label != "Hue")
        })
        .unwrap_or_default();
    let now = reach(&harness, Role::Slider, &area)[0].unwrap_or_default();
    adjusts(&mut harness, Role::Slider, &area, [now, 1.0, 20.0]);
}
