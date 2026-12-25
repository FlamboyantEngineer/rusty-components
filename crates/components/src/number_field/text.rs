//! How a number field writes and reads its decimal (RC-NUMBER-FIELD-2.2), after ui-components'
//! `decimal-locale.ts` in English: `,` groups thousands, `.` is the decimal sign.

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
        text.push_str(fraction);
        // A format width would panic past 65,535.
        text.extend(std::iter::repeat_n('0', shown - fraction.len()));
    }
    text
}

/// The minus signs and dashes read as `-`: `−`, `‒`, `–` and the small and full-width hyphens.
const MINUS_SIGNS: [char; 5] = ['\u{2212}', '\u{2012}', '\u{2013}', '\u{fe63}', '\u{ff0d}'];

/// Whether `c` is skipped wherever it stands: spaces, direction marks and the byte order mark,
/// which come along with text copied from a page.
fn is_skipped(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{feff}')
}

/// The decimal a reader's text spells, `Ok(None)` for empty text. It skips spaces, direction
/// marks and `,` that group the whole part by threes (`6,000`), reads `−` and the dashes written
/// for it as a minus, and refuses digits grouped as
/// no one writes them (`1,5`, `12,50`, a `,` after the point), so they never read as another
/// number.
pub(crate) fn read(text: &str) -> Result<Option<Decimal>, DecimalError> {
    let text: String = text
        .chars()
        .filter(|c| !is_skipped(*c))
        .map(|c| if MINUS_SIGNS.contains(&c) { '-' } else { c })
        .collect();
    if text.is_empty() {
        return Ok(None);
    }
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    if fraction.contains(',') || !grouped_by_threes(whole) {
        return Err(DecimalError::Unreadable);
    }
    let mut text = text.replace(',', "");
    if text.contains('.') && text.contains(|c: char| c.is_ascii_digit()) {
        // Zeros at a fraction's end say nothing, however many there are; one stays behind the
        // point, which may have no digit before it (`.0`).
        text.truncate(text.trim_end_matches('0').len());
        if text.ends_with('.') {
            text.push('0');
        }
    }
    text.parse().map(Some)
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
        // RC-NUMBER-FIELD-1.1: also longer than a format width reaches.
        let long = write(Decimal::from_scaled(1, 70_000), format);
        assert_eq!(long.len(), 70_002);
        let padded = Format {
            min_fraction_digits: 70_000,
            ..format
        };
        assert_eq!(write(d("1"), padded).len(), 70_002);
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
        // Dashes written for a minus, and marks copied along with a number.
        for text in [
            "\u{2212}5",
            "\u{2012}5",
            "\u{2013}5",
            "\u{fe63}5",
            "\u{ff0d}5",
            "\u{200e}-5",
            "\u{200f}\u{61c}-5\u{feff}",
        ] {
            assert_eq!(read(text), Ok(Some(d("-5"))), "{text:?}");
        }
        let zeros = "0".repeat(40);
        assert_eq!(read(&format!("1.{zeros}")), Ok(Some(d("1"))));
        assert_eq!(read(&format!("0.{zeros}")), Ok(Some(d("0"))));
        for text in [".0", ".00", "-.0", &format!(".{zeros}")] {
            assert_eq!(read(text), Ok(Some(d("0"))), "{text}");
        }
        read(&format!(".{zeros}1")).expect_err("too many fraction digits are refused");
        for text in ["1,5", "12,50", "1,2345", "0.5,5", "-", ".", "abc"] {
            if let Ok(value) = read(text) {
                panic!("{text} should be unreadable, read {value:?}");
            }
        }
    }
}
