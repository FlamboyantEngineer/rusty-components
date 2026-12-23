//! JSON numbers as exact decimals (ui-components `json-decimal.ts`): the significant digits and
//! where the point goes, never rounded to a float nor expanded by the exponent.

use std::cmp::Ordering;

/// A number: `sign` (-1, 0 or 1), its significant `digits` with no leading or trailing zeros, and
/// the point after `places` of them (negative or past the end for small or large numbers).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Decimal {
    pub sign: i8,
    pub digits: String,
    pub places: i64,
}

impl Decimal {
    /// Whether it has no fraction.
    pub(crate) fn is_integer(&self) -> bool {
        i64::try_from(self.digits.len()).is_ok_and(|digits| self.places >= digits)
    }
}

/// An exponent too large to add exactly is already beyond any bound a schema can spell, so only
/// its direction counts.
fn read_exponent(text: &str) -> i64 {
    let negative = text.starts_with('-');
    let digits = text.trim_start_matches(['+', '-']);
    match digits.parse::<i64>() {
        Ok(value) if negative => -value,
        Ok(value) => value,
        Err(_) if negative => i64::MIN / 2,
        Err(_) => i64::MAX / 2,
    }
}

/// Reads a JSON number token (or a number's decimal spelling) without rounding it.
pub(crate) fn read_decimal(text: &str) -> Decimal {
    let (mantissa, exponent) = text.split_once(['e', 'E']).unwrap_or((text, "0"));
    let negative = mantissa.starts_with('-');
    let unsigned = mantissa.trim_start_matches('-');
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    let digits = format!("{whole}{fraction}");
    let Some(first_index) = digits.find(|c: char| ('1'..='9').contains(&c)) else {
        return Decimal {
            sign: 0,
            digits: String::new(),
            places: 0,
        };
    };
    let whole_len = i64::try_from(whole.len()).unwrap_or(i64::MAX / 2);
    let first = i64::try_from(first_index).unwrap_or(0);
    Decimal {
        sign: if negative { -1 } else { 1 },
        digits: digits
            .get(first_index..)
            .unwrap_or_default()
            .trim_end_matches('0')
            .to_owned(),
        places: (whole_len - first).saturating_add(read_exponent(exponent)),
    }
}

/// Orders two decimals.
pub(crate) fn compare(value: &Decimal, other: &Decimal) -> Ordering {
    let sign = |ordering: Ordering| {
        if value.sign < 0 {
            ordering.reverse()
        } else {
            ordering
        }
    };
    value
        .sign
        .cmp(&other.sign)
        .then_with(|| sign(value.places.cmp(&other.places)))
        .then_with(|| sign(value.digits.cmp(&other.digits)))
}

/// Orders a decimal against a schema bound, read by its decimal spelling; an infinite bound is
/// beyond every number.
pub(crate) fn compare_to_bound(value: &Decimal, bound: f64) -> Ordering {
    if bound.is_nan() {
        return Ordering::Equal;
    }
    if bound.is_infinite() {
        return if bound > 0.0 {
            Ordering::Less
        } else {
            Ordering::Greater
        };
    }
    compare(value, &read_decimal(&format!("{bound}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-CODE-EDITOR-13.1
    #[test]
    fn decimals_keep_their_digits() {
        let read = |text| {
            let decimal = read_decimal(text);
            (decimal.sign, decimal.digits, decimal.places)
        };
        assert_eq!(read("-0.00"), (0, String::new(), 0));
        assert_eq!(read("120.50"), (1, "1205".to_owned(), 3));
        assert_eq!(read("-0.05e2"), (-1, "5".to_owned(), 1));
        assert_eq!(read("1e99999999999999999999").2, i64::MAX / 2 + 1);
        assert!(read_decimal("1.0e1").is_integer());
        assert!(!read_decimal("12.5").is_integer());
        assert!(read_decimal("1e400").is_integer());
        assert_eq!(
            compare_to_bound(&read_decimal("20.000000000000000001"), 20.0),
            Ordering::Greater
        );
        assert_eq!(compare_to_bound(&read_decimal("-3"), -2.5), Ordering::Less);
        assert_eq!(compare_to_bound(&read_decimal("0.1"), 0.1), Ordering::Equal);
        assert_eq!(
            compare_to_bound(&read_decimal("1e400"), f64::INFINITY),
            Ordering::Less
        );
    }
}
