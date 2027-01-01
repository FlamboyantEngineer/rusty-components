//! How numbers are written, in English as ui-components' `en` strings and `Intl.NumberFormat`
//! write them: charts, tables and counts share these.

use crate::common::part::str_part;

/// Writes `value` with thousands separators and at most three decimals, trailing zeros dropped,
/// as `Intl.NumberFormat` does by default (`1,234.5`); a value too small for three decimals keeps
/// three significant digits (`0.0000125`).
#[cfg(feature = "data-views")]
pub(crate) fn number(value: f64) -> String {
    let magnitude = value.abs();
    if magnitude > 0.0 && magnitude < 0.001 && magnitude.is_finite() {
        let decimals = (-magnitude.log10().floor()) as usize + 2;
        return fixed(value, decimals.min(20), true);
    }
    fixed(value, 3, true)
}

/// The power of ten of `value`'s first digit, 0 for zero.
#[cfg(feature = "charts")]
fn order(value: f64) -> i32 {
    if value == 0.0 {
        0
    } else {
        value.abs().log10().floor() as i32
    }
}

/// Writes `value`, one of a chart's values whose highest and lowest are `span` apart: with three
/// decimals, with as many as a value below one needs to show three figures, or with as many as the
/// values need to differ (`1.0001` beside `1.0002`), up to 15 digits in all (RC-CHART-4.2;
/// `getValueFormat` in ui-components).
#[cfg(feature = "charts")]
pub(crate) fn number_in(value: f64, span: f64) -> String {
    let figures = |number: f64| {
        if number != 0.0 && number.abs() < 1.0 {
            2_i32.saturating_sub(order(number))
        } else {
            0
        }
    };
    let decimals = figures(value)
        .max(figures(span))
        .min(14_i32.saturating_sub(order(value)))
        .clamp(3, 20);
    fixed(value, decimals.unsigned_abs() as usize, true)
}

/// Writes a reading, a coordinate or a difference in full: up to 12 digits, enough to tell acquired
/// samples apart and too few to show rounding noise, with a power of ten below a millionth and from
/// 1e15 (RC-CHART-15.2; `getReadingFormat` in ui-components).
#[cfg(feature = "charts")]
pub(crate) fn reading(value: f64) -> String {
    let magnitude = value.abs();
    if value == 0.0 || !value.is_finite() {
        return fixed(value, 0, true);
    }
    if !(1e-6..1e15).contains(&magnitude) {
        return scientific(value, 12);
    }
    let rounded = format!("{value:.11e}");
    let decimals = 11_i32.saturating_sub(order(value)).clamp(0, 20);
    let rounded = rounded.parse().unwrap_or(value);
    fixed(rounded, decimals.unsigned_abs() as usize, true)
}

/// Writes `value` with `decimals` decimals, all kept: an axis label for a step with that many.
#[cfg(feature = "charts")]
pub(crate) fn number_with(value: f64, decimals: usize) -> String {
    fixed(value, decimals, false)
}

/// The decimals a tick step needs: 0 for 5, 1 for 0.5, 2 for 0.05, however many (`countDecimals`
/// in ui-components).
#[cfg(feature = "charts")]
pub(crate) fn step_decimals(step: f64) -> usize {
    if step.is_nan() || step <= 0.0 || !step.is_finite() {
        return 0;
    }
    let decimals = -(step.log10() + 1e-9).floor();
    if decimals <= 0.0 {
        0
    } else {
        decimals as usize
    }
}

/// The most decimals a step's multiples are written with; past them, 15 significant digits.
#[cfg(feature = "charts")]
pub(crate) const MOST_STEP_DECIMALS: usize = 100;

/// `value` as an axis of `step` labels it: with the step's decimals and `extra` more, or past
/// [`MOST_STEP_DECIMALS`] with 15 significant digits and a power of ten (`createLabelFormat` in
/// ui-components).
#[cfg(feature = "charts")]
pub(crate) fn step_label(value: f64, step: f64, extra: usize) -> String {
    let decimals = step_decimals(step);
    if decimals > MOST_STEP_DECIMALS {
        return scientific(value, 15);
    }
    number_with(value, decimals + extra)
}

/// `value` with at most `figures` significant digits and a power of ten: `1.25E308`.
#[cfg(feature = "charts")]
pub(crate) fn scientific(value: f64, figures: usize) -> String {
    let rounded = format!("{value:.*e}", figures.saturating_sub(1));
    let (digits, power) = rounded.split_once('e').unwrap_or((&rounded, "0"));
    let digits = if digits.contains('.') {
        digits.trim_end_matches('0').trim_end_matches('.')
    } else {
        digits
    };
    format!("{digits}E{power}")
}

/// A share of a whole as a percentage with at most `decimals` decimals (`12.5%`).
pub(crate) fn percent_with(share: f64, decimals: usize) -> String {
    format!("{}%", shown(share, 2, decimals, true))
}

/// `text`, a plain decimal number without a sign, times ten to the `shift`, rounded to `decimals`
/// decimals: a half goes up by the digits a reader sees, as `Intl.NumberFormat` rounds, not by the
/// binary value behind them (`1.0005` is a little less than it reads).
fn round_digits(text: &str, shift: usize, decimals: usize) -> String {
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    let point = whole.len() + shift;
    let kept = point + decimals;
    let mut digits: Vec<u8> = whole.bytes().chain(fraction.bytes()).collect();
    let up = digits.get(kept).is_some_and(|digit| *digit >= b'5');
    digits.resize(kept, b'0');
    let mut carry = up;
    for digit in digits.iter_mut().rev() {
        if !carry {
            break;
        }
        carry = *digit == b'9';
        *digit = if carry { b'0' } else { *digit + 1 };
    }
    let mut out = String::with_capacity(kept + 2);
    if carry {
        out.push('1');
    }
    out.extend(digits.iter().map(|digit| char::from(*digit)));
    let point = out.len() - decimals;
    let leading = str_part(&out, ..point)
        .find(|c| c != '0')
        .unwrap_or(point.saturating_sub(1));
    if decimals == 0 {
        str_part(&out, leading..).to_owned()
    } else {
        format!(
            "{}.{}",
            str_part(&out, leading..point),
            str_part(&out, point..)
        )
    }
}

pub(crate) fn fixed(value: f64, decimals: usize, trim: bool) -> String {
    shown(value, 0, decimals, trim)
}

/// `value` times ten to the `shift` with `decimals` decimals, those at the end that are zero
/// dropped with `trim`.
fn shown(value: f64, shift: usize, decimals: usize, trim: bool) -> String {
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
    let text = round_digits(&value.abs().to_string(), shift, decimals);
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let fraction = if trim {
        fraction.trim_end_matches('0')
    } else {
        fraction
    };
    let grouped = group_thousands(whole);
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

/// A whole count with a comma before every third digit from the right, as the widgets write counts
/// and `Intl.NumberFormat('en')` writes integers: `1234567` reads `1,234,567` (RC-FORMAT-1.1).
pub fn integer(value: u64) -> String {
    group_thousands(&value.to_string())
}

/// `digits`, a run of ASCII digits, with a comma before every third digit from the right
/// (`1234567` to `1,234,567`).
pub(crate) fn group_thousands(digits: &str) -> String {
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

/// `text`, a plain decimal number, with its whole part grouped by threes: `-1234.5678` to
/// `-1,234.5678`.
pub(crate) fn group_whole(text: &str) -> String {
    let (sign, digits) = text
        .strip_prefix('-')
        .map_or(("", text), |rest| ("-", rest));
    match digits.split_once('.') {
        Some((whole, fraction)) => format!("{sign}{}.{fraction}", group_thousands(whole)),
        None => format!("{sign}{}", group_thousands(digits)),
    }
}

#[cfg(test)]
mod integer_tests {
    // RC-FORMAT-1.1
    #[test]
    fn integers_group_their_thousands() {
        assert_eq!(super::integer(0), "0");
        assert_eq!(super::integer(999), "999");
        assert_eq!(super::integer(1_000), "1,000");
        assert_eq!(super::integer(1_234_567), "1,234,567");
        assert_eq!(super::integer(u64::MAX), "18,446,744,073,709,551,615");
    }
}

#[cfg(test)]
mod tests {
    #[cfg(any(feature = "charts", feature = "data-views"))]
    use super::*;

    #[cfg(feature = "data-views")]
    #[test]
    fn numbers_group_and_trim() {
        assert_eq!(number(1234.5), "1,234.5");
        assert_eq!(number(42.0), "42");
        assert_eq!(number(-0.0004), "-0.0004");
        assert_eq!(number(0.000_012_54), "0.0000125");
        assert_eq!(number(-1_000_000.125), "-1,000,000.125");
    }

    // RC-CHART-4.2: values read with the digits that tell them apart.
    #[cfg(feature = "charts")]
    #[test]
    fn chart_values_keep_the_digits_that_differ() {
        assert_eq!(number_in(0.0012, 0.0002), "0.0012");
        assert_eq!(number_in(0.0014, 0.0002), "0.0014");
        assert_eq!(number_in(0.0015, 0.0), "0.0015");
        assert_eq!(number_in(1.0001, 0.0001), "1.0001");
        assert_eq!(number_in(1000.0002, 0.0001), "1,000.0002");
        assert_eq!(number_in(1_234.567_89, 500.0), "1,234.568");
        assert_eq!(number_in(0.1 + 0.2, 0.0), "0.3");
        assert_eq!(number_in(-0.0, 1.0), "0");
        assert_eq!(number_in(1e18, 1e-9), "1,000,000,000,000,000,000");
        assert_eq!(number_in(f64::INFINITY, f64::NAN), "∞");
    }

    // RC-CHART-15.2: a reading keeps twelve digits, and a power of ten where it is tiny or huge.
    #[cfg(feature = "charts")]
    #[test]
    fn readings_keep_twelve_digits() {
        assert_eq!(reading(1.0001), "1.0001");
        assert_eq!(reading(-1_234.567_890_123_4), "-1,234.56789012");
        assert_eq!(reading(0.1 + 0.2), "0.3");
        assert_eq!(reading(0.0), "0");
        assert_eq!(reading(-0.0), "0");
        assert_eq!(reading(2.5e-7), "2.5E-7");
        assert_eq!(reading(-3e15), "-3E15");
        assert_eq!(reading(0.000_001), "0.000001");
        assert_eq!(reading(123_456_789_012_345.0), "123,456,789,012,000");
        assert_eq!(reading(f64::NEG_INFINITY), "-∞");
    }

    // RC-CHART-4.2: half values round away from zero by their decimal digits, as
    // `Intl.NumberFormat` rounds them.
    #[cfg(feature = "data-views")]
    #[test]
    fn halves_round_away_from_zero() {
        assert_eq!(number(1.0005), "1.001");
        assert_eq!(number(3.9995), "4");
        assert_eq!(number(-2.0005), "-2.001");
        assert_eq!(number(999.9995), "1,000");
        assert_eq!(number(0.3005), "0.301");
        assert_eq!(number(0.3004), "0.3");
    }

    #[cfg(feature = "charts")]
    #[test]
    fn half_labels_and_shares_round_away_from_zero() {
        assert_eq!(number_with(0.125, 2), "0.13");
        assert_eq!(number_with(1.0, 2), "1.00");
        assert_eq!(number_with(0.05, 1), "0.1");
        assert_eq!(percent_with(0.125, 0), "13%");
        assert_eq!(percent_with(0.285, 0), "29%");
        assert_eq!(percent_with(1e-9, 1), "0%");
    }

    #[cfg(feature = "charts")]
    #[test]
    fn axis_labels_and_shares() {
        assert_eq!(number_with(2.5, 2), "2.50");
        assert_eq!(step_decimals(0.25), 1);
        assert_eq!(step_decimals(0.2), 1);
        assert_eq!(step_decimals(5.0), 0);
        assert_eq!(percent_with(0.5, 1), "50%");
    }
}
