//! The segments of a date time field: the parts of a value the reader types into or steps, as
//! English writes them (`3/5/2026, 9:05 PM`), and the drafts they hold (RC-DATE-TIME-FIELD-1.1,
//! RC-DATE-TIME-FIELD-5).

use super::value::{DateTimeMode, Granularity, HourCycle, Moment, Time};
use crate::{Date, date::days_in_month};

/// One editable part of a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    Month,
    Day,
    Year,
    Hour,
    Minute,
    Second,
    Period,
}

impl Kind {
    const ALL: [Self; 7] = [
        Self::Month,
        Self::Day,
        Self::Year,
        Self::Hour,
        Self::Minute,
        Self::Second,
        Self::Period,
    ];

    fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|kind| *kind == self)
            .unwrap_or_default()
    }

    /// The segment's name, before the field's label.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Month => "Month",
            Self::Day => "Day",
            Self::Year => "Year",
            Self::Hour => "Hour",
            Self::Minute => "Minute",
            Self::Second => "Second",
            Self::Period => "AM/PM",
        }
    }

    pub(crate) fn is_time(self) -> bool {
        matches!(
            self,
            Self::Hour | Self::Minute | Self::Second | Self::Period
        )
    }

    fn range(self, cycle: HourCycle) -> (u32, u32) {
        match self {
            Self::Month => (1, 12),
            Self::Day => (1, 31),
            Self::Year => (1, 9999),
            Self::Hour if cycle == HourCycle::H12 => (1, 12),
            Self::Hour => (0, 23),
            Self::Minute | Self::Second => (0, 59),
            Self::Period => (0, 1),
        }
    }

    fn digits(self) -> usize {
        if self == Self::Year { 4 } else { 2 }
    }
}

/// A piece of a value's row: a segment or the literal text between segments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Piece {
    Segment(Kind),
    Literal(&'static str),
}

/// The pieces of one value of `mode`.
pub(crate) fn pieces(mode: DateTimeMode, granularity: Granularity, cycle: HourCycle) -> Vec<Piece> {
    let mut out = Vec::new();
    if mode.has_date() {
        out.extend([
            Piece::Segment(Kind::Month),
            Piece::Literal("/"),
            Piece::Segment(Kind::Day),
            Piece::Literal("/"),
            Piece::Segment(Kind::Year),
        ]);
    }
    if mode.has_time() {
        if mode.has_date() {
            out.push(Piece::Literal(", "));
        }
        out.push(Piece::Segment(Kind::Hour));
        if granularity >= Granularity::Minute {
            out.extend([Piece::Literal(":"), Piece::Segment(Kind::Minute)]);
        }
        if granularity == Granularity::Second {
            out.extend([Piece::Literal(":"), Piece::Segment(Kind::Second)]);
        }
        if cycle == HourCycle::H12 {
            out.extend([Piece::Literal("\u{a0}"), Piece::Segment(Kind::Period)]);
        }
    }
    out
}

/// The segments of `pieces`.
pub(crate) fn kinds(pieces: &[Piece]) -> Vec<Kind> {
    pieces
        .iter()
        .filter_map(|piece| match piece {
            Piece::Segment(kind) => Some(*kind),
            Piece::Literal(_) => None,
        })
        .collect()
}

/// The segments of one value as typed so far.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Part {
    values: [Option<u32>; 7],
}

/// Whether a part holds nothing, everything, or some of its segments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fill {
    Empty,
    Complete(Moment),
    Partial,
}

impl Part {
    /// The segments of `moment`.
    pub(crate) fn of(moment: Moment, cycle: HourCycle) -> Self {
        let mut part = Self::default();
        if let Some(date) = moment.date {
            let (year, month, day) = date.ymd();
            part.set(Kind::Year, u32::try_from(year).ok());
            part.set(Kind::Month, Some(month));
            part.set(Kind::Day, Some(day));
        }
        if let Some(time) = moment.time {
            part.set_time(time, cycle);
        }
        part
    }

    pub(crate) fn get(&self, kind: Kind) -> Option<u32> {
        self.values.get(kind.index()).copied().flatten()
    }

    pub(crate) fn set(&mut self, kind: Kind, value: Option<u32>) {
        if let Some(slot) = self.values.get_mut(kind.index()) {
            *slot = value;
        }
    }

    /// Writes `time` into the time segments.
    pub(crate) fn set_time(&mut self, time: Time, cycle: HourCycle) {
        match cycle {
            HourCycle::H12 => {
                let hour = time.hour % 12;
                self.set(Kind::Hour, Some(if hour == 0 { 12 } else { hour }));
                self.set(Kind::Period, Some(u32::from(time.hour >= 12)));
            }
            HourCycle::H24 => self.set(Kind::Hour, Some(time.hour)),
        }
        self.set(Kind::Minute, Some(time.minute));
        self.set(Kind::Second, Some(time.second));
    }

    /// Writes `date` into the date segments.
    pub(crate) fn set_date(&mut self, date: Date) {
        let (year, month, day) = date.ymd();
        self.set(Kind::Year, u32::try_from(year).ok());
        self.set(Kind::Month, Some(month));
        self.set(Kind::Day, Some(day));
    }

    /// The time the segments hold, midnight for what is missing.
    pub(crate) fn time_or_midnight(&self, cycle: HourCycle) -> Time {
        let hour = self.get(Kind::Hour).unwrap_or(match cycle {
            HourCycle::H12 => 12,
            HourCycle::H24 => 0,
        });
        let hour = match cycle {
            HourCycle::H12 => hour % 12 + 12 * self.get(Kind::Period).unwrap_or(0),
            HourCycle::H24 => hour,
        };
        Time {
            hour,
            minute: self.get(Kind::Minute).unwrap_or(0),
            second: self.get(Kind::Second).unwrap_or(0),
        }
    }

    /// How full the segments `kinds` are, and the value they make when full; a day past the
    /// month's end falls back to its last day.
    pub(crate) fn fill(&self, kinds: &[Kind], cycle: HourCycle) -> Fill {
        let filled = kinds
            .iter()
            .filter(|kind| self.get(**kind).is_some())
            .count();
        if filled == 0 {
            return Fill::Empty;
        }
        if filled < kinds.len() {
            return Fill::Partial;
        }
        let date = kinds.contains(&Kind::Day).then(|| {
            let year = i32::try_from(self.get(Kind::Year).unwrap_or(1)).unwrap_or(1);
            let month = self.get(Kind::Month).unwrap_or(1);
            let day = self
                .get(Kind::Day)
                .unwrap_or(1)
                .min(days_in_month(year, month));
            Date::new(year, month, day)
        });
        let date = match date {
            Some(Some(date)) => Some(date),
            Some(None) => return Fill::Partial,
            None => None,
        };
        let time = kinds
            .contains(&Kind::Hour)
            .then(|| self.time_or_midnight(cycle));
        Fill::Complete(Moment { date, time })
    }

    /// The text a segment shows and whether it is its placeholder.
    pub(crate) fn text(&self, kind: Kind, typed: Option<&str>, cycle: HourCycle) -> (String, bool) {
        if let Some(typed) = typed.filter(|typed| !typed.is_empty()) {
            return (typed.to_owned(), false);
        }
        match (kind, self.get(kind)) {
            (Kind::Month, None) => ("mm".to_owned(), true),
            (Kind::Day, None) => ("dd".to_owned(), true),
            (Kind::Year, None) => ("yyyy".to_owned(), true),
            (Kind::Period, None) => ("AM".to_owned(), true),
            (_, None) => ("––".to_owned(), true),
            (Kind::Year, Some(year)) => (format!("{year:04}"), false),
            (Kind::Hour, Some(hour)) if cycle == HourCycle::H24 => (format!("{hour:02}"), false),
            (Kind::Minute | Kind::Second, Some(value)) => (format!("{value:02}"), false),
            (Kind::Period, Some(value)) => {
                ((if value == 0 { "AM" } else { "PM" }).to_owned(), false)
            }
            (_, Some(value)) => (value.to_string(), false),
        }
    }

    fn max(&self, kind: Kind, cycle: HourCycle) -> u32 {
        if kind == Kind::Day {
            let year = self
                .get(Kind::Year)
                .and_then(|year| i32::try_from(year).ok())
                .unwrap_or(2000);
            return self
                .get(Kind::Month)
                .map_or(31, |month| days_in_month(year, month));
        }
        kind.range(cycle).1
    }

    /// Types `digit` into `kind`, with `typed` the digits typed there so far; returns whether
    /// the segment is full and focus moves on.
    pub(crate) fn type_digit(
        &mut self,
        kind: Kind,
        typed: &mut String,
        digit: char,
        cycle: HourCycle,
    ) -> bool {
        let (min, _) = kind.range(cycle);
        let max = kind.range(cycle).1;
        let mut text = format!("{typed}{digit}");
        let mut number: u32 = text.parse().unwrap_or(0);
        let too_long = text.len() > kind.digits();
        if number > max || too_long {
            text = digit.to_string();
            number = digit.to_digit(10).unwrap_or(0);
        }
        self.set(kind, (number >= min).then_some(number));
        let done = text.len() >= kind.digits() || number * 10 > max;
        if done {
            typed.clear();
        } else {
            *typed = text;
        }
        done
    }

    /// Sets the day period from a typed `a` or `p`.
    pub(crate) fn type_period(&mut self, letter: char) -> bool {
        match letter.to_ascii_lowercase() {
            'a' => self.set(Kind::Period, Some(0)),
            'p' => self.set(Kind::Period, Some(1)),
            _ => return false,
        }
        true
    }

    /// Steps `kind` by `delta`, wrapping within its range (the year stops at its ends); an
    /// empty segment takes `start`.
    pub(crate) fn step(&mut self, kind: Kind, delta: i64, cycle: HourCycle, start: u32) {
        let (min, _) = kind.range(cycle);
        let max = self.max(kind, cycle);
        let next = match self.get(kind) {
            None => start.clamp(min, max),
            Some(value) if kind == Kind::Year => {
                (i64::from(value) + delta).clamp(i64::from(min), i64::from(max)) as u32
            }
            Some(value) => {
                let span = i64::from(max - min + 1);
                let at = (i64::from(value.clamp(min, max) - min) + delta).rem_euclid(span);
                min + at as u32
            }
        };
        self.set(kind, Some(next));
    }

    /// The number of `kind`, when it has one, and the least and the most it takes.
    pub(crate) fn reach(&self, kind: Kind, cycle: HourCycle) -> (Option<u32>, u32, u32) {
        (self.get(kind), kind.range(cycle).0, self.max(kind, cycle))
    }

    /// Sets `kind` to the whole number nearest to `number` that it takes.
    pub(crate) fn set_number(&mut self, kind: Kind, number: f64, cycle: HourCycle) {
        let (_, min, max) = self.reach(kind, cycle);
        let number = number.round().clamp(min.into(), max.into());
        self.set(kind, Some(number as u32));
    }

    /// Removes the last digit `kind` shows; returns the digits left typed.
    pub(crate) fn backspace(&mut self, kind: Kind, typed: &mut String, cycle: HourCycle) {
        let (shown, placeholder) = self.text(kind, Some(typed), cycle);
        if placeholder || kind == Kind::Period {
            self.set(kind, None);
            typed.clear();
            return;
        }
        let mut digits = shown.trim_start_matches('0').to_owned();
        digits.pop();
        let (min, _) = kind.range(cycle);
        match digits.parse::<u32>() {
            Ok(number) if !digits.is_empty() => {
                self.set(kind, (number >= min).then_some(number));
                *typed = digits;
            }
            _ => {
                self.set(kind, None);
                typed.clear();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date_kinds() -> Vec<Kind> {
        kinds(&pieces(
            DateTimeMode::Date,
            Granularity::Minute,
            HourCycle::H12,
        ))
    }

    #[test]
    fn typing_fills_segments_and_moves_on() {
        let mut part = Part::default();
        let mut typed = String::new();
        // `2` could start 2 or 20-something days only for the day; a month of 2 is full.
        assert!(part.type_digit(Kind::Month, &mut typed, '2', HourCycle::H12));
        assert!(!part.type_digit(Kind::Day, &mut typed, '1', HourCycle::H12));
        assert!(part.type_digit(Kind::Day, &mut typed, '5', HourCycle::H12));
        for digit in ['1', '9', '9'] {
            assert!(!part.type_digit(Kind::Year, &mut typed, digit, HourCycle::H12));
        }
        assert!(part.type_digit(Kind::Year, &mut typed, '9', HourCycle::H12));
        assert_eq!(
            part.fill(&date_kinds(), HourCycle::H12),
            Fill::Complete(Moment {
                date: Date::new(1999, 2, 15),
                time: None
            })
        );
    }

    #[test]
    fn days_past_the_month_end_fall_back() {
        let mut part = Part::default();
        part.set(Kind::Month, Some(2));
        part.set(Kind::Day, Some(31));
        part.set(Kind::Year, Some(2026));
        assert_eq!(
            part.fill(&date_kinds(), HourCycle::H12),
            Fill::Complete(Moment {
                date: Date::new(2026, 2, 28),
                time: None
            })
        );
    }

    #[test]
    fn steps_wrap_and_backspace_removes_digits() {
        let mut part = Part::default();
        part.step(Kind::Minute, -1, HourCycle::H12, 0);
        assert_eq!(part.get(Kind::Minute), Some(0));
        part.step(Kind::Minute, -1, HourCycle::H12, 0);
        assert_eq!(part.get(Kind::Minute), Some(59));
        let mut typed = String::new();
        part.backspace(Kind::Minute, &mut typed, HourCycle::H12);
        assert_eq!(part.get(Kind::Minute), Some(5));
        part.backspace(Kind::Minute, &mut typed, HourCycle::H12);
        assert_eq!(part.get(Kind::Minute), None);
        assert_eq!(part.fill(&[Kind::Minute], HourCycle::H12), Fill::Empty);
    }

    #[test]
    fn twelve_hour_times_read_their_period() {
        let mut part = Part::default();
        part.set_time(
            Time {
                hour: 0,
                minute: 30,
                second: 0,
            },
            HourCycle::H12,
        );
        assert_eq!(part.get(Kind::Hour), Some(12));
        assert_eq!(part.get(Kind::Period), Some(0));
        part.type_period('p');
        assert_eq!(part.time_or_midnight(HourCycle::H12).hour, 12);
    }
}
