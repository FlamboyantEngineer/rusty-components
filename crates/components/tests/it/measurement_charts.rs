//! Behaviour of the charts on a numeric viewport, the event chart and the linked line chart,
//! driven through their accessibility tree as a user would.

use egui::{Key, Role, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    ChartCursor, ChartEvent, EventChart, LinkedChannel, LinkedLineChart, Reference,
};

/// The label of the node with keyboard focus.
fn focused(harness: &Harness<'_, impl Sized>) -> Option<String> {
    harness
        .query_by(|node| node.is_focused() && node.label().is_some())
        .and_then(|node| node.accesskit_node().label())
}

#[derive(Default)]
struct View {
    visible: (f64, f64),
    changed: bool,
}

fn events(ui: &mut egui::Ui, view: &mut View) {
    let response = EventChart::new("events", "Test run")
        .events([
            ChartEvent::interval("warm", "Warm-up", 0.0, 2.0),
            ChartEvent::point("start", "Start", 2.0),
            ChartEvent::point("peak", "Peak", 5.25),
            ChartEvent::interval("bad", "Reversed", 6.0, 4.0),
            ChartEvent::point("stop", "Stop", 10.0),
        ])
        .format_x(|value| format!("{value:.1} s"))
        .x_label("Time")
        .show(ui);
    view.visible = response.visible_range;
    view.changed |= response.range_changed;
}

fn event_harness() -> Harness<'static, View> {
    let mut harness = Harness::builder()
        .with_size(vec2(640.0, 260.0))
        .build_ui_state(events, View::default());
    harness.run();
    harness
}

// RC-CHART-16.1: valid events are named images with their exact values beside rounded ones; the
// summary counts them; a reversed interval is left out.
#[test]
fn events_are_named_with_their_values() {
    let harness = event_harness();
    let figure = harness.get_by_role_and_label(Role::Figure, "Test run");
    assert_eq!(
        figure.accesskit_node().description().as_deref(),
        Some("4 items")
    );
    let _ = harness.get_by_role_and_label(Role::Image, "Warm-up, 0.0 s (0) – 2.0 s (2)");
    let _ = harness.get_by_role_and_label(Role::Image, "Peak, 5.2 s (5.25)");
    assert!(harness.query_by_label_contains("Reversed").is_none());
}

// RC-CHART-16.1: the events share one tab stop; arrows and Home/End move along them by start.
#[test]
fn arrows_move_between_events() {
    let mut harness = event_harness();
    harness
        .get_by_role_and_label(Role::Image, "Warm-up, 0.0 s (0) – 2.0 s (2)")
        .focus();
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(focused(&harness).as_deref(), Some("Start, 2.0 s (2)"));
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(focused(&harness).as_deref(), Some("Peak, 5.2 s (5.25)"));
    harness.key_press(Key::Home);
    harness.run();
    assert_eq!(
        focused(&harness).as_deref(),
        Some("Warm-up, 0.0 s (0) – 2.0 s (2)")
    );
}

// RC-CHART-14.1: on the focused plot, + zooms at the centre, arrows pan inside the extent and
// Home resets.
#[test]
fn plot_keys_zoom_pan_and_reset() {
    let mut harness = event_harness();
    assert_eq!(harness.state().visible, (0.0, 10.0));
    harness
        .get_by_role_and_label(Role::Pane, "Time plot")
        .focus();
    harness.run();
    harness.key_press(Key::Plus);
    harness.run();
    assert!(harness.state().changed);
    assert_eq!(harness.state().visible, (1.0, 9.0));
    harness.key_press(Key::ArrowLeft);
    harness.run();
    assert_eq!(harness.state().visible, (0.0, 8.0));
    // Panning stops at the extent's edge.
    harness.key_press(Key::ArrowLeft);
    harness.run();
    assert_eq!(harness.state().visible, (0.0, 8.0));
    harness.key_press(Key::Home);
    harness.run();
    assert_eq!(harness.state().visible, (0.0, 10.0));
}

#[derive(Default)]
struct Linked {
    cursors: Vec<(String, f64)>,
    selected: Option<String>,
}

fn capture(ui: &mut egui::Ui, seen: &mut Linked) {
    let samples = (0..=10).map(|i| (f64::from(i), f64::from(i % 5)));
    let response = LinkedLineChart::new("capture", "Capture")
        .channel(
            LinkedChannel::new("v", "Voltage", samples)
                .unit("V")
                .threshold(2.5),
        )
        .channel(LinkedChannel::new("i", "Current", [(0.0, 1.0), (10.0, 2.0)]).unit("A"))
        .x_reference(Reference::line("trigger", "Trigger", 5.0))
        .default_cursors(vec![
            ChartCursor::new("A", 1.0),
            ChartCursor::new("B", 3.5),
            ChartCursor::new("O", 0.0).label("Origin").permanent(true),
        ])
        .x_label("Time")
        .show(ui);
    seen.cursors = response
        .cursors
        .iter()
        .map(|cursor| (cursor.id().to_owned(), cursor.value()))
        .collect();
    seen.selected = response.selected;
}

fn linked_harness() -> Harness<'static, Linked> {
    let mut harness = Harness::builder()
        .with_size(vec2(720.0, 900.0))
        .build_ui_state(capture, Linked::default());
    harness.run();
    harness
}

fn cursor(harness: &Harness<'_, Linked>, id: &str) -> Option<f64> {
    harness
        .state()
        .cursors
        .iter()
        .find(|(key, _)| key == id)
        .map(|(_, value)| *value)
}

// RC-CHART-15.2: a cursor's name stands at the top of its line, lower where a point's label is.
#[test]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "an egui enum: only the named variants act here, and egui adds more"
)]
fn a_cursors_name_keeps_clear_of_a_points_label() {
    let mut harness = Harness::builder()
        .with_size(vec2(720.0, 500.0))
        .build_ui(|ui| {
            let samples = (0..=10).map(|i| (f64::from(i), f64::from(i % 5)));
            let _ = LinkedLineChart::new("labels", "Capture")
                .channel(
                    LinkedChannel::new("v", "Voltage", samples)
                        .y_range(0.0, 4.0)
                        .point("p", "Overshoot", 0.5, 3.8),
                )
                .default_cursors(vec![ChartCursor::new("A", 1.0), ChartCursor::new("B", 8.0)])
                .show(ui);
        });
    harness.run();
    let painted = |label: &str| {
        harness
            .output()
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) if text.galley.job.text == label => {
                    Some(egui::Rect::from_min_size(text.pos, text.galley.size()))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {label}"))
    };
    let (point, a, b) = (painted("Overshoot"), painted("A"), painted("B"));
    assert!(!point.intersects(a), "{a:?} covers {point:?}");
    assert!(a.min.y > b.min.y, "A moved down, B stays at the top");
    assert!(point.x_range().contains(a.min.x), "the case still collides");
}

// RC-CHART-15.2: each cursor is a slider named after it whose value reads the coordinate and
// every channel's reading, ≈ marking an interpolated one.
#[test]
fn cursors_are_sliders_with_readings() {
    let harness = linked_harness();
    let slider = harness.get_by_role_and_label(Role::Slider, "Cursor B");
    assert_eq!(
        slider.value().as_deref(),
        Some("Time 3.5, Voltage ≈3.5 V, Current ≈1.35 A")
    );
    let _ = harness.get_by_role_and_label(Role::Slider, "Cursor Origin");
}

// RC-CHART-15.2: arrows move the focused cursor, snapping to a sample within 8 px; Home and End
// take it to the view's edges.
#[test]
fn keys_move_a_cursor() {
    let mut harness = linked_harness();
    harness
        .get_by_role_and_label(Role::Slider, "Cursor B")
        .focus();
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    // A hundredth of the view is 0.1; the sample at 4 is more than 8 px away, so B moves freely.
    let moved = cursor(&harness, "B").expect("B");
    assert!((moved - 3.6).abs() < 1e-9, "B at {moved}");
    harness.key_press(Key::End);
    harness.run();
    assert_eq!(cursor(&harness, "B"), Some(10.0));
    assert_eq!(harness.state().selected.as_deref(), Some("cursor:B"));
}

// RC-CHART-15.2: Delete removes a cursor, but a permanent one stays.
#[test]
fn delete_removes_all_but_permanent_cursors() {
    let mut harness = linked_harness();
    harness
        .get_by_role_and_label(Role::Slider, "Cursor A")
        .focus();
    harness.run();
    harness.key_press(Key::Delete);
    harness.run();
    assert_eq!(cursor(&harness, "A"), None);
    harness
        .get_by_role_and_label(Role::Slider, "Cursor Origin")
        .focus();
    harness.run();
    harness.key_press(Key::Delete);
    harness.run();
    assert_eq!(cursor(&harness, "O"), Some(0.0));
}

// RC-CHART-15.2, RC-CHART-15.3: the readings list cursors, fixed references, B − A and
// peak-to-peak per channel, their borders whole in the frame.
#[test]
fn readings_table_lists_cursors_and_results() {
    let mut harness = linked_harness();
    let _ = harness.get_by_role_and_label(Role::Table, "Cursor readings");
    expect_borders_inside_clip(&harness);
    for cell in ["3.5", "≈3.5", "≈1.35", "Visible range", "4", "1"] {
        assert!(
            harness
                .query_all_by_role_and_label(Role::Cell, cell)
                .next()
                .is_some(),
            "a cell {cell}"
        );
    }
    let _ = harness.get_by_role_and_label(Role::Button, "Trigger");
    harness.get_by_role_and_label(Role::Button, "B − A").click();
    harness.run();
    assert_eq!(harness.state().selected.as_deref(), Some("delta"));
}

// RC-CHART-15.3: the plot menu inserts a cursor with the first free id and places A at a
// channel's maximum.
#[test]
fn plot_menu_inserts_and_places_cursors() {
    let mut harness = linked_harness();
    harness
        .get_by_role_and_label(Role::Pane, "Voltage plot")
        .click_secondary();
    harness.run();
    harness
        .get_by_label("Place cursors at minimum and maximum")
        .click();
    harness.run();
    assert_eq!(cursor(&harness, "A"), Some(0.0));
    assert_eq!(cursor(&harness, "B"), Some(4.0));
    harness
        .get_by_role_and_label(Role::Pane, "Voltage plot")
        .click_secondary();
    harness.run();
    harness.get_by_label("Insert cursor").click();
    harness.run();
    assert!(cursor(&harness, "C").is_some());
}

/// Asserts every centred cell border is drawn whole inside its clip (RC-CHART-1.3, RC-CHART-15.3).
fn expect_borders_inside_clip<State>(harness: &Harness<'_, State>) {
    let mut strokes = 0;
    for clipped in &harness.output().shapes {
        if let egui::Shape::Rect(rect) = &clipped.shape
            && rect.stroke.width > 0.0
            && rect.stroke_kind == egui::StrokeKind::Middle
        {
            strokes += 1;
            let outer = rect.rect.expand(rect.stroke.width / 2.0);
            assert!(
                clipped.clip_rect.contains_rect(outer),
                "border {outer:?} reaches past the clip {:?}",
                clipped.clip_rect
            );
        }
    }
    assert!(strokes > 0, "the table draws its cell borders");
}

// RC-CHART-4.7: the active event's index is its place in the host's list, also when the list is
// not in order of start or holds an event that is not drawn.
#[test]
fn an_events_active_index_is_the_hosts() {
    let mut harness = Harness::builder()
        .with_size(vec2(640.0, 260.0))
        .build_ui_state(
            |ui, active: &mut Option<(String, usize)>| {
                *active = EventChart::new("events", "Test run")
                    .events([
                        ChartEvent::point("late", "Late", 5.0),
                        ChartEvent::interval("bad", "Reversed", 6.0, 4.0),
                        ChartEvent::point("early", "Early", 1.0),
                    ])
                    .show(ui)
                    .chart
                    .active
                    .map(|value| (value.series, value.index));
            },
            None,
        );
    harness.run();
    harness
        .get_by_role_and_label(Role::Image, "Early, 1")
        .focus();
    harness.run();
    assert_eq!(*harness.state(), Some(("early".to_owned(), 2)));
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(focused(&harness).as_deref(), Some("Late, 5"));
    assert_eq!(*harness.state(), Some(("late".to_owned(), 0)));
}

// RC-CHART-14.2: the plot leaves + and - pressed with Ctrl or Alt to the page.
#[test]
fn plot_zoom_keys_take_no_ctrl_or_alt() {
    let mut harness = event_harness();
    harness
        .get_by_role_and_label(Role::Pane, "Time plot")
        .focus();
    harness.run();
    for modifiers in [
        egui::Modifiers::ALT,
        egui::Modifiers::COMMAND,
        egui::Modifiers::CTRL,
    ] {
        for key in [Key::Plus, Key::Equals, Key::Minus] {
            harness.key_press_modifiers(modifiers, key);
            harness.run();
            assert_eq!(
                harness.state().visible,
                (0.0, 10.0),
                "{modifiers:?} {key:?}"
            );
        }
    }
    harness.key_press_modifiers(egui::Modifiers::SHIFT, Key::Plus);
    harness.run();
    assert_eq!(harness.state().visible, (1.0, 9.0));
    harness.key_press(Key::Minus);
    harness.run();
    assert_eq!(harness.state().visible, (0.0, 10.0));
}
