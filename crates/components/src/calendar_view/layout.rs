//! Pure layout for a calendar view: events read into days and minutes, bars packed into lanes
//! across a week, timed events placed within a day, agenda days, the changes a drag or a key
//! makes, and the texts the view shows (ui-components `calendar-layout.ts`, `calendar-days.ts`,
//! `calendar-event-change.ts`, `use-calendar-format.ts`).

use crate::Date;
use crate::common::flag;

use super::{CalendarEvent, CalendarTime, CalendarWhen};

/// Minutes in a day.
pub(crate) const DAY: i64 = 1440;
/// The step of a time-grid drag or key (`UIC-CALENDAR-VIEW-6.2`).
pub(crate) const STEP_MINUTES: i64 = 15;

/// An event read into days and minutes (`PlacedEvent`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Placed {
    /// Its index in the events given.
    pub index: usize,
    /// Given as days: it lasts whole days.
    pub all_day: bool,
    /// Lasts whole days or at least one day: drawn as a bar across the days it covers.
    pub span: bool,
    /// The first day it covers.
    pub start_day: Date,
    /// The last day it covers.
    pub end_day: Date,
    /// Its start and end, in minutes since 1970-01-01; an all-day event's are its days'.
    pub start: i64,
    pub end: i64,
}

/// Minutes since 1970-01-01 of a day and a time.
pub(crate) fn instant(time: CalendarTime) -> i64 {
    time.date.days() * DAY + i64::from(time.minute.min(1439))
}

/// The day and time of an instant.
pub(crate) fn time_of(instant: i64) -> CalendarTime {
    CalendarTime {
        date: Date::from_days(instant.div_euclid(DAY)),
        // A minute of the day, below 1440.
        minute: instant.rem_euclid(DAY) as u32,
    }
}

/// Reads an event: an end before its start is read as the start (`UIC-CALENDAR-VIEW-2.1`).
pub(crate) fn place(index: usize, event: &CalendarEvent) -> Placed {
    match event.when {
        CalendarWhen::AllDay { first, last } => {
            let last = last.max(first);
            Placed {
                index,
                all_day: true,
                span: true,
                start_day: first,
                end_day: last,
                start: first.days() * DAY,
                end: (last.days() + 1) * DAY,
            }
        }
        CalendarWhen::Timed { start, end } => {
            let start = instant(start);
            let end = instant(end).max(start);
            let start_day = Date::from_days(start.div_euclid(DAY));
            let end_day = Date::from_days((end - 1).max(start).div_euclid(DAY)).max(start_day);
            Placed {
                index,
                all_day: false,
                span: end - start >= DAY,
                start_day,
                end_day,
                start,
                end,
            }
        }
    }
}

/// Every event, read.
#[cfg(test)]
pub(crate) fn place_all(events: &[CalendarEvent]) -> Vec<Placed> {
    events
        .iter()
        .enumerate()
        .map(|(index, event)| place(index, event))
        .collect()
}

/// The events that touch a day any view of `focus` can show, placed, in the owner's order: the
/// weeks of its month hold its week, its day and its agenda month. Every later pass of a frame
/// then runs over the events of the period, not over the owner's whole list.
pub(crate) fn place_all_near(events: &[CalendarEvent], focus: Date, first_day: u32) -> Vec<Placed> {
    let from = week_start(focus.month_start(0), first_day);
    let to = week_start(focus.month_start(1).add_days(-1), first_day).add_days(6);
    events
        .iter()
        .enumerate()
        .map(|(index, event)| place(index, event))
        .filter(|placed| placed.start_day <= to && from <= placed.end_day)
        .collect()
}

/// The first day of the week holding `day`, weeks starting on `first_day` (0 for Sunday).
pub(crate) fn week_start(day: Date, first_day: u32) -> Date {
    let back = (i64::from(day.weekday()) - i64::from(first_day % 7)).rem_euclid(7);
    day.add_days(-back)
}

/// The seven days of the week holding `day`.
pub(crate) fn week_days(day: Date, first_day: u32) -> [Date; 7] {
    let mut next = week_start(day, first_day);
    [(); 7].map(|()| {
        let this = next;
        next = next.add_days(1);
        this
    })
}

/// The weeks showing part of the month holding `day`.
pub(crate) fn month_weeks(day: Date, first_day: u32) -> Vec<Vec<Date>> {
    let first = day.month_start(0);
    let next = day.month_start(1);
    let mut weeks = Vec::new();
    let mut start = week_start(first, first_day);
    while start < next {
        weeks.push((0..7).map(|offset| start.add_days(offset)).collect());
        start = start.add_days(7);
    }
    weeks
}

/// The day of `day` in the month `months` away, or that month's last day.
pub(crate) fn shift_months(day: Date, months: i64) -> Date {
    let month = day.month_start(months);
    let last = month.month_start(1).add_days(-1);
    let (_, _, number) = day.ymd();
    month.add_days(i64::from(number.min(last.ymd().2)) - 1)
}

/// Bars first, then by start day, longer bars first, then by start, then by title.
fn compare_events(first: &Placed, second: &Placed, events: &[CalendarEvent]) -> std::cmp::Ordering {
    second
        .span
        .cmp(&first.span)
        .then(first.start_day.cmp(&second.start_day))
        .then(second.end_day.cmp(&first.end_day))
        .then(first.start.cmp(&second.start))
        .then_with(|| compare_titles(title_of(events, first), title_of(events, second)))
}

/// Titles in reading order, ignoring case, as a collator for English does.
/// The title of a placed event, empty when it is not listed.
fn title_of<'e>(events: &'e [CalendarEvent], placed: &Placed) -> &'e str {
    events
        .get(placed.index)
        .map_or("", |event| event.title.as_str())
}

fn compare_titles(first: &str, second: &str) -> std::cmp::Ordering {
    first
        .to_lowercase()
        .cmp(&second.to_lowercase())
        .then(first.cmp(second))
}

/// A bar of an event in a week: the columns it covers and its lane (`WeekSegment`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Segment {
    pub placed: Placed,
    /// The first column it covers.
    pub column: usize,
    /// How many columns it covers.
    pub span: usize,
    pub lane: usize,
    /// Started before the run of days.
    pub before: bool,
    /// Goes on after the run of days.
    pub after: bool,
}

/// The columns of a run of days an event covers, and whether it goes on past either end.
fn week_span(placed: &Placed, days: &[Date]) -> (usize, usize, bool, bool) {
    let (Some(&first), Some(&last)) = (days.first(), days.last()) else {
        return (0, 0, false, false);
    };
    let before = placed.start_day < first;
    let after = placed.end_day > last;
    let column = if before {
        0
    } else {
        days.iter()
            .position(|day| *day == placed.start_day)
            .unwrap_or(0)
    };
    let end = if after {
        days.len() - 1
    } else {
        days.iter()
            .position(|day| *day == placed.end_day)
            .unwrap_or(days.len() - 1)
    };
    (column, end + 1 - column, before, after)
}

/// The events of a run of days as bars packed into lanes: each takes the first lane free across
/// its days. With `spans_only`, events within one day that are not all-day are left out (a week
/// view draws them on its time grid). Returns the segments and the number of lanes.
pub(crate) fn layout_week(
    days: &[Date],
    events: &[CalendarEvent],
    placed: &[Placed],
    spans_only: bool,
) -> (Vec<Segment>, usize) {
    let (Some(&first), Some(&last)) = (days.first(), days.last()) else {
        return (Vec::new(), 0);
    };
    let mut shown: Vec<&Placed> = placed
        .iter()
        .filter(|item| {
            (!spans_only || item.span) && item.start_day <= last && item.end_day >= first
        })
        .collect();
    shown.sort_by(|a, b| compare_events(a, b, events));
    let mut lanes: Vec<Vec<bool>> = Vec::new();
    let segments = shown
        .into_iter()
        .map(|item| {
            let (column, span, before, after) = week_span(item, days);
            let free = lanes
                .iter()
                .position(|lane| (column..column + span).all(|at| !flag(lane, at)));
            let lane = free.unwrap_or_else(|| {
                lanes.push(vec![false; days.len()]);
                lanes.len() - 1
            });
            for taken in lanes
                .get_mut(lane)
                .and_then(|lane| lane.get_mut(column..column + span))
                .unwrap_or_default()
            {
                *taken = true;
            }
            Segment {
                placed: *item,
                column,
                span,
                lane,
                before,
                after,
            }
        })
        .collect();
    (segments, lanes.len())
}

/// A bar for a preview, over the first lane, packed with nothing.
pub(crate) fn preview_segment(days: &[Date], placed: &Placed, spans_only: bool) -> Option<Segment> {
    let (&first, &last) = (days.first()?, days.last()?);
    if (spans_only && !placed.span) || placed.start_day > last || placed.end_day < first {
        return None;
    }
    let (column, span, before, after) = week_span(placed, days);
    Some(Segment {
        placed: *placed,
        column,
        span,
        lane: 0,
        before,
        after,
    })
}

/// The segments covering a column.
pub(crate) fn covering(segments: &[Segment], column: usize) -> impl Iterator<Item = &Segment> {
    segments
        .iter()
        .filter(move |segment| segment.column <= column && column < segment.column + segment.span)
}

/// How many lanes a week shows when each day shows at most `max_events` rows: all of them when
/// every day fits, else one fewer, leaving a row for the count of the hidden ones.
pub(crate) fn visible_lanes(segments: &[Segment], columns: usize, max_events: usize) -> usize {
    let most = max_events.max(1);
    let fits = (0..columns).all(|column| covering(segments, column).count() <= most);
    if fits { most } else { most - 1 }
}

/// A timed event within one day: its minutes on the day's ruler and its share of the width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Block {
    pub placed: Placed,
    /// Minutes from the day's start.
    pub top: f32,
    /// Minutes drawn.
    pub height: f32,
    /// Its start and width as shares of the day's width.
    pub left: f32,
    pub width: f32,
    /// Started on an earlier day.
    pub before: bool,
    /// Goes on into a later day.
    pub after: bool,
}

/// Clips a timed event to `day`, drawn at least `min_minutes` tall short of the day's end.
fn clip(day: Date, placed: &Placed, min_minutes: f32) -> Option<Block> {
    let from = day.days() * DAY;
    let to = from + DAY;
    let shown = !placed.span && placed.start < to && (placed.end > from || placed.start >= from);
    if !shown {
        return None;
    }
    let start = placed.start.max(from);
    let end = placed.end.min(to);
    // Minutes within a day, at most 1440.
    let top = (start - from) as f32;
    let length = (end - start) as f32;
    Some(Block {
        placed: *placed,
        top,
        height: length.max(min_minutes).min(1440.0 - top),
        left: 0.0,
        width: 1.0,
        before: placed.start < from,
        after: placed.end > to,
    })
}

/// The timed events of one day (those that are not bars), each clipped to the day, with
/// overlapping events side by side: each takes the first column free at its top, packed by what
/// is drawn, so a short event never covers the next.
pub(crate) fn layout_day(day: Date, placed: &[Placed], min_minutes: f32) -> Vec<Block> {
    let mut blocks: Vec<Block> = placed
        .iter()
        .filter_map(|item| clip(day, item, min_minutes))
        .collect();
    blocks.sort_by(|a, b| {
        a.top
            .total_cmp(&b.top)
            .then(b.height.total_cmp(&a.height))
            .then(a.placed.start.cmp(&b.placed.start))
            .then(b.placed.end.cmp(&a.placed.end))
    });
    let mut result = Vec::with_capacity(blocks.len());
    let mut cluster: Vec<(Block, usize)> = Vec::new();
    let mut column_ends: Vec<f32> = Vec::new();
    let mut cluster_end = f32::NEG_INFINITY;
    let flush =
        |cluster: &mut Vec<(Block, usize)>, column_ends: &mut Vec<f32>, result: &mut Vec<Block>| {
            // A handful of columns.
            let width = 1.0 / column_ends.len().max(1) as f32;
            for (block, column) in cluster.drain(..) {
                let left = column as f32 * width;
                result.push(Block {
                    left,
                    width,
                    ..block
                });
            }
            column_ends.clear();
        };
    for block in blocks {
        let bottom = block.top + block.height;
        if block.top >= cluster_end {
            flush(&mut cluster, &mut column_ends, &mut result);
        }
        let column = if let Some(free) = column_ends.iter().position(|end| *end <= block.top) {
            if let Some(end) = column_ends.get_mut(free) {
                *end = bottom;
            }
            free
        } else {
            column_ends.push(bottom);
            column_ends.len() - 1
        };
        cluster.push((block, column));
        cluster_end = cluster_end.max(bottom);
    }
    flush(&mut cluster, &mut column_ends, &mut result);
    result
}

/// A preview block for one day: the day's whole width, packed with nothing.
pub(crate) fn preview_block(day: Date, placed: &Placed, min_minutes: f32) -> Option<Block> {
    clip(day, placed, min_minutes)
}

/// The events covering `day`, all-day ones first, then by start, the shorter first, then by
/// title: an agenda day's or a crowded day's list.
pub(crate) fn day_events(day: Date, events: &[CalendarEvent], placed: &[Placed]) -> Vec<Placed> {
    let mut listed: Vec<Placed> = placed
        .iter()
        .filter(|item| item.start_day <= day && day <= item.end_day)
        .copied()
        .collect();
    listed.sort_by(|a, b| {
        b.all_day
            .cmp(&a.all_day)
            .then(a.start.cmp(&b.start))
            .then(a.end.cmp(&b.end))
            .then_with(|| compare_titles(title_of(events, a), title_of(events, b)))
    });
    listed
}

/// What part of an event a drag or a key changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Part {
    /// The whole event.
    Body,
    /// Its start.
    Start,
    /// Its end.
    End,
}

/// The event moved by `days` and `minutes`, or one end of it, never past the other: an all-day
/// event keeps at least its one day, a timed one 15 minutes. A shift of nothing keeps the event as it
/// is, however short (`UIC-CALENDAR-VIEW-6.2`).
pub(crate) fn shifted(event: &CalendarEvent, part: Part, days: i64, minutes: i64) -> CalendarWhen {
    if days == 0 && minutes == 0 {
        return event.when;
    }
    match event.when {
        CalendarWhen::AllDay { first, last } => {
            let last = last.max(first);
            match part {
                Part::Body => CalendarWhen::AllDay {
                    first: first.add_days(days),
                    last: last.add_days(days),
                },
                Part::Start => CalendarWhen::AllDay {
                    first: first.add_days(days).min(last),
                    last,
                },
                Part::End => CalendarWhen::AllDay {
                    first,
                    last: last.add_days(days).max(first),
                },
            }
        }
        CalendarWhen::Timed { start, end } => {
            let start = instant(start);
            let end = instant(end).max(start);
            let delta = days * DAY + minutes;
            let (start, end) = match part {
                Part::Body => (start + delta, end + delta),
                Part::Start => ((start + delta).min(end - STEP_MINUTES), end),
                Part::End => (start, (end + delta).max(start + STEP_MINUTES)),
            };
            CalendarWhen::Timed {
                start: time_of(start),
                end: time_of(end),
            }
        }
    }
}

/// `9 AM`: an hour of the time grid.
pub(crate) fn format_hour(hour: u32) -> String {
    let (shown, period) = twelve(hour);
    format!("{shown} {period}")
}

fn twelve(hour: u32) -> (u32, &'static str) {
    let period = if hour < 12 { "AM" } else { "PM" };
    let shown = match hour % 12 {
        0 => 12,
        other => other,
    };
    (shown, period)
}

/// `10:00 AM`: a time of day.
pub(crate) fn format_time(minute: u32) -> String {
    let (shown, period) = twelve(minute / 60 % 24);
    format!("{shown}:{:02} {period}", minute % 60)
}

/// `March 2`.
fn long_month_day(day: Date) -> String {
    let (_, month, number) = day.ymd();
    format!("{} {number}", crate::date::month_name(month))
}

/// When an event happens: `March 2`, `March 2 – 4`, `March 30 – April 2`, `9:00 – 10:30 AM`,
/// `11:00 AM – 1:00 PM` or `Mar 2, 9:00 AM – Mar 3, 10:00 AM` (`formatWhen`).
pub(crate) fn format_when(placed: &Placed) -> String {
    if placed.all_day {
        let (first, last) = (placed.start_day, placed.end_day);
        if first == last {
            return long_month_day(first);
        }
        let (first_year, first_month, _) = first.ymd();
        let (last_year, last_month, last_number) = last.ymd();
        if first_year != last_year {
            return format!(
                "{}, {first_year} – {}, {last_year}",
                long_month_day(first),
                long_month_day(last)
            );
        }
        if first_month == last_month {
            return format!("{} – {last_number}", long_month_day(first));
        }
        return format!("{} – {}", long_month_day(first), long_month_day(last));
    }
    let start = time_of(placed.start);
    let end = time_of(placed.end);
    if placed.start_day == placed.end_day && end.date == start.date || placed.start == placed.end {
        let (start_hour, start_period) = twelve(start.minute / 60);
        let (end_hour, end_period) = twelve(end.minute / 60);
        if start.minute == end.minute {
            return format_time(start.minute);
        }
        if start_period == end_period {
            return format!(
                "{start_hour}:{:02} – {end_hour}:{:02} {end_period}",
                start.minute % 60,
                end.minute % 60
            );
        }
        return format!(
            "{} – {}",
            format_time(start.minute),
            format_time(end.minute)
        );
    }
    if placed.start_day == placed.end_day && start.minute != end.minute {
        // Ends at midnight: the end reads as the next day's start. A whole day, midnight to
        // midnight, names both days below.
        return format!(
            "{} – {}",
            format_time(start.minute),
            format_time(end.minute)
        );
    }
    format!(
        "{}, {} – {}, {}",
        start.date.month_day(),
        format_time(start.minute),
        end.date.month_day(),
        format_time(end.minute)
    )
}

/// `Mar 1 – 7, 2026`, `Feb 22 – Mar 7, 2026` or `Dec 28, 2025 – Jan 3, 2026`: a week.
pub(crate) fn format_week(first: Date, last: Date) -> String {
    let (first_year, first_month, _) = first.ymd();
    let (last_year, last_month, last_number) = last.ymd();
    if first_year != last_year {
        return format!("{} – {}", first.medium(), last.medium());
    }
    if first_month == last_month {
        return format!("{} – {last_number}, {last_year}", first.month_day());
    }
    format!("{} – {}, {last_year}", first.month_day(), last.month_day())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CalendarEvent;

    fn day(text: &str) -> Date {
        Date::parse(text).expect("a date")
    }

    fn at(text: &str, hour: u32, minute: u32) -> CalendarTime {
        CalendarTime::new(day(text), hour, minute)
    }

    #[test]
    fn month_weeks_cover_the_month_from_the_first_weekday() {
        // RC-CALENDAR-VIEW-1.1: March 2026 starts on a Sunday and needs five weeks.
        let weeks = month_weeks(day("2026-03-11"), 0);
        assert_eq!(weeks.len(), 5);
        assert_eq!(weeks[0][0], day("2026-03-01"));
        assert_eq!(weeks[4][6], day("2026-04-04"));
        let monday = month_weeks(day("2026-03-11"), 1);
        assert_eq!(monday[0][0], day("2026-02-23"));
        assert_eq!(monday.len(), 6);
    }

    #[test]
    fn only_events_near_the_focused_period_are_placed() {
        // RC-CALENDAR-VIEW-1.1, 2.1: the month grid of March 2026 (weeks from Sunday) shows
        // 2026-03-01 to 2026-04-04; an event that touches it is kept with its owner index.
        let events = vec![
            CalendarEvent::all_day("a", "Before", day("2026-02-10"), day("2026-02-12")),
            CalendarEvent::all_day("b", "Into", day("2026-02-27"), day("2026-03-01")),
            CalendarEvent::all_day("c", "Inside", day("2026-03-11"), day("2026-03-11")),
            CalendarEvent::all_day("d", "Spill", day("2026-04-04"), day("2026-04-08")),
            CalendarEvent::all_day("e", "After", day("2026-04-05"), day("2026-04-06")),
        ];
        let near: Vec<usize> = place_all_near(&events, day("2026-03-11"), 0)
            .iter()
            .map(|placed| placed.index)
            .collect();
        assert_eq!(near, vec![1, 2, 3]);
    }

    #[test]
    fn bars_pack_into_the_first_free_lane() {
        // RC-CALENDAR-VIEW-2.3: longer bars first, then later ones fill the gaps.
        let events = vec![
            CalendarEvent::all_day("a", "Short", day("2026-03-03"), day("2026-03-03")),
            CalendarEvent::all_day("b", "Long", day("2026-03-02"), day("2026-03-05")),
            CalendarEvent::all_day("c", "Late", day("2026-03-06"), day("2026-03-10")),
            CalendarEvent::timed("d", "Call", at("2026-03-02", 9, 0), at("2026-03-02", 10, 0)),
        ];
        let placed = place_all(&events);
        let days = week_days(day("2026-03-04"), 0);
        let (segments, lanes) = layout_week(&days, &events, &placed, false);
        let lane_of = |id: &str| {
            segments
                .iter()
                .find(|segment| events[segment.placed.index].id == id)
                .map(|segment| (segment.lane, segment.column, segment.span, segment.after))
        };
        assert_eq!(lanes, 2);
        assert_eq!(lane_of("b"), Some((0, 1, 4, false)));
        assert_eq!(lane_of("a"), Some((1, 2, 1, false)));
        assert_eq!(lane_of("c"), Some((0, 5, 2, true)));
        assert_eq!(lane_of("d"), Some((1, 1, 1, false)));
        let (spans, _) = layout_week(&days, &events, &placed, true);
        assert_eq!(spans.len(), 3);
        // RC-CALENDAR-VIEW-2.4: three rows fit; four would hide one.
        assert_eq!(visible_lanes(&segments, 7, 3), 3);
        assert_eq!(visible_lanes(&segments, 7, 1), 0);
    }

    #[test]
    fn overlapping_timed_events_share_the_width() {
        // RC-CALENDAR-VIEW-2.5
        let events = vec![
            CalendarEvent::timed("a", "A", at("2026-03-02", 9, 0), at("2026-03-02", 11, 0)),
            CalendarEvent::timed("b", "B", at("2026-03-02", 10, 0), at("2026-03-02", 10, 5)),
            CalendarEvent::timed("c", "C", at("2026-03-02", 11, 0), at("2026-03-02", 12, 0)),
            CalendarEvent::timed("d", "D", at("2026-03-01", 23, 0), at("2026-03-02", 1, 0)),
        ];
        let placed = place_all(&events);
        let blocks = layout_day(day("2026-03-02"), &placed, 30.0);
        let find = |index: usize| {
            blocks
                .iter()
                .find(|block| block.placed.index == index)
                .copied()
                .expect("drawn")
        };
        assert_eq!((find(0).left, find(0).width), (0.0, 0.5));
        assert_eq!((find(1).left, find(1).height), (0.5, 30.0));
        assert_eq!((find(2).left, find(2).width), (0.0, 1.0));
        assert_eq!(
            (find(3).top, find(3).height, find(3).before),
            (0.0, 60.0, true)
        );
    }

    #[test]
    fn shifts_keep_the_other_end() {
        // RC-CALENDAR-VIEW-6.2
        let event = CalendarEvent::timed("a", "A", at("2026-03-02", 9, 0), at("2026-03-02", 10, 0));
        assert_eq!(
            shifted(&event, Part::Body, 1, 30),
            CalendarWhen::Timed {
                start: at("2026-03-03", 9, 30),
                end: at("2026-03-03", 10, 30)
            }
        );
        assert_eq!(
            shifted(&event, Part::End, 0, -120),
            CalendarWhen::Timed {
                start: at("2026-03-02", 9, 0),
                end: at("2026-03-02", 9, 15)
            }
        );
        let bar = CalendarEvent::all_day("b", "B", day("2026-03-02"), day("2026-03-04"));
        assert_eq!(
            shifted(&bar, Part::Start, 5, 0),
            CalendarWhen::AllDay {
                first: day("2026-03-04"),
                last: day("2026-03-04")
            }
        );
    }

    #[test]
    fn texts_read_as_english_writes_them() {
        // RC-CALENDAR-VIEW-1.3, 2.2
        assert_eq!(
            format_week(day("2026-03-01"), day("2026-03-07")),
            "Mar 1 – 7, 2026"
        );
        assert_eq!(
            format_week(day("2026-02-22"), day("2026-03-07")),
            "Feb 22 – Mar 7, 2026"
        );
        assert_eq!(
            format_week(day("2025-12-28"), day("2026-01-03")),
            "Dec 28, 2025 – Jan 3, 2026"
        );
        let events = vec![
            CalendarEvent::all_day("a", "A", day("2026-03-30"), day("2026-04-02")),
            CalendarEvent::timed("b", "B", at("2026-03-02", 9, 0), at("2026-03-02", 10, 30)),
            CalendarEvent::timed("c", "C", at("2026-03-02", 11, 0), at("2026-03-02", 13, 0)),
            CalendarEvent::timed("d", "D", at("2026-03-02", 9, 0), at("2026-03-03", 10, 0)),
            CalendarEvent::timed("e", "E", at("2026-03-02", 0, 0), at("2026-03-03", 0, 0)),
            CalendarEvent::timed("f", "F", at("2026-03-02", 22, 0), at("2026-03-03", 0, 0)),
        ];
        let placed = place_all(&events);
        assert_eq!(format_when(&placed[4]), "Mar 2, 12:00 AM – Mar 3, 12:00 AM");
        assert_eq!(format_when(&placed[5]), "10:00 PM – 12:00 AM");
        assert_eq!(format_when(&placed[0]), "March 30 – April 2");
        assert_eq!(format_when(&placed[1]), "9:00 – 10:30 AM");
        assert_eq!(format_when(&placed[2]), "11:00 AM – 1:00 PM");
        assert_eq!(format_when(&placed[3]), "Mar 2, 9:00 AM – Mar 3, 10:00 AM");
        assert_eq!(format_hour(0), "12 AM");
        assert_eq!(format_hour(13), "1 PM");
    }
}
