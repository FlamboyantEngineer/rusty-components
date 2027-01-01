//! How a number field writes and reads its decimal (RC-NUMBER-FIELD-2.2), after ui-components'
//! `decimal-locale.ts` in English: `,` groups thousands, `.` is the decimal sign.

use super::decimal::{Decimal, DecimalError, Rounding};

/// How the value is written: grouping and the fraction digits shown at least (`formatOptions`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Format {
    pub grouping: bool,
    pub min_fraction_digits: u32,
    /// The fraction digits shown at most; the value keeps the rest.
    pub max_fraction_digits: Option<u32>,
    /// The significant digits shown at most; the whole part always shows whole.
    pub significant_digits: Option<u32>,
    /// The significant digits the value's type is good for, unless the caller says others.
    pub type_digits: Option<u32>,
    /// The number was converted from another unit, so its digits may have no end.
    pub converted: bool,
}

/// Fraction digits past which a converted number shows only [`CONVERTED_DIGITS`].
const LONG_FRACTION: u32 = 15;
/// The significant digits shown of a converted number that does not end.
const CONVERTED_DIGITS: u32 = 10;

impl Format {
    /// The value as the reader sees it (RC-NUMBER-FIELD-7.3).
    pub fn rounded(&self, value: Decimal) -> Decimal {
        let endless = self.converted && value.fraction_digits() > LONG_FRACTION;
        let own = if endless {
            Some(CONVERTED_DIGITS)
        } else {
            self.type_digits
                .filter(|_| self.max_fraction_digits.is_none())
        };
        let digits = self.significant_digits.or(own);
        let value = digits.map_or(value, |digits| value.round_significant(digits));
        self.max_fraction_digits
            .map_or(value, |digits| value.round(digits, Rounding::HalfExpand))
    }
}

impl Default for Format {
    fn default() -> Self {
        Self {
            grouping: true,
            min_fraction_digits: 0,
            max_fraction_digits: None,
            significant_digits: None,
            type_digits: None,
            converted: false,
        }
    }
}

/// The decimal's text: the whole part grouped by threes, then every fraction digit, padded with
/// zeros to the minimum. Nothing is rounded unless the format says so.
pub(crate) fn write(value: Decimal, format: Format) -> String {
    let value = format.rounded(value);
    let mut text = value.to_string();
    if format.grouping {
        text = crate::format::group_whole(&text);
    }
    let digits = value.fraction_digits();
    if digits == 0 && format.min_fraction_digits > 0 {
        text.push('.');
    }
    text.extend((digits..format.min_fraction_digits).map(|_| '0'));
    text
}

/// The minus signs and dashes read as `-`: `−`, `‒`, `–` and the small and full-width hyphens.
const MINUS_SIGNS: [char; 5] = ['\u{2212}', '\u{2012}', '\u{2013}', '\u{fe63}', '\u{ff0d}'];

/// Whether `c` is skipped wherever it stands: spaces, direction marks and the byte order mark,
/// which come along with text copied from a page.
fn is_skipped(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{feff}')
}

/// [`read`] for a field that takes a decimal comma: the only `,` of a text without a `.` is the
/// decimal sign (RC-NUMBER-FIELD-2.9).
pub(crate) fn read_with(text: &str, decimal_comma: bool) -> Result<Option<Decimal>, DecimalError> {
    if decimal_comma && !text.contains('.') && text.matches(',').count() == 1 {
        read(&text.replace(',', "."))
    } else {
        read(text)
    }
}

/// The decimal a reader's text spells, `Ok(None)` for text without a sign or a digit. It skips
/// spaces, direction marks, `,` that group the whole part (`6,000`, `12,34,567`) and `,` after the
/// number, which come along from a list (`21000,`), reads `−` and the dashes written
/// for it as a minus, and refuses digits grouped as
/// no one writes them (`1,5`, `12,50`, a `,` after the point) and a `,` before them (`,5`), so they never read as another
/// number.
pub(crate) fn read(text: &str) -> Result<Option<Decimal>, DecimalError> {
    let text: String = text
        .chars()
        .filter(|c| !is_skipped(*c))
        .map(|c| if MINUS_SIGNS.contains(&c) { '-' } else { c })
        .collect();
    // `,5` is half to a reader who writes a decimal comma, and five to nobody.
    if text.trim_start_matches(['-', '+']).starts_with(',')
        && text.contains(|c: char| c.is_ascii_digit())
    {
        return Err(DecimalError::Unreadable);
    }
    let digits = |text: &str| {
        let digit = |c: char| c.is_ascii_digit();
        text.find(digit).zip(text.rfind(digit))
    };
    let number = digits(&text);
    let inside = |at: usize| number.is_some_and(|(first, last)| first < at && at < last);
    let text: String = text
        .char_indices()
        .filter(|(at, c)| *c != ',' || inside(*at))
        .map(|(_, c)| c)
        .collect();
    if text.is_empty() {
        return Ok(None);
    }
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    if fraction.contains(',') || !grouped(whole) {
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

/// Whether the `,` in a whole part (with its sign) group it as someone writes numbers: the last
/// group holds three digits, those before it two or three, the first one to three.
fn grouped(whole: &str) -> bool {
    let digits = whole.trim_start_matches(['-', '+']);
    let mut groups = digits.split(',').map(str::len);
    let (Some(first), Some(last)) = (groups.next(), groups.next_back()) else {
        return true;
    };
    (1..=3).contains(&first) && last == 3 && groups.all(|middle| (2..=3).contains(&middle))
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
            ..format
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
        // A comma after the number, and Indian grouping.
        for (text, value) in [
            ("21000,", "21000"),
            ("1,234,", "1234"),
            ("1.5,", "1.5"),
            ("12,34,567", "1234567"),
            ("1,23,456.5", "123456.5"),
        ] {
            assert_eq!(read(text), Ok(Some(d(value))), "{text}");
        }
        assert_eq!(read(", ,"), Ok(None));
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
        for text in [
            ",5", "-,5", ", 5", "1,5", "12,50", "1,2345", "1234,567", "1,2,345", "1,,234", "0.5,5",
            "-", ".", "abc",
        ] {
            if let Ok(value) = read(text) {
                panic!("{text} should be unreadable, read {value:?}");
            }
        }
    }
}
