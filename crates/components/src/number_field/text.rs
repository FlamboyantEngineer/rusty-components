//! How a number field writes and reads its decimal (RC-NUMBER-FIELD-2.2), after ui-components'
//! `decimal-locale.ts` in English: `,` groups thousands, `.` is the decimal sign.

use std::fmt::Write as _;

use super::decimal::{Decimal, DecimalError};

/// How the value is written: grouping and the fraction digits shown at least (`formatOptions`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Format {
    pub grouping: bool,
    pub min_fraction_digits: u32,
}

impl Default for Format {
    fn default() -> Self {
        Self {
            grouping: true,
            min_fraction_digits: 0,
        }
    }
}

/// The decimal's text: the whole part grouped by threes, then every fraction digit, padded with
/// zeros to the minimum. Nothing is rounded.
pub(crate) fn write(value: Decimal, format: Format) -> String {
    let canonical = value.to_string();
    let (sign, unsigned) = canonical
        .strip_prefix('-')
        .map_or(("", canonical.as_str()), |rest| ("-", rest));
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    let mut text = String::from(sign);
    for (index, digit) in whole.chars().enumerate() {
        if format.grouping && index > 0 && (whole.len() - index) % 3 == 0 {
            text.push(',');
        }
        text.push(digit);
    }
    let shown = fraction.len().max(format.min_fraction_digits as usize);
    if shown > 0 {
        text.push('.');
        let _ = write!(text, "{fraction:0<shown$}");
    }
    text
}

/// The decimal a reader's text spells, `Ok(None)` for empty text. It skips spaces and `,` that
/// group the whole part by threes (`6,000`), reads `−` as a minus, and refuses digits grouped as
/// no one writes them (`1,5`, `12,50`, a `,` after the point), so they never read as another
/// number.
pub(crate) fn read(text: &str) -> Result<Option<Decimal>, DecimalError> {
    let text: String = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| if c == '\u{2212}' { '-' } else { c })
        .collect();
    if text.is_empty() {
        return Ok(None);
    }
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    if fraction.contains(',') || !grouped_by_threes(whole) {
        return Err(DecimalError::Unreadable);
    }
    text.replace(',', "").parse().map(Some)
}

/// Whether the `,` in a whole part (with its sign) group it by threes: the first group holds one
/// to three digits, every later group three.
fn grouped_by_threes(whole: &str) -> bool {
    let digits = whole.trim_start_matches(['-', '+']);
    if !digits.contains(',') {
        return true;
    }
    let mut groups = digits.split(',');
    let first = groups.next().unwrap_or_default();
    (1..=3).contains(&first.len()) && groups.all(|group| group.len() == 3)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> Decimal {
        text.parse().unwrap()
    }

    // RC-NUMBER-FIELD-2.2: grouped whole part, every fraction digit, padded to the minimum.
    #[test]
    fn writes_grouped_text() {
        let format = Format::default();
        assert_eq!(write(d("6000"), format), "6,000");
        assert_eq!(write(d("-1234567.125"), format), "-1,234,567.125");
        assert_eq!(write(d("999"), format), "999");
        assert_eq!(
            write(d("9007199254740993"), format),
            "9,007,199,254,740,993"
        );
        let plain = Format {
            grouping: false,
            min_fraction_digits: 2,
        };
        assert_eq!(write(d("3.3"), plain), "3.30");
        assert_eq!(write(d("1.125"), plain), "1.125");
    }

    // RC-NUMBER-FIELD-2.2: reading skips grouping and refuses grouping no one writes.
    #[test]
    fn reads_text_and_refuses_odd_grouping() {
        assert_eq!(read(""), Ok(None));
        assert_eq!(read("  "), Ok(None));
        assert_eq!(read("6,000"), Ok(Some(d("6000"))));
        assert_eq!(read("\u{2212}12.5"), Ok(Some(d("-12.5"))));
        assert_eq!(read("1 000.5"), Ok(Some(d("1000.5"))));
        assert_eq!(read("1."), Ok(Some(d("1"))));
        for text in ["1,5", "12,50", "1,2345", "0.5,5", "-", ".", "abc"] {
            assert!(read(text).is_err(), "{text} should be unreadable");
        }
    }
}
