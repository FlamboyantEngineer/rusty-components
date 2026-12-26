//! The charts over data and options a careless host can hand them (missing or endless bounds,
//! values too close together, far-off days): every frame ends and still reads.

use egui::{Event, Role, Vec2, pos2, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    BarChart, BarLayout, BarOrientation, BarSeries, BusValue, CalendarHeatmap, ChartCursor,
    ChartEvent, Columns, Date, DonutChart, DonutSegment, EventChart, Grid, LineChart, LineSeries,
    LinkedChannel, LinkedLayout, LinkedLineChart, ScatterChart, ScatterSeries, Sparkline,
};

use super::support::Drive as _;

/// Draws `ui` for two frames.
fn drawn(size: Vec2, ui: impl FnMut(&mut egui::Ui) + 'static) -> Harness<'static> {
    let mut harness = Harness::builder().with_size(size).build_ui(ui);
    harness.run_steps(2);
    harness
}

/// Every text painted in the last frame.
fn painted(harness: &Harness<'_, impl Sized>) -> Vec<String> {
    let texts = super::chart_view::painted(harness).into_iter();
    texts.map(|(text, _)| text).collect()
}

// RC-CHART-3.4: values that differ by rounding only, or whose spread is near the resolution of
// their size, draw and end the frame, on every axis.
#[test]
fn values_too_close_for_a_tick_step_still_draw() {
    let sets: [[f64; 3]; 4] = [
        [1.0, 1.000_000_000_000_000_4, 1.0],
        [0.1 + 0.2 + 0.3, 0.6, 0.600_000_000_000_000_2],
        [1e16, 1e16 + 2.0, 1e16 + 4.0],
        [5e-324, 1e-323, 5e-324],
    ];
    for set in sets {
        for layout in [
            LinkedLayout::Stacked,
            LinkedLayout::Overlay,
            LinkedLayout::Rows,
        ] {
            let harness = drawn(vec2(600.0, 500.0), move |ui| {
                let up = set.iter().zip([0.0, 1.0, 2.0]).map(|(y, x)| (x, *y));
                let along = set.iter().zip([0.0, 1.0, 2.0]).map(|(x, y)| (*x, y));
                let _ = LinkedLineChart::new("y", "Up")
                    .layout(layout)
                    .channel(LinkedChannel::new("a", "Alpha", up))
                    .show(ui);
                let _ = LinkedLineChart::new("x", "Along")
                    .layout(layout)
                    .channel(LinkedChannel::new("a", "Beta", along))
                    .show(ui);
            });
            let _ = harness.get_by_role_and_label(Role::Figure, "Along");
        }
        let harness = drawn(vec2(600.0, 1200.0), move |ui| {
            let points: Vec<(f64, f64)> = set.iter().map(|x| (*x, *x)).collect();
            let _ = LineChart::new("line", "Line")
                .series(LineSeries::new("a", "Alpha", points.clone()))
                .show(ui);
            let _ = ScatterChart::new("scatter", "Scatter")
                .series(ScatterSeries::new("a", "Alpha", points))
                .show(ui);
            let _ = EventChart::new("events", "Events")
                .events(set.map(|x| ChartEvent::point(x.to_string(), "Event", x)))
                .show(ui);
        });
        let _ = harness.get_by_role_and_label(Role::Figure, "Events");
    }
}

// RC-CHART-3.4, RC-CHART-14.2: a capture stamped in nanoseconds zooms until its ticks would
// stop differing, and no further.
#[test]
fn nanosecond_stamps_zoom_to_a_readable_axis() {
    let mut harness = Harness::builder()
        .with_size(vec2(600.0, 300.0))
        .build_ui_state(
            |ui, visible: &mut (f64, f64)| {
                let samples = (0..1000).map(|i| (1.76e18 + f64::from(i) * 1e5, f64::from(i % 7)));
                *visible = LinkedLineChart::new("l", "Capture")
                    .show_readings(false)
                    .default_cursors(Vec::new())
                    .channel(LinkedChannel::new("a", "Alpha", samples))
                    .show(ui)
                    .view
                    .visible_range;
            },
            (0.0, 0.0),
        );
    harness.run_steps(2);
    let at = harness.rect_of(Role::Pane, "Alpha plot").center();
    harness.event(Event::PointerMoved(at));
    for _ in 0..40 {
        harness.event(Event::Zoom(2.0));
        harness.step();
    }
    let (low, high) = *harness.state();
    assert!(high - low > 1000.0, "{low} to {high}");
    let mut ticks: Vec<String> = painted(&harness)
        .into_iter()
        .filter(|text| text.starts_with("1,7"))
        .collect();
    let count = ticks.len();
    ticks.dedup();
    assert!(count > 2 && ticks.len() == count, "{ticks:?}");
}

// RC-CHART-15.6: zooming a y axis stops at a millionth of its full range.
#[test]
fn zooming_a_y_axis_stops_at_a_millionth_of_its_range() {
    let mut harness = Harness::builder()
        .with_size(vec2(700.0, 400.0))
        .build_ui_state(
            |ui, ranges: &mut Vec<(String, (f64, f64))>| {
                *ranges = LinkedLineChart::new("l", "Capture")
                    .allows_y_zoom(true)
                    .show_readings(false)
                    .channel(LinkedChannel::new(
                        "a",
                        "Alpha",
                        [(0.0, 1000.0), (4.0, 1003.0)],
                    ))
                    .show(ui)
                    .y_ranges;
            },
            Vec::new(),
        );
    harness.run_steps(2);
    let plot = harness.rect_of(Role::Pane, "Alpha plot");
    harness.event(Event::PointerMoved(pos2(
        plot.min.x - 10.0,
        plot.center().y + 7.0,
    )));
    for _ in 0..60 {
        harness.event(Event::Zoom(2.0));
        harness.step();
    }
    let (low, high) = harness.state()[0].1;
    assert!((3e-6..=1e-5).contains(&(high - low)), "{low} to {high}");
}

// RC-CHART-3.3, RC-CHART-12.2: a bound that is not a finite number fixes nothing, and values as
// far apart as numbers go still draw.
#[test]
fn bounds_that_are_not_finite_are_left_out() {
    let ends = [
        None,
        Some(f64::NAN),
        Some(f64::INFINITY),
        Some(f64::NEG_INFINITY),
        Some(2.0),
    ];
    let sets: [&[f64]; 4] = [
        &[5.0],
        &[1.0, 3.0],
        &[f64::MAX, f64::MIN],
        &[f64::MAX, f64::MAX],
    ];
    for values in sets {
        let mut harness = Harness::builder()
            .with_size(vec2(600.0, 2400.0))
            .build_ui_state(
                move |ui, bounds| every_chart(ui, values, *bounds),
                (None, None),
            );
        for low in ends {
            for high in ends {
                *harness.state_mut() = (low, high);
                harness.run_steps(2);
                let texts = painted(&harness);
                assert!(
                    !texts.iter().any(|t| t.contains("NaN") || t.contains('∞')),
                    "{values:?} {low:?} {high:?}: {texts:?}"
                );
                assert!(harness.query_all_by_role(Role::Image).count() > 6 * values.len());
            }
        }
    }
}

/// Every chart that takes bounds, over `values` as its amplitudes and its places.
fn every_chart(ui: &mut egui::Ui, values: &[f64], (low, high): (Option<f64>, Option<f64>)) {
    let points: Vec<(f64, f64)> = values.iter().map(|value| (*value, *value)).collect();
    let mut spark = Sparkline::new(values.to_vec()).label("Spark");
    let mut line =
        LineChart::new("line", "Line").series(LineSeries::new("a", "Alpha", points.clone()));
    if let Some(low) = low {
        (spark, line) = (spark.min_value(low), line.min_value(low));
    }
    if let Some(high) = high {
        (spark, line) = (spark.max_value(high), line.max_value(high));
    }
    ui.add(spark);
    let _ = line.show(ui);
    for (id, layout, orientation) in [
        ("g", BarLayout::Grouped, BarOrientation::Vertical),
        ("s", BarLayout::Stacked, BarOrientation::Vertical),
        ("h", BarLayout::Stacked, BarOrientation::Horizontal),
    ] {
        let mut bars = BarChart::new(id, "Bars")
            .categories(["x"])
            .layout(layout)
            .orientation(orientation);
        for (place, value) in values.iter().enumerate() {
            bars = bars.series(BarSeries::new(place.to_string(), "Alpha", [*value]));
        }
        if let Some(low) = low {
            bars = bars.min_value(low);
        }
        if let Some(high) = high {
            bars = bars.max_value(high);
        }
        let _ = bars.show(ui);
    }
    let _ = ScatterChart::new("scatter", "Scatter")
        .series(ScatterSeries::new("a", "Alpha", points.clone()))
        .x_range(low, high)
        .y_range(low, high)
        .show(ui);
    let mut heat = CalendarHeatmap::new("heat", "Heat").days(
        (0i64..)
            .zip(values)
            .map(|(day, value)| (Date::from_days(20_000 + day), *value)),
    );
    if let Some(low) = low {
        heat = heat.min_value(low);
    }
    if let Some(high) = high {
        heat = heat.max_value(high);
    }
    let _ = heat.show(ui);
    let mut channel = LinkedChannel::new("a", "Alpha", points);
    if let (Some(low), Some(high)) = (low, high) {
        channel = channel.y_range(low, high);
    }
    let _ = LinkedLineChart::new("linked", "Linked")
        .show_readings(false)
        .channel(channel)
        .show(ui);
}

/// Each chart told to be `length` tall (or wide), in one cell of a grid.
fn sized_charts(ui: &mut egui::Ui, length: f32) {
    let points = [(1.0, 1.0), (2.0, 2.0)];
    let _ = LineChart::new("line", "Line")
        .height(length)
        .series(LineSeries::new("a", "Alpha", points))
        .show(ui);
    let _ = ScatterChart::new("scatter", "Scatter")
        .height(length)
        .series(ScatterSeries::new("a", "Alpha", points))
        .show(ui);
    let _ = BarChart::new("bar", "Bars")
        .height(length)
        .categories(["x"])
        .series(BarSeries::new("a", "Alpha", [1.0]))
        .show(ui);
    let _ = DonutChart::new("donut", "Donut")
        .diameter(length)
        .segment(DonutSegment::new("a", "Alpha", 1.0))
        .show(ui);
    let _ = LinkedLineChart::new("linked", "Linked")
        .channel_height(length)
        .channel(LinkedChannel::new("a", "Alpha", points))
        .show(ui);
    ui.add(
        Sparkline::new([1.0, 2.0])
            .label("Spark")
            .size(length, length),
    );
}

// RC-CHART-4.6: a chart told to fill the endless height of a grid's cell keeps its own height, as
// it does for a height below zero or one that is not a number.
#[test]
fn heights_that_are_not_finite_keep_the_default() {
    for length in [f32::INFINITY, f32::NAN, -50.0] {
        let harness = drawn(vec2(900.0, 1600.0), move |ui| {
            Grid::new(Columns::Count(1)).show(ui, |grid| {
                grid.cell(|ui| sized_charts(ui, length));
            });
        });
        let height = |label: &str| harness.rect_of_label(label).height();
        for label in ["Line", "Scatter", "Bars"] {
            assert!(
                (240.0..300.0).contains(&height(label)),
                "{label} {}",
                height(label)
            );
        }
        assert!((160.0..240.0).contains(&height("Donut")));
        assert!((160.0..500.0).contains(&height("Linked")));
        assert!((height("Spark") - 24.0).abs() < 0.5);
    }
}

// RC-CHART-3.2: grid lines dash only what shows of the plot, so a very tall chart stays cheap.
#[test]
fn tall_charts_dash_only_what_shows() {
    let harness = drawn(vec2(600.0, 400.0), |ui| sized_charts(ui, 1e6));
    let shapes = harness.output().shapes.len();
    assert!(shapes < 20_000, "{shapes} shapes");
}

// RC-CHART-4.6: a chart shorter than its margins still draws.
#[test]
fn charts_shorter_than_their_margins_draw() {
    for length in [0.0, 10.0, 33.0] {
        let harness = drawn(vec2(600.0, 900.0), move |ui| sized_charts(ui, length));
        let _ = harness.get_by_role_and_label(Role::Figure, "Linked");
    }
}

// RC-CHART-11.1: days further apart than twenty years draw the twenty years that hold the most of
// them; the table still lists every one.
#[test]
fn a_far_off_day_leaves_the_others_drawn() {
    let near = |day: i64| Date::from_days(20_000 + day);
    for far in [
        Date::new(1, 1, 1).expect("a date"),
        Date::new(9999, 12, 31).expect("a date"),
        Date::from_days(i64::MIN),
        Date::from_days(i64::MAX),
    ] {
        for table in [false, true] {
            let harness = drawn(vec2(900.0, 400.0), move |ui| {
                let _ = CalendarHeatmap::new("days", "Daily readings")
                    .days((0..5).map(|day| (near(day), 3.0)).chain([(far, 7.0)]))
                    .default_table_view(table)
                    .show(ui);
            });
            if table {
                assert!(harness.query_by_label_contains(&far.medium()).is_some());
                continue;
            }
            let days = harness.query_all_by_role(Role::Image).count();
            assert!(days <= 7306, "{far}: {days} days");
            let name = format!("{}: 3", near(4).medium());
            let _ = harness.get_by_role_and_label(Role::Image, &name);
        }
    }
}

/// A year of readings around `middle`, with the bounds a test gives.
fn heatmap_between(middle: Date, start: Option<Date>, end: Option<Date>) -> Harness<'static> {
    drawn(vec2(900.0, 400.0), move |ui| {
        let mut heatmap = CalendarHeatmap::new("days", "Daily readings").days([
            (Date::from_days(-700_000), 9.0),
            (middle, 3.0),
            (Date::from_days(2_900_000), 9.0),
        ]);
        if let Some(start) = start {
            heatmap = heatmap.start(start);
        }
        if let Some(end) = end {
            heatmap = heatmap.end(end);
        }
        let _ = heatmap.show(ui);
    })
}

// RC-CHART-11.1: with one bound the other is the furthest given day within twenty years of it.
#[test]
fn a_bound_left_out_stays_within_twenty_years() {
    let middle = Date::new(2015, 6, 30).expect("a date");
    let bound = |year| Date::new(year, 6, 30);
    for (start, end) in [(bound(2000), None), (None, bound(2030))] {
        let harness = heatmap_between(middle, start, end);
        let days = harness.query_all_by_role(Role::Image).count();
        let expected = start.map_or_else(
            || bound(2030).expect("a date").days() - middle.days(),
            |start| middle.days() - start.days(),
        );
        assert_eq!(
            i64::try_from(days),
            Ok(expected + 1),
            "{start:?} to {end:?}"
        );
        let _ = harness.get_by_role_and_label(Role::Image, "Jun 30, 2015: 3");
    }
}

// RC-CHART-11.1: a start with an end draws the span the host asks for, however long, making only
// the weeks in view, and the keyboard reaches both of its ends.
#[test]
fn a_span_the_host_asks_for_draws_whole() {
    let year = |year| Date::new(year, 1, 1).expect("a date");
    for (start, end, values) in [
        (year(1925), year(2025), "1 value, from 3 to 3"),
        (year(1), year(9999), "3 values, from 3 to 9"),
    ] {
        let mut harness = heatmap_between(year(2020), Some(start), Some(end));
        let days = end.days() - start.days() + 1;
        let figure = harness.get_by_role_and_label(Role::Figure, "Daily readings");
        assert_eq!(
            figure.accesskit_node().description(),
            Some(format!("{days} days, {values}")),
        );
        let drawn = harness.query_all_by_role(Role::Image).count();
        assert!((500..1200).contains(&drawn), "{drawn} squares");
        harness.press(egui::Key::Tab).run_steps(2);
        for _ in 0..4 {
            if focused_day(&harness).is_some() {
                break;
            }
            harness.press(egui::Key::Tab).run_steps(2);
        }
        assert_eq!(focused_day(&harness), Some(start));
        for (key, by) in [
            (egui::Key::ArrowRight, 7),
            (egui::Key::ArrowRight, 14),
            (egui::Key::ArrowDown, 15),
            (egui::Key::ArrowLeft, 8),
            (egui::Key::Home, 1),
            (egui::Key::End, (days - 2) / 7 * 7 + 1),
            (egui::Key::ArrowLeft, (days - 2) / 7 * 7 - 6),
        ] {
            harness.press(key).run_steps(3);
            assert_eq!(focused_day(&harness), Some(start.add_days(by)), "{key:?}");
        }
    }
}

/// The day whose square has the focus.
fn focused_day(harness: &Harness<'_>) -> Option<Date> {
    let focused = harness
        .query_all_by_role(Role::Image)
        .find(egui_kittest::Node::is_focused)?;
    let label = focused.accesskit_node().label()?;
    let name = label.split_once(':')?.0.to_owned();
    (-720_000..3_000_000)
        .map(Date::from_days)
        .find(|date| date.medium() == name)
}

// RC-CHART-11.2: a heatmap shades at most a hundred levels.
#[test]
fn levels_stop_at_a_hundred() {
    let harness = drawn(vec2(900.0, 900.0), |ui| {
        let _ = CalendarHeatmap::new("days", "Daily readings")
            .days([(Date::from_days(20_000), 1000.0)])
            .levels(1_000_000)
            .show(ui);
    });
    assert_eq!(harness.query_all_by_role(Role::ListItem).count(), 101);
}

// RC-CHART-17.6: a tick label taller than its row starts at the row's top instead of failing.
#[test]
fn a_tick_label_taller_than_its_row_draws() {
    let harness = drawn(vec2(600.0, 300.0), |ui| {
        let channel = LinkedChannel::new("a", "Alpha", [(1.0, 1.0), (2.0, 2.0)])
            .format_y(|value| format!("{value}\nvolts\nper hour"));
        let _ = LinkedLineChart::new("l", "Rows")
            .layout(LinkedLayout::Rows)
            .channel(channel)
            .show(ui);
    });
    assert!(
        painted(&harness)
            .iter()
            .any(|text| text.contains("per hour"))
    );
}

// RC-CHART-17.3: a bus value that only just fits its segment draws at every width around it.
#[test]
fn a_segment_name_that_only_just_fits_draws() {
    let mut harness = Harness::builder()
        .with_size(vec2(1900.0 - 2.0 * 6.37, 120.0))
        .build_ui_state(
            |ui, end: &mut f64| {
                let _ = LinkedLineChart::new("l", "Rows")
                    .layout(LinkedLayout::Rows)
                    .show_readings(false)
                    .default_cursors(Vec::new())
                    .visible_range(0.62, *end)
                    .channel(LinkedChannel::bus(
                        "b",
                        "B",
                        16,
                        [],
                        (0..200).map(|i| {
                            (
                                f64::from(i),
                                BusValue::Value([0x1234, 0x4321][i as usize % 2]),
                            )
                        }),
                    ))
                    .show(ui);
            },
            20.0,
        );
    let mut names = |end: f64| {
        *harness.state_mut() = end;
        harness.step();
        painted(&harness)
            .iter()
            .filter(|text| text.starts_with("0x"))
            .count()
    };
    // Bisects to the view where the names stop fitting, then draws the views around it.
    let (mut fits, mut crowded) = (20.0, 150.0);
    for _ in 0..40 {
        let middle = f64::midpoint(fits, crowded);
        if names(middle) > 10 {
            fits = middle;
        } else {
            crowded = middle;
        }
    }
    for step in -700..700 {
        names(fits * (1.0 + f64::from(step) * 3e-9));
    }
    assert!(names(20.0) > 10);
}

// RC-CHART-6.1: a date axis reaches the first and the last year a date holds.
#[test]
fn date_axes_reach_the_ends_of_the_calendar() {
    let ends = |days: i64| Date::from_days(days);
    for (first, last) in [
        (ends(i64::MIN), ends(20_000)),
        (ends(20_000), ends(i64::MAX)),
        (ends(i64::MIN), ends(i64::MAX)),
        (ends(i64::MAX).add_days(-4000), ends(i64::MAX)),
        (ends(i64::MAX).add_days(-20), ends(i64::MAX)),
        (ends(i64::MIN), ends(i64::MIN).add_days(4000)),
    ] {
        let harness = drawn(vec2(600.0, 300.0), move |ui| {
            let _ = LineChart::new("l", "Line")
                .series(LineSeries::new("a", "Alpha", [(first, 1.0), (last, 2.0)]))
                .show(ui);
        });
        assert_eq!(harness.query_all_by_role(Role::Image).count(), 2);
    }
}

/// How many strokes and other shapes the last frame painted.
fn shape_count(harness: &Harness<'_, impl Sized>) -> usize {
    fn count(shape: &egui::Shape) -> usize {
        if let egui::Shape::Vec(shapes) = shape {
            shapes.iter().map(count).sum()
        } else {
            1
        }
    }
    let shapes = harness.output().shapes.iter();
    shapes.map(|clipped| count(&clipped.shape)).sum()
}

// RC-CHART-15.1: the dashed reference trace is dashed in the plot only, however far a zoom along
// the value axis or a far-off sample takes it out of there.
#[test]
fn a_reference_trace_is_dashed_in_the_plot_only() {
    let wave = |i: i32| (f64::from(i), (f64::from(i) * 0.1).sin());
    let mut harness = Harness::builder()
        .with_size(vec2(700.0, 400.0))
        .build_ui(move |ui| {
            let channel =
                LinkedChannel::new("a", "Alpha", (0..600).map(wave)).reference((0..600).map(wave));
            let _ = LinkedLineChart::new("l", "Capture")
                .allows_y_zoom(true)
                .show_readings(false)
                .channel(channel)
                .show(ui);
        });
    harness.run_steps(2);
    let plot = harness.rect_of(Role::Pane, "Alpha plot");
    harness.event(Event::PointerMoved(pos2(
        plot.min.x - 10.0,
        plot.center().y,
    )));
    for notch in 0..4 {
        harness.event(Event::Zoom(2.7));
        harness.run_steps(2);
        let count = shape_count(&harness);
        assert!(count < 8_000, "{count} shapes at notch {notch}");
    }
    let harness = drawn(vec2(700.0, 400.0), |ui| {
        let channel = LinkedChannel::new("a", "Alpha", [(0.0, 0.0), (4.0, 5.0)])
            .y_range(0.0, 5.0)
            .reference([(0.0, 1.0), (1.0, 100_000.0), (4.0, 2.0)]);
        let _ = LinkedLineChart::new("l", "Capture")
            .show_readings(false)
            .channel(channel)
            .show(ui);
    });
    let count = shape_count(&harness);
    assert!(count < 1_000, "{count} shapes with a far-off sample");
}

// RC-CHART-15.2, RC-CHART-15.6: a cursor, a marker or a y range that is no number draws nothing,
// reports no change and lets the chart come to rest.
#[test]
fn marks_that_are_no_number_let_the_chart_rest() {
    type Options = fn(LinkedLineChart) -> LinkedLineChart;
    let cases: [(&str, Options); 4] = [
        ("cursors", |chart| {
            chart.cursors(vec![ChartCursor::new("A", f64::NAN)])
        }),
        ("default cursors", |chart| {
            chart.default_cursors(vec![ChartCursor::new("A", f64::NAN)])
        }),
        ("markers", |chart| {
            chart.markers(vec![ChartCursor::new("m", f64::NAN)])
        }),
        ("y ranges", |chart| {
            chart.y_ranges(vec![("a".to_owned(), (f64::NAN, 1.0))])
        }),
    ];
    for (case, options) in cases {
        let mut harness =
            Harness::builder()
                .with_size(vec2(600.0, 400.0))
                .build_ui_state(
                    move |ui, changes: &mut usize| {
                        let chart = LinkedLineChart::new("l", "Capture")
                            .channel(LinkedChannel::new("a", "Alpha", [(0.0, 1.0), (5.0, 2.0)]));
                        *changes += usize::from(options(chart).show(ui).changed);
                    },
                    0,
                );
        assert!(harness.try_run().is_ok(), "{case}: never rests");
        assert_eq!(*harness.state(), 0, "{case}");
    }
}

// RC-CHART-4.6: a chart takes the height, a donut the diameter, it is told.
#[test]
fn charts_take_the_height_they_are_told() {
    let harness = drawn(vec2(900.0, 3000.0), |ui| sized_charts(ui, 400.0));
    for label in ["Line", "Scatter", "Bars", "Donut"] {
        let height = harness.rect_of_label(label).height();
        assert!((400.0..=500.0).contains(&height), "{label} {height}");
    }
}
