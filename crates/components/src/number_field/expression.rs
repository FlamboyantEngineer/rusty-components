//! Reads what a person types for a number: a sum, a product, a fraction, with units and constants
//! (RC-NUMBER-FIELD-9), such as `2in + 3mm`, `1 1/2 in` or `pi/2 rad`.

use std::fmt;

use super::decimal::{Decimal, DecimalError, MAX_DIGITS};
use super::text;
use super::unit::{NumberUnit, settled};
use crate::common::part::str_part;
use crate::strings;

/// How deep brackets and signs can go.
const DEEPEST: usize = 32;
/// π, to the digits a quotient is worked out to.
const PI: Decimal = Decimal::from_scaled(314_159_265_358_979_323_846_264, 23);
/// A full turn in radians.
const TAU: Decimal = Decimal::from_scaled(628_318_530_717_958_647_692_529, 23);

/// Why a text is no number. [`Display`](fmt::Display) says it for a person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NumberExpressionError {
    /// Where in the text, in bytes.
    pub at: usize,
    /// What is wrong there.
    pub problem: NumberExpressionProblem,
}

/// What is wrong with a typed number.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum NumberExpressionProblem {
    /// This is no number or sign, or not in this place. Holds its first characters.
    Unexpected(String),
    /// This is none of the units.
    UnknownUnit {
        /// The word typed.
        word: String,
        /// The symbols of the units there are, with commas between them.
        known: String,
    },
    /// The text ends where a number has to follow.
    Unfinished,
    /// A bracket is not closed.
    Unclosed,
    /// There are too many brackets or signs inside each other.
    TooDeep,
    /// Something is divided by zero.
    DividedByZero,
    /// A number without a unit is divided by an amount with one.
    DividedByUnit,
    /// Both sides of a product have a unit.
    UnitTwice,
    /// A unit with a zero of its own, such as a temperature, is added up or multiplied.
    UnitAlone(String),
    /// The result, or a number in the text, has more digits than a [`Decimal`] holds.
    TooLong,
}

impl fmt::Display for NumberExpressionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use NumberExpressionProblem as Problem;
        match &self.problem {
            Problem::Unexpected(word) => f.write_str(&strings::expression_unexpected(word)),
            Problem::UnknownUnit { word, known } => {
                f.write_str(&strings::expression_unknown_unit(word, known))
            }
            Problem::Unfinished => f.write_str(strings::EXPRESSION_UNFINISHED),
            Problem::Unclosed => f.write_str(strings::EXPRESSION_UNCLOSED),
            Problem::TooDeep => f.write_str(strings::EXPRESSION_TOO_DEEP),
            Problem::DividedByZero => f.write_str(strings::EXPRESSION_DIVIDED_BY_ZERO),
            Problem::DividedByUnit => f.write_str(strings::EXPRESSION_DIVIDED_BY_UNIT),
            Problem::UnitTwice => f.write_str(strings::EXPRESSION_UNIT_TWICE),
            Problem::UnitAlone(unit) => f.write_str(&strings::expression_unit_alone(unit)),
            Problem::TooLong => f.write_str(strings::NUMBER_TOO_LONG),
        }
    }
}

impl std::error::Error for NumberExpressionError {}

/// How [`read_number_expression`] reads a text.
#[derive(Clone, Copy, Debug, Default)]
pub struct NumberReader<'a> {
    /// The units a reader may type.
    pub units: &'a [NumberUnit<'a>],
    /// The unit of the result, and of a number typed without one.
    pub unit: NumberUnit<'a>,
    /// A single `,` in a number is its decimal sign.
    pub decimal_comma: bool,
}

/// The number `text` spells, in the reader's own unit: numbers and units, `+ − × /`, brackets,
/// fractions, exponents (`1e-3`) and the constants `pi` and `tau`. Capital and small letters are
/// alike, except between units that differ by nothing else.
///
/// ```
/// use rusty_components::{LENGTH_UNITS, NumberReader, NumberUnit, read_number_expression};
/// let reader = NumberReader {
///     units: &LENGTH_UNITS,
///     unit: NumberUnit::MM,
///     decimal_comma: false,
/// };
/// let number = |text: &str| read_number_expression(text, reader).map(|number| number.to_string());
/// assert_eq!(number("2in + 3mm").as_deref(), Ok("53.8"));
/// assert_eq!(number("1 1/2 in").as_deref(), Ok("38.1"));
/// assert_eq!(number("2 miles").unwrap_err().at, 2);
/// ```
///
/// # Errors
///
/// [`NumberExpressionError`] when it spells none.
pub fn read_number_expression(
    text: &str,
    reader: NumberReader<'_>,
) -> Result<Decimal, NumberExpressionError> {
    let mut rest = Rest {
        text: text.trim_start(),
        length: text.len(),
        reader,
        depth: 0,
    };
    let value = rest.sum()?;
    if !rest.text.is_empty() {
        return Err(rest.unexpected());
    }
    let own = reader.unit;
    let number = match value {
        Value::Plain(number) => Some(settled(number)),
        Value::Typed(number, unit) if unit == own => Some(settled(number)),
        Value::Typed(number, unit) => unit
            .reference_of(settled(number))
            .and_then(|amount| own.at_reference(settled(amount))),
        Value::Amount(amount) => own.at_reference(settled(amount)),
    };
    number.ok_or_else(|| error(0, NumberExpressionProblem::TooLong))
}

/// A number, or an amount in the reference unit.
#[derive(Clone, Copy)]
enum Value<'a> {
    Plain(Decimal),
    /// So many of a unit, as it was typed.
    Typed(Decimal, NumberUnit<'a>),
    Amount(Decimal),
}

/// A value once it is part of a sum or a product: whether it has a unit, and how much it is.
#[derive(Clone, Copy)]
struct Term {
    has_unit: bool,
    amount: Decimal,
}

impl Term {
    fn value<'a>(self) -> Value<'a> {
        if self.has_unit {
            Value::Amount(self.amount)
        } else {
            Value::Plain(self.amount)
        }
    }
}

/// What is still to be read.
struct Rest<'a> {
    text: &'a str,
    /// How long the whole text is.
    length: usize,
    reader: NumberReader<'a>,
    depth: usize,
}

fn error(at: usize, problem: NumberExpressionProblem) -> NumberExpressionError {
    NumberExpressionError { at, problem }
}

type Read<T> = Result<T, NumberExpressionError>;

impl<'a> Rest<'a> {
    fn skip(&mut self, bytes: usize) {
        self.text = str_part(self.text, bytes..).trim_start();
    }

    /// Takes the next sign when it is one of `signs`.
    fn take(&mut self, signs: &[char]) -> Option<char> {
        let next = self.text.chars().next().filter(|c| signs.contains(c))?;
        self.skip(next.len_utf8());
        Some(next)
    }

    /// Takes a plus or a minus, and says whether it is a minus.
    fn take_sign(&mut self) -> Option<bool> {
        let minus = ['-', '\u{2212}', '\u{2012}', '\u{2013}'];
        if self.take(&['+']).is_some() {
            Some(false)
        } else {
            self.take(&minus).map(|_| true)
        }
    }

    fn at(&self) -> usize {
        self.length - self.text.len()
    }

    fn unexpected(&self) -> NumberExpressionError {
        let word: String = self
            .text
            .chars()
            .take_while(|c| !c.is_whitespace())
            .take(12)
            .collect();
        let problem = if word.is_empty() {
            NumberExpressionProblem::Unfinished
        } else {
            NumberExpressionProblem::Unexpected(word)
        };
        error(self.at(), problem)
    }

    /// `value` as part of a sum or a product, read from `at`.
    fn term(value: Value<'a>, at: usize) -> Read<Term> {
        let (has_unit, amount) = match value {
            Value::Plain(number) => (false, Some(number)),
            Value::Amount(amount) => (true, Some(amount)),
            Value::Typed(number, unit) => {
                let factor = unit.plain_factor().ok_or_else(|| {
                    let symbol = unit.symbol().to_owned();
                    error(at, NumberExpressionProblem::UnitAlone(symbol))
                })?;
                (true, number.multiplied(factor))
            }
        };
        let amount = amount.ok_or_else(|| error(at, NumberExpressionProblem::TooLong))?;
        Ok(Term { has_unit, amount })
    }

    /// The amount of a term beside one with a unit: a number without one is in the reader's own.
    fn amount(&self, term: Term, at: usize) -> Read<Decimal> {
        if term.has_unit {
            Ok(term.amount)
        } else {
            let own = Value::Typed(term.amount, self.reader.unit);
            Self::term(own, at).map(|term| term.amount)
        }
    }

    fn sum(&mut self) -> Read<Value<'a>> {
        let from = self.at();
        let mut sum = self.product()?;
        while let Some(minus) = self.take_sign() {
            let at = self.at();
            let next = self.product()?;
            let (mut a, mut b) = (Self::term(sum, from)?, Self::term(next, at)?);
            let has_unit = a.has_unit || b.has_unit;
            if has_unit {
                a.amount = self.amount(a, from)?;
                b.amount = self.amount(b, at)?;
            }
            let by = if minus { -b.amount } else { b.amount };
            let amount = a.amount.added(by);
            let amount = amount.ok_or_else(|| error(at, NumberExpressionProblem::TooLong))?;
            sum = Term { has_unit, amount }.value();
        }
        Ok(sum)
    }

    fn product(&mut self) -> Read<Value<'a>> {
        let from = self.at();
        let mut product = self.signed()?;
        while let Some(sign) = self.take(&['*', '×', '·', '/', '÷']) {
            let at = self.at();
            let next = self.signed()?;
            let divides = matches!(sign, '/' | '÷');
            // 3/4in are three quarters of an inch.
            if divides
                && let (Value::Plain(a), Value::Typed(b, unit)) = (product, next)
                && b != Decimal::ZERO
            {
                let quotient = a.divided(b);
                let quotient =
                    quotient.ok_or_else(|| error(at, NumberExpressionProblem::TooLong))?;
                product = Value::Typed(quotient, unit);
                continue;
            }
            let (a, b) = (Self::term(product, from)?, Self::term(next, at)?);
            let problem = match (divides, a.has_unit, b.has_unit) {
                (true, ..) if b.amount == Decimal::ZERO => {
                    Some(NumberExpressionProblem::DividedByZero)
                }
                (true, false, true) => Some(NumberExpressionProblem::DividedByUnit),
                (false, true, true) => Some(NumberExpressionProblem::UnitTwice),
                (true | false, ..) => None,
            };
            if let Some(problem) = problem {
                return Err(error(at, problem));
            }
            let amount = if divides {
                a.amount.divided(b.amount)
            } else {
                a.amount.multiplied(b.amount)
            };
            let amount = amount.ok_or_else(|| error(at, NumberExpressionProblem::TooLong))?;
            product = Term {
                has_unit: a.has_unit != b.has_unit,
                amount,
            }
            .value();
        }
        Ok(product)
    }

    fn signed(&mut self) -> Read<Value<'a>> {
        self.depth += 1;
        if self.depth > DEEPEST {
            return Err(error(self.at(), NumberExpressionProblem::TooDeep));
        }
        let value = if let Some(minus) = self.take_sign() {
            match self.signed()? {
                value if !minus => value,
                Value::Plain(number) => Value::Plain(-number),
                Value::Typed(number, unit) => Value::Typed(-number, unit),
                Value::Amount(amount) => Value::Amount(-amount),
            }
        } else if self.text.starts_with('(') {
            let at = self.at();
            self.skip(1);
            let value = self.sum()?;
            if self.take(&[')']).is_none() {
                let problem = if self.text.is_empty() {
                    error(at, NumberExpressionProblem::Unclosed)
                } else {
                    self.unexpected()
                };
                return Err(problem);
            }
            self.with_unit(value)?
        } else if let Some(constant) = self.constant() {
            self.with_unit(Value::Plain(constant))?
        } else {
            let number = self.number()?;
            self.with_unit(Value::Plain(number))?
        };
        self.depth -= 1;
        Ok(value)
    }

    /// Takes `pi` or `tau`.
    fn constant(&mut self) -> Option<Decimal> {
        let word = self.word();
        if self.unit().is_some() {
            return None;
        }
        let constant = match word.to_lowercase().as_str() {
            "pi" | "π" => PI,
            "tau" | "τ" => TAU,
            _ => return None,
        };
        self.skip(word.len());
        Some(constant)
    }

    /// The letters the text goes on with.
    fn word(&self) -> &'a str {
        let end = self.text.find(|c: char| !c.is_alphabetic());
        str_part(self.text, ..end.unwrap_or(self.text.len()))
    }

    /// A number with its exponent, or a whole number and a fraction (`1 1/2`).
    fn number(&mut self) -> Read<Decimal> {
        let at = self.at();
        let end = |text: &str, part: fn(char) -> bool| {
            text.find(|c: char| !part(c)).unwrap_or(text.len())
        };
        let digits = str_part(
            self.text,
            ..end(self.text, |c| c.is_ascii_digit() || matches!(c, '.' | ',')),
        );
        if !digits.contains(|c: char| c.is_ascii_digit()) {
            return Err(self.unexpected());
        }
        let number = match text::read_with(digits, self.reader.decimal_comma) {
            Ok(Some(number)) => number,
            Ok(None) | Err(DecimalError::Unreadable) => return Err(self.unexpected()),
            Err(DecimalError::TooLong) => {
                return Err(error(at, NumberExpressionProblem::TooLong));
            }
        };
        let after = str_part(self.text, digits.len()..);
        // An `e` with digits after it is an exponent, not a unit.
        if let Some(exponent) = after.strip_prefix(['e', 'E']) {
            let sign = usize::from(exponent.starts_with(['+', '-']));
            let digits_end = sign + end(str_part(exponent, sign..), |c| c.is_ascii_digit());
            if digits_end > sign {
                let power = str_part(exponent, ..digits_end).parse().ok();
                // A decimal holds 36 digits, after the point too: a finer exponent is too long.
                let number = power
                    .and_then(|power| number.shifted(power))
                    .filter(|number| {
                        usize::try_from(number.fraction_digits())
                            .is_ok_and(|scale| scale <= MAX_DIGITS)
                    });
                self.skip(digits.len() + 1 + digits_end);
                return number.ok_or_else(|| error(at, NumberExpressionProblem::TooLong));
            }
        }
        self.skip(digits.len());
        if after.starts_with(char::is_whitespace)
            && digits.bytes().all(|byte| byte.is_ascii_digit())
            && let Some(fraction) = self.fraction()
        {
            return number
                .added(fraction)
                .ok_or_else(|| error(at, NumberExpressionProblem::TooLong));
        }
        Ok(number)
    }

    /// Takes a fraction of two whole numbers, `1/2`.
    fn fraction(&mut self) -> Option<Decimal> {
        let whole = |text: &'a str| {
            let end = text.find(|c: char| !c.is_ascii_digit());
            text.split_at(end.unwrap_or(text.len()))
        };
        let (over, rest) = whole(self.text);
        let (under, rest) = whole(rest.trim_start().strip_prefix('/')?.trim_start());
        let fraction = over.parse::<Decimal>().ok()?.divided(under.parse().ok()?)?;
        self.skip(self.text.len() - rest.len());
        Some(fraction)
    }

    /// The unit the text goes on with and how long its name is: the longest that fits, in the
    /// letters as typed before other ones.
    fn unit(&self) -> Option<(NumberUnit<'a>, usize)> {
        let named = |fits: fn(&str, &str) -> Option<usize>| {
            let units = self.reader.units.iter();
            let found: Vec<(NumberUnit<'a>, usize)> = units
                .flat_map(|unit| unit.names().map(move |name| (*unit, name)))
                .filter_map(|(unit, name)| Some((unit, fits(self.text, name)?)))
                .filter(|(_, length)| {
                    // Not the first letters of a longer word.
                    let (name, after) = self.text.split_at(*length);
                    !(name.ends_with(char::is_alphabetic) && after.starts_with(char::is_alphabetic))
                })
                .collect();
            let longest = found.iter().map(|(_, length)| *length).max()?;
            let mut longest = found.into_iter().filter(|(_, length)| *length == longest);
            let first = longest.next()?;
            // Two units that the letters fit alike, such as `mW` and `MW` for `mw`: neither.
            longest.all(|(unit, _)| unit == first.0).then_some(first)
        };
        named(|text, name| (!name.is_empty() && text.starts_with(name)).then_some(name.len()))
            .or_else(|| named(prefix_in_any_case))
    }

    /// `value` times the constant and with the unit that follow it, where they do.
    fn with_unit(&mut self, mut value: Value<'a>) -> Read<Value<'a>> {
        let mut at = self.at();
        // `2 pi`: each constant multiplies the number. Zero never grows too long, so the run of
        // constants is bounded as brackets are.
        let mut constants = 0;
        while let Value::Plain(number) = value
            && let Some(constant) = self.constant()
        {
            constants += 1;
            if self.depth + constants > DEEPEST {
                return Err(error(at, NumberExpressionProblem::TooDeep));
            }
            let number = number.multiplied(constant);
            value =
                Value::Plain(number.ok_or_else(|| error(at, NumberExpressionProblem::TooLong))?);
            at = self.at();
        }
        match (self.unit(), value) {
            (Some((unit, length)), Value::Plain(number)) => {
                self.skip(length);
                Ok(Value::Typed(number, unit))
            }
            (Some(_), Value::Typed(..) | Value::Amount(_)) => Err(self.unexpected()),
            (None, value) => {
                let word = self.word();
                if word.is_empty() {
                    return Ok(value);
                }
                if self.reader.units.is_empty() {
                    return Err(self.unexpected());
                }
                let known: Vec<&str> = self.reader.units.iter().map(NumberUnit::symbol).collect();
                let problem = NumberExpressionProblem::UnknownUnit {
                    word: word.chars().take(12).collect(),
                    known: known.join(", "),
                };
                Err(error(at, problem))
            }
        }
    }
}

/// How many bytes of `text` spell `name` in capital or small letters.
fn prefix_in_any_case(text: &str, name: &str) -> Option<usize> {
    let mut rest = text.chars();
    for wanted in name.chars() {
        let found = rest.next()?;
        if !found.to_lowercase().eq(wanted.to_lowercase()) {
            return None;
        }
    }
    let length = text.len() - rest.as_str().len();
    (length > 0).then_some(length)
}

#[cfg(test)]
mod tests {
    use super::super::unit::{ANGLE_UNITS, LENGTH_UNITS};
    use super::*;

    fn read<'a>(
        text: &str,
        units: &'a [NumberUnit<'a>],
        unit: NumberUnit<'a>,
    ) -> Result<String, NumberExpressionError> {
        let reader = NumberReader {
            units,
            unit,
            decimal_comma: false,
        };
        read_number_expression(text, reader).map(|number| number.to_string())
    }

    fn mm(text: &str) -> Result<String, NumberExpressionError> {
        read(text, &LENGTH_UNITS, NumberUnit::MM)
    }

    // RC-NUMBER-FIELD-9.1, RC-NUMBER-FIELD-9.2: sums, products, fractions, exponents and mixed
    // units, exactly.
    #[test]
    fn reads_sums_products_and_units() {
        for (text, number) in [
            ("1in", "25.4"),
            ("2in+3mm", "53.8"),
            (" 2 IN - 100 mil ", "48.26"),
            ("1\" + 0.5 cm", "30.4"),
            ("-(1in + 1mm) / 2", "-13.2"),
            ("(1 + 1)in", "50.8"),
            ("3 * 2.5mm + 250um", "7.75"),
            ("1ft / 12", "25.4"),
            ("10 - 2 - 3", "5"),
            ("2 + 3 × 4", "14"),
            ("6in / 2in", "3"),
            ("3/4in", "19.05"),
            ("1/2 in", "12.7"),
            ("1 1/2 in", "38.1"),
            ("1 + 1/2in", "13.7"),
            ("0.1 + 0.2", "0.3"),
            ("1e-3 m", "1"),
            ("2.5E2", "250"),
            ("1,000 + 1", "1001"),
            ("1/3 * 3", "1"),
            ("−5 mm", "-5"),
        ] {
            assert_eq!(mm(text).as_deref(), Ok(number), "{text}");
        }
        // A number without a unit is in the field's own.
        let own = |text, unit| read(text, &LENGTH_UNITS, unit);
        assert_eq!(own("25.4mm+1", NumberUnit::INCH).as_deref(), Ok("2"));
        assert_eq!(own("50*2", NumberUnit::MIL).as_deref(), Ok("100"));
        assert_eq!(read("5+1", &[], NumberUnit::default()).as_deref(), Ok("6"));
    }

    // RC-NUMBER-FIELD-9.2: angles, with the constants a reader writes them by.
    #[test]
    fn reads_angles_and_constants() {
        let degrees = |text| read(text, &ANGLE_UNITS, NumberUnit::DEGREE);
        for (text, number) in [
            ("90/4", "22.5"),
            ("90deg", "90"),
            ("45° + 15deg", "60"),
            ("pi/2 rad", "90"),
            ("2 pi rad", "360"),
            ("π rad", "180"),
            ("tau rad / 4", "90"),
            ("1/4 turn", "90"),
        ] {
            assert_eq!(degrees(text).as_deref(), Ok(number), "{text}");
        }
        // Constants after numbers in a long sum leave the depth as it was.
        let long = vec!["0 pi"; 40].join(" + ");
        assert_eq!(degrees(&format!("{long} rad")).as_deref(), Ok("0"));
        let radians = read("180°", &ANGLE_UNITS, NumberUnit::RADIAN).unwrap();
        assert!(radians.starts_with("3.14159265358979"), "{radians}");
    }

    // RC-NUMBER-FIELD-9.3: an error says what is wrong and where.
    #[test]
    fn an_error_says_what_and_where() {
        use NumberExpressionProblem as Problem;
        let error = |text: &str| {
            let error = mm(text).unwrap_err();
            (error.at, error.problem)
        };
        assert_eq!(error("  2in + é3"), (8, Problem::Unexpected("é3".into())));
        assert_eq!(error("2in +"), (5, Problem::Unfinished));
        assert_eq!(error(""), (0, Problem::Unfinished));
        assert_eq!(error("1 + (2in "), (4, Problem::Unclosed));
        assert_eq!(error("4 / 0"), (4, Problem::DividedByZero));
        assert_eq!(error("1in * 2in"), (6, Problem::UnitTwice));
        assert_eq!(error("1/(1in+1mm)"), (2, Problem::DividedByUnit));
        assert_eq!(error("1in 2"), (4, Problem::Unexpected("2".into())));
        assert_eq!(error("1in mm"), (4, Problem::Unexpected("mm".into())));
        assert_eq!(error("1.2.3").1, Problem::Unexpected("1.2.3".into()));
        assert_eq!(error("1,5").1, Problem::Unexpected("1,5".into()));
        assert_eq!(error(&"(".repeat(100_000)).1, Problem::TooDeep);
        assert_eq!(
            error(&format!("0{}", " pi".repeat(100_000))).1,
            Problem::TooDeep
        );
        assert_eq!(error(&"9".repeat(400)).1, Problem::TooLong);
        assert_eq!(error("1e999").1, Problem::TooLong);
        // A decimal holds 36 digits after the point, as plain text does: a finer exponent is too
        // long instead of a text of millions of digits.
        assert_eq!(error("1e-37").1, Problem::TooLong);
        assert_eq!(error("1e-99999999").1, Problem::TooLong);
        assert_eq!(
            mm("1.5e-35").as_deref(),
            Ok("0.000000000000000000000000000000000015")
        );
        let miles = mm("2 miles").unwrap_err();
        assert_eq!(miles.at, 2);
        assert_eq!(
            miles.to_string(),
            "“miles” is not a unit here. Use mm, cm, m, µm, nm, in, mil, ft."
        );
    }

    // RC-NUMBER-FIELD-9.2: capital letters tell apart units that differ by nothing else, and a
    // unit with a zero of its own stands alone.
    #[test]
    fn units_of_a_caller() {
        let one = Decimal::from(1);
        let units = [
            NumberUnit::new("mW", Decimal::from_scaled(1, 3)),
            NumberUnit::new("MW", Decimal::from(1_000_000)),
            NumberUnit::new("W", one),
        ];
        let watts = |text| read(text, &units, NumberUnit::new("W", one));
        assert_eq!(watts("5 mW").as_deref(), Ok("0.005"));
        assert_eq!(watts("5 MW").as_deref(), Ok("5000000"));
        assert_eq!(watts("5 w").as_deref(), Ok("5"));
        // Letters that two units fit alike name neither: `mw` is no guess between mW and MW.
        assert!(matches!(
            watts("5 mw").unwrap_err().problem,
            NumberExpressionProblem::UnknownUnit { .. }
        ));
        let kelvin = NumberUnit::new("K", one);
        let celsius = NumberUnit::new("°C", one).offset("273.15".parse().unwrap());
        let units = [kelvin, celsius];
        let shown = |text| read(text, &units, kelvin);
        assert_eq!(shown("20 °C").as_deref(), Ok("293.15"));
        assert_eq!(shown("-20 °C").as_deref(), Ok("253.15"));
        assert_eq!(
            shown("20 °C + 5").unwrap_err().problem,
            NumberExpressionProblem::UnitAlone("°C".into())
        );
    }

    // RC-NUMBER-FIELD-2.9: a decimal comma in an expression.
    #[test]
    fn reads_a_decimal_comma() {
        let reader = NumberReader {
            units: &LENGTH_UNITS,
            unit: NumberUnit::MM,
            decimal_comma: true,
        };
        let number = read_number_expression("0,5in + 1,3", reader);
        assert_eq!(number, Ok(Decimal::from(14)));
    }
}
