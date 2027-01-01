//! The chart labs: bar, line, donut and scatter charts with references; the calendar heatmap;
//! sparklines; the event chart and the linked line chart on a numeric viewport.

use std::sync::Arc;

use egui::Ui;
use rusty_components::{
    AxisScale, BarChart, BarLayout, BarOrientation, BarSeries, CalendarHeatmap, ChartCursor,
    ChartEvent, ChartResponse, Date, DonutChart, DonutSegment, EventChart, LineChart, LineSeries,
    LineVariant, LinkedChannel, LinkedLayout, LinkedLineChart, Reference, ScatterChart,
    ScatterPoint, ScatterSeries, SegmentedChoice, Sparkline, SparklineMarker, SparklineVariant,
    Switch, Tone, ViewResponse,
};

use crate::section::{caption, listed, log, log_change, row, section};

/// What the chart samples keep between frames.
#[derive(Debug, Default)]
pub struct ChartState {
    stacked: bool,
    horizontal: bool,
    area: bool,
    empty: bool,
    monday: bool,
    second_quarter: bool,
    y_axes: bool,
    log_x: bool,
    /// The linked chart's capture, built once and shared with the chart every frame.
    capture: Option<Capture>,
    /// The channels of the shared axis sample.
    shared: Option<Filter>,
    /// The state channel, rows and live stream samples.
    signals: crate::signal_labs::SignalState,
}

/// The two channels of the linked chart samples.
#[derive(Clone)]
struct Capture(Arc<LinkedChannel>, Arc<LinkedChannel>);

/// The channels of the shared axis sample.
#[derive(Clone)]
struct Filter([Arc<LinkedChannel>; 3]);

impl std::fmt::Debug for Filter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Filter")
    }
}

impl std::fmt::Debug for Capture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Capture")
    }
}

fn report_view(ui: &Ui, chart: &str, response: &ViewResponse) {
    report(ui, chart, &response.chart);
    if response.range_changed {
        let (from, to) = response.visible_range;
        log_change(ui, format!("{chart}: visible {from:.3} to {to:.3}"));
    }
}

fn report(ui: &Ui, chart: &str, response: &ChartResponse) {
    if let Some(value) = &response.clicked {
        let (series, index) = (&value.series, value.index);
        log(ui, format!("{chart}: clicked: {series} {index}"));
    }
    if response.hidden_changed {
        let hidden = listed(&response.hidden, "none");
        log(ui, format!("{chart}: hidden series: {hidden}"));
    }
    if response.view_changed {
        let view = if response.table_view {
            "table"
        } else {
            "chart"
        };
        log(ui, format!("{chart}: view: {view}"));
    }
}

/// The day `text` names (`2026-03-02`).
pub fn date(text: &str) -> Date {
    Date::parse(text).unwrap_or_else(|| Date::from_days(0))
}

/// The categories of [`crates`].
pub const QUARTERS: [&str; 4] = ["Q1", "Q2", "Q3", "Q4"];

/// Crates sold by quarter.
pub fn crates() -> [BarSeries; 3] {
    [
        BarSeries::new("apples", "Apples", [42.0, 55.0, 61.0, 48.0]),
        BarSeries::new("pears", "Pears", [24.0, 31.0, 28.0, 35.0]),
        BarSeries::new("plums", "Plums", [12.0, 18.0, 26.0, 15.0]),
    ]
}

/// The categories of [`checks`].
pub const WEEKS: [&str; 5] = ["Week 1", "Week 2", "Week 3", "Week 4", "Week 5"];

/// Passed, failed and skipped checks by week.
pub fn checks() -> [BarSeries; 3] {
    [
        BarSeries::new("passed", "Passed", [180.0, 192.0, 201.0, 188.0, 214.0]).tone(Tone::Success),
        BarSeries::new("failed", "Failed", [14.0, 9.0, 11.0, 22.0, 6.0]).tone(Tone::Danger),
        BarSeries::new("skipped", "Skipped", [6.0, 4.0, 3.0, 5.0, 2.0]).tone(Tone::Neutral),
    ]
}

/// What remains of a sprint by day, one day missing, and the ideal line.
pub fn burndown() -> [LineSeries; 2] {
    let remaining = [
        ("2026-03-02", 40.0),
        ("2026-03-03", 38.0),
        ("2026-03-04", 35.0),
        ("2026-03-05", 35.0),
        ("2026-03-06", 30.0),
        ("2026-03-09", f64::NAN),
        ("2026-03-10", 24.0),
        ("2026-03-11", 19.0),
        ("2026-03-12", 14.0),
        ("2026-03-13", 9.0),
    ];
    let ideal = [("2026-03-02", 40.0), ("2026-03-13", 0.0)];
    [
        LineSeries::new(
            "remaining",
            "Remaining",
            remaining.map(|(day, left)| (date(day), left)),
        ),
        LineSeries::new("ideal", "Ideal", ideal.map(|(day, left)| (date(day), left)))
            .tone(Tone::Neutral),
    ]
}

/// Minutes by build number.
pub fn build_minutes() -> LineSeries {
    let minutes = [6.2, 6.8, 6.1, 7.4, 9.2, 8.1, 7.3, 6.9];
    LineSeries::new(
        "minutes",
        "Build minutes",
        (1201..).map(f64::from).zip(minutes),
    )
}

/// Test results by outcome.
pub fn test_results(id: &str) -> DonutChart {
    DonutChart::new(id, "Test results")
        .segment(DonutSegment::new("passed", "Passed", 214.0).tone(Tone::Success))
        .segment(DonutSegment::new("failed", "Failed", 6.0).tone(Tone::Danger))
        .segment(DonutSegment::new("blocked", "Blocked", 9.0).tone(Tone::Warning))
        .segment(DonutSegment::new("skipped", "Skipped", 2.0).tone(Tone::Neutral))
}

/// The bar, line, donut and scatter charts.
pub fn chart(ui: &mut Ui, state: &mut ChartState) {
    section(
        ui,
        "Bar chart",
        "Grouped or stacked, vertical or horizontal. Hover or tab to a bar; arrows move between values and series.",
        |ui| {
            row(ui, |ui| {
                ui.add(Switch::new(&mut state.stacked, "Stacked"));
                ui.add(Switch::new(&mut state.horizontal, "Horizontal"));
                ui.add(Switch::new(&mut state.empty, "No data"));
            });
            ui.add_space(8.0);
            let [apples, pears, plums] = crates();
            let mut chart = BarChart::new("crates", "Crates sold")
                .categories(QUARTERS)
                .layout(if state.stacked {
                    BarLayout::Stacked
                } else {
                    BarLayout::Grouped
                })
                .orientation(if state.horizontal {
                    BarOrientation::Horizontal
                } else {
                    BarOrientation::Vertical
                })
                .category_label("Quarter")
                .reference(Reference::line("goal", "Goal", 50.0).tone(Tone::Info));
            if !state.empty {
                chart = chart.series(apples).series(pears).series(plums);
            }
            let response = chart.show(ui);
            report(ui, "Crates sold", &response);
        },
    );
    section(
        ui,
        "Tones and a summary",
        "Series take a tone's color; neutral is the strong border. The summary can show under the title.",
        |ui| {
            let [passed, failed, skipped] = checks();
            let response = BarChart::new("checks", "Checks per week")
                .categories(WEEKS)
                .layout(BarLayout::Stacked)
                .series(passed)
                .series(failed)
                .series(skipped)
                .height(200.0)
                .show_summary(true)
                .show(ui);
            report(ui, "Checks per week", &response);
        },
    );
    section(
        ui,
        "Distribution",
        "How often each weight occurs: the chart makes the ranges from the values.",
        |ui| {
            // Two waves of different lengths: a spread with a middle and no pattern to the eye.
            let weights = (0..240_u32).map(|at| {
                let at = f64::from(at);
                150.0 + 9.0 * (at * 0.71).sin() + 6.0 * (at * 2.37).sin()
            });
            let response = BarChart::new("weights", "Weights of 240 apples")
                .distribution("apples", "Apples", weights, 12, |grams| {
                    format!("{grams:.0} g")
                })
                .category_label("Weight")
                .height(200.0)
                .show(ui);
            report(ui, "Weights", &response);
        },
    );
    section(
        ui,
        "Line chart",
        "Dates make a calendar axis. A missing value breaks the line; a neutral series is dashed. References mark a target and a band.",
        |ui| {
            row(ui, |ui| {
                ui.add(Switch::new(&mut state.area, "Area"));
            });
            ui.add_space(8.0);
            let [remaining, ideal] = burndown();
            let response = LineChart::new("burndown", "Sprint burndown")
                .series(remaining)
                .series(ideal)
                .variant(if state.area {
                    LineVariant::Area
                } else {
                    LineVariant::Line
                })
                .category_label("Day")
                .reference(Reference::band("buffer", "Buffer", 0.0, 10.0).tone(Tone::Success))
                .x_reference(
                    Reference::line("review", "Review", date("2026-03-06")).tone(Tone::Warning),
                )
                .show_summary(true)
                .show(ui);
            report(ui, "Sprint burndown", &response);
            ui.add_space(12.0);
            let response = LineChart::new("builds", "Build minutes")
                .series(build_minutes())
                .reference(Reference::line("budget", "Budget", 8.0).tone(Tone::Danger))
                .height(180.0)
                .show(ui);
            report(ui, "Build minutes", &response);
            ui.add_space(12.0);
            let response = LineChart::new("warm-up", "Warm-up, without points")
                .series(LineSeries::new(
                    "temperature",
                    "Temperature",
                    (0..=240).map(|second| {
                        let time = f64::from(second);
                        let level = 20.0 + 60.0 * (1.0 - (-time / 50.0).exp());
                        (time, (level * 10.0).round() / 10.0)
                    }),
                ))
                .points(false)
                .height(180.0)
                .show(ui);
            report(ui, "Warm-up", &response);
        },
    );
    section(
        ui,
        "Donut chart",
        "Slices clockwise from the top around the total. The legend always shows.",
        |ui| {
            row(ui, |ui| {
                let response = test_results("results").show(ui);
                report(ui, "Test results", &response);
            });
            ui.add_space(12.0);
            let response = DonutChart::new("fruit", "Fruit sold")
                .segment(DonutSegment::new("apples", "Apples", 48.0))
                .segment(DonutSegment::new("pears", "Pears", 35.0))
                .segment(DonutSegment::new("plums", "Plums", 15.0))
                .segment(DonutSegment::new("figs", "Figs", 9.0))
                .diameter(200.0)
                .show(ui);
            report(ui, "Fruit sold", &response);
        },
    );
    section(
        ui,
        "Scatter chart",
        "Observations on two linear axes; labelled ones name themselves in the tooltip.",
        |ui| {
            let heights = [
                (152.0, 48.0),
                (160.0, 55.0),
                (165.0, 61.0),
                (171.0, 66.0),
                (178.0, 72.0),
                (183.0, 80.0),
                (169.0, 58.0),
            ];
            let spans = [
                (148.0, 44.0),
                (156.0, 50.0),
                (162.0, 53.0),
                (175.0, 64.0),
                (181.0, 70.0),
            ];
            let response = ScatterChart::new("measures", "Height and weight")
                .series(ScatterSeries::new(
                    "first",
                    "First group",
                    heights.map(ScatterPoint::from),
                ))
                .series(ScatterSeries::new(
                    "second",
                    "Second group",
                    spans.iter().enumerate().map(|(index, (x, y))| {
                        let point = ScatterPoint::new(*x, *y);
                        if index == 3 {
                            point.label("Tallest of the week")
                        } else {
                            point
                        }
                    }),
                ))
                .x_label("Height")
                .y_label("Weight")
                .show(ui);
            report(ui, "Height and weight", &response);
        },
    );
    section(
        ui,
        "Table view",
        "The toggle shows the values as a table, hidden series included.",
        |ui| {
            let [apples, pears, plums] = crates();
            let response = BarChart::new("crates-table", "Crates sold, as a table")
                .categories(QUARTERS)
                .series(apples)
                .series(pears)
                .series(plums)
                .category_label("Quarter")
                .default_hidden(["plums"])
                .default_table_view(true)
                .show(ui);
            report(ui, "Crates sold, as a table", &response);
        },
    );
}

/// Daily counts over a quarter from `first`: quiet weekends, a missing reading every 17th day,
/// no entry every 23rd day, and one outlier above the scale's bound.
pub fn quarter(first: &str, length: i64, seed: i64) -> Vec<(Date, f64)> {
    let start = date(first);
    (0..length)
        .filter(|offset| offset % 23 != 22)
        .map(|offset| {
            let day = start.add_days(offset);
            let base = if matches!(day.weekday(), 0 | 6) { 1 } else { 6 };
            let value = if offset == 40 {
                48.0
            } else if offset % 17 == 16 {
                f64::NAN
            } else {
                (base + (offset * 7 + seed) % 11) as f64
            };
            (day, value)
        })
        .collect()
}

/// The calendar heatmap.
pub fn heatmap(ui: &mut Ui, state: &mut ChartState) {
    section(
        ui,
        "Calendar heatmap",
        "A week per column, a weekday per row, five levels. Missing readings are dashed, days without an entry faded. Arrows move a day or a week.",
        |ui| {
            row(ui, |ui| {
                ui.add(Switch::new(&mut state.monday, "Weeks start on Monday"));
                let mut which = u8::from(state.second_quarter);
                ui.add(SegmentedChoice::new(
                    &mut which,
                    [(0, "First quarter"), (1, "Second quarter")],
                ));
                state.second_quarter = which == 1;
            });
            ui.add_space(8.0);
            let (start, end, seed) = if state.second_quarter {
                ("2028-04-01", "2028-06-30", 5)
            } else {
                ("2028-01-01", "2028-03-31", 3)
            };
            let response = CalendarHeatmap::new("sign-ins", "Daily sign-ins")
                .days(quarter(start, 91, seed))
                .start(date(start))
                .end(date(end))
                .first_day_of_week(u32::from(state.monday))
                .max_value(20.0)
                .show_summary(true)
                .show(ui);
            report(ui, "Daily sign-ins", &response);
        },
    );
    section(
        ui,
        "Small squares",
        "A long range shrinks its squares to fit, down to 8 points.",
        |ui| {
            let response = CalendarHeatmap::new("year", "A year of readings")
                .days(quarter("2027-01-01", 365, 7))
                .show(ui);
            report(ui, "A year of readings", &response);
        },
    );
}

/// Sparklines.
pub fn sparkline(ui: &mut Ui) {
    let week = [4.0, 9.0, 7.0, 12.0, 18.0, 11.0, 15.0];
    section(
        ui,
        "Sparkline",
        "A word-sized line with no axes, named by its label and described by its lowest, highest and last values.",
        |ui| {
            row(ui, |ui| {
                ui.add(Sparkline::new(week).label("Sign-ins this week"));
                caption(ui, "Line");
                ui.add(
                    Sparkline::new(week)
                        .label("Sign-ins this week, as an area")
                        .variant(SparklineVariant::Area),
                );
                caption(ui, "Area");
                ui.add(
                    Sparkline::new(week)
                        .label("Sign-ins this week, marked")
                        .markers([
                            SparklineMarker::Min,
                            SparklineMarker::Max,
                            SparklineMarker::Last,
                        ]),
                );
                caption(ui, "Markers");
            });
        },
    );
    section(
        ui,
        "Gaps and edges",
        "Values that are not numbers leave gaps; a value alone is a dot. Values cross zero, and the area fills toward it.",
        |ui| {
            row(ui, |ui| {
                ui.add(
                    Sparkline::new([3.0, 5.0, f64::NAN, 6.0, f64::NAN, 4.0, 7.0, 8.0])
                        .label("Readings with gaps"),
                );
                caption(ui, "Gaps");
                ui.add(
                    Sparkline::new([4.0, -2.0, 3.0, -5.0, 6.0, 1.0])
                        .label("Balance")
                        .variant(SparklineVariant::Area),
                );
                caption(ui, "Across zero");
                ui.add(Sparkline::new([5.0, 5.0, 5.0, 5.0]).label("Flat"));
                caption(ui, "Flat");
                ui.add(Sparkline::new([f64::NAN]).label("No readings"));
                caption(ui, "No data");
            });
        },
    );
    section(
        ui,
        "Sizes",
        "Any box: a wide trend beside a figure, a narrow one in a table cell.",
        |ui| {
            row(ui, |ui| {
                let trend = [
                    12.0, 14.0, 13.0, 17.0, 16.0, 21.0, 19.0, 24.0, 23.0, 27.0, 26.0, 31.0,
                ];
                ui.add(
                    Sparkline::new(trend)
                        .label("Monthly visitors")
                        .size(200.0, 40.0)
                        .variant(SparklineVariant::Area)
                        .markers([SparklineMarker::Last]),
                );
                ui.add(
                    Sparkline::new(trend)
                        .label("Monthly visitors, small")
                        .size(48.0, 16.0),
                );
            });
        },
    );
}

/// Seconds as the event and linked samples write them.
pub fn seconds(value: f64) -> String {
    format!("{value:.1} s")
}

/// The event chart: points and intervals on the numeric viewport.
pub fn event_chart(ui: &mut Ui) {
    section(
        ui,
        "Event chart",
        "Points and intervals along one track. Tab to an event and use the arrows; hover for details. Drag a zoomed track to pan, Shift+drag to zoom to an interval, Ctrl+wheel to zoom; the plot's menu resets the view.",
        |ui| {
            let response = EventChart::new("events", "Test run")
                .events([
                    ChartEvent::interval("warm", "Warm-up", 0.0, 1.5),
                    ChartEvent::point("start", "Start", 1.5),
                    ChartEvent::point("peak", "Peak load", 3.24),
                    ChartEvent::point("peak-2", "Second peak", 3.3),
                    ChartEvent::interval("hold", "Hold", 4.0, 6.5),
                    ChartEvent::point("stop", "Stop", 7.5),
                    ChartEvent::interval("cool", "Cool-down", 7.5, 10.0),
                ])
                .format_x(seconds)
                .x_label("Time")
                .show(ui);
            report_view(ui, "Event chart", &response);
        },
    );
    section(
        ui,
        "Logarithmic axis",
        "Equal ratios take equal distances; only positive values draw.",
        |ui| {
            let response = EventChart::new("events-log", "Resonances")
                .events([
                    ChartEvent::point("a", "First mode", 12.0),
                    ChartEvent::point("b", "Second mode", 85.0),
                    ChartEvent::interval("c", "Band", 300.0, 900.0),
                    ChartEvent::point("d", "Fourth mode", 4200.0),
                ])
                .x_scale(AxisScale::Log)
                .format_x(|value| format!("{value} Hz"))
                .x_label("Frequency")
                .show(ui);
            report_view(ui, "Log events", &response);
        },
    );
}

/// A damped wave sampled every 5 ms, with a gap.
fn capture() -> Capture {
    let xs = (0..=2000).map(|i| f64::from(i) * 0.005);
    let voltage = xs.clone().map(|t| {
        let y = 4.0 * (-t / 4.0).exp() * (t * 3.0).sin() + 0.5;
        (t, if (5.2..5.4).contains(&t) { f64::NAN } else { y })
    });
    let current = xs.map(|t| {
        let y = 0.8 + 0.6 * (t * 1.3).cos() * (-t / 6.0).exp();
        (t, y, y - 0.08, y + 0.08)
    });
    let voltage = LinkedChannel::new("voltage", "Voltage", voltage)
        .unit("V")
        .threshold(1.0)
        .baseline(0.5)
        .reference((0..=40).map(|i| {
            let t = f64::from(i) * 0.25;
            (t, 0.5 + 3.0 * (-t / 3.0).exp() * (t * 3.0).sin())
        }))
        .band([(0.0, -4.0, 5.0), (5.0, -1.5, 2.5), (10.0, -0.5, 1.5)])
        .point("p1", "Overshoot", 0.52, 4.0);
    let current = LinkedChannel::with_limits("current", "Current", current)
        .unit("A")
        .format_y(|value| format!("{value:.2}"));
    Capture(Arc::new(voltage), Arc::new(current))
}

/// A filter's input and output on one axis, and the current of its load on another.
fn shared_axis() -> Filter {
    let wave = |id: &str, name: &str, size: f64, delay: f64| {
        let points = (0..=400).map(move |i| {
            let t = f64::from(i) * 0.01;
            (t, size * (t * 6.0 - delay).sin())
        });
        LinkedChannel::new(id, name, points)
    };
    Filter([
        Arc::new(wave("in", "Input", 5.0, 0.0).unit("V").axis("V")),
        Arc::new(wave("out", "Output", 2.0, 1.1).unit("V").axis("V")),
        Arc::new(wave("load", "Load", 0.02, 1.1).unit("A")),
    ])
}

/// The linked line chart: channels on a shared axis, cursors, placements and readings.
pub fn linked_line_chart(ui: &mut Ui, state: &mut ChartState) {
    section(
        ui,
        "Stacked channels",
        "Channels of one capture share the x axis, its pan and zoom, and the cursors. Drag or tab to a cursor and use the arrows; right-click a plot to place cursors and markers, or a row of the readings to delete one.",
        |ui| {
            row(ui, |ui| {
                ui.add(Switch::new(&mut state.log_x, "Logarithmic x"));
            });
            ui.add_space(8.0);
            linked(ui, state, LinkedLayout::Stacked);
        },
    );
    section(
        ui,
        "Overlay",
        "Every channel in one plot, each with its own y axis and color, beside a legend that toggles each layer. With y zoom and pan, Ctrl+wheel over an axis zooms it and Ctrl+drag moves it, its zero snapping to the middle.",
        |ui| {
            row(ui, |ui| {
                ui.add(Switch::new(&mut state.y_axes, "Y zoom and pan"));
            });
            ui.add_space(8.0);
            linked(ui, state, LinkedLayout::Overlay);
        },
    );
    section(
        ui,
        "Shared y axis",
        "Channels that name one axis share it: equal values stand at the same height. A narrow chart has its legend above the plot.",
        |ui| {
            let Filter([input, output, load]) =
                state.shared.get_or_insert_with(shared_axis).clone();
            for (name, width) in [("wide", 640.0), ("narrow", 300.0)] {
                ui.allocate_ui(egui::vec2(width, 0.0), |ui| {
                    ui.set_max_width(width);
                    let _ = LinkedLineChart::new(("shared", name), "Filter")
                        .channel(input.clone())
                        .channel(output.clone())
                        .channel(load.clone())
                        .layout(LinkedLayout::Overlay)
                        .show_readings(false)
                        .allows_y_zoom(true)
                        .format_x(seconds)
                        .x_label("Time")
                        .show(ui);
                });
                ui.add_space(8.0);
            }
        },
    );
    crate::signal_labs::signals_lab(ui, &mut state.signals);
}

fn linked(ui: &mut Ui, state: &mut ChartState, layout: LinkedLayout) {
    let Capture(voltage, current) = state.capture.get_or_insert_with(capture).clone();
    let overlay = layout == LinkedLayout::Overlay;
    let log_x = state.log_x && !overlay;
    let mut chart = LinkedLineChart::new(("linked", overlay, log_x), "Capture")
        .channel(voltage)
        .channel(current)
        .layout(layout)
        .x_reference(Reference::line("trigger", "Trigger", 2.0))
        .default_cursors(vec![ChartCursor::new("A", 1.0), ChartCursor::new("B", 3.0)])
        .default_markers(vec![ChartCursor::new("M1", 6.0).label("Settled")])
        .allows_y_zoom(overlay && state.y_axes)
        .allows_y_pan(overlay && state.y_axes)
        .format_x(seconds)
        .x_label("Time");
    if log_x {
        chart = chart.x_scale(AxisScale::Log);
    }
    let response = chart.show(ui);
    let name = if overlay { "Overlay" } else { "Stacked" };
    report_view(ui, name, &response.view);
    if response.changed {
        let cursors: Vec<String> = response
            .cursors
            .iter()
            .map(|cursor| format!("{} at {:.3}", cursor.name(), cursor.value()))
            .collect();
        log_change(ui, format!("{name}: cursors {}", cursors.join(", ")));
    }
}

/// Continuous keys in two orientations, with all labels and colors supplied here.
pub fn color_legend(ui: &mut Ui) {
    use rusty_components::{ColorLegend, series_color, theme::Theme};
    let theme = Theme::of(ui);
    let color = |slot| series_color(&theme, slot, None);
    let warm = [(0.0, color(2)), (0.5, color(3)), (1.0, color(4))];
    let split = [(0.0, color(1)), (0.5, theme.border()), (1.0, color(4))];
    let looped = [
        (0.0, color(5)),
        (0.25, color(7)),
        (0.5, color(3)),
        (0.75, color(2)),
        (1.0, color(5)),
    ];
    section(
        ui,
        "Vertical",
        "Coordinates and formatted ticks come from the data. Hover to read every label.",
        |ui| {
            row(ui, |ui| {
                ui.set_row_height(200.0);
                ui.add(
                    ColorLegend::new("Room", warm)
                        .unit("°C")
                        .ticks([
                            (0.0, "15"),
                            (0.25, "20"),
                            (0.5, "25"),
                            (0.75, "30"),
                            (1.0, "35"),
                        ])
                        .swatch("Below 15", color(2))
                        .swatch("Above 35", color(4))
                        .swatch("Missing", theme.muted()),
                );
                ui.add(
                    ColorLegend::new("Signal", split)
                        .unit("mV")
                        .ticks([
                            (0.0, "−2"),
                            (0.25, "−1"),
                            (0.5, "0"),
                            (0.75, "+1"),
                            (1.0, "+2"),
                        ])
                        .lines([0.25, 0.5, 0.75]),
                );
                ui.add(ColorLegend::new("Frequency", warm).unit("Hz").ticks([
                    (0.0, "1"),
                    (1.0 / 3.0, "10"),
                    (2.0 / 3.0, "100"),
                    (1.0, "1,000"),
                ]));
                ui.add(ColorLegend::new("Phase", looped).unit("°").ticks([
                    (0.0, "0"),
                    (0.25, "90"),
                    (0.5, "180"),
                    (0.75, "270"),
                    (1.0, "360"),
                ]));
                ui.add(ColorLegend::new("Empty", []).size(90.0, 200.0));
            });
        },
    );
    section(
        ui,
        "Horizontal",
        "The ends keep their labels as space shrinks.",
        |ui| {
            let ticks = (0..=12).map(|i| (f32::from(i) / 12.0, (i - 6_i16).to_string()));
            row(ui, |ui| {
                ui.set_row_height(66.0);
                for width in [360.0, 130.0] {
                    ui.add(
                        ColorLegend::new("Offset", split)
                            .unit("mV")
                            .ticks(ticks.clone())
                            .horizontal()
                            .size(width, 66.0),
                    );
                }
            });
        },
    );
}
