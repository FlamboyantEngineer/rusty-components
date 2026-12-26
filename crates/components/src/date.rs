//! The calendar day the crate's dates are made of: charts, calendars, timelines, tables and date
//! fields share it, with its English month and weekday names.

use crate::common::part::str_part;

/// A clock part of exactly two digits.
pub(crate) fn two_digits<N: std::str::FromStr>(text: &str) -> Option<N> {
    (text.len() == 2 && text.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

/// The English month names, January first; the short name is the first three letters (`Jan`).
pub(crate) const MONTH_NAMES: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// The English weekday names, Sunday first, in [`Date::weekday`] order; the short name is the
/// first three letters (`Sun`).
pub(crate) const WEEKDAY_NAMES: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

/// `January` for month 1; empty outside 1 to 12.
pub(crate) fn month_name(month: u32) -> &'static str {
    (month as usize)
        .checked_sub(1)
        .and_then(|at| MONTH_NAMES.get(at))
        .copied()
        .unwrap_or_default()
}

/// `Jan` for month 1.
fn short_month(month: u32) -> &'static str {
    str_part(month_name(month), ..3)
}

/// A calendar day, never an instant, so no time zone moves it (`YYYY-MM-DD`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    days: i64,
}

impl Date {
    /// The first and last day an `i32` year names: every date lies between them, so its year fits
    /// and arithmetic on its days cannot overflow.
    const MIN_DAYS: i64 = days_from_civil(i32::MIN as i64, 1, 1);
    const MAX_DAYS: i64 = days_from_civil(i32::MAX as i64, 12, 31);

    /// The day `year`-`month`-`day`, or `None` when there is no such day.
    pub fn new(year: i32, month: u32, day: u32) -> Option<Self> {
        if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
            return None;
        }
        Some(Self {
            days: days_from_civil(i64::from(year), i64::from(month), i64::from(day)),
        })
    }

    /// Reads a `YYYY-MM-DD` date, or `None` when the text is not one.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.trim().splitn(3, '-');
        let year = parts.next()?;
        let month = parts.next()?;
        let day = parts.next()?;
        // Digits only: `str::parse` would take a sign as well.
        let digits = |part: &str, count: usize| {
            part.len() == count && part.bytes().all(|byte| byte.is_ascii_digit())
        };
        if !digits(year, 4) || !digits(month, 2) || !digits(day, 2) {
            return None;
        }
        Self::new(year.parse().ok()?, month.parse().ok()?, day.parse().ok()?)
    }

    /// Reads a `YYYY-MM-DD` day in years 1 to 9999.
    #[cfg(feature = "data-views")]
    pub(crate) fn real(text: &str) -> Option<Self> {
        Self::parse(text).filter(|day| day.ymd().0 >= 1)
    }

    /// The day `days` days after 1970-01-01, held to the days of the years an `i32` counts.
    pub fn from_days(days: i64) -> Self {
        Self {
            days: days.clamp(Self::MIN_DAYS, Self::MAX_DAYS),
        }
    }

    /// Days since 1970-01-01, negative before it.
    pub fn days(self) -> i64 {
        self.days
    }

    /// The year, month (1 to 12) and day (1 to 31).
    pub fn ymd(self) -> (i32, u32, u32) {
        civil_from_days(self.days)
    }

    /// The weekday, 0 for Sunday to 6 for Saturday.
    pub fn weekday(self) -> u32 {
        // 1970-01-01 was a Thursday.
        (self.days + 4).rem_euclid(7) as u32
    }

    /// `self` moved by `count` days, stopping where [`Date::from_days`] does.
    #[must_use]
    pub fn add_days(self, count: i64) -> Self {
        Self::from_days(self.days.saturating_add(count))
    }

    /// The first day of the month holding `self`, moved by `months` months, stopping at the first
    /// and last year an `i32` counts.
    #[must_use]
    pub fn month_start(self, months: i64) -> Self {
        let (year, month, _) = self.ymd();
        // Months since January of year 0, held between January of the first year and December
        // of the last, so a move past either end stops there.
        let index = (i64::from(year) * 12 + i64::from(month) - 1)
            .saturating_add(months)
            .clamp(i64::from(i32::MIN) * 12, i64::from(i32::MAX) * 12 + 11);
        Self {
            days: days_from_civil(index.div_euclid(12), index.rem_euclid(12) + 1, 1),
        }
    }

    /// The day of `self` in the month holding `month`, or that month's last day.
    pub(crate) fn same_day_in(self, month: Self) -> Self {
        let first = month.month_start(0);
        let (year, month, _) = first.ymd();
        let day = self.ymd().2.min(days_in_month(year, month));
        first.add_days(i64::from(day) - 1)
    }

    /// `self` moved by `months` months, its day held to the end of a shorter month.
    pub(crate) fn add_months(self, months: i64) -> Self {
        self.same_day_in(self.month_start(months))
    }

    /// The first day of the week holding `self`; weeks start on `first_day` (0 for Sunday).
    #[cfg(feature = "data-views")]
    pub(crate) fn week_start(self, first_day: u32) -> Self {
        let back = (i64::from(self.weekday()) - i64::from(first_day)).rem_euclid(7);
        self.add_days(-back)
    }

    /// The day of a clock reading in seconds since 1970.
    pub(crate) fn of_seconds(seconds: i64) -> Self {
        Self::from_days(seconds.div_euclid(86_400))
    }

    /// `Mar 5, 2026`, a medium date.
    pub fn medium(self) -> String {
        let (year, month, day) = self.ymd();
        format!("{} {day}, {year}", short_month(month))
    }

    /// `Mar 1 – 7, 2026`, `Feb 22 – Mar 7, 2026` or `Dec 28, 2025 – Jan 3, 2026`: the days from this
    /// one to `last`; one day reads as [`Self::medium`].
    #[cfg(feature = "data-views")]
    pub(crate) fn medium_range(self, last: Self) -> String {
        let (first_year, first_month, _) = self.ymd();
        let (last_year, last_month, last_number) = last.ymd();
        if self == last {
            return self.medium();
        }
        if first_year != last_year {
            return format!("{} – {}", self.medium(), last.medium());
        }
        if first_month == last_month {
            return format!("{} – {last_number}, {last_year}", self.month_day());
        }
        format!("{} – {}, {last_year}", self.month_day(), last.month_day())
    }

    /// `Mar 5`.
    pub fn month_day(self) -> String {
        let (_, month, day) = self.ymd();
        format!("{} {day}", short_month(month))
    }

    /// `Apr 2026`.
    pub fn month_year(self) -> String {
        let (year, month, _) = self.ymd();
        format!("{} {year}", short_month(month))
    }

    /// `Apr`.
    pub fn month_name(self) -> &'static str {
        short_month(self.ymd().1)
    }

    /// `Mon`.
    pub fn weekday_name(self) -> &'static str {
        str_part(self.long_weekday_name(), ..3)
    }

    /// `Monday`.
    pub(crate) fn long_weekday_name(self) -> &'static str {
        WEEKDAY_NAMES
            .get(self.weekday() as usize)
            .copied()
            .unwrap_or_default()
    }
}

impl std::fmt::Display for Date {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (year, month, day) = self.ymd();
        write!(f, "{year:04}-{month:02}-{day:02}")
    }
}

/// The first and last of `days`, unless they lie more than `limit` days apart: then those of the
/// stretch of that length that holds the most of them, the latest of equals. A drawing that takes
/// its days from its data uses it, so one placeholder date (a year 1 or 9999) cannot stretch it
/// over thousands of years.
#[cfg(any(feature = "charts", feature = "data-views"))]
pub(crate) fn densest_span(mut days: Vec<Date>, limit: i64) -> Option<(Date, Date)> {
    let (first, last) = (*days.iter().min()?, *days.iter().max()?);
    if last.days() - first.days() <= limit {
        return Some((first, last));
    }
    days.sort_unstable();
    let mut starts = days.iter().copied().enumerate().peekable();
    let (mut most, mut best) = (0, (first, last));
    for (place, &day) in days.iter().enumerate() {
        while starts
            .next_if(|(_, start)| day.days() - start.days() > limit)
            .is_some()
        {}
        if let Some(&(from, start)) = starts.peek()
            && place + 1 - from >= most
        {
            (most, best) = (place + 1 - from, (start, day));
        }
    }
    Some(best)
}

/// The first and last day a calendar and a timeline plan for: a year inside each end of the
/// four-digit years, so every unit around such a day is a real date (RC-TIMELINE-1.2,
/// RC-CALENDAR-VIEW-1.6).
#[cfg(feature = "data-views")]
pub(crate) const PLANNING_DAYS: (Date, Date) = (
    Date {
        days: days_from_civil(2, 1, 1),
    },
    Date {
        days: days_from_civil(9998, 12, 31),
    },
);

/// What part of a span of days, or of an event, a drag or a key changes.
#[cfg(feature = "data-views")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SpanPart {
    /// The whole of it.
    Body,
    /// Its start.
    Start,
    /// Its end.
    End,
}

/// The days from `first` to `last` with `part` of them moved by `days`, neither end past the
/// other.
#[cfg(feature = "data-views")]
pub(crate) fn drag_span((first, last): (Date, Date), part: SpanPart, days: i64) -> (Date, Date) {
    match part {
        SpanPart::Body => (first.add_days(days), last.add_days(days)),
        SpanPart::Start => (first.add_days(days).min(last), last),
        SpanPart::End => (first, last.add_days(days).max(first)),
    }
}

/// An hour of the day on a twelve-hour clock, with its half of the day: `(9, "AM")`.
pub(crate) fn twelve(hour: u32) -> (u32, &'static str) {
    let period = if hour < 12 { "AM" } else { "PM" };
    let shown = match hour % 12 {
        0 => 12,
        other => other,
    };
    (shown, period)
}

/// `9:05 AM`: a time of day in minutes.
pub(crate) fn format_time(minute: u32) -> String {
    let (shown, period) = twelve(minute / 60 % 24);
    format!("{shown}:{:02} {period}", minute % 60)
}

fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// How many days `month` (1 to 12) of `year` has.
pub(crate) fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

// Howard Hinnant's civil calendar algorithms, valid for every year.
const fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_index = (month + 9) % 12;
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year as i32, month as u32, day as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_round_trip() {
        let date = Date::parse("2028-02-29").expect("a leap day");
        assert_eq!(date.to_string(), "2028-02-29");
        assert_eq!(Date::parse("2027-02-29"), None);
        assert_eq!(Date::parse("1970-01-01").map(Date::days), Some(0));
        assert_eq!(date.medium(), "Feb 29, 2028");
        assert_eq!(Date::parse("2026-03-02").map(Date::weekday), Some(1));
        assert_eq!(date.month_start(1).to_string(), "2028-03-01");
        assert_eq!(date.month_start(-2).to_string(), "2027-12-01");
        assert_eq!(
            Date::parse("0099-12-31").map(|d| d.add_days(1).to_string()),
            Some("0100-01-01".to_owned())
        );
    }

    // RC-TIMELINE-2.2
    #[test]
    fn months_keep_their_day_or_the_last_one() {
        let day = |text: &str| Date::parse(text).expect("a date");
        assert_eq!(day("2026-01-31").add_months(1), day("2026-02-28"));
    }

    // RC-TIMELINE-1.2, RC-CHART-11.1
    #[cfg(any(feature = "charts", feature = "data-views"))]
    #[test]
    fn the_densest_span_leaves_far_days_out() {
        let span = |days: &[i64], limit| {
            let days = days.iter().copied().map(Date::from_days).collect();
            densest_span(days, limit).map(|(first, last)| (first.days(), last.days()))
        };
        assert_eq!(span(&[], 10), None);
        assert_eq!(span(&[5], 10), Some((5, 5)));
        assert_eq!(span(&[9, 0, 10], 10), Some((0, 10)));
        assert_eq!(span(&[-900, 1, 4, 3, 900], 10), Some((1, 4)));
        assert_eq!(span(&[0, 1, 50, 51], 10), Some((50, 51)), "the latest");
    }

    #[test]
    fn only_digits_are_a_date() {
        for text in [
            "2026-+3-+5",
            "+026-01-01",
            "-026-01-01",
            "2026-3-05",
            "2026-03",
        ] {
            assert_eq!(Date::parse(text), None, "{text}");
        }
    }

    #[test]
    fn extreme_days_stop_at_the_last_year() {
        let last = Date::from_days(i64::MAX);
        assert_eq!(last.ymd(), (i32::MAX, 12, 31));
        assert_eq!(Date::new(i32::MAX, 12, 31), Some(last));
        assert_eq!(Date::from_days(i64::MIN).ymd(), (i32::MIN, 1, 1));
        assert_eq!(Date::from_days(0).add_days(i64::MAX), last);
        assert_eq!(last.add_days(1), last);
        assert_eq!(last.month_start(i64::MAX).ymd().0, i32::MAX);
        assert_eq!(Date::from_days(0).month_start(i64::MIN).ymd().0, i32::MIN);
    }

    // RC-DATE-1.1, RC-DATE-1.2: a date exists only for a month from 1 to 12 and a day that month
    // has; text is exactly four, two and two digits, white space around it aside.
    #[test]
    fn only_real_days_are_dates() {
        assert!(Date::new(2028, 2, 29).is_some());
        assert_eq!(Date::new(2027, 2, 29), None);
        assert_eq!(Date::new(2026, 13, 1), None);
        assert_eq!(Date::new(2026, 4, 31), None);
        assert_eq!(Date::new(2026, 1, 0), None);
        assert_eq!(Date::new(-44, 3, 15).map(Date::ymd), Some((-44, 3, 15)));
        assert_eq!(
            Date::parse("  2026-03-05\n").map(Date::ymd),
            Some((2026, 3, 5))
        );
        for text in [
            "2026-03-05T10:00",
            "20260-03-05",
            "2026-02-30",
            "2026-03-05 x",
        ] {
            assert_eq!(Date::parse(text), None, "{text}");
        }
    }

    // RC-DATE-1.3, RC-DATE-1.5: days count from 1970-01-01, weekdays run from Sunday, dates order
    // by day and `month_start` moves by months.
    #[test]
    fn days_weekdays_order_and_months() {
        let day = |text: &str| Date::parse(text).unwrap_or_else(|| Date::from_days(0));
        assert_eq!(day("1969-12-31").days(), -1);
        assert_eq!(Date::from_days(-1), day("1969-12-31"));
        assert_eq!(day("1970-01-04").weekday(), 0);
        assert_eq!(day("1970-01-10").weekday(), 6);
        assert!(day("2026-01-31") < day("2026-02-01"));
        assert!(day("1999-12-31") < day("2000-01-01"));
        assert_eq!(day("2026-01-31").month_start(1), day("2026-02-01"));
        assert_eq!(day("2026-03-15").month_start(0), day("2026-03-01"));
    }

    // RC-DATE-1.4: the arithmetic stops at the first and last days an `i32` year counts.
    #[test]
    fn arithmetic_stops_at_the_ends() {
        let first = Date::from_days(i64::MIN);
        assert_eq!(first.add_days(-1), first);
        assert_eq!(first.month_start(-1).ymd(), (i32::MIN, 1, 1));
        assert_eq!(
            Date::from_days(i64::MAX).add_days(i64::MAX).ymd(),
            (i32::MAX, 12, 31)
        );
    }

    // RC-DATE-2.1: dates read in English.
    #[test]
    fn dates_read_in_english() {
        let date = Date::new(2026, 4, 5).unwrap_or_else(|| Date::from_days(0));
        assert_eq!(date.medium(), "Apr 5, 2026");
        assert_eq!(date.month_day(), "Apr 5");
        assert_eq!(date.month_year(), "Apr 2026");
        assert_eq!(date.month_name(), "Apr");
    }
}
