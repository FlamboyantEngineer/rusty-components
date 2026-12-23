//! How numbers are written, in English as ui-components' `en` strings and `Intl.NumberFormat`
//! write them: charts, tables and counts share these.

/// Writes `value` with thousands separators and at most three decimals, trailing zeros dropped,
/// as `Intl.NumberFormat` does by default (`1,234.5`); a value too small for three decimals keeps
/// three significant digits (`0.0000125`).
#[cfg(any(feature = "charts", feature = "data-views"))]
pub fn number(value: f64) -> String {
    let magnitude = value.abs();
    if magnitude > 0.0 && magnitude < 0.001 && magnitude.is_finite() {
        let decimals = (-magnitude.log10().floor()) as usize + 2;
        return fixed(value, decimals.min(20), true);
    }
    fixed(value, 3, true)
}

/// Writes `value` with `decimals` decimals, all kept: an axis label for a step with that many.
#[cfg(feature = "charts")]
pub fn number_with(value: f64, decimals: usize) -> String {
    fixed(value, decimals, false)
}

/// The decimals a tick step needs: 0 for 5, 1 for 0.5, 2 for 0.05.
#[cfg(feature = "charts")]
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
#[cfg(feature = "charts")]
pub fn percent(share: f64) -> String {
    percent_with(share, 0)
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
    let leading = out
        .get(..point)
        .unwrap_or_default()
        .find(|c| c != '0')
        .unwrap_or(point.saturating_sub(1));
    if decimals == 0 {
        out.get(leading..).unwrap_or_default().to_owned()
    } else {
        format!(
            "{}.{}",
            out.get(leading..point).unwrap_or_default(),
            out.get(point..).unwrap_or_default()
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

#[cfg(test)]
mod tests {
    #[cfg(any(feature = "charts", feature = "data-views"))]
    use super::*;

    #[cfg(any(feature = "charts", feature = "data-views"))]
    #[test]
    fn numbers_group_and_trim() {
        assert_eq!(number(1234.5), "1,234.5");
        assert_eq!(number(42.0), "42");
        assert_eq!(number(-0.0004), "-0.0004");
        assert_eq!(number(0.000_012_54), "0.0000125");
        assert_eq!(number(-1_000_000.125), "-1,000,000.125");
    }

    // RC-CHART-4.2: half values round away from zero by their decimal digits, as
    // `Intl.NumberFormat` rounds them.
    #[cfg(any(feature = "charts", feature = "data-views"))]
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
        assert_eq!(percent(0.125), "13%");
        assert_eq!(percent(0.285), "29%");
        assert_eq!(percent(1e-9), "0%");
    }

    #[cfg(feature = "charts")]
    #[test]
    fn axis_labels_and_shares() {
        assert_eq!(number_with(2.5, 2), "2.50");
        assert_eq!(step_decimals(0.25), 1);
        assert_eq!(step_decimals(0.2), 1);
        assert_eq!(step_decimals(5.0), 0);
        assert_eq!(percent(0.5), "50%");
    }
}
