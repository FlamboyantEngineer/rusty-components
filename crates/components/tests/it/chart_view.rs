//! The view, cursors and rows of the linked line chart and the event chart, driven by pointer and
//! keys as a user would.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Role, pos2, vec2};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{
    AxisScale, BusValue, ChannelState, ChartCursor, ChartEvent, EventChart, LineChart, LineSeries,
    LinkedChannel, LinkedLayout, LinkedLineChart, Radix,
};

use super::drawing::{paths, texts};
use super::support::{Drive as _, window, window_of};

/// What a host gives the chart and reads back.
struct Host {
    samples: Vec<(f64, f64)>,
    layout: LinkedLayout,
    visible: (f64, f64),
    /// How many frames reported that the reader changed the range.
    changes: usize,
    cursors: Vec<f64>,
}

impl Host {
    fn new(samples: impl IntoIterator<Item = (f64, f64)>) -> Self {
        Self {
            samples: samples.into_iter().collect(),
            layout: LinkedLayout::Stacked,
            visible: (0.0, 0.0),
            changes: 0,
            cursors: Vec::new(),
        }
    }
}

/// 0 to `end` in whole steps of x.
fn wave(end: i32) -> impl Iterator<Item = (f64, f64)> {
    (0..=end).map(|i| (f64::from(i), f64::from(i % 5)))
}

/// A chart of one channel, `Alpha`, that `options` completes.
fn linked(
    host: Host,
    options: impl Fn(LinkedChannel, &Host) -> LinkedLineChart + 'static,
) -> Harness<'static, Host> {
    let mut harness = window_of(vec2(700.0, 400.0), host, move |ui, host: &mut Host| {
        ui.set_max_width(500.0);
        let channel = LinkedChannel::new("a", "Alpha", host.samples.clone());
        let response = options(channel, host).layout(host.layout).show(ui);
        host.visible = response.view.visible_range;
        host.changes += usize::from(response.view.range_changed);
        host.cursors = response.cursors.iter().map(ChartCursor::value).collect();
    });
    harness.run_steps(3);
    harness
}

/// The chart without readings or cursors.
fn bare(channel: LinkedChannel) -> LinkedLineChart {
    LinkedLineChart::new("l", "Capture")
        .default_cursors(Vec::new())
        .show_readings(false)
        .channel(channel)
}

fn plot(harness: &Harness<'_, impl Sized>) -> Rect {
    harness.rect_of(Role::Pane, "Alpha plot")
}

fn point_at(harness: &mut Harness<'_, impl Sized>, at: Pos2) {
    harness.event(Event::PointerMoved(at));
    harness.run_steps(2);
}

fn button(
    harness: &mut Harness<'_, impl Sized>,
    pos: Pos2,
    (button, pressed): (PointerButton, bool),
    modifiers: Modifiers,
) {
    harness.event(Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers,
    });
    harness.run_steps(2);
}

/// Drags through `path` with `modifiers` held.
fn drag(harness: &mut Harness<'_, impl Sized>, path: &[Pos2], modifiers: Modifiers) {
    harness.event(Event::ModifiersChanged(modifiers));
    let (first, last) = (path[0], path[path.len() - 1]);
    point_at(harness, first);
    button(harness, first, (PointerButton::Primary, true), modifiers);
    for at in &path[1..] {
        point_at(harness, *at);
    }
    button(harness, last, (PointerButton::Primary, false), modifiers);
    harness.event(Event::ModifiersChanged(Modifiers::NONE));
    harness.run_steps(2);
}

/// Every text painted in the last frame, with its place.
pub(super) fn painted(harness: &Harness<'_, impl Sized>) -> Vec<(String, Rect)> {
    texts(&harness.output().shapes)
        .map(|text| (text.galley.text().to_owned(), text.visual_bounding_rect()))
        .collect()
}

/// The labels painted left of the plot.
fn y_labels(harness: &Harness<'_, impl Sized>) -> Vec<String> {
    let plot = plot(harness);
    painted(harness)
        .into_iter()
        .filter(|(text, at)| {
            at.max.x < plot.min.x
                && plot.expand(12.0).y_range().contains(at.center().y)
                && !text.contains("Alpha")
        })
        .map(|(text, _)| text)
        .collect()
}

fn close(a: (f64, f64), b: (f64, f64), by: f64) -> bool {
    (a.0 - b.0).abs() < by && (a.1 - b.1).abs() < by
}

// RC-CHART-18.2: a new stream fills its window from the left, then the window scrolls.
#[test]
fn a_new_stream_fills_its_window_from_the_left() {
    let mut harness = linked(Host::new([(0.0, 1.0)]), |channel, _| {
        bare(channel).live(10.0)
    });
    for tenths in [0, 1, 10, 50, 99, 100, 120] {
        let newest = f64::from(tenths) / 10.0;
        if tenths > 0 {
            harness.state_mut().samples.push((newest, 2.0));
            harness.run_steps(2);
        }
        let start = (newest - 10.0).max(0.0);
        let visible = harness.state().visible;
        assert!(
            close(visible, (start, start + 10.0), 1e-6),
            "{newest}: {visible:?}"
        );
    }
}

// RC-CHART-17.6: a logarithmic row fits the decades of its values; values the axis cannot show do
// not count.
#[test]
fn a_logarithmic_row_fits_its_decades() {
    let samples = [
        (0.0, 0.001),
        (1.0, 0.01),
        (2.0, -5.0),
        (3.0, 1.0),
        (4.0, 10.0),
    ];
    let mut host = Host::new(samples);
    host.layout = LinkedLayout::Rows;
    let harness = linked(host, |channel, _| {
        bare(channel.y_scale(AxisScale::Log)).row_height(60.0)
    });
    assert_eq!(y_labels(&harness), ["0.001", "10"]);
}

// RC-CHART-3.3, RC-CHART-15.1: a y axis over values close together writes its step's decimals in
// every layout, so no two ticks read the same.
#[test]
fn close_y_ticks_read_apart() {
    for layout in [
        LinkedLayout::Stacked,
        LinkedLayout::Overlay,
        LinkedLayout::Rows,
    ] {
        for (low, high) in [(3.3001, 3.3004), (1001.32484, 1001.3252)] {
            let mut host = Host::new([(0.0, low), (1.0, high)]);
            host.layout = layout;
            let mut harness = linked(host, |channel, _| bare(channel));
            harness.run_steps(1);
            let labels: Vec<String> = painted(&harness)
                .into_iter()
                .map(|(text, _)| text)
                .filter(|text| text.starts_with("3.") || text.starts_with("1,001."))
                .collect();
            assert!(labels.len() > 1, "{layout:?} {labels:?}");
            for (place, label) in labels.iter().enumerate() {
                assert!(!labels[..place].contains(label), "{layout:?} {labels:?}");
            }
        }
    }
}

// RC-CHART-18.2: a paused view keeps its width when the stream drops the samples under it: it
// slides to the oldest sample kept.
#[test]
fn a_paused_view_slides_with_the_oldest_sample_kept() {
    let kept = |newest: i32| (newest - 40..=newest).map(|i| (f64::from(i), f64::from(i % 5)));
    let mut harness = linked(Host::new(kept(100)), |channel, _| bare(channel).live(10.0));
    harness.focus(Role::Pane, "Alpha plot").run_steps(2);
    harness.press(Key::ArrowLeft).run_steps(2);
    assert!(close(harness.state().visible, (88.0, 98.0), 1e-6));
    for newest in 101..=145 {
        harness.state_mut().samples = kept(newest).collect();
        harness.run_steps(2);
        let start = f64::from(newest - 40).max(88.0);
        let visible = harness.state().visible;
        assert!(
            close(visible, (start, start + 10.0), 1e-6),
            "{newest}: {visible:?}"
        );
    }
}

// RC-CHART-14.2: an interval dragged past the plot's edge ends at the edge.
#[test]
fn an_interval_dragged_past_the_edge_ends_there() {
    for (from, to, wanted) in [
        (0.5, 1.05, (50.0, 100.0)),
        (0.5, 1.3, (50.0, 100.0)),
        (0.5, -0.05, (0.0, 50.0)),
    ] {
        let mut harness = linked(Host::new(wave(100)), |channel, _| bare(channel));
        let plot = plot(&harness);
        let at = |t: f32| pos2(plot.min.x + plot.width() * t, plot.center().y);
        let path: Vec<Pos2> = (0..=100)
            .map(|step| at(from + (to - from) * step as f32 / 100.0))
            .collect();
        drag(&mut harness, &path, Modifiers::SHIFT);
        let visible = harness.state().visible;
        assert!(close(visible, wanted, 2.0), "{from} to {to}: {visible:?}");
    }
}

// RC-CHART-17.7: a bus value that does not fit its segment is left out, never cut to a digit that
// reads as another value; a state's name still shortens to its first letter.
#[test]
fn a_bus_value_is_whole_or_left_out() {
    for (radix, whole) in [(Radix::Hex, "0xA5"), (Radix::Dec, "165")] {
        let mut seen = 0;
        for width in [120.0, 160.0, 200.0, 600.0] {
            let mut harness = window(vec2(width, 300.0), move |ui| {
                let samples = (0..4)
                    .map(|i| (f64::from(i), BusValue::Value(0xA5)))
                    .chain([(4.0, BusValue::Mark(0)), (5.0, BusValue::Idle)]);
                let _ = LinkedLineChart::new("l", "Capture")
                    .layout(LinkedLayout::Rows)
                    .default_cursors(Vec::new())
                    .show_readings(false)
                    .format_x(|_| "x".to_owned())
                    .channel(
                        LinkedChannel::bus("a", "Alpha", 8, [ChannelState::new("Zed")], samples)
                            .radix(radix),
                    )
                    .show(ui);
            });
            harness.run_steps(3);
            let plot = plot(&harness);
            let texts: Vec<String> = painted(&harness)
                .into_iter()
                .filter(|(_, at)| plot.contains(at.center()))
                .map(|(text, _)| text)
                .collect();
            for text in &texts {
                assert!(text == whole || text.starts_with('Z'), "{width}: {texts:?}");
            }
            seen += texts.iter().filter(|text| *text == whole).count();
        }
        assert!(seen > 0, "a wide segment writes its value");
    }
}

// RC-CHART-15.2: a cursor dragged past the plot's edge waits there and follows the pointer back.
#[test]
fn a_cursor_dragged_past_the_edge_waits_there() {
    let mut harness = linked(
        Host::new((0..=200).map(|i| (f64::from(i) * 0.501, 1.0))),
        |channel, _| {
            bare(channel)
                .default_visible_range(40.0, 60.0)
                .default_cursors(vec![ChartCursor::new("A", 58.0)])
        },
    );
    let plot = plot(&harness);
    let at = |t: f32| pos2(plot.min.x + plot.width() * t, plot.center().y);
    point_at(&mut harness, at(0.9));
    let primary = |pressed| (PointerButton::Primary, pressed);
    button(&mut harness, at(0.9), primary(true), Modifiers::NONE);
    for (t, wanted) in [
        (0.95, 59.0),
        (1.0, 60.0),
        (1.02, 60.0),
        (1.3, 60.0),
        (0.5, 50.0),
        (-0.2, 40.0),
        (0.25, 45.0),
    ] {
        point_at(&mut harness, at(t));
        let value = harness.state().cursors[0];
        // Within the view, and no further from the pointer than a sample it snaps to.
        assert!((40.0..=60.0).contains(&value), "{t}: {value}");
        assert!((value - wanted).abs() < 0.4, "{t}: {value}");
        let _ = harness.get_by_role_and_label(Role::Slider, "Cursor A");
    }
    button(&mut harness, at(0.25), primary(false), Modifiers::NONE);
}

// RC-CHART-15.2: until the reader moves one, cursors A and B stand at the ends of the capture as
// it is now.
#[test]
fn default_cursors_follow_the_capture_until_moved() {
    let mut harness = linked(Host::new([]), |channel, _| {
        LinkedLineChart::new("l", "Capture").channel(channel)
    });
    harness.state_mut().samples = vec![(1000.0, 1.0), (2000.0, 2.0)];
    harness.run_steps(3);
    assert_eq!(harness.state().cursors, [1000.0, 2000.0]);
    let _ = harness.get_by_role_and_label(Role::Slider, "Cursor B");
    harness.focus(Role::Slider, "Cursor A").run_steps(2);
    harness.press(Key::ArrowRight).run_steps(2);
    let moved = harness.state().cursors.clone();
    assert!(moved[0] > 1000.0);
    harness.state_mut().samples.push((3000.0, 1.0));
    harness.run_steps(3);
    assert_eq!(harness.state().cursors, moved, "a moved pair stays");
}

#[test]
fn default_cursors_of_a_stream_stand_on_its_samples() {
    let mut harness = linked(Host::new([(0.0, 1.0)]), |channel, _| {
        LinkedLineChart::new("l", "Capture")
            .channel(channel)
            .live(10.0)
    });
    harness.state_mut().samples.push((4.0, 2.0));
    harness.run_steps(3);
    assert_eq!(harness.state().cursors, [0.0, 4.0]);
}

// RC-CHART-17.6: only rows fit their visible samples: another layout chosen after them has its
// own y range again.
#[test]
fn leaving_the_rows_drops_their_fitted_range() {
    let mut host = Host::new(wave(100));
    host.layout = LinkedLayout::Rows;
    let mut harness = linked(host, |channel, _| bare(channel));
    harness.state_mut().layout = LinkedLayout::Stacked;
    for (_, y) in &mut harness.state_mut().samples {
        *y *= 100.0;
    }
    harness.run_steps(3);
    let labels = y_labels(&harness);
    assert!(labels.contains(&"400".to_owned()), "{labels:?}");
}

// RC-CHART-17.6: a row whose channel fixes its y range keeps that range.
#[test]
fn a_fixed_y_range_holds_in_a_row() {
    let mut host = Host::new([(0.0, 2.49), (1.0, 2.5), (2.0, 2.51)]);
    host.layout = LinkedLayout::Rows;
    let harness = linked(host, |channel, _| bare(channel.y_range(0.0, 5.0)));
    let labels = y_labels(&harness);
    assert!(labels.contains(&"0".to_owned()), "{labels:?}");
    assert!(
        !labels.iter().any(|label| label.contains("2.4")),
        "{labels:?}"
    );
}

// RC-CHART-14.2: Ctrl+wheel zooms wherever the pointer is on the plot, over a cursor, a point's
// label or an event as well.
#[test]
fn zooming_works_over_the_marks_of_a_plot() {
    let mut harness = linked(Host::new(wave(100)), |channel, _| {
        bare(channel.point("p", "Peak", 20.0, 2.0))
            .default_cursors(vec![ChartCursor::new("A", 50.0)])
    });
    let cursor = harness.rect_of(Role::Slider, "Cursor A").center();
    let point = harness
        .get_by(|node| {
            node.role() == Role::Button && node.label().is_some_and(|name| name.contains("Peak,"))
        })
        .rect()
        .center();
    let mut span = 100.0;
    for at in [cursor, point] {
        point_at(&mut harness, at);
        harness.event(Event::Zoom(1.25));
        harness.run_steps(2);
        let visible = harness.state().visible;
        assert!(visible.1 - visible.0 < span * 0.9, "{visible:?}");
        span = visible.1 - visible.0;
        harness.event(Event::Zoom(0.1));
        harness.run_steps(2);
        span = span.max(100.0);
    }
}

#[test]
fn zooming_works_over_an_event() {
    let mut harness = window_of(
        vec2(640.0, 260.0),
        (0.0, 0.0),
        |ui, visible: &mut (f64, f64)| {
            *visible = EventChart::new("events", "Test run")
                .events([
                    ChartEvent::point("start", "Start", 0.0),
                    ChartEvent::interval("run", "Run", 4.0, 6.0),
                    ChartEvent::point("stop", "Stop", 10.0),
                ])
                .show(ui)
                .visible_range;
        },
    );
    harness.run_steps(2);
    let at = harness.rect_of(Role::Image, "Run, 4 – 6").center();
    point_at(&mut harness, at);
    harness.event(Event::Zoom(2.0));
    harness.run_steps(2);
    let (low, high) = *harness.state();
    assert!((high - low - 5.0).abs() < 1e-6, "{low} to {high}");
}

// RC-CHART-17.2: a zoomed state channel names only the levels inside its plot.
#[test]
fn a_zoomed_state_axis_names_only_levels_in_its_plot() {
    let mut harness = window(vec2(700.0, 700.0), |ui| {
        let _ = bare(LinkedChannel::new("b", "Before", [(0.0, 1.0), (4.0, 2.0)]))
            .allows_y_zoom(true)
            .channel(LinkedChannel::states(
                "a",
                "Alpha",
                ["Idle", "Run", "Stop", "Fault"].map(ChannelState::new),
                (0..4).map(|i| (i as f64, i)),
            ))
            .show(ui);
    });
    harness.run_steps(3);
    let plot = plot(&harness);
    point_at(
        &mut harness,
        pos2(plot.min.x - 10.0, plot.center().y - 20.0),
    );
    harness.event(Event::Zoom(3.0));
    harness.run_steps(3);
    let mut inside = 0;
    for (text, at) in painted(&harness) {
        if ["Idle", "Run", "Stop", "Fault"].contains(&text.as_str()) && at.max.x < plot.min.x {
            assert!(
                plot.expand(8.0).y_range().contains(at.center().y),
                "{text} {at:?}"
            );
            inside += 1;
        }
    }
    assert!((1..4).contains(&inside), "{inside} names");
}

// RC-CHART-14.1: only the reader's moves count as changes of the range, not a live view that
// follows its stream.
#[test]
fn following_a_stream_is_not_the_readers_change() {
    let mut harness = linked(Host::new(wave(20)), |channel, _| bare(channel).live(10.0));
    for newest in 21..30 {
        harness.state_mut().samples.push((f64::from(newest), 1.0));
        harness.run_steps(2);
    }
    assert_eq!(harness.state().changes, 0);
    harness.focus(Role::Pane, "Alpha plot").run_steps(2);
    harness.press(Key::ArrowLeft).run_steps(3);
    assert_eq!(harness.state().changes, 1);
}

// RC-CHART-15.4: a cursor placed from the plot's menu takes the sample within 8 px of the pointer,
// as a dragged one does.
#[test]
fn cursors_placed_from_the_menu_snap_to_a_sample() {
    for (items, count) in [(&["Insert cursor"][..], 1), (&["Cursor A", "Here"][..], 1)] {
        let mut harness = linked(
            Host::new((0..=10).map(|i| (f64::from(i) * 10.0, 1.0))),
            |channel, _| bare(channel),
        );
        let plot = plot(&harness);
        let at = pos2(plot.min.x + plot.width() * 0.5 + 5.0, plot.center().y);
        point_at(&mut harness, at);
        for pressed in [true, false] {
            button(
                &mut harness,
                at,
                (PointerButton::Secondary, pressed),
                Modifiers::NONE,
            );
        }
        for item in items {
            harness.run_steps(4);
            harness.click_label(item);
        }
        harness.run_steps(4);
        assert_eq!(harness.state().cursors.len(), count);
        assert_eq!(harness.state().cursors, [50.0]);
    }
}

// RC-CHART-14.2, RC-CHART-15.6: a pan, an interval and a moved y axis start where the button went
// down, however far the pointer had moved when the drag was noticed.
#[test]
fn drags_start_where_the_button_went_down() {
    let mut harness = linked(Host::new(wave(100)), |channel, _| bare(channel));
    let rect = plot(&harness);
    let at = |t: f32| pos2(rect.min.x + rect.width() * t, rect.center().y);
    drag(&mut harness, &[at(0.2), at(0.4), at(0.8)], Modifiers::SHIFT);
    let visible = harness.state().visible;
    assert!(close(visible, (20.0, 80.0), 0.5), "{visible:?}");
    // A quarter of the plot to the left moves the view by a quarter of its span.
    drag(&mut harness, &[at(0.5), at(0.4), at(0.25)], Modifiers::NONE);
    let visible = harness.state().visible;
    assert!(close(visible, (35.0, 95.0), 0.5), "{visible:?}");
}

#[test]
fn a_y_axis_moves_from_where_the_button_went_down() {
    let mut harness = window_of(
        vec2(700.0, 400.0),
        None,
        |ui, range: &mut Option<(f64, f64)>| {
            let response = bare(LinkedChannel::new("a", "Alpha", [(0.0, 10.0), (1.0, 20.0)]))
                .allows_y_pan(true)
                .show(ui);
            *range = response.y_ranges.first().map(|(_, range)| *range);
        },
    );
    harness.run_steps(3);
    let rect = plot(&harness);
    let at = |t: f32| pos2(rect.min.x - 10.0, rect.min.y + rect.height() * t);
    drag(
        &mut harness,
        &[at(0.2), at(0.5), at(0.7)],
        Modifiers::COMMAND,
    );
    let range = harness.state().expect("the axis moved");
    assert!(close(range, (15.0, 25.0), 0.2), "{range:?}");
}

// RC-CHART-14.2: a view zoomed out to the whole capture shows the whole capture as it grows.
#[test]
fn zooming_all_the_way_out_follows_a_growing_capture() {
    let mut harness = linked(Host::new(wave(100)), |channel, _| bare(channel));
    let at = plot(&harness).center();
    point_at(&mut harness, at);
    harness.event(Event::Zoom(1.25));
    harness.run_steps(2);
    assert!(!close(harness.state().visible, (0.0, 100.0), 1.0));
    harness.event(Event::Zoom(0.1));
    harness.run_steps(2);
    assert_eq!(harness.state().visible, (0.0, 100.0));
    harness.state_mut().samples = wave(200).collect();
    harness.run_steps(2);
    assert_eq!(harness.state().visible, (0.0, 200.0));
}

// RC-CHART-14.1: a single place widens by a twentieth of itself either side (1 for zero), so the
// axis has a tick step and names the place whole.
#[test]
fn an_axis_over_one_event_names_its_place() {
    for at in [0.4, 0.0] {
        let mut harness = window_of(
            vec2(640.0, 260.0),
            (0.0, 0.0),
            move |ui, visible: &mut (f64, f64)| {
                *visible = EventChart::new("events", "Test run")
                    .event(ChartEvent::point("a", "Start", at))
                    .show(ui)
                    .visible_range;
            },
        );
        harness.run_steps(2);
        let by = if at == 0.0 { 1.0 } else { at * 0.05 };
        assert!(
            close(*harness.state(), (at - by, at + by), 1e-9),
            "{:?}",
            harness.state()
        );
        assert!(
            painted(&harness)
                .iter()
                .any(|(text, _)| text.parse() == Ok(at)),
            "{:?}",
            painted(&harness)
        );
    }
}

// RC-FOCUS-3.1, 3.2
#[test]
fn only_the_primary_button_drags_on_a_plot() {
    let read = |harness: &Harness<'static, Host>| {
        let host = harness.state();
        format!("{:.3?} {:.3?}", host.visible, host.cursors)
    };
    let make = || {
        linked(Host::new(wave(100)), |channel, _| {
            bare(channel)
                .default_visible_range(40.0, 60.0)
                .default_cursors(vec![ChartCursor::new("A", 58.0)])
        })
    };
    let at = |harness: &Harness<'static, Host>, t: f32| {
        let plot = plot(harness);
        pos2(plot.min.x + plot.width() * t, plot.center().y)
    };
    let pan = |harness: &Harness<'static, Host>| (at(harness, 0.5), at(harness, 0.3));
    super::drags::assert_only_the_primary_button_drags("pan", make, pan, read);
    let cursor = |harness: &Harness<'static, Host>| (at(harness, 0.9), at(harness, 0.6));
    super::drags::assert_only_the_primary_button_drags("cursor", make, cursor, read);
}

/// The traces one frame painted, in paint order, by color. Open paths thinner than a pixel are
/// glyph strokes, not traces.
fn trace_colors(harness: &Harness<'_>) -> Vec<egui::Color32> {
    paths(&harness.output().shapes)
        .filter(|path| !path.closed && path.points.len() > 2 && path.stroke.width > 1.0)
        .filter_map(|path| match path.stroke.color {
            egui::epaint::ColorMode::Solid(color) => Some(color),
            egui::epaint::ColorMode::UV(_) => None,
        })
        .collect()
}

// RC-CHART-15.5: the overlay draws every channel in one plot 320 tall, each in its series color
// with its own y axis titled by its unit, and a legend of layer toggles beside the plot; hovering
// a channel's toggle draws it above the others.
#[test]
fn rc_chart_15_5_the_overlay_draws_every_channel_in_one_plot() {
    let mut harness = window(vec2(700.0, 500.0), |ui| {
        let _ = LinkedLineChart::new("o", "Capture")
            .layout(LinkedLayout::Overlay)
            .default_cursors(Vec::new())
            .show_readings(false)
            .channel(LinkedChannel::new("v", "Voltage", wave(20)).unit("V"))
            .channel(
                LinkedChannel::new(
                    "i",
                    "Current",
                    (0..=20).map(|i| (f64::from(i), f64::from(i % 3))),
                )
                .unit("A"),
            )
            .show(ui);
    });
    harness.run_steps(3);
    let panes: Vec<Rect> = harness
        .get_all_by_role(Role::Pane)
        .map(|pane| pane.rect())
        .collect();
    let [plot] = panes.as_slice() else {
        panic!("one plot: {panes:?}");
    };
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let first = rusty_components::series_color(&theme, 0, None);
    let second = rusty_components::series_color(&theme, 1, None);
    assert_eq!(trace_colors(&harness), [first, second]);
    let texts = painted(&harness);
    for unit in ["V", "A"] {
        let (_, at) = texts
            .iter()
            .find(|(text, _)| text == unit)
            .unwrap_or_else(|| panic!("the {unit} axis is titled"));
        assert!(
            at.bottom() <= plot.top(),
            "{unit} titles its axis above the plot: {at:?} {plot:?}"
        );
        assert!(
            at.left() < plot.left(),
            "{unit} titles its axis at the plot's start: {at:?} {plot:?}"
        );
    }
    let voltage = harness.rect_of(Role::Button, "Voltage (V)");
    let current = harness.rect_of(Role::Button, "Current (A)");
    assert!(
        voltage.min.x > plot.max.x && current.min.x > plot.max.x,
        "beside the plot"
    );
    assert!(current.min.y > voltage.max.y, "one under the other");
    let figure = harness.rect_of(Role::Figure, "Capture");
    assert!(figure.height() >= 320.0 - 0.5, "320 tall: {figure:?}");
    // The 320 px hold the titles over the plot and the x axis under it.
    assert!((240.0..=320.0).contains(&plot.height()), "{plot:?}");
    harness.hover_at(voltage.center());
    harness.run_steps(2);
    assert_eq!(
        trace_colors(&harness),
        [second, first],
        "the hovered channel draws last"
    );
}

// RC-CHART-15.10: channels that name one axis share its range, and the overlay draws it once.
// RC-CHART-15.5: a narrow chart has its legend above the plot.
#[test]
fn channels_that_name_one_axis_share_it() {
    let draw = |width: f32, shares: bool| {
        let mut harness = window(vec2(width, 600.0), move |ui| {
            let channel = |id: &str, name: &str, size: f64| {
                let points = (0..=20).map(move |i| (f64::from(i), size * f64::from(i % 2)));
                let channel = LinkedChannel::new(id, name, points).unit("V");
                if shares {
                    channel.axis("volts")
                } else {
                    channel
                }
            };
            let _ = LinkedLineChart::new("o", "Filter")
                .layout(LinkedLayout::Overlay)
                .default_cursors(Vec::new())
                .show_readings(false)
                .channel(channel("in", "Input", 8.0))
                .channel(channel("out", "Output", 4.0))
                .show(ui);
        });
        harness.run_steps(3);
        harness
    };
    // How high each trace goes, from the bottom of the plot.
    let heights = |harness: &Harness<'_>| -> Vec<f32> {
        let plot = harness.get_by_role(Role::Pane).rect();
        paths(&harness.output().shapes)
            .filter(|path| !path.closed && path.points.len() > 2 && path.stroke.width > 1.0)
            .map(|path| {
                let top = path
                    .points
                    .iter()
                    .map(|p| p.y)
                    .fold(f32::INFINITY, f32::min);
                (plot.max.y - top) / plot.height()
            })
            .collect()
    };
    let axes = |harness: &Harness<'_>| painted(harness).iter().filter(|(t, _)| t == "V").count();

    let own = draw(700.0, false);
    assert_eq!(axes(&own), 2);
    let high = heights(&own);
    assert!(
        (high[0] - high[1]).abs() < 0.01,
        "each fills the plot: {high:?}"
    );

    let shared = draw(700.0, true);
    assert_eq!(axes(&shared), 1);
    let high = heights(&shared);
    assert!(
        (high[0] - 2.0 * high[1]).abs() < 0.01,
        "half as high: {high:?}"
    );
    let plot = shared.get_by_role(Role::Pane).rect();
    assert!(shared.rect_of(Role::Button, "Input (V)").min.x > plot.max.x);

    let narrow = draw(300.0, true);
    let plot = narrow.get_by_role(Role::Pane).rect();
    let input = narrow.rect_of(Role::Button, "Input (V)");
    let output = narrow.rect_of(Role::Button, "Output (V)");
    assert!(input.max.y <= plot.min.y && output.max.y <= plot.min.y);
    assert!(plot.width() >= 150.0, "{plot:?}");
}

// RC-CHART-17.1: a state channel takes any list of named states and `(x, state)` samples, each
// state held until the next sample; an index past the list is a gap.
#[test]
fn rc_chart_17_1_states_hold_until_the_next_sample() {
    let read = |states: Vec<ChannelState>, at: [f64; 2]| {
        let harness = window(vec2(640.0, 400.0), move |ui| {
            let _ = LinkedLineChart::new("s", "Capture")
                .layout(LinkedLayout::Rows)
                .default_cursors(vec![
                    ChartCursor::new("A", at[0]),
                    ChartCursor::new("B", at[1]),
                ])
                .channel(LinkedChannel::states(
                    "m",
                    "Mode",
                    states.clone(),
                    [(0.0, 0), (2.0, 1), (4.0, 9), (6.0, 2), (8.0, 2)],
                ))
                .show(ui);
        });
        let mut harness = harness;
        harness.run_steps(3);
        let value = |name: &str| harness.value_of(Role::Slider, name).unwrap_or_default();
        (value("Cursor A"), value("Cursor B"))
    };
    let (a, b) = read(
        vec![
            ChannelState::new("OFF"),
            ChannelState::new("ON").tone(rusty_components::Tone::Success),
            ChannelState::new("Hi-Z").floating(true),
        ],
        [1.5, 7.0],
    );
    assert!(a.contains("Mode OFF"), "held from x 0: {a}");
    assert!(b.contains("Mode Hi-Z"), "{b}");
    let (gap, _) = read(
        ["Cool", "Heat", "Fan"].map(ChannelState::new).to_vec(),
        [5.0, 7.0],
    );
    assert!(
        !gap.contains("Mode Cool") && !gap.contains("Mode Heat") && !gap.contains("Mode Fan"),
        "a gap: {gap}"
    );
    let (heat, fan) = read(
        ["Cool", "Heat", "Fan"].map(ChannelState::new).to_vec(),
        [3.0, 6.5],
    );
    assert!(
        heat.contains("Mode Heat") && fan.contains("Mode Fan"),
        "{heat} {fan}"
    );
}

// RC-CHART-14.2: a zoom made during a drag is kept, along the values and along an axis: the drag
// goes on from the zoomed view.
#[test]
fn a_zoom_during_a_drag_is_kept() {
    let mut harness = linked(Host::new(wave(100)), |channel, _| bare(channel));
    let rect = plot(&harness);
    let at = |t: f32| pos2(rect.min.x + rect.width() * t, rect.center().y);
    let span = |harness: &Harness<'_, Host>| {
        let (low, high) = harness.state().visible;
        high - low
    };
    drag(&mut harness, &[at(0.2), at(0.4), at(0.8)], Modifiers::SHIFT);
    let down = (PointerButton::Primary, true);
    point_at(&mut harness, at(0.5));
    button(&mut harness, at(0.5), down, Modifiers::NONE);
    point_at(&mut harness, at(0.45));
    assert!((span(&harness) - 60.0).abs() < 0.5, "{}", span(&harness));
    harness.event(Event::Zoom(2.0));
    harness.run_steps(2);
    let zoomed = harness.state().visible;
    assert!((span(&harness) - 30.0).abs() < 0.5, "{zoomed:?}");
    point_at(&mut harness, at(0.45) + vec2(1.0, 0.0));
    let after = harness.state().visible;
    assert!(close(after, zoomed, 0.5), "{after:?} after {zoomed:?}");

    let mut harness = window_of(
        vec2(700.0, 400.0),
        None,
        |ui, range: &mut Option<(f64, f64)>| {
            let response = bare(LinkedChannel::new("a", "Alpha", [(0.0, 10.0), (1.0, 20.0)]))
                .allows_y_pan(true)
                .allows_y_zoom(true)
                .show(ui);
            *range = response.y_ranges.first().map(|(_, range)| *range);
        },
    );
    harness.run_steps(3);
    let rect = plot(&harness);
    let at = |t: f32| pos2(rect.min.x - 10.0, rect.min.y + rect.height() * t);
    harness.event(Event::ModifiersChanged(Modifiers::COMMAND));
    point_at(&mut harness, at(0.5));
    button(&mut harness, at(0.5), down, Modifiers::COMMAND);
    point_at(&mut harness, at(0.55));
    harness.event(Event::Zoom(2.0));
    harness.run_steps(2);
    let zoomed = harness.state().expect("the axis is zoomed");
    assert!(((zoomed.1 - zoomed.0) - 5.0).abs() < 0.5, "{zoomed:?}");
    point_at(&mut harness, at(0.55) + vec2(0.0, 1.0));
    let after = harness.state().expect("the axis is zoomed");
    assert!(close(after, zoomed, 0.1), "{after:?} after {zoomed:?}");
}

// RC-CHART-4.2: a series that has no points yet leaves the decimals of the others' x values alone.
#[test]
fn an_empty_series_keeps_the_decimals_of_the_x_values() {
    let harness = Harness::new_ui(|ui| {
        let two = LineSeries::new("a", "Alpha", [(1.0001, 3.0), (1.0002, 5.0)]);
        let empty = LineSeries::new("b", "Beta", Vec::<(f64, f64)>::new());
        LineChart::new("c", "Levels")
            .series(two)
            .series(empty)
            .show(ui);
    });
    assert!(harness.shows_label("Alpha, 1.0001: 3"));
    assert!(harness.shows_label("Alpha, 1.0002: 5"));
}

/// Opens the menu of the secondary button at `at` and presses `items` in turn.
fn choose_at(harness: &mut Harness<'_, Host>, at: Pos2, items: &[&str]) {
    point_at(harness, at);
    for pressed in [true, false] {
        button(
            harness,
            at,
            (PointerButton::Secondary, pressed),
            Modifiers::NONE,
        );
    }
    for item in items {
        harness.run_steps(4);
        harness.click(Role::MenuItem, item);
    }
    harness.run_steps(4);
}

// RC-CHART-15.2: the plot's menu adds a marker where the pointer is and moves one here; its own
// menu and the Delete key take it away.
#[test]
fn markers_are_placed_and_deleted_by_menu_and_key() {
    let readings = || Host::new((0..=10).map(|i| (f64::from(i) * 10.0, 1.0)));
    let mut harness = linked(readings(), |channel, _| bare(channel));
    let plot = plot(&harness);
    let across = |part: f32| pos2(plot.min.x + plot.width() * part, plot.center().y);
    let marker = |harness: &Harness<'_, Host>| {
        harness
            .query_by_role_and_label(Role::Slider, "Marker M1")
            .map(|slider| slider.rect())
    };
    assert_eq!(marker(&harness), None);
    choose_at(&mut harness, across(0.53), &["Add marker", "Here"]);
    let placed = marker(&harness).expect("a marker");
    assert!(
        (placed.center().x - across(0.53).x).abs() < 2.0,
        "{placed:?}"
    );
    choose_at(&mut harness, across(0.25), &["Marker M1", "Here"]);
    let moved = marker(&harness).expect("the marker").center();
    assert!((moved.x - across(0.25).x).abs() < 2.0, "{moved:?}");
    choose_at(&mut harness, moved, &["Delete marker"]);
    assert_eq!(marker(&harness), None);

    choose_at(&mut harness, across(0.53), &["Add marker", "Here"]);
    harness.focus(Role::Slider, "Marker M1").run_steps(3);
    harness.press(egui::Key::Delete).run_steps(3);
    assert_eq!(marker(&harness), None);
}
