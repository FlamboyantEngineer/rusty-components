//! How charts write numbers and calendar dates, in English as ui-components' `en` strings do.

/// Writes `value` with thousands separators and at most three decimals, trailing zeros dropped,
/// as `Intl.NumberFormat` does by default (`1,234.5`); a value too small for three decimals keeps
/// three significant digits (`0.0000125`).
pub fn number(value: f64) -> String {
    let magnitude = value.abs();
    if magnitude > 0.0 && magnitude < 0.001 && magnitude.is_finite() {
        let decimals = (-magnitude.log10().floor()) as usize + 2;
        return fixed(value, decimals.min(20), true);
    }
    fixed(value, 3, true)
}

/// Writes `value` with `decimals` decimals, all kept: an axis label for a step with that many.
pub fn number_with(value: f64, decimals: usize) -> String {
    fixed(value, decimals, false)
}

/// The decimals a tick step needs: 0 for 5, 1 for 0.5, 2 for 0.05.
pub fn step_decimals(step: f64) -> usize {
    if step.is_nan() || step <= 0.0 || !step.is_finite() {
        return 0;
    }
    let decimals = -(step.log10() + 1e-9).floor();
    if decimals <= 0.0 {
        0
    } else {
        // At most 20 decimals; a step that fine reads as noise anyway.
        (decimals as usize).min(20)
    }
}

/// A share of a whole as a whole percentage (`50%`).
pub fn percent(share: f64) -> String {
    format!("{}%", fixed(share * 100.0, 0, true))
}

fn fixed(value: f64, decimals: usize, trim: bool) -> String {
    if !value.is_finite() {
        return if value.is_nan() {
            "NaN".to_owned()
        } else if value > 0.0 {
            "∞".to_owned()
        } else {
            "-∞".to_owned()
        };
    }
    if value.abs() >= 1e21 {
        return format!("{value:.3e}").replace('e', "E");
    }
    let text = format!("{:.*}", decimals, value.abs());
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let fraction = if trim {
        fraction.trim_end_matches('0')
    } else {
        fraction
    };
    let mut grouped = String::with_capacity(whole.len() + whole.len() / 3);
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    let negative = value < 0.0
        && (grouped.chars().any(|c| c != '0' && c != ',')
            || !fraction.trim_matches('0').is_empty());
    let sign = if negative { "-" } else { "" };
    if fraction.is_empty() {
        format!("{sign}{grouped}")
    } else {
        format!("{sign}{grouped}.{fraction}")
    }
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

/// A calendar day, never an instant, so no time zone moves it (`YYYY-MM-DD`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    days: i64,
}

impl Date {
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
        if year.len() != 4 || month.len() != 2 || day.len() != 2 {
            return None;
        }
        Self::new(year.parse().ok()?, month.parse().ok()?, day.parse().ok()?)
    }

    /// The day `days` days after 1970-01-01.
    pub fn from_days(days: i64) -> Self {
        Self { days }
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

    /// `self` moved by `count` days.
    #[must_use]
    pub fn add_days(self, count: i64) -> Self {
        Self {
            days: self.days + count,
        }
    }

    /// The first day of the month holding `self`, moved by `months` months.
    #[must_use]
    pub fn month_start(self, months: i64) -> Self {
        let (year, month, _) = self.ymd();
        let index = i64::from(year) * 12 + i64::from(month) - 1 + months;
        let (year, month) = (index.div_euclid(12), index.rem_euclid(12) + 1);
        Self {
            days: days_from_civil(year, month, 1),
        }
    }

    /// `Mar 5, 2026`, a medium date.
    pub fn medium(self) -> String {
        let (year, month, day) = self.ymd();
        format!("{} {day}, {year}", MONTHS[month as usize - 1])
    }

    /// `Mar 5`.
    pub fn month_day(self) -> String {
        let (_, month, day) = self.ymd();
        format!("{} {day}", MONTHS[month as usize - 1])
    }

    /// `Apr 2026`.
    pub fn month_year(self) -> String {
        let (year, month, _) = self.ymd();
        format!("{} {year}", MONTHS[month as usize - 1])
    }

    /// `Apr`.
    pub fn month_name(self) -> &'static str {
        MONTHS[self.ymd().1 as usize - 1]
    }

    /// `Mon`.
    pub fn weekday_name(self) -> &'static str {
        WEEKDAYS[self.weekday() as usize]
    }
}

impl std::fmt::Display for Date {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (year, month, day) = self.ymd();
        write!(f, "{year:04}-{month:02}-{day:02}")
    }
}

fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

// Howard Hinnant's civil calendar algorithms, valid for every year.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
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
    fn numbers_group_and_trim() {
        assert_eq!(number(1234.5), "1,234.5");
        assert_eq!(number(42.0), "42");
        assert_eq!(number(-0.0004), "-0.0004");
        assert_eq!(number(0.000_012_54), "0.0000125");
        assert_eq!(number(-1_000_000.125), "-1,000,000.125");
        assert_eq!(number_with(2.5, 2), "2.50");
        assert_eq!(step_decimals(0.25), 1);
        assert_eq!(step_decimals(0.2), 1);
        assert_eq!(step_decimals(5.0), 0);
        assert_eq!(percent(0.5), "50%");
    }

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
}
