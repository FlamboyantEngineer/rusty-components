//! Behaviour of the linked line chart's state channels, rows, buses, Set range dialog and live
//! streams, driven through their accessibility tree as a user would.

use std::sync::Arc;

use egui::accesskit::Toggled;
use egui::{Key, Role, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    BusValue, ChannelState, ChannelStream, ChartCursor, LinkedChannel, LinkedLayout,
    LinkedLineChart, Tone,
};

struct Live {
    stream: Arc<ChannelStream>,
    newest: f64,
    visible: (f64, f64),
    y_ranges: Vec<(String, (f64, f64))>,
}

fn live_harness(layout: LinkedLayout) -> Harness<'static, Live> {
    let stream = Arc::new(ChannelStream::new(LinkedChannel::new("v", "Voltage", [])));
    stream.extend((0..=200).map(|i| (f64::from(i) / 10.0, f64::from(i % 7))));
    let mut harness = Harness::builder()
        .with_size(vec2(640.0, 520.0))
        .build_ui_state(
            move |ui, live: &mut Live| {
                let response = LinkedLineChart::new("live", "Live")
                    .layout(layout)
                    .channel(live.stream.channel())
                    .live(10.0)
                    .show_readings(false)
                    .show(ui);
                live.visible = response.view.visible_range;
                live.y_ranges = response.y_ranges;
            },
            Live {
                stream,
                newest: 20.0,
                visible: (0.0, 0.0),
                y_ranges: Vec::new(),
            },
        );
    harness.run();
    harness
}

fn following(harness: &Harness<'_, Live>) -> bool {
    harness
        .get_by_role_and_label(Role::Button, "Live")
        .accesskit_node()
        .toggled()
        == Some(Toggled::True)
}

/// Streams one more second of samples.
fn stream_on(harness: &mut Harness<'_, Live>) {
    let stream = Arc::clone(&harness.state().stream);
    let start = harness.state().newest;
    for step in 1..=10 {
        stream.push(start + f64::from(step) / 10.0, 1.0);
    }
    harness.state_mut().newest = start + 1.0;
    harness.run();
}

fn close(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6
}

// RC-CHART-18.2: the view follows the newest samples until the reader pans away, follows again
// when panned back to the newest sample, and Live resumes at the reader's zoom.
#[test]
fn live_view_follows_pauses_and_resumes() {
    let mut harness = live_harness(LinkedLayout::Stacked);
    assert!(following(&harness));
    assert!(close(harness.state().visible, (10.0, 20.0)));
    stream_on(&mut harness);
    assert!(close(harness.state().visible, (11.0, 21.0)));
    harness
        .get_by_role_and_label(Role::Pane, "Voltage plot")
        .focus();
    harness.run();
    harness.key_press(Key::ArrowLeft);
    harness.run();
    assert!(!following(&harness), "panning away pauses");
    let paused = harness.state().visible;
    stream_on(&mut harness);
    assert!(
        close(harness.state().visible, paused),
        "a paused view stays"
    );
    harness.key_press(Key::ArrowRight);
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert!(
        following(&harness),
        "reaching the newest sample follows again"
    );
    stream_on(&mut harness);
    assert!(close(harness.state().visible, (13.0, 23.0)));
    // Zooming in pauses; Live follows again at the zoomed span.
    harness.key_press(Key::Plus);
    harness.run();
    assert!(!following(&harness));
    let span = harness.state().visible.1 - harness.state().visible.0;
    harness.get_by_role_and_label(Role::Button, "Live").click();
    harness.run();
    stream_on(&mut harness);
    assert!(following(&harness));
    let visible = harness.state().visible;
    assert!((visible.1 - 24.0).abs() < 1e-6, "{visible:?}");
    assert!(
        (visible.1 - visible.0 - span).abs() < 1e-6,
        "{visible:?} keeps {span}"
    );
}

fn drag(harness: &mut Harness<'_, Live>, from: egui::Pos2, to: egui::Pos2) {
    let press = |harness: &mut Harness<'_, Live>, pos, pressed| {
        harness.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    };
    harness.event(egui::Event::PointerMoved(from));
    harness.run();
    press(harness, from, true);
    harness.run();
    for step in 1..=6 {
        let t = step as f32 / 6.0;
        harness.event(egui::Event::PointerMoved(from + (to - from) * t));
        harness.run();
    }
    press(harness, to, false);
    harness.run();
}

// RC-CHART-18.2: dragging the view back to the newest sample follows the stream again.
#[test]
fn dragging_to_the_newest_sample_follows_again() {
    let mut harness = live_harness(LinkedLayout::Rows);
    let plot = harness
        .get_by_role_and_label(Role::Pane, "Voltage plot")
        .rect();
    let middle = plot.center();
    drag(&mut harness, middle, middle + vec2(150.0, 0.0));
    assert!(!following(&harness), "dragging back pauses");
    stream_on(&mut harness);
    drag(&mut harness, middle, middle - vec2(400.0, 0.0));
    assert!(following(&harness), "dragging to the newest sample follows");
    stream_on(&mut harness);
    assert!(
        (harness.state().visible.1 - 22.0).abs() < 1e-6,
        "{:?}",
        harness.state().visible
    );
}

// RC-CHART-15.9: Set range opens on the minimum with its text selected; Enter keeps a field's
// value, Control+Enter applies both.
#[test]
fn set_range_focuses_the_minimum_and_applies_on_control_enter() {
    let mut harness = live_harness(LinkedLayout::Stacked);
    let plot = harness
        .get_by_role_and_label(Role::Pane, "Voltage plot")
        .rect();
    let axis = egui::pos2(plot.left() - 12.0, plot.center().y);
    harness.event(egui::Event::PointerMoved(axis));
    harness.run();
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: axis,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run();
    }
    harness.get_by_label("Set range…").click();
    for _ in 0..6 {
        harness.run();
    }
    let minimum = harness.get_by_role_and_label(Role::TextInput, "Minimum");
    assert!(minimum.is_focused(), "the minimum takes focus");
    minimum.type_text("-2");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(
        harness
            .get_by_role_and_label(Role::TextInput, "Minimum")
            .value()
            .as_deref(),
        Some("-2"),
        "typing replaced the selected bound"
    );
    assert!(
        harness
            .query_by_role_and_label(Role::Dialog, "Set range")
            .is_some(),
        "Enter keeps the dialog"
    );
    let maximum = harness.get_by_role_and_label(Role::TextInput, "Maximum");
    maximum.focus();
    harness.run();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Maximum")
        .type_text("9");
    harness.run();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::Enter);
    for _ in 0..3 {
        harness.run();
    }
    assert!(
        harness
            .query_by_role_and_label(Role::Dialog, "Set range")
            .is_none(),
        "applied and closed"
    );
    assert_eq!(
        harness.state().y_ranges,
        vec![("v".to_owned(), (-2.0, 9.0))]
    );
}

/// A capture in rows: an amplitude that can be left out, a state line and a bus.
struct Capture {
    with_voltage: bool,
    readings: bool,
    y_ranges: Vec<(String, (f64, f64))>,
}

fn capture_harness(readings: bool) -> Harness<'static, Capture> {
    let voltage = Arc::new(LinkedChannel::new(
        "v",
        "Voltage",
        (0..=40).map(|i| (f64::from(i) / 10.0, f64::from(i % 5))),
    ));
    let current = Arc::new(LinkedChannel::new(
        "i",
        "Current",
        (0..=40).map(|i| (f64::from(i) / 10.0, f64::from(i % 3))),
    ));
    let enable = Arc::new(LinkedChannel::states(
        "en",
        "Enable",
        [
            ChannelState::new("OFF"),
            ChannelState::new("ON").tone(Tone::Success),
            ChannelState::new("Hi-Z").floating(true),
        ],
        [(0.0, 0), (2.0, 1), (3.5, 2), (4.0, 2)],
    ));
    let bus = Arc::new(LinkedChannel::bus(
        "data",
        "Data",
        8,
        [ChannelState::new("Start")],
        [
            (0.0, BusValue::Mark(0)),
            (1.0, BusValue::Value(0xA5)),
            (2.5, BusValue::Idle),
        ],
    ));
    let mut harness = Harness::builder()
        .with_size(vec2(640.0, 560.0))
        .build_ui_state(
            move |ui, capture: &mut Capture| {
                let mut chart = LinkedLineChart::new("capture", "Capture")
                    .layout(LinkedLayout::Rows)
                    .default_cursors(vec![ChartCursor::new("A", 1.5), ChartCursor::new("B", 3.0)])
                    .show_readings(capture.readings);
                if capture.with_voltage {
                    chart = chart.channel(Arc::clone(&voltage));
                }
                let response = chart
                    .channel(Arc::clone(&current))
                    .channel(Arc::clone(&enable))
                    .channel(Arc::clone(&bus))
                    .show(ui);
                capture.y_ranges = response.y_ranges;
            },
            Capture {
                with_voltage: true,
                readings,
                y_ranges: Vec::new(),
            },
        );
    harness.run();
    harness
}

/// Opens a row's axis menu with a right-click left of its plot.
fn open_axis_menu<S>(harness: &mut Harness<'_, S>, row: &str) {
    let plot = harness
        .get_by_role_and_label(Role::Pane, &format!("{row} plot"))
        .rect();
    let at = egui::pos2(plot.left() - 12.0, plot.center().y);
    harness.event(egui::Event::PointerMoved(at));
    harness.run();
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run();
    }
}

fn slider_value<S>(harness: &Harness<'_, S>, name: &str) -> String {
    harness
        .get_by_role_and_label(Role::Slider, name)
        .value()
        .unwrap_or_default()
}

// RC-CHART-17.3, RC-CHART-17.4, RC-CHART-17.7: cursors read a state's name and a bus value in
// its radix; the last state holds to the newest sample.
#[test]
fn cursors_read_state_names_and_bus_values() {
    let harness = capture_harness(true);
    let a = slider_value(&harness, "Cursor A");
    assert!(a.contains("Enable OFF"), "{a}");
    assert!(a.contains("Data 0xA5"), "{a}");
    let b = slider_value(&harness, "Cursor B");
    assert!(b.contains("Enable ON"), "{b}");
    assert!(b.contains("Data No data"), "{b}");
}

// RC-CHART-17.7: a bus row's axis menu writes its values in another radix.
#[test]
fn the_axis_menu_changes_a_bus_radix() {
    let mut harness = capture_harness(true);
    open_axis_menu(&mut harness, "Data");
    harness.get_by_label("Decimal").click();
    harness.run();
    harness.run();
    let a = slider_value(&harness, "Cursor A");
    assert!(a.contains("Data 165"), "{a}");
    open_axis_menu(&mut harness, "Data");
    harness.get_by_label("Binary").click();
    harness.run();
    harness.run();
    let a = slider_value(&harness, "Cursor A");
    assert!(a.contains("Data 0b1010_0101"), "{a}");
}

// RC-CHART-15.7: the host leaves the readings table out; cursors still read every channel.
#[test]
fn the_host_can_leave_the_readings_out() {
    let shown = capture_harness(true);
    assert!(
        shown
            .query_by_role_and_label(Role::Table, "Cursor readings")
            .is_some()
    );
    let hidden = capture_harness(false);
    assert!(
        hidden
            .query_by_role_and_label(Role::Table, "Cursor readings")
            .is_none()
    );
    assert!(slider_value(&hidden, "Cursor A").contains("Enable OFF"));
}

// RC-CHART-15.8, RC-CHART-17.5: removing a row leaves another row's y range on its channel.
#[test]
fn removing_a_row_keeps_the_others_state() {
    let mut harness = capture_harness(false);
    open_axis_menu(&mut harness, "Current");
    harness.get_by_label("Set range…").click();
    for _ in 0..6 {
        harness.run();
    }
    harness
        .get_by_role_and_label(Role::TextInput, "Minimum")
        .type_text("-1");
    harness.run();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::Enter);
    for _ in 0..3 {
        harness.run();
    }
    let kept = harness.state().y_ranges.clone();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].0, "i");
    assert!((kept[0].1.0 + 1.0).abs() < 1e-9, "{kept:?}");
    harness.state_mut().with_voltage = false;
    harness.run();
    harness.run();
    assert_eq!(harness.state().y_ranges, kept);
    assert!(harness.query_by_label("Voltage plot").is_none());
    let _ = harness.get_by_role_and_label(Role::Pane, "Current plot");
}

/// A chart of one channel whose axis shows `range`, with its Set range dialog open.
fn range_dialog(range: (f64, f64)) -> Harness<'static, Option<(f64, f64)>> {
    let mut harness = Harness::builder()
        .with_size(vec2(640.0, 560.0))
        .build_ui_state(
            move |ui, set: &mut Option<(f64, f64)>| {
                let response = LinkedLineChart::new("capture", "Capture")
                    .show_readings(false)
                    .channel(
                        LinkedChannel::new("v", "Voltage", [(0.0, range.0), (4.0, range.1)])
                            .y_range(range.0, range.1),
                    )
                    .show(ui);
                *set = response.y_ranges.first().map(|(_, range)| *range);
            },
            None,
        );
    harness.run();
    open_axis_menu(&mut harness, "Voltage");
    harness.get_by_label("Set range…").click();
    for _ in 0..6 {
        harness.run();
    }
    harness
}

// RC-CHART-15.9: the fields open with enough digits to tell the bounds of a narrow range apart,
// and bounds left alone apply as they are.
#[test]
fn set_range_tells_narrow_bounds_apart() {
    for (range, minimum, maximum) in [
        ((1000.1, 1000.4), "1,000.1", "1,000.4"),
        ((12_345.212_345, 12_345.4), "12,345.212", "12,345.4"),
        ((99_999.5, 100_000.4), "99,999.5", "100,000.4"),
        ((1.25e-12, 4.5e-12), "0.00000000000125", "0.0000000000045"),
        ((0.0, 5.0), "0", "5"),
    ] {
        let mut harness = range_dialog(range);
        let field = |harness: &Harness<'_, _>, name: &str| {
            harness
                .get_by_role_and_label(Role::TextInput, name)
                .value()
                .unwrap_or_default()
        };
        assert_eq!(field(&harness, "Minimum"), minimum);
        assert_eq!(field(&harness, "Maximum"), maximum);
        assert!(harness.query_by_label_contains("must be below").is_none());
        harness.get_by_role_and_label(Role::Button, "Apply").click();
        for _ in 0..3 {
            harness.run();
        }
        assert_eq!(*harness.state(), Some(range), "untouched bounds stay exact");
    }
}

// RC-CHART-15.2: a reading keeps up to twelve digits, and a power of ten where it is tiny.
#[test]
fn readings_keep_twelve_digits() {
    let mut harness = Harness::builder()
        .with_size(vec2(640.0, 520.0))
        .build_ui(|ui| {
            let samples = [(0.0, 1.0001), (1.0, 1.0002), (2.0, 2.5e-7)];
            let cursors = ["A", "B", "C"].iter().zip([0.0, 1.0, 2.0]);
            let _ = LinkedLineChart::new("signal", "Signal")
                .default_cursors(cursors.map(|(id, x)| ChartCursor::new(*id, x)).collect())
                .channel(LinkedChannel::new("v", "Voltage", samples))
                .show(ui);
        });
    harness.run();
    for (cursor, reading) in [
        ("Cursor A", "Voltage 1.0001"),
        ("Cursor B", "Voltage 1.0002"),
        ("Cursor C", "Voltage 2.5E-7"),
    ] {
        let value = slider_value(&harness, cursor);
        assert!(value.contains(reading), "{value}");
    }
}
