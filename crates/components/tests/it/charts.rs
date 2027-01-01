//! Behaviour of the charts, driven through their accessibility tree as a user would: by role and
//! label, with clicks, keys and the pointer.

use egui::{Key, Role, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    BarChart, BarOrientation, BarSeries, CalendarHeatmap, ChartEvent, ChartResponse, Date, Dialog,
    DonutChart, DonutSegment, EventChart, LineChart, LineSeries, Reference, ScatterChart,
    ScatterPoint, ScatterSeries, Sparkline,
};

use super::drawing::{circles, meshes, paths, rects, segments, texts};
use super::support::{
    Drive as _, drag, focused_label, names_of, page_of, press_at, primary, window, window_of,
};

/// What a test keeps of the chart's last response.
#[derive(Default)]
struct Seen {
    hidden: Vec<String>,
    table: bool,
    active: Option<(String, usize)>,
}

fn fruit(orientation: BarOrientation, ui: &mut egui::Ui, seen: &mut Seen) {
    let response = BarChart::new("fruit", "Crates sold")
        .categories(["Q1", "Q2", "Q3"])
        .series(BarSeries::new("apples", "Apples", [42.0, 55.0, 61.0]))
        .series(BarSeries::new("pears", "Pears", [24.0, f64::NAN, 28.0]))
        .orientation(orientation)
        .reference(Reference::line("goal", "Goal", 50.0))
        .show(ui);
    seen.hidden = response.hidden;
    seen.table = response.table_view;
    seen.active = response.active.map(|value| (value.series, value.index));
}

fn bar_harness(orientation: BarOrientation) -> Harness<'static, Seen> {
    let mut harness = window_of(vec2(640.0, 420.0), Seen::default(), move |ui, seen| {
        fruit(orientation, ui, seen);
    });
    harness.run();
    harness
}

fn date(text: &str) -> Date {
    Date::parse(text).expect("a date")
}

// RC-CHART-1.1, RC-CHART-1.2, RC-CHART-4.5, RC-CHART-8.1: the chart is a figure named by its title
// and described by a generated summary that lists its references.
#[test]
fn chart_is_a_named_and_described_figure() {
    let harness = bar_harness(BarOrientation::Vertical);
    let figure = harness.get_by_role_and_label(Role::Figure, "Crates sold");
    assert_eq!(
        figure.accesskit_node().description().as_deref(),
        Some("2 series, 5 values, from 24 to 61. Marked: Goal: 50")
    );
}

// RC-CHART-4.2, RC-CHART-5.1: each finite value is an image named by its series, category and
// value; a value that is not finite draws nothing.
#[test]
fn bar_values_are_named_images() {
    let harness = bar_harness(BarOrientation::Vertical);
    assert_eq!(harness.get_all_by_role(Role::Image).count(), 5);
    let _ = harness.get_by_role_and_label(Role::Image, "Apples, Q1: 42");
    let _ = harness.get_by_role_and_label(Role::Image, "Pears, Q3: 28");
    assert!(harness.query_by_label_contains("Pears, Q2").is_none());
}

// RC-CHART-4.3: one tab stop; left and right move along a series, up and down between series to
// the nearest value, Home and End to its ends.
#[test]
fn arrow_keys_move_between_values() {
    let mut harness = bar_harness(BarOrientation::Vertical);
    harness.focus(Role::Image, "Apples, Q1: 42").run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Apples, Q1: 42"));
    harness.press(Key::ArrowRight).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Apples, Q2: 55"));
    // Pears has no Q2: down lands on the nearest of Q1 and Q3, the first of them.
    harness.press(Key::ArrowDown).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Pears, Q1: 24"));
    harness.press(Key::End).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Pears, Q3: 28"));
    harness.press(Key::ArrowUp).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Apples, Q3: 61"));
    assert_eq!(harness.state().active, Some(("apples".to_owned(), 2)));
}

// RC-CHART-4.3: a horizontal bar chart's categories run down, so up and down move along it.
#[test]
fn horizontal_bars_turn_the_arrow_keys() {
    let mut harness = bar_harness(BarOrientation::Horizontal);
    harness.focus(Role::Image, "Apples, Q1: 42").run();
    harness.press(Key::ArrowDown).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Apples, Q2: 55"));
    harness.press(Key::ArrowRight).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Pears, Q1: 24"));
}

// RC-CHART-4.4: focusing a value opens its tooltip; Escape closes it.
#[test]
fn focused_value_shows_a_tooltip_until_escape() {
    let mut harness = bar_harness(BarOrientation::Vertical);
    harness.focus(Role::Image, "Apples, Q1: 42").run();
    assert!(harness.shows_label("42"), "the tooltip shows the value");
    harness.press(Key::Escape).run();
    assert!(!harness.shows_label("42"), "Escape closes the tooltip");
}

// RC-CHART-4.4: hovering a value makes it active and opens its tooltip.
#[test]
fn hovered_value_is_active() {
    let mut harness = bar_harness(BarOrientation::Vertical);
    let bar = harness.rect_of(Role::Image, "Pears, Q3: 28");
    harness.hover_at(bar.center());
    harness.run();
    assert_eq!(harness.state().active, Some(("pears".to_owned(), 2)));
    let value = harness.rect_of_label("28");
    assert!(
        value.max.y <= bar.min.y - 8.0,
        "the tooltip sits 8 px above the value, as the Tooltip places it"
    );
}

/// The stroke color of the last point a frame painted.
fn last_point_stroke(harness: &Harness<'_>) -> Option<egui::Color32> {
    circles(&harness.output().shapes)
        .map(|circle| circle.stroke.color)
        .next_back()
}

/// The values a chart reports as clicked, one entry for each time.
type Clicks = Vec<(String, usize)>;

fn clicks_in(show: impl Fn(&mut egui::Ui) -> ChartResponse + 'static) -> Harness<'static, Clicks> {
    let mut harness = window_of(vec2(640.0, 420.0), Clicks::new(), move |ui, clicks| {
        clicks.extend(show(ui).clicked.map(|value| (value.series, value.index)));
    });
    harness.run();
    harness
}

fn fruit_bars(ui: &mut egui::Ui) -> ChartResponse {
    BarChart::new("fruit", "Crates sold")
        .categories(["Q1", "Q2"])
        .series(BarSeries::new("apples", "Apples", [42.0, 55.0]))
        .series(BarSeries::new("pears", "Pears", [24.0, 31.0]))
        .show(ui)
}

fn two_lines(ui: &mut egui::Ui) -> ChartResponse {
    LineChart::new("rooms", "Room temperature")
        .series(LineSeries::new(
            "hall",
            "Hall",
            [(0.0, 10.0), (5.0, 12.0), (10.0, 14.0)],
        ))
        .series(LineSeries::new(
            "attic",
            "Attic",
            [(0.0, 30.0), (5.0, 28.0), (10.0, 26.0)],
        ))
        .show(ui)
}

fn click_at(harness: &mut Harness<'_, Clicks>, at: egui::Pos2) {
    press_at(harness, at, true);
    press_at(harness, at, false);
    harness.run();
}

// RC-CHART-4.8: a click on a value reports it once; the space beside the bars, the legend and the
// view toggle report nothing, nor does a drag that ends on a value.
#[test]
fn a_clicked_bar_is_reported_once() {
    let mut harness = clicks_in(fruit_bars);
    let bar = harness.rect_of(Role::Image, "Pears, Q2: 31");
    click_at(&mut harness, bar.center());
    harness.run();
    assert_eq!(harness.state(), &[("pears".to_owned(), 1)]);
    click_at(&mut harness, egui::pos2(bar.center().x, bar.min.y - 20.0));
    let first = harness.rect_of(Role::Image, "Apples, Q1: 42").center();
    drag(&mut harness, first, bar.center(), 4);
    harness.run();
    harness.click(Role::Button, "Apples").run();
    harness.click(Role::Button, "Show as table").run();
    assert_eq!(harness.state().len(), 1, "{:?}", harness.state());
}

// RC-CHART-4.8: Enter and Space choose the focused value; with a modifier, or while focus is on the
// legend, they do not.
#[test]
fn enter_and_space_choose_the_focused_value() {
    let mut harness = clicks_in(fruit_bars);
    harness.focus(Role::Image, "Apples, Q1: 42").run();
    harness.press(Key::Enter).run();
    harness.press(Key::ArrowRight).run();
    harness.press(Key::Space).run();
    let chosen = [("apples".to_owned(), 0), ("apples".to_owned(), 1)];
    assert_eq!(harness.state(), &chosen);
    harness.press_with(egui::Modifiers::SHIFT, Key::Enter).run();
    assert_eq!(harness.state(), &chosen, "with Shift");
    harness.focus(Role::Button, "Apples").run();
    assert!(harness.has_focus(Role::Button, "Apples"));
    harness.press(Key::Enter).run();
    assert_eq!(harness.state(), &chosen, "on the legend");
}

// RC-CHART-4.8: a click between a line chart's points counts for the nearest one, and moves no
// focus; one on its axis counts for none.
#[test]
fn a_click_on_a_line_chart_takes_the_nearest_value() {
    let mut harness = clicks_in(two_lines);
    let point = harness.rect_of(Role::Image, "Attic, 5: 28").center();
    click_at(&mut harness, point + vec2(30.0, 25.0));
    assert_eq!(harness.state(), &[("attic".to_owned(), 1)]);
    assert!(!harness.has_focus(Role::Image, "Attic, 5: 28"));
    let low = harness.rect_of(Role::Image, "Hall, 10: 14").center();
    click_at(&mut harness, low - vec2(12.0, 0.0));
    assert_eq!(harness.state().last(), Some(&("hall".to_owned(), 2)));
    let axis = harness
        .rect_of(Role::Figure, "Room temperature")
        .left_center();
    click_at(&mut harness, axis);
    assert_eq!(harness.state().len(), 2);
}

// RC-CHART-2.4: hovering a series' legend item draws that series over the others, in its own
// color; leaving it restores the series order.
#[test]
fn legend_highlight_draws_the_series_last() {
    let mut harness = window(vec2(640.0, 420.0), |ui| {
        let _ = LineChart::new("levels", "Levels")
            .series(LineSeries::new("first", "First", [(1.0, 4.0), (2.0, 6.0)]))
            .series(LineSeries::new(
                "second",
                "Second",
                [(1.0, 5.0), (2.0, 3.0)],
            ))
            .show(ui);
    });
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let first = rusty_components::series_color(&theme, 0, None);
    let second = rusty_components::series_color(&theme, 1, None);
    assert_eq!(last_point_stroke(&harness), Some(second), "series order");
    harness.get_by_role_and_label(Role::Button, "First").hover();
    harness.run();
    assert_eq!(last_point_stroke(&harness), Some(first), "highlighted last");
    harness.hover_at(egui::pos2(630.0, 410.0));
    harness.run();
    assert_eq!(last_point_stroke(&harness), Some(second), "order restored");
}

// RC-CHART-2.1, RC-CHART-2.2: legend toggles hide a series; the last shown one stays.
#[test]
fn legend_hides_series_but_keeps_one() {
    let mut harness = bar_harness(BarOrientation::Vertical);
    harness.click(Role::Button, "Pears").run();
    assert_eq!(harness.state().hidden, vec!["pears".to_owned()]);
    assert!(!harness.shows_label("Pears, Q1: 24"));
    harness.click(Role::Button, "Apples").run();
    assert_eq!(
        harness.state().hidden,
        vec!["pears".to_owned()],
        "Apples stays shown"
    );
    harness.click(Role::Button, "Pears").run();
    assert_eq!(
        harness.state().hidden,
        Vec::<String>::new(),
        "both series shown"
    );
}

// RC-CHART-2.3: the legend is one tab stop; arrows move between its items.
#[test]
fn legend_arrows_move_between_items() {
    let mut harness = bar_harness(BarOrientation::Vertical);
    harness.focus(Role::Button, "Apples").run();
    harness.press(Key::ArrowRight).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Pears"));
}

// RC-CHART-1.3, RC-CHART-5.3: the toggle shows a table of every series, named by the chart's title,
// as wide as the chart, its borders whole in the frame, a blank cell for a value that is not finite.
#[test]
fn table_view_lists_the_values() {
    let mut harness = bar_harness(BarOrientation::Vertical);
    harness.click(Role::Button, "Show as table").run();
    assert!(harness.state().table);
    let _ = harness.get_by_role_and_label(Role::Table, "Crates sold");
    let _ = harness.get_by_role_and_label(Role::ColumnHeader, "Pears");
    let _ = harness.get_by_role_and_label(Role::RowHeader, "Q2");
    let _ = harness.get_by_role_and_label(Role::Cell, "55");
    expect_borders_inside_clip(&harness);
    let figure = harness.rect_of(Role::Figure, "Crates sold");
    let first = harness.rect_of(Role::ColumnHeader, "Category");
    let last = harness.rect_of(Role::ColumnHeader, "Pears");
    assert!(
        (last.max.x - first.min.x - figure.width()).abs() <= 1.0,
        "the columns span the chart's {figure:?}"
    );
    assert_eq!(
        harness.query_all_by_role(Role::Image).count(),
        0,
        "no drawing"
    );
}

// RC-CHART-4.5: a chart with no drawn value says so.
#[test]
fn empty_chart_shows_no_data() {
    let harness = Harness::new_ui(|ui| {
        let _ = BarChart::new("empty", "Nothing yet")
            .categories(["Q1"])
            .series(BarSeries::new("none", "None", [f64::NAN]))
            .show(ui);
    });
    let _ = harness.get_by_label("No data");
    let figure = harness.get_by_role_and_label(Role::Figure, "Nothing yet");
    assert_eq!(
        figure.accesskit_node().description().as_deref(),
        Some("No data")
    );
}

// RC-CHART-6.1, RC-CHART-6.5: dates name points as medium dates; a missing value takes no name,
// focus or place in the summary.
#[test]
fn line_chart_names_dated_points_and_skips_missing_ones() {
    let mut harness = window(vec2(640.0, 360.0), |ui| {
        let _ = LineChart::new("burndown", "Burndown")
            .series(LineSeries::new(
                "remaining",
                "Remaining",
                [
                    (date("2026-03-02"), 40.0),
                    (date("2026-03-03"), f64::NAN),
                    (date("2026-03-04"), 31.0),
                ],
            ))
            .show(ui);
    });
    harness.run();
    let figure = harness.get_by_role_and_label(Role::Figure, "Burndown");
    assert_eq!(
        figure.accesskit_node().description().as_deref(),
        Some("1 series, 2 values, from 31 to 40")
    );
    harness
        .focus(Role::Image, "Remaining, Mar 2, 2026: 40")
        .run();
    harness.press(Key::ArrowRight).run();
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Remaining, Mar 4, 2026: 31")
    );
}

// RC-CHART-6.6: without points only the line rests; a value with no neighbour and the focused value
// keep theirs, and every value stays reachable by name.
#[test]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "an egui enum: only the named variants act here, and egui adds more"
)]
fn points_can_be_left_out() {
    let circles = |harness: &Harness<'_>| {
        let shapes = &harness.output().shapes;
        shapes
            .iter()
            .filter(|clipped| match &clipped.shape {
                // Icons draw stroke caps as filled circles without a stroke of their own.
                egui::Shape::Circle(circle) => {
                    circle.stroke.width > 0.0
                        && (circle.radius + circle.stroke.width / 2.0 - 3.0).abs() < 0.01
                }
                _ => false,
            })
            .count()
    };
    let chart = |points: bool| {
        let mut harness = window(vec2(640.0, 360.0), move |ui| {
            let values = [3.0, 4.0, 5.0, f64::NAN, 6.0, f64::NAN, 2.0, 3.0];
            let _ = LineChart::new("trace", "Trace")
                .series(LineSeries::new(
                    "a",
                    "Level",
                    (1..).map(f64::from).zip(values),
                ))
                .points(points)
                .show(ui);
        });
        harness.run();
        harness
    };
    assert_eq!(circles(&chart(true)), 6);
    let mut harness = chart(false);
    assert_eq!(circles(&harness), 1, "only the value between two gaps");
    harness.focus(Role::Image, "Level, 1: 3").run();
    harness.press(Key::ArrowRight).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Level, 2: 4"));
    assert_eq!(circles(&harness), 2, "the focused value shows its point");
}

// RC-CHART-7.1, RC-CHART-4.2: slices are named by label, value and share; the summary names the
// largest.
#[test]
fn donut_slices_are_named_with_their_share() {
    let mut harness = donut(false);
    let _ = harness.get_by_role_and_label(Role::Image, "Apples: 60, 50%");
    let figure = harness.get_by_role_and_label(Role::Figure, "Fruit");
    assert_eq!(
        figure.accesskit_node().description().as_deref(),
        Some("Total 120, largest Apples at 50%")
    );
    let _ = harness.get_by_role_and_label(Role::Image, "Pears: 45, 37.5%");
    // Apples, the first half of the ring, spans from the centre to the right edge.
    let apples = harness.rect_of(Role::Image, "Apples: 60, 50%");
    let (centre, radius) = (egui::pos2(apples.min.x, apples.center().y), apples.width());
    // Pears runs from half a turn to seven eighths: hover the middle of its ring.
    let turn = std::f32::consts::TAU * 0.6875;
    harness.hover_at(centre + vec2(turn.sin(), -turn.cos()) * radius * 0.8);
    harness.run();
    let _ = harness.get_by_label("45 (37.5%)");
}

// RC-CHART-7.1: segments whose sum no number holds keep their proportions.
#[test]
fn donut_slices_share_a_sum_past_every_number() {
    let mut harness = window(vec2(400.0, 360.0), |ui| {
        let _ = DonutChart::new("huge", "Huge")
            .segment(DonutSegment::new("a", "Alpha", f64::MAX))
            .segment(DonutSegment::new("b", "Beta", f64::MAX / 2.0))
            .segment(DonutSegment::new("c", "Gamma", f64::MAX / 2.0))
            .show(ui);
    });
    harness.run();
    for (label, share) in [("Alpha", "50%"), ("Beta", "25%"), ("Gamma", "25%")] {
        let slice = harness
            .query_all_by_role(Role::Image)
            .find(|node| {
                let name = node.accesskit_node().label().unwrap_or_default();
                name.starts_with(label) && name.ends_with(share)
            })
            .expect("a slice named by its share");
        assert!(slice.rect().width() > 40.0, "{label}: {:?}", slice.rect());
    }
}

// RC-CHART-10.1, RC-CHART-10.2: observations are named by series, label and coordinates;
// non-finite ones draw nothing.
#[test]
fn scatter_points_are_named_by_their_coordinates() {
    let mut harness = window(vec2(640.0, 360.0), |ui| {
        let _ = ScatterChart::new("measures", "Measures")
            .series(ScatterSeries::new(
                "group",
                "Group",
                [
                    ScatterPoint::new(150.0, 48.0),
                    ScatterPoint::new(170.0, 66.0).label("Tallest"),
                    ScatterPoint::new(f64::NAN, 50.0),
                ],
            ))
            .x_label("Height")
            .y_label("Weight")
            .show(ui);
    });
    harness.run();
    assert_eq!(harness.get_all_by_role(Role::Image).count(), 2);
    let _ = harness.get_by_role_and_label(Role::Image, "Group: Height 150, Weight 48");
    let _ = harness.get_by_role_and_label(Role::Image, "Group, Tallest: Height 170, Weight 66");
}

// RC-CHART-11.1, RC-CHART-11.3: each day is named by its date and value, a missing reading or
// an absent day; left and right move a week, up and down a day.
#[test]
fn heatmap_days_are_named_and_moved_by_weeks() {
    let mut harness = window(vec2(640.0, 360.0), |ui| {
        let start = date("2026-03-01");
        let _ = CalendarHeatmap::new("days", "Daily readings")
            .days((0..20).filter(|day| day % 9 != 8).map(|day| {
                let value = if day == 3 { f64::NAN } else { f64::from(day) };
                (start.add_days(i64::from(day)), value)
            }))
            .show(ui);
    });
    harness.run();
    let _ = harness.get_by_role_and_label(Role::Image, "Mar 4, 2026: Not recorded");
    let _ = harness.get_by_role_and_label(Role::Image, "Mar 9, 2026: No data");
    let _ = harness.get_by_role_and_label(Role::ListItem, "Not recorded");
    // RC-CHART-11.2: the scale shows above the days, as a legend does.
    let scale = harness.rect_of(Role::List, "Scale");
    let day = harness.rect_of(Role::Image, "Mar 1, 2026: 0");
    assert!(scale.max.y < day.min.y, "{scale:?} above {day:?}");
    harness.focus(Role::Image, "Mar 1, 2026: 0").run();
    harness.press(Key::ArrowRight).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Mar 8, 2026: 7"));
    harness.press(Key::ArrowDown).run();
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Mar 9, 2026: No data")
    );
}

// RC-CHART-13.1, RC-CHART-13.2: a sparkline is an image named by its label and described by its
// lowest, highest and last values.
#[test]
fn sparkline_is_a_described_image() {
    let harness = Harness::new_ui(|ui| {
        let _ = ui.add(Sparkline::new([4.0, 18.0, f64::NAN, 15.0]).label("Sign-ins"));
    });
    let image = harness.get_by_role_and_label(Role::Image, "Sign-ins");
    assert_eq!(
        image.accesskit_node().description().as_deref(),
        Some("Low 4, high 18, last 15")
    );
}

/// Asserts every centred cell border is drawn whole inside its clip (RC-CHART-1.3, RC-CHART-15.3).
pub(super) fn expect_borders_inside_clip<State>(harness: &Harness<'_, State>) {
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
    assert!(strokes > 0, "the chart draws its cell borders");
}

// RC-CHART-4.5, RC-CHART-2.1: a chart whose shown series have no value keeps its legend over `No
// data`, so a hidden series can be shown again.
#[test]
fn an_empty_chart_keeps_its_legend() {
    let charts: [fn(&mut egui::Ui); 4] = [
        |ui| {
            let _ = BarChart::new("bar", "Bars")
                .categories(["Q1"])
                .series(BarSeries::new("a", "Alpha", [3.0]))
                .series(BarSeries::new("b", "Beta", [f64::NAN]))
                .show(ui);
        },
        |ui| {
            let _ = LineChart::new("line", "Lines")
                .series(LineSeries::new("a", "Alpha", [(1.0, 3.0)]))
                .series(LineSeries::new("b", "Beta", [(1.0, f64::NAN)]))
                .show(ui);
        },
        |ui| {
            let _ = ScatterChart::new("scatter", "Points")
                .series(ScatterSeries::new("a", "Alpha", [(1.0, 3.0)]))
                .series(ScatterSeries::new("b", "Beta", [(1.0, f64::NAN)]))
                .show(ui);
        },
        |ui| {
            let _ = DonutChart::new("donut", "Donut")
                .segment(DonutSegment::new("a", "Alpha", 3.0))
                .segment(DonutSegment::new("b", "Beta", 0.0))
                .show(ui);
        },
    ];
    for chart in charts {
        let mut harness = window(vec2(640.0, 420.0), chart);
        harness.run();
        for shown in [false, true] {
            harness.click(Role::Button, "Alpha").run();
            assert_eq!(!harness.shows_label("No data"), shown);
        }
    }
}

// RC-CHART-1.3: the table view of a chart whose shown series are empty still lists every series.
#[test]
fn the_table_of_an_empty_chart_lists_hidden_series() {
    let mut harness = window(vec2(640.0, 420.0), |ui| {
        let _ = BarChart::new("bar", "Bars")
            .categories(["Q1"])
            .series(BarSeries::new("a", "Alpha", [3.0]))
            .default_hidden(["a"])
            .default_table_view(true)
            .show(ui);
    });
    harness.run();
    let _ = harness.get_by_role_and_label(Role::Table, "Bars");
    let _ = harness.get_by_label("3");
}

// RC-CHART-11.1: a heatmap wider than its room scrolls sideways, and a day that takes the
// keyboard's focus scrolls into view.
#[test]
fn a_wide_heatmap_scrolls_to_the_focused_day() {
    let mut harness = window(vec2(260.0, 400.0), |ui| {
        let _ = CalendarHeatmap::new("days", "Daily readings")
            .days([(date("2025-01-01"), 4.0), (date("2025-12-31"), 5.0)])
            .show(ui);
    });
    harness.run();
    let last = "Dec 31, 2025: 5";
    let room = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(260.0, 400.0));
    let scale = harness.rect_of(Role::List, "Scale");
    harness.focus(Role::Image, "Jan 1, 2025: 4").run();
    harness.key_press(Key::End);
    for _ in 0..60 {
        harness.step();
    }
    assert_eq!(focused_label(&harness).as_deref(), Some(last));
    let day = harness.rect_of(Role::Image, last);
    assert!(room.contains_rect(day), "{day:?}");
    assert_eq!(
        harness.rect_of(Role::List, "Scale"),
        scale,
        "the scale does not scroll"
    );
}

// RC-CHART-4.4: Escape closes the tooltip and nothing around the chart; the next one is the
// dialog's.
#[test]
fn escape_closes_the_tooltip_before_the_dialog() {
    let mut harness = window_of(vec2(700.0, 600.0), true, |ui, open: &mut bool| {
        let _ = Dialog::new("host")
            .title("Report")
            .show(ui.ctx(), open, |ui, _| {
                let _ = BarChart::new("bar", "Bars")
                    .categories(["Q1", "Q2"])
                    .series(BarSeries::new("a", "Alpha", [21.0, 42.0]))
                    .show(ui);
            });
    });
    for _ in 0..5 {
        harness.run();
    }
    let bar = harness.rect_of(Role::Image, "Alpha, Q2: 42");
    harness.event(egui::Event::PointerMoved(bar.center()));
    harness.run();
    assert!(harness.shows_label("42"), "the tooltip shows");
    harness.press(Key::Escape).run();
    assert!(!harness.shows_label("42"), "the tooltip closed");
    assert!(*harness.state(), "the dialog stays");
    harness.press(Key::Escape).run();
    assert!(!*harness.state(), "the next Escape closes the dialog");
}

/// Draws six values from `from` on with `chart`, focuses the third, moves on by one and answers
/// the value with focus before and after.
fn focus_while_moving_on(chart: fn(&mut egui::Ui, i32)) -> [Option<String>; 2] {
    let mut harness = window_of(vec2(640.0, 420.0), 0, move |ui, from: &mut i32| {
        chart(ui, *from);
    });
    harness.run();
    harness
        .query_all_by_role(Role::Image)
        .next()
        .expect("the first value")
        .focus();
    harness.run();
    for _ in 0..2 {
        harness.press(Key::ArrowRight).run();
    }
    let before = focused_label(&harness);
    *harness.state_mut() = 1;
    harness.run();
    [before, focused_label(&harness)]
}

// RC-CHART-4.3: focus stays with a value while it is drawn, whatever goes before it.
#[test]
fn focus_stays_with_its_value_when_the_first_one_goes() {
    let line = focus_while_moving_on(|ui, from| {
        let points = (from..from + 6).map(|i| (f64::from(i), f64::from(i * 10)));
        let _ = LineChart::new("line", "Lines")
            .series(LineSeries::new("a", "Alpha", points))
            .show(ui);
    });
    let bar = focus_while_moving_on(|ui, from| {
        let _ = BarChart::new("bar", "Bars")
            .categories((from..from + 6).map(|i| format!("W{i}")))
            .series(BarSeries::new(
                "a",
                "Alpha",
                (from..from + 6).map(|i| f64::from(i * 10)),
            ))
            .show(ui);
    });
    let scatter = focus_while_moving_on(|ui, from| {
        let points = (from..from + 6).map(|i| (f64::from(i), f64::from(i * 10)));
        let _ = ScatterChart::new("scatter", "Points")
            .series(ScatterSeries::new("a", "Alpha", points))
            .show(ui);
    });
    let event = focus_while_moving_on(|ui, from| {
        let _ = EventChart::new("events", "Events")
            .events(
                (from..from + 6)
                    .map(|i| ChartEvent::point(i.to_string(), "Event", f64::from(i * 10))),
            )
            .show(ui);
    });
    for [before, after] in [line, bar, scatter, event] {
        assert!(before.is_some());
        assert_eq!(before, after);
    }
}

// RC-CHART-4.3: values at one place are told apart, so each can take focus.
#[test]
fn values_at_one_place_each_take_focus() {
    let mut harness = window(vec2(640.0, 420.0), |ui| {
        let _ = LineChart::new("line", "Lines")
            .series(LineSeries::new(
                "a",
                "Alpha",
                [(1.0, 10.0), (1.0, 20.0), (1.0, 30.0), (2.0, 40.0)],
            ))
            .show(ui);
    });
    harness.run();
    harness.focus(Role::Image, "Alpha, 1: 10").run();
    for name in ["Alpha, 1: 20", "Alpha, 1: 30", "Alpha, 2: 40"] {
        harness.press(Key::ArrowRight).run();
        assert_eq!(focused_label(&harness).as_deref(), Some(name));
    }
}

// RC-CHART-7.1: a slice's box holds its whole ring, however far round it goes.
#[test]
fn a_slices_box_holds_its_whole_ring() {
    for (values, wide) in [(&[5.0][..], 1), (&[9.0, 1.0], 1), (&[1.0, 3.0], 1)] {
        let harness = window(vec2(500.0, 400.0), move |ui| {
            let mut donut = DonutChart::new("donut", "Donut");
            for (place, value) in values.iter().enumerate() {
                let label = format!("Slice {place}");
                donut = donut.segment(DonutSegment::new(place.to_string(), label, *value));
            }
            let _ = donut.show(ui);
        });
        let whole = harness
            .query_all_by_role(Role::Image)
            .filter(|node| {
                let size = node.rect().size();
                (size - vec2(160.0, 160.0)).length() < 0.5
            })
            .count();
        assert_eq!(whole, wide, "{values:?}");
    }
}

// RC-CHART-3.3: an axis over a single value names it with its decimals.
#[test]
fn an_axis_over_one_value_names_it_whole() {
    let harness = window(vec2(640.0, 420.0), |ui| {
        let _ = LineChart::new("line", "Line")
            .series(LineSeries::new("a", "Alpha", [(2.5, 4.0)]))
            .show(ui);
    });
    let named = texts(&harness.output().shapes).any(|text| text.galley.text() == "2.5");
    assert!(named, "the x axis reads 2.5");
}

/// The rectangles of a series' bars, by category.
fn bars(harness: &Harness<'_, Seen>, series: &str) -> Vec<egui::Rect> {
    ["Q1", "Q2", "Q3"]
        .into_iter()
        .filter_map(|category| {
            harness
                .query_by_label_contains(&format!("{series}, {category}:"))
                .map(|bar| bar.rect())
        })
        .collect()
}

// RC-CHART-5.2: vertical bars rise from the bottom axis in category order, horizontal ones grow
// from the left axis down the categories, both as long as their values; bars past a fixed end
// stop at the plot's edge.
#[test]
fn bars_rise_or_grow_from_their_category_axis() {
    let near = |a: f32, b: f32| (a - b).abs() < 0.5;
    let up = bars(&bar_harness(BarOrientation::Vertical), "Apples");
    let [q1, q2, q3] = up.as_slice() else {
        panic!("three bars: {up:?}");
    };
    assert!(near(q1.bottom(), q2.bottom()) && near(q2.bottom(), q3.bottom()));
    assert!(q1.center().x < q2.center().x && q2.center().x < q3.center().x);
    assert!((q2.height() / q1.height() - 55.0 / 42.0).abs() < 0.02);

    let across = bars(&bar_harness(BarOrientation::Horizontal), "Apples");
    let [q1, q2, q3] = across.as_slice() else {
        panic!("three bars: {across:?}");
    };
    assert!(near(q1.left(), q2.left()) && near(q2.left(), q3.left()));
    assert!(q1.center().y < q2.center().y && q2.center().y < q3.center().y);
    assert!((q3.width() / q1.width() - 61.0 / 42.0).abs() < 0.02);

    let mut harness = window_of(vec2(640.0, 420.0), Seen::default(), |ui, _| {
        let _ = BarChart::new("capped", "Crates sold")
            .categories(["Q1", "Q2", "Q3"])
            .series(BarSeries::new("apples", "Apples", [42.0, 55.0, 61.0]))
            .max_value(50.0)
            .show(ui);
    });
    harness.run();
    let capped = bars(&harness, "Apples");
    let [q1, q2, q3] = capped.as_slice() else {
        panic!("three bars: {capped:?}");
    };
    assert!(
        near(q2.top(), q3.top()),
        "both stop at the edge: {q2:?} {q3:?}"
    );
    assert!(q1.top() > q2.top());
    assert!((q1.height() / q2.height() - 42.0 / 50.0).abs() < 0.02);
}

fn donut(table: bool) -> Harness<'static> {
    let mut harness = window(vec2(400.0, 360.0), move |ui| {
        let _ = DonutChart::new("fruit", "Fruit")
            .segment(DonutSegment::new("apples", "Apples", 60.0))
            .segment(DonutSegment::new("pears", "Pears", 45.0))
            .segment(DonutSegment::new("plums", "Plums", 15.0))
            .show(ui);
    });
    harness.run();
    if table {
        harness.click(Role::Button, "Show as table").run();
    }
    harness
}

// RC-CHART-7.2: the donut's table has a row per segment under Category, Value and Share.
#[test]
fn donut_table_lists_category_value_and_share() {
    let harness = donut(true);
    let headers: Vec<String> = harness
        .get_all_by_role(Role::ColumnHeader)
        .filter_map(|header| header.accesskit_node().label())
        .collect();
    assert_eq!(headers, ["Category", "Value", "Share"]);
    let rows: Vec<String> = harness
        .get_all_by_role(Role::RowHeader)
        .filter_map(|header| header.accesskit_node().label())
        .collect();
    assert_eq!(rows, ["Apples", "Pears", "Plums"]);
    let _ = harness.get_by_role_and_label(Role::Cell, "60");
    let _ = harness.get_by_role_and_label(Role::Cell, "50%");
    let _ = harness.get_by_role_and_label(Role::Cell, "12.5%");
}

// RC-CHART-8.2: axes, references, lines and the donut's total make no nodes: only the figure,
// its controls and the values do.
#[test]
fn chart_drawing_adds_no_nodes() {
    let bars = bar_harness(BarOrientation::Vertical);
    for label in ["Q1", "Q2", "Q3", "Goal", "0", "50"] {
        assert!(
            !bars.shows_label(label),
            "{label} is in the accessibility tree"
        );
    }
    assert!(bars.query_by_label_contains("Goal").is_none());

    let mut lines = window(vec2(640.0, 360.0), |ui| {
        let _ = LineChart::new("samples", "Samples")
            .series(LineSeries::new("a", "First", [(1.0, 3.0), (2.0, 4.0)]))
            .series(LineSeries::new("b", "Second", [(2.0, 5.0), (4.0, 6.0)]))
            .show(ui);
    });
    lines.run();
    assert_eq!(
        lines.get_all_by_role(Role::Image).count(),
        4,
        "a node per value and none for the lines"
    );

    let donut = donut(false);
    assert!(donut.query_by_label_contains("total").is_none());
    assert!(!donut.shows_label("120"));
    assert_eq!(donut.get_all_by_role(Role::Image).count(), 3);
}

// RC-CHART-3.1: axes are 1 px strong-border lines with ticks 4 px out and muted xs labels 8 px
// out, centred under the bottom axis and end-aligned beside the left one, out of the tree.
#[test]
fn axes_draw_lines_ticks_and_labels() {
    let mut harness = window(vec2(640.0, 420.0), |ui| {
        rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
        let _ = LineChart::new("line", "Line")
            .series(LineSeries::new(
                "a",
                "Alpha",
                [(0.0, 1.0), (2.0, 6.0), (4.0, 9.0)],
            ))
            .show(ui);
    });
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let segments: Vec<[egui::Pos2; 2]> = segments(&harness.output().shapes)
        .filter(|(_, stroke)| {
            stroke.color == theme.border_strong() && (stroke.width - 1.0).abs() < 0.01
        })
        .map(|(points, _)| *points)
        .collect();
    let length = |[a, b]: [egui::Pos2; 2]| (b - a).length();
    let horizontal = |[a, b]: &[egui::Pos2; 2]| (a.y - b.y).abs() < 0.01;
    let bottom = segments
        .iter()
        .filter(|s| horizontal(s))
        .copied()
        .max_by(|a, b| length(*a).total_cmp(&length(*b)))
        .expect("a bottom axis");
    let left = segments
        .iter()
        .filter(|s| !horizontal(s))
        .copied()
        .max_by(|a, b| length(*a).total_cmp(&length(*b)))
        .expect("a left axis");
    let axis_y = bottom[0].y;
    let axis_x = left[0].x;
    let down_ticks: Vec<f32> = segments
        .iter()
        .filter(|[a, b]| !horizontal(&[*a, *b]) && (length([*a, *b]) - 4.0).abs() < 0.01)
        .filter(|[a, b]| a.y.min(b.y) >= axis_y - 0.01)
        .map(|[a, _]| a.x)
        .collect();
    let side_ticks: Vec<f32> = segments
        .iter()
        .filter(|s| horizontal(s) && (length(**s) - 4.0).abs() < 0.01)
        .filter(|[a, b]| a.x.max(b.x) <= axis_x + 0.01)
        .map(|[a, _]| a.y)
        .collect();
    assert!(
        down_ticks.len() >= 2 && side_ticks.len() >= 2,
        "{down_ticks:?} {side_ticks:?}"
    );
    let labels: Vec<crate::drawing::Painted> = crate::drawing::painted_texts(&harness)
        .into_iter()
        .filter(|text| {
            (text.format.font_id.size - theme.tokens.font_size_xs).abs() < 0.01
                && text.color == theme.muted()
        })
        .collect();
    for x in &down_ticks {
        let label = labels
            .iter()
            .find(|label| (label.rect.center().x - x).abs() < 0.5 && label.rect.top() > axis_y)
            .unwrap_or_else(|| panic!("a label under the tick at {x}"));
        assert!(
            (label.rect.top() - (axis_y + 6.0)).abs() < 0.5,
            "hangs 8 px below"
        );
        assert_eq!(
            harness.query_by_label(&label.text).map(|_| ()),
            None,
            "out of the tree"
        );
    }
    for y in &side_ticks {
        let label = labels
            .iter()
            .find(|label| {
                (label.rect.center().y + 1.0 - y).abs() < 0.5 && label.rect.right() < axis_x
            })
            .unwrap_or_else(|| panic!("a label beside the tick at {y}"));
        assert!(
            (label.rect.right() - (axis_x - 8.0)).abs() < 0.5,
            "8 px out, end-aligned"
        );
    }
}

/// The names of a chart's values, and of its picture.
fn value_names(chart: impl FnMut(&mut egui::Ui)) -> Vec<String> {
    let harness = window(vec2(640.0, 420.0), chart);
    names_of(&harness, Role::Image)
}

// RC-CHART-4.2: values that differ read differently, in names, the summary and the table.
#[test]
fn values_keep_the_digits_that_tell_them_apart() {
    let line = |values: &'static [f64]| {
        value_names(move |ui| {
            let points = values.iter().enumerate().map(|(x, y)| (x as f64, *y));
            let _ = LineChart::new("line", "Line")
                .series(LineSeries::new("a", "Alpha", points))
                .show(ui);
        })
    };
    assert_eq!(
        line(&[0.0012, 0.0014]),
        ["Alpha, 0: 0.0012", "Alpha, 1: 0.0014"]
    );
    assert_eq!(line(&[0.0015]), ["Alpha, 0: 0.0015"]);
    assert_eq!(
        line(&[1.0001, 1.0002]),
        ["Alpha, 0: 1.0001", "Alpha, 1: 1.0002"]
    );
    assert_eq!(
        line(&[1.5, 1000.25]),
        ["Alpha, 0: 1.5", "Alpha, 1: 1,000.25"]
    );

    let bars = value_names(|ui| {
        let _ = BarChart::new("bars", "Bars")
            .categories(["Q1", "Q2"])
            .series(BarSeries::new("a", "Alpha", [1000.0001, 1000.0002]))
            .show(ui);
    });
    assert_eq!(bars, ["Alpha, Q1: 1,000.0001", "Alpha, Q2: 1,000.0002"]);

    let dots = value_names(|ui| {
        let points = [
            ScatterPoint::new(0.0012, 5.0),
            ScatterPoint::new(0.0014, 6.0),
        ];
        let _ = ScatterChart::new("dots", "Dots")
            .series(ScatterSeries::new("a", "Alpha", points))
            .show(ui);
    });
    assert_eq!(dots, ["Alpha: x 0.0012, y 5", "Alpha: x 0.0014, y 6"]);
}

// RC-CHART-13.2: a sparkline's summary keeps the digits its values differ in.
#[test]
fn a_sparkline_summary_keeps_the_digits_that_differ() {
    let summary = Sparkline::new([1.0001, 1.0003, 1.0002]).summary();
    assert_eq!(summary, "Low 1.0001, high 1.0003, last 1.0002");
}

// RC-CHART-4.3, RC-FOCUS-1.3: a press leaves the page where it is; an arrow key brings the value
// it moves to into view.
#[test]
fn only_the_keyboard_scrolls_to_a_value() {
    let mut harness = window_of(vec2(640.0, 260.0), 0.0, |ui, offset: &mut f32| {
        *offset = egui::ScrollArea::vertical()
            .show(ui, |ui| {
                ui.add_space(120.0);
                let _ = BarChart::new("bars", "Bars")
                    .categories(["Q1", "Q2"])
                    .series(BarSeries::new("a", "Alpha", [50.0, 48.0]))
                    .show(ui);
                ui.add_space(400.0);
            })
            .state
            .clamped_offset()
            .y;
    });
    harness.run_steps(4);
    let bar = harness.rect_of_label("Alpha, Q1: 50");
    assert!(bar.top() < 250.0 && bar.bottom() > 270.0, "{bar:?}");
    let at = egui::pos2(bar.center().x, bar.top() + 4.0);
    harness.event(egui::Event::PointerMoved(at));
    for pressed in [true, false] {
        harness.event(primary(at, pressed));
        harness.run_steps(20);
    }
    assert!(
        harness.state().abs() < 0.5,
        "a press scrolls: {}",
        harness.state()
    );
    assert_eq!(focused_label(&harness).as_deref(), Some("Alpha, Q1: 50"));
    harness.press(Key::ArrowRight).run_steps(60);
    assert_eq!(focused_label(&harness).as_deref(), Some("Alpha, Q2: 48"));
    assert!(*harness.state() > 1.0, "the arrow brings it into view");
}

/// The open lines, filled meshes and dots one frame painted, in paint order. Open lines thinner
/// than a pixel are the toolbar's glyph strokes, not marks.
#[derive(Debug, Default)]
struct Marks {
    lines: Vec<(Vec<egui::Pos2>, f32, egui::Color32)>,
    fills: Vec<egui::Color32>,
    dots: Vec<(egui::Pos2, f32, egui::Color32)>,
}

fn marks(shapes: &[egui::epaint::ClippedShape]) -> Marks {
    let mut found = Marks::default();
    for path in paths(shapes).filter(|path| !path.closed && path.stroke.width > 1.0) {
        if let egui::epaint::ColorMode::Solid(color) = path.stroke.color {
            found
                .lines
                .push((path.points.clone(), path.stroke.width, color));
        }
    }
    found.fills = meshes(shapes)
        .filter_map(|mesh| Some(mesh.vertices.first()?.color))
        .collect();
    let dots = circles(shapes).filter(|dot| dot.fill != egui::Color32::TRANSPARENT);
    found.dots = dots.map(|dot| (dot.center, dot.radius, dot.fill)).collect();
    found
}

// RC-CHART-12.1: a sparkline draws its values in an 80 by 24 box as a 1.5 px accent line through
// each run of finite values, the area variant filling under it at 15 %; a lone finite value is a
// dot and a value that is not finite leaves a gap.
#[test]
fn rc_chart_12_1_a_sparkline_draws_runs_dots_and_gaps() {
    let mut harness = page_of(false, |ui, area: &mut bool| {
        let variant = if *area {
            rusty_components::SparklineVariant::Area
        } else {
            rusty_components::SparklineVariant::Line
        };
        let _ = ui.add(
            Sparkline::new([4.0, 18.0, 12.0, f64::NAN, 15.0, f64::NAN, 9.0, 11.0])
                .label("Sign-ins")
                .variant(variant),
        );
    });
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let image = harness.rect_of(Role::Image, "Sign-ins");
    assert_eq!(image.size(), vec2(80.0, 24.0));
    let drawn = marks(&harness.output().shapes);
    let runs: Vec<usize> = drawn.lines.iter().map(|line| line.0.len()).collect();
    assert_eq!(runs, [3, 2], "a line per run, a gap at each missing value");
    assert!(
        drawn
            .lines
            .iter()
            .all(|line| (line.1 - 1.5).abs() < 0.01 && line.2 == theme.accent())
    );
    assert_eq!(drawn.dots.len(), 1, "the lone 15 is a dot");
    assert_eq!(drawn.dots.first().map(|dot| dot.2), Some(theme.accent()));
    assert_eq!(
        drawn.fills,
        Vec::<egui::Color32>::new(),
        "a line fills nothing"
    );
    *harness.state_mut() = true;
    harness.run();
    let area = marks(&harness.output().shapes);
    assert_eq!(
        area.fills,
        [theme.accent().gamma_multiply(0.15); 2],
        "each run fills at 15 %"
    );
}

/// The filled rectangles one frame painted.
fn filled_rects(shapes: &[egui::epaint::ClippedShape]) -> Vec<(egui::Rect, egui::Color32)> {
    rects(shapes).map(|rect| (rect.rect, rect.fill)).collect()
}

fn referenced(tone: Option<rusty_components::Tone>) -> Harness<'static> {
    let mut harness = window(vec2(640.0, 420.0), move |ui| {
        let mut target = Reference::line("goal", "Target", 40.0);
        if let Some(tone) = tone {
            target = target.tone(tone);
        }
        let _ = BarChart::new("fruit", "Crates sold")
            .categories(["Q1", "Q2"])
            .series(BarSeries::new("apples", "Apples", [42.0, 55.0]))
            .reference(target)
            .reference(Reference::band("normal", "Normal", 10.0, 20.0))
            .reference(Reference::line("far", "Far", 9000.0))
            .show(ui);
    });
    harness.run();
    harness
}

// RC-CHART-9.1: a reference line is a 1.5 px line dashed 6 4 across the plot in the text color or
// its tone's, a band a 12 % fill, each labelled extra small and medium; a line beyond the axis
// draws nothing.
#[test]
fn rc_chart_9_1_references_draw_dashed_lines_and_bands() {
    let harness = referenced(None);
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let shapes = &harness.output().shapes;
    let dashes: Vec<_> = segments(shapes)
        .filter(|(_, stroke)| stroke.color == theme.text() && (stroke.width - 1.5).abs() < 0.01)
        .collect();
    assert!(
        dashes.len() > 10,
        "dashed across the plot: {}",
        dashes.len()
    );
    let first = dashes.first().map(|(ends, _)| **ends).unwrap_or_default();
    assert!(
        (first[0].distance(first[1]) - 6.0).abs() < 0.01,
        "6 px dashes: {first:?}"
    );
    assert!(
        dashes
            .iter()
            .all(|(ends, _)| (ends[0].y - first[0].y).abs() < 0.01),
        "one line"
    );
    let band = theme.text().gamma_multiply(0.12);
    assert_eq!(
        filled_rects(shapes)
            .iter()
            .filter(|rect| rect.1 == band)
            .count(),
        1,
        "the band"
    );
    for label in ["Target", "Normal"] {
        let painted = crate::drawing::painted_text(&harness, label);
        assert_eq!(painted.color, theme.text(), "{label}");
        assert_eq!(
            painted.format.font_id,
            theme.font(theme.tokens.font_size_xs, rusty_theme::Weight::Medium)
        );
    }
    assert!(
        crate::drawing::painted_texts(&harness)
            .iter()
            .all(|text| text.text != "Far"),
        "a line beyond the axis draws nothing"
    );
    let toned = referenced(Some(rusty_components::Tone::Danger));
    let danger = rusty_components::Tone::Danger.color(&theme);
    assert!(
        segments(&toned.output().shapes)
            .any(|(_, stroke)| stroke.color == danger && (stroke.width - 1.5).abs() < 0.01),
        "in its tone's color"
    );
}

// RC-CHART-9.2: references take no focus or pointer, and the summary lists them.
#[test]
fn rc_chart_9_2_references_are_read_in_the_summary_only() {
    let mut harness = referenced(None);
    let figure = harness.get_by_role_and_label(Role::Figure, "Crates sold");
    let description = figure.accesskit_node().description().unwrap_or_default();
    assert!(
        description.contains("Marked: Target: 40") && description.contains("Normal: 10 to 20"),
        "{description}"
    );
    assert!(
        harness.query_by_label_contains("Target").is_none(),
        "no node of its own"
    );
    let label = crate::drawing::painted_text(&harness, "Target").rect;
    harness.hover_at(label.center());
    harness.run();
    assert!(
        harness.query_by_label_contains("Target").is_none(),
        "hovering it opens nothing"
    );
}

fn levels_chart(
    series: Vec<LineSeries>,
    configure: fn(LineChart) -> LineChart,
) -> Harness<'static> {
    let mut harness = window(vec2(640.0, 420.0), move |ui| {
        let mut chart = LineChart::new("levels", "Levels");
        for one in series.clone() {
            chart = chart.series(one);
        }
        let _ = configure(chart).show(ui);
    });
    harness.run();
    harness
}

fn level(id: &str, values: &[f64]) -> LineSeries {
    LineSeries::new(id, id, (1..).map(f64::from).zip(values.iter().copied()))
}

// RC-CHART-4.1: series take the category colors by their place among all series, which hiding
// another keeps; a toned series takes its tone's color, the neutral tone the strong border.
#[test]
fn rc_chart_4_1_series_colors_follow_their_place_and_tone() {
    use rusty_components::Tone;
    let mut harness = levels_chart(
        vec![
            level("First", &[1.0, 2.0]),
            level("Second", &[2.0, 3.0]),
            level("Third", &[3.0, 4.0]).tone(Tone::Success),
            level("Fourth", &[4.0, 5.0]).tone(Tone::Neutral),
        ],
        |chart| chart,
    );
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let colors = |harness: &Harness<'_>| -> Vec<egui::Color32> {
        marks(&harness.output().shapes)
            .lines
            .iter()
            .map(|line| line.2)
            .collect()
    };
    let category = |slot| rusty_components::series_color(&theme, slot, None);
    assert_eq!(
        colors(&harness),
        [category(0), category(1), Tone::Success.color(&theme)],
        "the neutral series is dashed, not a line"
    );
    assert!(
        segments(&harness.output().shapes).any(|(_, stroke)| stroke.color == theme.border_strong()),
        "the neutral tone takes the strong border"
    );
    harness.click(Role::Button, "First").run();
    assert_eq!(
        colors(&harness),
        [category(1), Tone::Success.color(&theme)],
        "the second keeps its color once the first hides"
    );
}

// RC-CHART-6.2: each series draws a 2 px line in x order and a 3 px point on each value, filled
// with the canvas and stroked 2 px in the series color; the neutral tone is dashed 4 4, and the
// area variant fills under each line at 15 %.
#[test]
fn rc_chart_6_2_lines_points_dashes_and_areas() {
    let harness = levels_chart(
        vec![
            LineSeries::new("a", "Level", [(3.0, 5.0), (1.0, 3.0), (2.0, 4.0)]),
            level("Quiet", &[1.0, 1.0]).tone(rusty_components::Tone::Neutral),
        ],
        |chart| chart,
    );
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let color = rusty_components::series_color(&theme, 0, None);
    let drawn = marks(&harness.output().shapes);
    let [(points, width, stroke)] = drawn.lines.as_slice() else {
        panic!("one line: {drawn:?}");
    };
    assert!((width - 2.0).abs() < 0.01 && *stroke == color);
    assert!(
        points.windows(2).all(|pair| pair[0].x < pair[1].x),
        "in x order: {points:?}"
    );
    let rings: Vec<egui::epaint::CircleShape> = circles(&harness.output().shapes)
        .filter(|circle| circle.stroke.color == color)
        .copied()
        .collect();
    assert_eq!(rings.len(), 3, "a point per value");
    assert!(rings.iter().all(|ring| ring.fill == theme.canvas()
        && (ring.stroke.width - 2.0).abs() < 0.01
        && (ring.radius + ring.stroke.width / 2.0 - 3.0).abs() < 0.01));
    let dashes: Vec<_> = segments(&harness.output().shapes)
        .filter(|(_, stroke)| {
            stroke.color == theme.border_strong() && (stroke.width - 2.0).abs() < 0.01
        })
        .collect();
    // The legend's dashed swatch is drawn too, at its own dash; the plot's dashes are 4 px.
    let fours = dashes
        .iter()
        .filter(|(ends, _)| (ends[0].distance(ends[1]) - 4.0).abs() < 0.01)
        .count();
    assert!(fours > 2, "dashed 4 4 across the plot: {dashes:?}");
    let area = levels_chart(vec![level("Level", &[3.0, 4.0, 5.0])], |chart| {
        chart.variant(rusty_components::LineVariant::Area)
    });
    assert_eq!(
        marks(&area.output().shapes).fills,
        [color.gamma_multiply(0.15)]
    );
}

// RC-CHART-6.3: a y that is not finite breaks the line, unless `connects_missing` draws across it.
#[test]
fn rc_chart_6_3_a_missing_value_breaks_the_line() {
    let values = [3.0, 4.0, f64::NAN, 6.0, 7.0];
    let runs = |harness: &Harness<'_>| -> Vec<usize> {
        marks(&harness.output().shapes)
            .lines
            .iter()
            .map(|line| line.0.len())
            .collect()
    };
    let broken = levels_chart(vec![level("Level", &values)], |chart| chart);
    assert_eq!(runs(&broken), [2, 2]);
    assert!(
        broken.query_by_label_contains("Level, 3:").is_none(),
        "no name"
    );
    let joined = levels_chart(vec![level("Level", &values)], |chart| {
        chart.connects_missing(true)
    });
    assert_eq!(runs(&joined), [4]);
}

// RC-CHART-4.7: the active point's index is the host's, also in a series out of order with an
// unreadable x in it.
#[test]
fn a_lines_active_index_is_the_hosts() {
    let mut harness = window_of(
        vec2(640.0, 420.0),
        None,
        |ui, active: &mut Option<(String, usize)>| {
            let points = [(3.0, 30.0), (f64::NAN, 5.0), (1.0, 10.0), (2.0, 20.0)];
            *active = LineChart::new("points", "Points")
                .series(LineSeries::new("a", "Alpha", points))
                .show(ui)
                .active
                .map(|value| (value.series, value.index));
        },
    );
    harness.run();
    for (key, name, index) in [
        (Key::Home, "Alpha, 1: 10", 2),
        (Key::ArrowRight, "Alpha, 2: 20", 3),
        (Key::ArrowRight, "Alpha, 3: 30", 0),
    ] {
        if key == Key::Home {
            harness.focus_label(name);
        } else {
            harness.key_press(key);
        }
        harness.run();
        assert_eq!(focused_label(&harness).as_deref(), Some(name));
        assert_eq!(*harness.state(), Some(("a".to_owned(), index)), "{name}");
    }
}

// RC-CHART-5.2: the category axis is one line under the bars, not cut by their outlines.
#[test]
fn the_category_axis_goes_on_under_the_bars() {
    for orientation in [BarOrientation::Vertical, BarOrientation::Horizontal] {
        let mut harness = Harness::new_ui(move |ui| {
            fruit(orientation, ui, &mut Seen::default());
        });
        harness.run();
        let theme = rusty_components::Theme::of_ctx(&harness.ctx);
        let line = |shape: &egui::Shape| {
            matches!(shape, egui::Shape::LineSegment { points: [a, b], stroke }
                if stroke.color == theme.border_strong() && a.distance(*b) > 60.0)
        };
        let shapes = &harness.output().shapes;
        let axis = shapes.iter().rposition(|clipped| line(&clipped.shape));
        let bar = shapes.iter().rposition(|clipped| {
            matches!(&clipped.shape, egui::Shape::Rect(rect)
                if rect.stroke.color == theme.canvas() && rect.stroke.width > 0.0)
        });
        assert!(bar.is_some(), "{orientation:?}: the bars have an outline");
        assert!(axis > bar, "{orientation:?}: {axis:?} after {bar:?}");
    }
}

// RC-CHART-6.4: the table has a row per distinct x, in the order of x, whichever series has the
// point.
#[test]
fn line_table_orders_its_rows_by_x() {
    let mut harness = window(vec2(640.0, 360.0), |ui| {
        let _ = LineChart::new("samples", "Samples")
            .series(LineSeries::new("a", "First", [(1.0, 10.0), (3.0, 30.0)]))
            .series(LineSeries::new("b", "Second", [(2.0, 20.0), (3.0, 5.0)]))
            .default_table_view(true)
            .show(ui);
    });
    harness.run();
    let headers = super::support::names_of(&harness, Role::RowHeader);
    assert_eq!(headers, ["1", "2", "3"]);
    for value in ["30", "20", "5"] {
        let _ = harness.get_by_role_and_label(Role::Cell, value);
    }
}

// RC-CHART-6.2: a point is filled with its series color while it is active, with the canvas
// otherwise.
#[test]
fn an_active_point_is_filled() {
    let mut harness = levels_chart(vec![level("Level", &[3.0, 5.0, 4.0])], |chart| chart);
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let color = rusty_components::series_color(&theme, 0, None);
    let points = |harness: &Harness<'_>| -> Vec<(egui::Pos2, egui::Color32)> {
        circles(&harness.output().shapes)
            .filter(|circle| circle.stroke.color == color)
            .map(|circle| (circle.center, circle.fill))
            .collect()
    };
    let rest = points(&harness);
    assert!(
        rest.iter().all(|(_, fill)| *fill == theme.canvas()),
        "{rest:?}"
    );
    harness.hover_at(rest[1].0);
    harness.run();
    let fills: Vec<egui::Color32> = points(&harness).iter().map(|(_, fill)| *fill).collect();
    assert_eq!(fills, [theme.canvas(), color, theme.canvas()]);
}

// RC-CHART-9.1: the label of a horizontal line stands over its end, that of a vertical one beside
// its top.
#[test]
fn reference_labels_stand_at_the_end_and_the_top() {
    let harness = levels_chart(vec![level("Level", &[3.0, 5.0, 4.0])], |chart| {
        chart
            .reference(Reference::line("goal", "Goal", 4.5))
            .x_reference(Reference::line("start", "Start", 2.0))
    });
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let mut lines: Vec<egui::Rect> = segments(&harness.output().shapes)
        .filter(|(_, stroke)| stroke.color == theme.text() && (stroke.width - 1.5).abs() < 0.01)
        .map(|(ends, _)| egui::Rect::from_two_pos(ends[0], ends[1]))
        .collect();
    lines.retain(|dash| dash.width().max(dash.height()) > 1.0);
    let line = |across: bool| {
        let dashes = lines
            .iter()
            .filter(|dash| (dash.width() > dash.height()) == across);
        dashes.copied().reduce(egui::Rect::union).expect("a line")
    };
    let (goal, start) = (line(true), line(false));
    let label = |name: &str| crate::drawing::painted_text(&harness, name).rect;
    let (over, beside) = (label("Goal"), label("Start"));
    assert!(
        (goal.right() - 4.0 - over.right()).abs() < 6.0,
        "{goal:?} {over:?}"
    );
    assert!(
        over.bottom() <= goal.top() && goal.top() - over.bottom() < 4.0,
        "{over:?}"
    );
    assert!(
        (beside.left() - start.left() - 4.0).abs() < 1.0,
        "{start:?} {beside:?}"
    );
    assert!(
        (beside.top() - start.top() - 2.0).abs() < 1.0,
        "{start:?} {beside:?}"
    );
}

// RC-CHART-4.1, RC-CHART-7.1: a donut's slice carries the color of its legend entry, by place and
// by tone, in every look.
#[test]
fn donut_slices_match_their_legend_in_every_look() {
    for (flavor, mode) in [
        (rusty_components::Flavor::Reference, egui::Theme::Light),
        (rusty_components::Flavor::Reference, egui::Theme::Dark),
        (rusty_components::Flavor::Shadcn, egui::Theme::Light),
        (rusty_components::Flavor::Shadcn, egui::Theme::Dark),
    ] {
        let mut harness = Harness::new_ui(|ui| {
            let mut chart = DonutChart::new("shares", "Shares");
            for place in 0..8 {
                let name = format!("Part {place}");
                chart = chart.segment(DonutSegment::new(name.clone(), name, 1.0));
            }
            for tone in rusty_components::Tone::ALL {
                chart = chart.segment(DonutSegment::new(tone.name(), tone.name(), 1.0).tone(tone));
            }
            let _ = chart.show(ui);
        });
        rusty_components::theme::install(&harness.ctx, flavor);
        harness.ctx.set_theme(mode);
        harness.run();
        let shapes = &harness.output().shapes;
        let slices: Vec<egui::Color32> = meshes(shapes)
            .filter_map(|mesh| mesh.vertices.first().map(|vertex| vertex.color))
            .collect();
        let swatches: Vec<egui::Color32> = rects(shapes)
            .filter(|rect| rect.rect.size() == egui::vec2(8.0, 8.0))
            .map(|rect| rect.fill)
            .collect();
        assert_eq!(slices.len(), 13, "one slice per segment");
        assert_eq!(slices, swatches, "{flavor:?} {mode:?}");
    }
}

// RC-CHART-6.4: a row per exact x, so x values a rounding step apart (0.3 and 0.1 + 0.2) keep each
// series' value in the table.
#[test]
fn rc_chart_6_4_close_x_values_keep_their_cells() {
    let mut harness = window(vec2(640.0, 420.0), |ui| {
        let _ = LineChart::new("close", "Close")
            .series(LineSeries::new("a", "A", [(0.3, 1.0)]))
            .series(LineSeries::new("b", "B", [(0.1 + 0.2, 2.0)]))
            .default_table_view(true)
            .show(ui);
    });
    harness.run();
    let _ = harness.get_by_role_and_label(Role::Cell, "1");
    let _ = harness.get_by_role_and_label(Role::Cell, "2");
}

/// The centres of the named values, in the order the tree lists them.
fn value_centres(harness: &Harness<'_>) -> Vec<egui::Pos2> {
    harness
        .get_all_by_role(Role::Image)
        .map(|node| node.rect().center())
        .collect()
}

// RC-CHART-3.3: values far below one (a step under 1e-20) still spread over the plot, on a line
// chart's value axis and a scatter chart's x axis.
#[test]
fn rc_chart_3_3_tiny_values_spread_over_the_plot() {
    let mut line = window(vec2(640.0, 420.0), |ui| {
        let _ = LineChart::new("tiny", "Tiny")
            .series(LineSeries::new("a", "A", [(0.0, 1e-25), (1.0, 5e-25)]))
            .show(ui);
    });
    line.run();
    let ys: Vec<f32> = value_centres(&line).iter().map(|at| at.y).collect();
    assert!(
        matches!(ys.as_slice(), [a, b] if (a - b).abs() > 10.0),
        "points at {ys:?}"
    );
    let mut scatter = window(vec2(640.0, 420.0), |ui| {
        let _ = ScatterChart::new("tiny", "Tiny")
            .series(ScatterSeries::new(
                "a",
                "A",
                [ScatterPoint::new(1e-25, 1.0), ScatterPoint::new(5e-25, 2.0)],
            ))
            .show(ui);
    });
    scatter.run();
    let xs: Vec<f32> = value_centres(&scatter).iter().map(|at| at.x).collect();
    assert!(
        matches!(xs.as_slice(), [a, b] if (a - b).abs() > 10.0),
        "points at {xs:?}"
    );
}

// RC-CHART-14.1: a logarithmic axis zoomed inside one decade labels linear ticks.
#[test]
fn rc_chart_14_1_a_log_axis_inside_a_decade_has_ticks() {
    let mut harness = window(vec2(640.0, 300.0), |ui| {
        let _ = EventChart::new("log", "Log")
            .events([
                ChartEvent::point("a", "A", 1.0),
                ChartEvent::point("b", "B", 1000.0),
            ])
            .x_scale(rusty_components::AxisScale::Log)
            .visible_range(31.0, 39.0)
            .show(ui);
    });
    harness.run();
    let numbers: Vec<String> = texts(&harness.output().shapes)
        .map(|text| text.galley.text().to_owned())
        .filter(|text| {
            text.parse::<f64>()
                .is_ok_and(|value| (31.0..=39.0).contains(&value))
        })
        .collect();
    assert!(numbers.len() >= 2, "tick labels {numbers:?}");
}

// RC-CHART-7.1: of equally largest segments the summary names the first.
#[test]
fn rc_chart_7_1_the_summary_names_the_first_largest() {
    let mut harness = window(vec2(640.0, 420.0), |ui| {
        let _ = DonutChart::new("tie", "Tie")
            .segment(DonutSegment::new("a", "Alpha", 50.0))
            .segment(DonutSegment::new("b", "Beta", 50.0))
            .show(ui);
    });
    harness.run();
    let figure = harness.get_by_role_and_label(Role::Figure, "Tie");
    assert_eq!(
        figure.accesskit_node().description().as_deref(),
        Some("Total 100, largest Alpha at 50%")
    );
}

// RC-CHART-5.1: a stack whose sum passes the largest number keeps its proportions: two equal
// values draw two equal bars.
#[test]
fn rc_chart_5_1_a_stack_past_the_largest_number_keeps_proportions() {
    let mut harness = window(vec2(640.0, 420.0), |ui| {
        let _ = BarChart::new("huge", "Huge")
            .categories(["Q1"])
            .series(BarSeries::new("a", "A", [1e308]))
            .series(BarSeries::new("b", "B", [1e308]))
            .layout(rusty_components::BarLayout::Stacked)
            .show(ui);
    });
    harness.run();
    let heights: Vec<f32> = harness
        .get_all_by_role(Role::Image)
        .map(|node| node.rect().height())
        .collect();
    assert!(
        matches!(heights.as_slice(), [a, b] if *a > 50.0 && (a - b).abs() < 1.0),
        "bars {heights:?}"
    );
}

// RC-CHART-12.2: a minimum above the maximum draws the line upside down, and a minimum above every
// value is such a reversed pair too, which holds them all at the top edge rather than the middle.
#[test]
fn rc_chart_12_2_a_reversed_range_draws_upside_down() {
    let mut harness = page_of(0_u8, |ui, case: &mut u8| {
        let line = match case {
            0 => Sparkline::new([0.0, 10.0]).min_value(10.0).max_value(0.0),
            _ => Sparkline::new([1.0, 3.0]).min_value(5.0),
        };
        let _ = ui.add(line.label("Trend"));
    });
    harness.run();
    let image = harness.rect_of(Role::Image, "Trend");
    let line = |harness: &Harness<'_, u8>| {
        marks(&harness.output().shapes)
            .lines
            .first()
            .map(|line| line.0.clone())
            .unwrap_or_default()
    };
    let points = line(&harness);
    assert!(
        matches!(points.as_slice(), [first, last]
            if (first.y - (image.top() + 3.0)).abs() < 0.5
                && (last.y - (image.bottom() - 3.0)).abs() < 0.5),
        "0 at the top and 10 at the bottom: {points:?} in {image:?}"
    );
    *harness.state_mut() = 1;
    harness.run();
    let points = line(&harness);
    assert!(
        points.len() == 2
            && points
                .iter()
                .all(|point| (point.y - (image.top() + 3.0)).abs() < 0.5),
        "values past the reversed pair sit at its edge: {points:?} in {image:?}"
    );
}

// RC-CHART-4.1: the ninth and later series cycle the eight category colors.
#[test]
fn rc_chart_4_1_later_series_cycle_the_colors() {
    let names = ["S1", "S2", "S3", "S4", "S5", "S6", "S7", "S8", "S9", "S10"];
    let series = names
        .iter()
        .zip(1..)
        .map(|(name, at)| level(name, &[f64::from(at), f64::from(at) + 1.0]))
        .collect();
    let harness = levels_chart(series, |chart| chart);
    let colors: Vec<egui::Color32> = marks(&harness.output().shapes)
        .lines
        .iter()
        .map(|line| line.2)
        .collect();
    let (first, rest) = colors.split_at(8.min(colors.len()));
    assert_eq!(
        rest,
        first.get(..2).unwrap_or_default(),
        "series 9 and 10 take 1 and 2"
    );
    let mut distinct = first.to_vec();
    distinct.dedup();
    assert_eq!(distinct.len(), 8, "the first eight differ: {first:?}");
}

// RC-CHART-5.4: a distribution counts the finite values in equal ranges, the highest in the last,
// each named by its middle; values that are all the same make one bar.
#[test]
fn a_distribution_counts_values_in_ranges() {
    let names = |values: Vec<f64>| {
        value_names(move |ui| {
            BarChart::new("weights", "Weights")
                .distribution("apples", "Apples", values.clone(), 4, |at| {
                    format!("{at} g")
                })
                .show(ui);
        })
    };
    let spread = vec![0.0, 1.0, 1.5, f64::NAN, 2.0, 8.0, f64::INFINITY, 7.0];
    assert_eq!(
        names(spread),
        [
            "Apples, 1 g: 3",
            "Apples, 3 g: 1",
            "Apples, 5 g: 0",
            "Apples, 7 g: 2"
        ]
    );
    assert_eq!(names(vec![5.0; 3]), ["Apples, 5 g: 3"]);
    assert_eq!(names(Vec::new()), Vec::<String>::new());
    assert_eq!(names(vec![f64::MIN, f64::MAX]).len(), 4);
}
