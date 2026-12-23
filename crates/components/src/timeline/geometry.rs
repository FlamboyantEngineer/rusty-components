//! The timeline's time scale: units, range, scale cells, placements and connector paths, free of
//! any drawing (RC-TIMELINE-1.2, 1.3, 1.5 to 1.7).

use egui::{Pos2, pos2};

use crate::Date;

/// The zoom level of a [`super::Timeline`] (`scale`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TimelineScale {
    /// Days, 32 pixels each.
    Day,
    /// Weeks, 16 pixels a day: the default.
    #[default]
    Week,
    /// Months, 4 pixels a day.
    Month,
    /// Quarters, 1.5 pixels a day.
    Quarter,
}

impl TimelineScale {
    /// Every scale, finest first.
    pub const ALL: [Self; 4] = [Self::Day, Self::Week, Self::Month, Self::Quarter];

    /// Pixels per day.
    pub fn pixels_per_day(self) -> f32 {
        match self {
            Self::Day => 32.0,
            Self::Week => 16.0,
            Self::Month => 4.0,
            Self::Quarter => 1.5,
        }
    }

    /// The days of a unit, a month's and a quarter's about.
    fn unit_days(self) -> i64 {
        match self {
            Self::Day => 1,
            Self::Week => 7,
            Self::Month => 30,
            Self::Quarter => 91,
        }
    }

    /// The scale's name, as labs print it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Day => "Day",
            Self::Week => "Week",
            Self::Month => "Month",
            Self::Quarter => "Quarter",
        }
    }
}

/// The last day of the month holding `date`.
fn month_end(date: Date) -> Date {
    date.month_start(1).add_days(-1)
}

/// `date` moved by `months` months, its day held to the end of a shorter month.
pub(crate) fn add_months(date: Date, months: i64) -> Date {
    let (_, _, day) = date.ymd();
    let start = date.month_start(months);
    let last = month_end(start).ymd().2;
    start.add_days(i64::from(day.min(last)) - 1)
}

/// The first day of the unit of `scale` holding `date`; weeks start on `first_day` (0 Sunday).
pub(crate) fn unit_start(date: Date, scale: TimelineScale, first_day: u32) -> Date {
    match scale {
        TimelineScale::Day => date,
        TimelineScale::Week => {
            let back = (i64::from(date.weekday()) - i64::from(first_day)).rem_euclid(7);
            date.add_days(-back)
        }
        TimelineScale::Month => date.month_start(0),
        TimelineScale::Quarter => {
            let month = i64::from(date.ymd().1);
            date.month_start(-((month - 1) % 3))
        }
    }
}

/// The first day of the unit after the one starting at `start`.
pub(crate) fn next_unit(start: Date, scale: TimelineScale) -> Date {
    match scale {
        TimelineScale::Day => start.add_days(1),
        TimelineScale::Week => start.add_days(7),
        TimelineScale::Month => start.month_start(1),
        TimelineScale::Quarter => start.month_start(3),
    }
}

/// `date` moved by `count` units of `scale`: days, weeks, months or quarters (RC-TIMELINE-2.2).
pub(crate) fn step(date: Date, scale: TimelineScale, count: i64) -> Date {
    match scale {
        TimelineScale::Day => date.add_days(count),
        TimelineScale::Week => date.add_days(7 * count),
        TimelineScale::Month => add_months(date, count),
        TimelineScale::Quarter => add_months(date, 3 * count),
    }
}

/// The first and last day the chart supports (`planningDateRange`): a year inside each end of the
/// four-digit years, so every unit around a supported day is a real date (RC-TIMELINE-1.2).
#[expect(clippy::expect_used, reason = "both ends are constant, real dates")]
pub(crate) fn supported_days() -> (Date, Date) {
    let day = |year, month, day| Date::new(year, month, day).expect("a real day");
    (day(2, 1, 1), day(9998, 12, 31))
}

/// Whether both days lie in the supported range.
pub(crate) fn supports((start, end): (Date, Date)) -> bool {
    let (first, last) = supported_days();
    first <= start && start <= last && first <= end && end <= last
}

/// The most units of the scale an axis taken from the items spans.
const MOST_UNITS: i64 = 2_000;

/// The items' first to last day. Where they start more than [`MOST_UNITS`] apart it is the
/// stretch of that length in which the most items start, to their last day or the stretch's: one
/// placeholder date would make the axis centuries long (RC-TIMELINE-1.2).
fn item_days(days: &[(Date, Date)], scale: TimelineScale) -> Option<(Date, Date)> {
    let longest = MOST_UNITS * scale.unit_days();
    let starts = days.iter().map(|(start, _)| *start).collect();
    let (first, last) = crate::date::densest_span(starts, longest)?;
    let end = days
        .iter()
        .filter(|(start, _)| (first..=last).contains(start))
        .map(|(_, end)| *end)
        .fold(last, Date::max);
    Some((first, end.min(first.add_days(longest))))
}

/// The days the chart shows, both included: `explicit` (readable, as the caller checked), else the items'
/// first to last day (`fallback` without items) widened to whole units and one more unit on each
/// side (RC-TIMELINE-1.2).
pub(crate) fn chart_range(
    explicit: Option<(Date, Date)>,
    days: impl IntoIterator<Item = (Date, Date)>,
    fallback: Date,
    scale: TimelineScale,
    first_day: u32,
) -> (Date, Date) {
    if let Some(range) = explicit {
        return range;
    }
    let days: Vec<(Date, Date)> = days.into_iter().collect();
    let (low, high) = item_days(&days, scale).unwrap_or((fallback, fallback));
    let first = unit_start(
        unit_start(low, scale, first_day).add_days(-1),
        scale,
        first_day,
    );
    let after = next_unit(next_unit(unit_start(high, scale, first_day), scale), scale);
    (first, after.add_days(-1))
}

/// Which row of the header a cell is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tier {
    /// The upper row: months, or years.
    Major,
    /// The lower row: days, weeks, months or quarters.
    Minor,
}

/// One unit of a header row, as placed on the axis.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ScaleCell {
    pub start: Date,
    /// The cell's offset from the axis's start, in pixels.
    pub x: f32,
    pub width: f32,
}

/// The label of a `tier` unit starting at `start` (RC-TIMELINE-1.3), built only for the cells
/// that show.
pub(crate) fn scale_label(start: Date, scale: TimelineScale, tier: Tier) -> String {
    let (year, month, day) = start.ymd();
    match (tier, scale) {
        (Tier::Major, TimelineScale::Day | TimelineScale::Week) => start.month_year(),
        (Tier::Major, _) => year.to_string(),
        (Tier::Minor, TimelineScale::Day) => day.to_string(),
        (Tier::Minor, TimelineScale::Week) => start.month_day(),
        (Tier::Minor, TimelineScale::Month) => start.month_name().to_owned(),
        (Tier::Minor, TimelineScale::Quarter) => {
            crate::strings::timeline_quarter((month - 1) / 3 + 1)
        }
    }
}

/// The days of the axis from `first` to `last` that `width` pixels show from `offset` pixels on,
/// both included.
pub(crate) fn days_in_view(
    (first, last): (Date, Date),
    scale: TimelineScale,
    offset: f32,
    width: f32,
) -> (Date, Date) {
    let day_at = |x: f32| {
        let days = (x / scale.pixels_per_day()).floor() as i64;
        first.add_days(days).clamp(first, last)
    };
    (day_at(offset), day_at(offset + width))
}

/// The units of `tier` over the days `first` to `last` that hold a day of `view`, so the work
/// follows what shows and not the axis (RC-TIMELINE-1.3).
pub(crate) fn scale_cells(
    (first, last): (Date, Date),
    view: (Date, Date),
    scale: TimelineScale,
    first_day: u32,
    tier: Tier,
) -> Vec<ScaleCell> {
    let pixels = scale.pixels_per_day();
    let unit_of = |date: Date| -> (Date, Date) {
        match (tier, scale) {
            (Tier::Major, TimelineScale::Day | TimelineScale::Week) => {
                (date.month_start(0), date.month_start(1))
            }
            (Tier::Major, _) => {
                let (year, _, _) = date.ymd();
                let start = Date::new(year, 1, 1).unwrap_or(date);
                (start, start.month_start(12))
            }
            (Tier::Minor, _) => {
                let start = unit_start(date, scale, first_day);
                (start, next_unit(start, scale))
            }
        }
    };
    let mut cells = Vec::new();
    let mut at = unit_of(view.0.max(first)).0.max(first);
    while at <= last.min(view.1) {
        let (start, next) = unit_of(at);
        let end = next.min(last.add_days(1));
        let (x, width) = (
            (at.days() - first.days()) as f32 * pixels,
            (end.days() - at.days()) as f32 * pixels,
        );
        cells.push(ScaleCell { start, x, width });
        if next <= at {
            break;
        }
        at = next;
    }
    cells
}

/// Where an item sits on the axis, in pixels from its start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Placement {
    /// A bar from `left`, `width` wide.
    Bar { left: f32, width: f32 },
    /// A milestone centred at `center`.
    Milestone { center: f32 },
}

/// The pixel offset of the start of `date`.
pub(crate) fn offset(first: Date, date: Date, scale: TimelineScale) -> f32 {
    let days = (date.days() - first.days()) as f32;
    days * scale.pixels_per_day()
}

/// A bar from the start of `start` to the end of `end`, or a milestone in the middle of `start`
/// (RC-TIMELINE-1.5, 1.6).
pub(crate) fn place(
    first: Date,
    start: Date,
    end: Option<Date>,
    scale: TimelineScale,
) -> Placement {
    let pixels = scale.pixels_per_day();
    match end {
        None => Placement::Milestone {
            center: offset(first, start, scale) + pixels / 2.0,
        },
        Some(end) => {
            let left = offset(first, start, scale);
            Placement::Bar {
                left,
                width: offset(first, end.add_days(1), scale) - left,
            }
        }
    }
}

/// How far a connector runs out of its item before it turns (RC-TIMELINE-1.7).
const RUN: f32 = 8.0;

/// A finish-to-start connector from `from` (the end of the earlier item, at its row's middle) to
/// `to` (the start of the later one): out and along, or, when the later item starts less than 16
/// pixels after, back along the boundary of its row (`boundary_y`) (RC-TIMELINE-1.7).
pub(crate) fn connector(from: Pos2, to: Pos2, boundary_y: f32) -> Vec<Pos2> {
    let out = from.x + RUN;
    if to.x - from.x >= 2.0 * RUN {
        vec![from, pos2(out, from.y), pos2(out, to.y), to]
    } else {
        let back = to.x - RUN;
        vec![
            from,
            pos2(out, from.y),
            pos2(out, boundary_y),
            pos2(back, boundary_y),
            pos2(back, to.y),
            to,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> Date {
        Date::parse(text).expect("a date")
    }

    #[test]
    fn units_start_on_the_first_day_of_the_week_month_and_quarter() {
        // RC-TIMELINE-1.3: 2026-03-05 is a Thursday.
        let date = day("2026-03-05");
        assert_eq!(unit_start(date, TimelineScale::Week, 0), day("2026-03-01"));
        assert_eq!(unit_start(date, TimelineScale::Week, 1), day("2026-03-02"));
        assert_eq!(unit_start(date, TimelineScale::Month, 0), day("2026-03-01"));
        assert_eq!(
            unit_start(date, TimelineScale::Quarter, 0),
            day("2026-01-01")
        );
        assert_eq!(
            next_unit(day("2026-01-01"), TimelineScale::Quarter),
            day("2026-04-01")
        );
    }

    #[test]
    fn the_range_widens_the_items_to_whole_units_and_one_more_each_side() {
        // RC-TIMELINE-1.2
        let items = [
            (day("2026-03-10"), day("2026-03-20")),
            (day("2026-02-20"), day("2026-02-25")),
        ];
        let (first, last) = chart_range(None, items, day("2026-01-01"), TimelineScale::Month, 0);
        assert_eq!((first, last), (day("2026-01-01"), day("2026-04-30")));
        let explicit = Some((day("2026-01-05"), day("2026-01-09")));
        assert_eq!(
            chart_range(explicit, items, day("2026-01-01"), TimelineScale::Month, 0),
            (day("2026-01-05"), day("2026-01-09"))
        );
    }

    #[test]
    fn header_cells_cover_the_range_with_cut_ends() {
        // RC-TIMELINE-1.3
        let cells = scale_cells(
            (day("2026-03-30"), day("2026-04-12")),
            (day("2026-03-30"), day("2026-04-12")),
            TimelineScale::Week,
            1,
            Tier::Minor,
        );
        let labels: Vec<String> = cells
            .iter()
            .map(|cell| scale_label(cell.start, TimelineScale::Week, Tier::Minor))
            .collect();
        assert_eq!(labels, vec!["Mar 30", "Apr 6"]);
        assert!((cells[1].x - 7.0 * 16.0).abs() < 1e-3);
        let months = scale_cells(
            (day("2026-03-30"), day("2026-04-12")),
            (day("2026-03-30"), day("2026-04-12")),
            TimelineScale::Week,
            1,
            Tier::Major,
        );
        assert_eq!(
            scale_label(months[0].start, TimelineScale::Week, Tier::Major),
            "Mar 2026"
        );
        assert!((months[0].width - 2.0 * 16.0).abs() < 1e-3);
        let quarters = scale_cells(
            (day("2026-01-01"), day("2026-06-30")),
            (day("2026-01-01"), day("2026-06-30")),
            TimelineScale::Quarter,
            0,
            Tier::Minor,
        );
        assert_eq!(
            scale_label(quarters[1].start, TimelineScale::Quarter, Tier::Minor),
            "Q2"
        );
    }

    #[test]
    fn header_cells_cover_only_the_days_in_view() {
        // RC-TIMELINE-1.3
        let axis = supported_days();
        let view = days_in_view(axis, TimelineScale::Day, 40.0 * 32.0, 95.0);
        assert_eq!(view, (day("0002-02-10"), day("0002-02-12")));
        let cells = |tier| scale_cells(axis, view, TimelineScale::Day, 0, tier);
        assert_eq!(cells(Tier::Minor).len(), 3);
        assert!((cells(Tier::Minor)[0].x - 40.0 * 32.0).abs() < 1e-3);
        let months = cells(Tier::Major);
        assert_eq!(months.len(), 1);
        assert_eq!(months[0].start, day("0002-02-01"));
        // The end of the axis is whole and the largest dates end the walk.
        let end = (axis.1, axis.1);
        assert_eq!(
            scale_cells(axis, end, TimelineScale::Quarter, 0, Tier::Major).len(),
            1
        );
        let largest = Date::from_days(i64::MAX);
        let past = (largest, largest);
        assert_eq!(
            scale_cells(past, past, TimelineScale::Day, 0, Tier::Minor).len(),
            1
        );
    }

    #[test]
    fn bars_span_whole_days_and_milestones_mark_the_middle() {
        // RC-TIMELINE-1.5, 1.6
        let first = day("2026-03-01");
        assert_eq!(
            place(
                first,
                day("2026-03-02"),
                Some(day("2026-03-03")),
                TimelineScale::Day
            ),
            Placement::Bar {
                left: 32.0,
                width: 64.0
            }
        );
        assert_eq!(
            place(first, day("2026-03-02"), None, TimelineScale::Day),
            Placement::Milestone { center: 48.0 }
        );
    }

    #[test]
    fn months_keep_their_day_or_the_last_one() {
        // RC-TIMELINE-2.2
        assert_eq!(add_months(day("2026-01-31"), 1), day("2026-02-28"));
        assert_eq!(
            step(day("2026-01-15"), TimelineScale::Quarter, 1),
            day("2026-04-15")
        );
    }

    #[test]
    fn close_items_step_back_along_the_row_boundary() {
        // RC-TIMELINE-1.7
        assert_eq!(connector(pos2(0.0, 10.0), pos2(40.0, 50.0), 36.0).len(), 4);
        let path = connector(pos2(0.0, 10.0), pos2(4.0, 50.0), 36.0);
        assert_eq!(path.len(), 6);
        assert_eq!(path[3], pos2(-4.0, 36.0));
    }
}
