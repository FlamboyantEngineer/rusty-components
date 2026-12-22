//! How numbers are written, in English as ui-components' `en` strings and `Intl.NumberFormat`
//! write them: charts, tables and counts share these.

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
    use super::*;

    #[test]
    fn numbers_group_and_trim() {
        assert_eq!(number(1234.5), "1,234.5");
        assert_eq!(number(42.0), "42");
        assert_eq!(number(-0.0004), "-0.0004");
        assert_eq!(number(0.000_012_54), "0.0000125");
        assert_eq!(number(-1_000_000.125), "-1,000,000.125");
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
