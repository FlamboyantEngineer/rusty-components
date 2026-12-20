//! Behaviour of the linked line chart's live streams, driven through their accessibility tree
//! as a user would.

use std::sync::Arc;

use egui::accesskit::Toggled;
use egui::{Key, Role, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{ChannelStream, LinkedChannel, LinkedLayout, LinkedLineChart};

struct Live {
    stream: Arc<ChannelStream>,
    newest: f64,
    visible: (f64, f64),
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
            },
            Live {
                stream,
                newest: 20.0,
                visible: (0.0, 0.0),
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
