//! The values a date time field holds: ISO 8601 texts read into dates and times and written back
//! in each mode's canonical form (RC-DATE-TIME-FIELD-1.2).

use crate::Date;

/// What a date time field edits (`mode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DateTimeMode {
    /// A calendar date, `YYYY-MM-DD` (the default).
    #[default]
    Date,
    /// A time of day, `HH:mm` (`HH:mm:ss` at the second granularity).
    Time,
    /// A floating date and time, `YYYY-MM-DDTHH:mm`.
    DateTime,
    /// A range of dates, `{ start, end }`.
    DateRange,
}

impl DateTimeMode {
    pub(crate) fn has_date(self) -> bool {
        self != Self::Time
    }

    pub(crate) fn has_time(self) -> bool {
        matches!(self, Self::Time | Self::DateTime)
    }
}

/// The smallest time segment (`granularity`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Granularity {
    /// Hours only; minutes are written as zero.
    Hour,
    /// Hours and minutes (the default).
    #[default]
    Minute,
    /// Hours, minutes and seconds.
    Second,
}

/// How the hours of a day read (`hourCycle`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum HourCycle {
    /// 12, 1 to 11 and AM or PM (the default, as in English).
    #[default]
    H12,
    /// 0 to 23.
    H24,
}

/// A range of two values of a range mode, each in its single mode's form.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct DateRange {
    /// The first day.
    pub start: String,
    /// The last day.
    pub end: String,
}

impl DateRange {
    /// The range from `start` to `end`.
    pub fn new(start: impl Into<String>, end: impl Into<String>) -> Self {
        Self {
            start: start.into(),
            end: end.into(),
        }
    }
}

/// A time of day.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Time {
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

/// A point the field compares: a date, a time, or both (a missing part counts as the earliest).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Moment {
    pub date: Option<Date>,
    pub time: Option<Time>,
}

fn two_digits(text: &str) -> Option<u32> {
    (text.len() == 2 && text.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

/// Reads `HH:mm`, `HH:mm:ss` or `HH:mm:ss.sss`.
pub(crate) fn parse_time(text: &str) -> Option<Time> {
    let (clock, fraction) = text.split_once('.').unwrap_or((text, ""));
    if !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let mut parts = clock.split(':');
    let hour = two_digits(parts.next()?)?;
    let minute = two_digits(parts.next()?)?;
    let second = match parts.next() {
        Some(second) => two_digits(second)?,
        None if fraction.is_empty() => 0,
        None => return None,
    };
    if parts.next().is_some() || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    Some(Time {
        hour,
        minute,
        second,
    })
}

/// Reads one value of `mode` (a range reads each end as its single mode).
pub(crate) fn parse(text: &str, mode: DateTimeMode) -> Option<Moment> {
    let text = text.trim();
    match mode {
        DateTimeMode::Date | DateTimeMode::DateRange => Date::parse(text).map(|date| Moment {
            date: Some(date),
            time: None,
        }),
        DateTimeMode::Time => parse_time(text).map(|time| Moment {
            date: None,
            time: Some(time),
        }),
        DateTimeMode::DateTime => {
            let (date, time) = text.split_once(['T', 't'])?;
            Some(Moment {
                date: Some(Date::parse(date)?),
                time: Some(parse_time(time)?),
            })
        }
    }
}

/// Writes a moment in `mode`'s canonical form, without parts finer than `granularity`.
pub(crate) fn write(moment: Moment, mode: DateTimeMode, granularity: Granularity) -> String {
    let time = moment.time.map(|time| {
        let minute = if granularity == Granularity::Hour {
            0
        } else {
            time.minute
        };
        if granularity == Granularity::Second {
            format!("{:02}:{minute:02}:{:02}", time.hour, time.second)
        } else {
            format!("{:02}:{minute:02}", time.hour)
        }
    });
    match (mode, moment.date, time) {
        (DateTimeMode::Time, _, Some(time)) => time,
        (DateTimeMode::DateTime, Some(date), Some(time)) => format!("{date}T{time}"),
        (_, Some(date), _) => date.to_string(),
        _ => String::new(),
    }
}

/// Reads a bound (`minValue`, `maxValue`) by its meaning: a day bounds a date and time from its
/// start (a minimum) or to its end (a maximum); a date and time bounds a date by its day.
/// A date field's `min` or `max` as a day.
pub(crate) fn date_bound(text: Option<&str>, maximum: bool) -> Option<Date> {
    text.and_then(|text| parse_bound(text, DateTimeMode::Date, maximum))
        .and_then(|bound| bound.date)
}

pub(crate) fn parse_bound(text: &str, mode: DateTimeMode, maximum: bool) -> Option<Moment> {
    let text = text.trim();
    match mode {
        DateTimeMode::Time => parse(text, mode),
        DateTimeMode::Date | DateTimeMode::DateRange => {
            let date = Date::parse(text)
                .or_else(|| parse(text, DateTimeMode::DateTime).and_then(|moment| moment.date))?;
            Some(Moment {
                date: Some(date),
                time: None,
            })
        }
        DateTimeMode::DateTime => parse(text, mode).or_else(|| {
            let date = Date::parse(text)?;
            let time = if maximum {
                Time {
                    hour: 23,
                    minute: 59,
                    second: 59,
                }
            } else {
                Time::default()
            };
            Some(Moment {
                date: Some(date),
                time: Some(time),
            })
        }),
    }
}

/// `3/5/2026`, as English writes a short date.
pub(crate) fn display_date(date: Date) -> String {
    let (year, month, day) = date.ymd();
    format!("{month}/{day}/{year:04}")
}

/// `9:05 AM`, `21:05` or `9:05:30 AM`, as the segments show a time.
pub(crate) fn display_time(time: Time, granularity: Granularity, cycle: HourCycle) -> String {
    let (hour, period) = match cycle {
        HourCycle::H12 => (
            if time.hour.is_multiple_of(12) {
                12
            } else {
                time.hour % 12
            },
            Some(if time.hour < 12 { "AM" } else { "PM" }),
        ),
        HourCycle::H24 => (time.hour, None),
    };
    let mut text = match cycle {
        HourCycle::H12 => format!("{hour}"),
        HourCycle::H24 => format!("{hour:02}"),
    };
    if granularity >= Granularity::Minute {
        crate::common::append(&mut text, format_args!(":{:02}", time.minute));
    }
    if granularity == Granularity::Second {
        crate::common::append(&mut text, format_args!(":{:02}", time.second));
    }
    if let Some(period) = period {
        text.push(' ');
        text.push_str(period);
    }
    text
}

/// A moment as the field writes it in a message.
pub(crate) fn display(moment: Moment, granularity: Granularity, cycle: HourCycle) -> String {
    match (moment.date, moment.time) {
        (Some(date), Some(time)) => format!(
            "{}, {}",
            display_date(date),
            display_time(time, granularity, cycle)
        ),
        (Some(date), None) => display_date(date),
        (None, Some(time)) => display_time(time, granularity, cycle),
        (None, None) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_writes_each_mode() {
        let moment = parse("2026-03-05T09:05", DateTimeMode::DateTime).unwrap();
        assert_eq!(
            write(moment, DateTimeMode::DateTime, Granularity::Minute),
            "2026-03-05T09:05"
        );
        assert_eq!(
            write(moment, DateTimeMode::DateTime, Granularity::Second),
            "2026-03-05T09:05:00"
        );
        assert_eq!(
            write(moment, DateTimeMode::DateTime, Granularity::Hour),
            "2026-03-05T09:00"
        );
        let time = parse("21:30:15.250", DateTimeMode::Time).unwrap();
        assert_eq!(
            write(time, DateTimeMode::Time, Granularity::Minute),
            "21:30"
        );
        assert_eq!(parse("2026-02-30", DateTimeMode::Date), None);
        assert_eq!(parse("25:00", DateTimeMode::Time), None);
        assert_eq!(parse("2026-03-05", DateTimeMode::DateTime), None);
        let old = parse("0099-04-20", DateTimeMode::Date).unwrap();
        assert_eq!(
            write(old, DateTimeMode::Date, Granularity::Minute),
            "0099-04-20"
        );
    }

    #[test]
    fn bounds_read_by_meaning() {
        let max = parse_bound("2026-03-05", DateTimeMode::DateTime, true).unwrap();
        assert_eq!(
            write(max, DateTimeMode::DateTime, Granularity::Second),
            "2026-03-05T23:59:59"
        );
        let min = parse_bound("2026-03-05T10:00", DateTimeMode::Date, false).unwrap();
        assert_eq!(min.date, Date::new(2026, 3, 5));
    }

    #[test]
    fn displays_as_english() {
        let moment = parse("2026-03-05T21:05", DateTimeMode::DateTime).unwrap();
        assert_eq!(
            display(moment, Granularity::Minute, HourCycle::H12),
            "3/5/2026, 9:05 PM"
        );
        assert_eq!(
            display(moment, Granularity::Minute, HourCycle::H24),
            "3/5/2026, 21:05"
        );
    }
}
