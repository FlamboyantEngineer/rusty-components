//! Testing records against conditions (`filter-matching`, RC-FILTER-BAR-3).

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

use super::{FilterCondition, FilterField, FilterOperator, FilterValue, ValueKind, value_kind};
use crate::Date;

/// A record's value for one field (`FilterRecordValue`).
#[derive(Clone, Debug, PartialEq)]
pub enum FilterRecordValue {
    /// No value.
    Null,
    /// Text: also a number written plainly, or a day (`YYYY-MM-DD`, or a date and time with an
    /// offset or a zone).
    Text(String),
    /// A number.
    Number(f64),
    /// True or false.
    Boolean(bool),
    /// Several values; the record passes when one of them does.
    List(Vec<FilterRecordValue>),
}

impl From<&str> for FilterRecordValue {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

impl From<String> for FilterRecordValue {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<f64> for FilterRecordValue {
    fn from(number: f64) -> Self {
        Self::Number(number)
    }
}

impl From<bool> for FilterRecordValue {
    fn from(value: bool) -> Self {
        Self::Boolean(value)
    }
}

/// Text without case or accents: decomposed, combining marks dropped, upper- then lower-cased.
fn fold(text: &str) -> String {
    let bare: String = text.nfd().filter(|c| !is_combining_mark(*c)).collect();
    bare.to_uppercase().to_lowercase()
}

/// A plainly written finite number: `300`, `-4.5`, `2.5e2`; not `1,000`, `0x10` or `Infinity`.
fn plain_number(text: &str) -> Option<f64> {
    let text = text.trim();
    let body = text.strip_prefix(['+', '-']).unwrap_or(text);
    let (mantissa, exponent) = match body.find(['e', 'E']) {
        Some(at) => (
            body.get(..at).unwrap_or_default(),
            Some(body.get(at + 1..).unwrap_or_default()),
        ),
        None => (body, None),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = |part: &str| part.chars().all(|c| c.is_ascii_digit());
    let mantissa_ok =
        digits(whole) && digits(fraction) && !(whole.is_empty() && fraction.is_empty());
    let exponent_ok = exponent.is_none_or(|exponent| {
        let digits_part = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
        !digits_part.is_empty() && digits(digits_part)
    });
    if !(mantissa_ok && exponent_ok) {
        return None;
    }
    text.parse::<f64>().ok().filter(|number| number.is_finite())
}

/// A real day in years 1 to 9999.
fn real_day(text: &str) -> Option<Date> {
    let date = Date::parse(text)?;
    (date.ymd().0 >= 1).then_some(date)
}

/// The day a record's text falls on: an instant's day in `zone`, else the written day.
fn record_day(text: &str, zone: &jiff::tz::TimeZone) -> Option<Date> {
    let text = text.trim();
    let day = real_day(text.get(..10)?)?;
    if text.len() == 10 {
        return Some(day);
    }
    // A date and time with an offset or a zone annotation is an instant.
    let zoned = || {
        text.parse::<jiff::ZonedDateTime>()
            .map(|zoned| zoned.timestamp())
    };
    let Ok(instant) = text.parse::<jiff::Timestamp>().or_else(|_| zoned()) else {
        return Some(day);
    };
    let seconds = instant.as_second() + i64::from(zone.to_offset(instant).seconds());
    Some(Date::from_days(seconds.div_euclid(86_400)))
}

fn decimal(value: crate::Decimal) -> f64 {
    value.to_string().parse().unwrap_or(f64::NAN)
}

/// A compiled test of one scalar record value.
pub(crate) enum ScalarTest {
    List(Vec<String>),
    Boolean(bool),
    Number {
        operator: FilterOperator,
        min: Option<f64>,
        max: Option<f64>,
        bound: f64,
        range: bool,
    },
    Date {
        operator: FilterOperator,
        start: Option<Date>,
        end: Option<Date>,
    },
    Text {
        operator: FilterOperator,
        needle: String,
    },
    All,
}

impl ScalarTest {
    fn new(condition: &FilterCondition, field: &FilterField) -> Self {
        let operator = condition.operator;
        match (value_kind(field.kind, operator), &condition.value) {
            (ValueKind::List, FilterValue::List(values)) => Self::List(values.clone()),
            (ValueKind::Boolean, FilterValue::Boolean(value)) => Self::Boolean(*value),
            (ValueKind::Number, FilterValue::Number(value)) => Self::Number {
                operator,
                min: None,
                max: None,
                bound: decimal(*value),
                range: false,
            },
            (ValueKind::NumberRange, FilterValue::NumberRange(bounds)) => Self::Number {
                operator,
                min: bounds.min.map(decimal),
                max: bounds.max.map(decimal),
                bound: f64::NAN,
                range: true,
            },
            (ValueKind::Date, FilterValue::Date(day)) => Self::Date {
                operator,
                start: real_day(day),
                end: None,
            },
            (ValueKind::DateRange, FilterValue::DateRange(range)) => Self::Date {
                operator,
                start: real_day(&range.start),
                end: real_day(&range.end),
            },
            (ValueKind::Text, FilterValue::Text(text)) => Self::Text {
                operator,
                needle: fold(text),
            },
            _ => Self::All,
        }
    }

    fn test(&self, value: &FilterRecordValue, zone: &jiff::tz::TimeZone) -> bool {
        match self {
            Self::All => true,
            Self::List(values) => {
                let text = match value {
                    FilterRecordValue::Text(text) => text.clone(),
                    FilterRecordValue::Number(number) => number.to_string(),
                    FilterRecordValue::Boolean(flag) => flag.to_string(),
                    FilterRecordValue::Null | FilterRecordValue::List(_) => return false,
                };
                values.contains(&text)
            }
            Self::Boolean(wanted) => *value == FilterRecordValue::Boolean(*wanted),
            Self::Number {
                operator,
                min,
                max,
                bound,
                range,
            } => {
                let number = match value {
                    FilterRecordValue::Number(number) if number.is_finite() => *number,
                    FilterRecordValue::Text(text) => match plain_number(text) {
                        Some(number) => number,
                        None => return false,
                    },
                    FilterRecordValue::Null
                    | FilterRecordValue::Number(_)
                    | FilterRecordValue::Boolean(_)
                    | FilterRecordValue::List(_) => return false,
                };
                if *range {
                    return min.is_none_or(|min| number >= min)
                        && max.is_none_or(|max| number <= max);
                }
                #[expect(
                    clippy::float_cmp,
                    reason = "the filter compares a typed value with the bound the reader typed, exactly, as ui-components does"
                )]
                match operator {
                    FilterOperator::LessThan => number < *bound,
                    FilterOperator::AtMost => number <= *bound,
                    FilterOperator::GreaterThan => number > *bound,
                    FilterOperator::AtLeast => number >= *bound,
                    FilterOperator::Contains
                    | FilterOperator::NotContains
                    | FilterOperator::Equals
                    | FilterOperator::NotEquals
                    | FilterOperator::StartsWith
                    | FilterOperator::Before
                    | FilterOperator::After
                    | FilterOperator::Between
                    | FilterOperator::AnyOf
                    | FilterOperator::NoneOf
                    | FilterOperator::Empty
                    | FilterOperator::NotEmpty => number == *bound,
                }
            }
            Self::Date {
                operator,
                start,
                end,
            } => {
                let FilterRecordValue::Text(text) = value else {
                    return false;
                };
                let (Some(day), Some(start)) = (record_day(text, zone), start) else {
                    return false;
                };
                match (operator, end) {
                    (_, Some(end)) => day >= *start && day <= *end,
                    (FilterOperator::Before, None) => day < *start,
                    (FilterOperator::After, None) => day > *start,
                    _ => day == *start,
                }
            }
            Self::Text { operator, needle } => {
                let text = match value {
                    FilterRecordValue::Text(text) => fold(text),
                    FilterRecordValue::Number(number) => number.to_string(),
                    FilterRecordValue::Boolean(flag) => flag.to_string(),
                    FilterRecordValue::Null | FilterRecordValue::List(_) => return false,
                };
                match operator {
                    FilterOperator::Equals | FilterOperator::NotEquals => text == *needle,
                    FilterOperator::StartsWith => text.starts_with(needle.as_str()),
                    FilterOperator::Contains
                    | FilterOperator::NotContains
                    | FilterOperator::LessThan
                    | FilterOperator::AtMost
                    | FilterOperator::GreaterThan
                    | FilterOperator::AtLeast
                    | FilterOperator::Before
                    | FilterOperator::After
                    | FilterOperator::Between
                    | FilterOperator::AnyOf
                    | FilterOperator::NoneOf
                    | FilterOperator::Empty
                    | FilterOperator::NotEmpty => text.contains(needle.as_str()),
                }
            }
        }
    }
}

fn is_empty_value(value: &FilterRecordValue) -> bool {
    match value {
        FilterRecordValue::Null => true,
        FilterRecordValue::Text(text) => text.is_empty(),
        FilterRecordValue::List(values) => values.is_empty(),
        FilterRecordValue::Number(_) | FilterRecordValue::Boolean(_) => false,
    }
}

/// One compiled condition.
pub(crate) enum ConditionTest {
    All,
    Empty(bool),
    Scalar { test: ScalarTest, negated: bool },
}

impl ConditionTest {
    pub(crate) fn new(condition: &FilterCondition, field: &FilterField) -> Self {
        if !condition.is_complete(field) {
            return Self::All;
        }
        match condition.operator {
            FilterOperator::Empty => Self::Empty(true),
            FilterOperator::NotEmpty => Self::Empty(false),
            operator @ (FilterOperator::Contains
            | FilterOperator::NotContains
            | FilterOperator::Equals
            | FilterOperator::NotEquals
            | FilterOperator::StartsWith
            | FilterOperator::LessThan
            | FilterOperator::AtMost
            | FilterOperator::GreaterThan
            | FilterOperator::AtLeast
            | FilterOperator::Before
            | FilterOperator::After
            | FilterOperator::Between
            | FilterOperator::AnyOf
            | FilterOperator::NoneOf) => Self::Scalar {
                test: ScalarTest::new(condition, field),
                negated: operator.negated(),
            },
        }
    }

    pub(crate) fn test(&self, value: &FilterRecordValue, zone: &jiff::tz::TimeZone) -> bool {
        match self {
            Self::All => true,
            Self::Empty(empty) => is_empty_value(value) == *empty,
            Self::Scalar { test, negated } => match value {
                FilterRecordValue::Null => *negated,
                FilterRecordValue::List(values) => {
                    values.iter().any(|value| test.test(value, zone)) != *negated
                }
                value @ (FilterRecordValue::Text(_)
                | FilterRecordValue::Number(_)
                | FilterRecordValue::Boolean(_)) => test.test(value, zone) != *negated,
            },
        }
    }
}

/// The system's time zone, else UTC.
pub(crate) fn system_zone() -> jiff::tz::TimeZone {
    jiff::tz::TimeZone::try_system().unwrap_or(jiff::tz::TimeZone::UTC)
}

/// A test of records against conditions, each compiled once (`createFilterMatcher`,
/// RC-FILTER-BAR-3.2): a record passes when it passes every condition on a known field.
pub struct FilterMatcher {
    tests: Vec<(String, ConditionTest)>,
    zone: jiff::tz::TimeZone,
}

impl std::fmt::Debug for FilterMatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FilterMatcher")
            .field("conditions", &self.tests.len())
            .finish_non_exhaustive()
    }
}

impl FilterMatcher {
    /// Compiles `conditions` on `fields`; conditions on unknown fields are left out. Instants fall
    /// on their day in the system's time zone until [`Self::time_zone`].
    #[must_use]
    pub fn new(conditions: &[FilterCondition], fields: &[FilterField]) -> Self {
        let tests = conditions
            .iter()
            .filter_map(|condition| {
                let field = fields.iter().find(|field| field.id == condition.field)?;
                Some((field.id.clone(), ConditionTest::new(condition, field)))
            })
            .collect();
        Self {
            tests,
            zone: system_zone(),
        }
    }

    /// Reads each instant's day in the IANA zone `name` (unknown names keep the zone).
    #[must_use]
    pub fn time_zone(mut self, name: &str) -> Self {
        if let Ok(zone) = jiff::tz::TimeZone::get(name) {
            self.zone = zone;
        }
        self
    }

    /// Whether the record passes, reading each field's value with `value_of(field_id)`.
    pub fn matches(&self, mut value_of: impl FnMut(&str) -> FilterRecordValue) -> bool {
        self.tests
            .iter()
            .all(|(id, test)| test.test(&value_of(id), &self.zone))
    }
}

/// Whether a record's `value` for `field` passes `condition` (`matchesFilterCondition`,
/// RC-FILTER-BAR-3.1), reading instants in the system's time zone.
#[must_use]
pub fn matches_filter_condition(
    value: &FilterRecordValue,
    condition: &FilterCondition,
    field: &FilterField,
) -> bool {
    ConditionTest::new(condition, field).test(value, &system_zone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_numbers_only() {
        assert_eq!(plain_number(" 300 "), Some(300.0));
        assert_eq!(plain_number("-4.5"), Some(-4.5));
        assert_eq!(plain_number("2.5e2"), Some(250.0));
        assert_eq!(plain_number(".5"), Some(0.5));
        for text in ["1,000", "0x10", "Infinity", "1e999", "", ".", "e5"] {
            assert_eq!(plain_number(text), None, "{text}");
        }
    }

    // RC-FILTER-BAR-3.2: the default zone is the system's, which jiff reads only with its
    // `tz-system` feature. Naming the zone keeps the test off the host's own.
    #[cfg(unix)]
    #[test]
    fn the_system_zone_is_readable() {
        let zone = jiff::tz::TimeZone::try_system_with_tz_env(Some(b"Asia/Tokyo"))
            .expect("jiff reads the system's zone");
        assert_eq!(zone.iana_name(), Some("Asia/Tokyo"));
    }

    // RC-FILTER-BAR-3.1: an instant may name its zone with an offset, an annotation or both.
    #[test]
    fn a_time_with_only_a_zone_is_an_instant() {
        let zone = jiff::tz::TimeZone::get("America/New_York").expect("a known zone");
        for text in [
            "2026-03-01T12:00:00[Asia/Tokyo]",
            "2026-03-01T12:00:00+09:00",
            "2026-03-01T12:00:00+09:00[Asia/Tokyo]",
        ] {
            assert_eq!(record_day(text, &zone), Date::new(2026, 2, 28), "{text}");
        }
        // Without either it is the day written.
        let written = record_day("2026-03-01T12:00:00", &zone);
        assert_eq!(written, Date::new(2026, 3, 1));
    }

    #[test]
    fn folding_drops_case_and_accents() {
        assert_eq!(fold("Café"), "cafe");
        assert_eq!(fold("cafe\u{301}"), "cafe");
        assert_eq!(fold("Straße"), fold("STRASSE"));
    }
}
