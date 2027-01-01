//! Exact decimal arithmetic for the number field (`specs/NUMBER-FIELD.md`, RC-NUMBER-FIELD-1.1),
//! after ui-components' `decimal.ts`: a decimal is `units / 10^scale`, so no value ever passes
//! through a float.

use crate::common::part::str_part;
use std::{cmp::Ordering, fmt, str::FromStr};

/// The most digits a decimal holds: what fits an `i128` with room to align two of them.
pub(super) const MAX_DIGITS: usize = 36;

/// The significant digits of a quotient that does not end.
const QUOTIENT_DIGITS: u32 = 24;

/// An exact decimal number, such as `9007199254740993` or `-0.125`.
///
/// It reads plain decimal text (`-12.50`, `.5`, `7.`) with [`str::parse`] and writes its
/// canonical text with [`fmt::Display`]: no exponent, no leading or trailing zeros, no `-0`
/// (RC-NUMBER-FIELD-1.1). Two decimals that spell the same number are equal (`1.50 == 1.5`).
/// It holds up to 36 digits.
///
/// ```
/// use rusty_components::Decimal;
/// let half: Decimal = "+0.50".parse().unwrap();
/// assert_eq!(half.to_string(), "0.5");
/// assert_eq!(half.to_scaled(3), Some(500));
/// assert_eq!(Decimal::from(1500), Decimal::from_scaled(1_500_000, 3));
/// ```
#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct Decimal {
    units: i128,
    scale: u32,
}

/// Why text is not a [`Decimal`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecimalError {
    /// The text spells no plain decimal: letters, separators, exponents or nothing.
    Unreadable,
    /// The decimal has more digits than a [`Decimal`] holds.
    TooLong,
}

impl fmt::Display for DecimalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unreadable => "not a decimal number",
            Self::TooLong => "too many digits for a decimal",
        })
    }
}

impl std::error::Error for DecimalError {}

/// How a value with more fraction digits than a field keeps is rounded (`roundingMode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Rounding {
    /// Half away from zero: `0.125` to two digits is `0.13`. The default.
    #[default]
    HalfExpand,
    /// Half to the even digit: `0.125` to two digits is `0.12`.
    HalfEven,
    /// Drops the extra digits: `0.129` to two digits is `0.12`.
    Trunc,
}

fn pow10(exponent: u32) -> Option<i128> {
    10i128.checked_pow(exponent)
}

impl Decimal {
    /// Zero.
    pub const ZERO: Self = Self { units: 0, scale: 0 };

    /// The decimal `units / 10^scale`: `from_scaled(1250, 3)` is `1.25`. Units past 36 digits, or
    /// a scale past 36, still compare and round exactly. Checked addition and subtraction need
    /// units that fit at a common scale and a result with at most 36 digits.
    pub const fn from_scaled(units: i128, scale: u32) -> Self {
        Self { units, scale }.normalized()
    }

    /// The value times `10^scale` when that is a whole number that fits: `1.25` at scale 3 is
    /// `1250`; `1.2345` at scale 3 is `None`, since that would round.
    pub fn to_scaled(self, scale: u32) -> Option<i128> {
        if self.units == 0 {
            return Some(0);
        }
        self.units
            .checked_mul(pow10(scale.checked_sub(self.scale)?)?)
    }

    /// The number of fraction digits of the canonical form: `1.250` has 2.
    pub fn fraction_digits(self) -> u32 {
        self.scale
    }

    /// The nearest `f64`, as reading its text gives.
    pub fn to_f64(self) -> f64 {
        self.exponent_text().parse().unwrap_or(f64::NAN)
    }

    /// The text a float reads. The exponent lets even a very fine step reach the accessibility
    /// tree in bounded space.
    pub(super) fn exponent_text(self) -> String {
        format!("{}e-{}", self.units, self.scale)
    }

    /// The decimal of a float's shortest exponent text, such as `1.25e-3`: a sign, digits with at
    /// most one point, and an exponent.
    pub(super) fn from_exponent_text(text: &str) -> Result<Self, DecimalError> {
        let (digits, exponent) = text.split_once('e').ok_or(DecimalError::Unreadable)?;
        let digits: Self = digits.parse()?;
        let exponent: i32 = exponent
            .parse()
            .map_err(|_not_whole| DecimalError::Unreadable)?;
        digits.shifted(exponent).ok_or(DecimalError::TooLong)
    }

    /// `self × 10^exponent`, or `None` past the digits a decimal holds.
    pub(super) fn shifted(self, exponent: i32) -> Option<Self> {
        let by = exponent.unsigned_abs();
        if exponent < 0 {
            return Some(Self::from_scaled(self.units, self.scale.checked_add(by)?));
        }
        if self.units == 0 {
            return Some(Self::ZERO);
        }
        let kept = self.scale.checked_sub(by);
        let units = self
            .units
            .checked_mul(pow10(by.saturating_sub(self.scale))?)?;
        let shifted = Self::from_scaled(units, kept.unwrap_or(0));
        shifted.fits().then_some(shifted)
    }

    /// The decimal rounded to `digits` significant digits, half away from zero. Only fraction
    /// digits go: the whole part stays, however long.
    #[must_use]
    pub fn round_significant(self, digits: u32) -> Self {
        let held = i64::try_from(digit_count(self.units)).unwrap_or(i64::MAX);
        let whole = held - i64::from(self.scale);
        let fraction = (i64::from(digits) - whole).max(0);
        u32::try_from(fraction).map_or(self, |scale| self.round(scale, Rounding::HalfExpand))
    }

    /// `self × other`: exact where the digits fit, else to 19 significant digits of each. `None`
    /// for a product too large to hold.
    pub(super) fn multiplied(self, other: Self) -> Option<Self> {
        let product = |a: Self, b: Self| {
            let units = a.units.checked_mul(b.units)?;
            Some(Self::from_scaled(units, a.scale.checked_add(b.scale)?))
        };
        product(self, other)
            .or_else(|| product(self.round_significant(19), other.round_significant(19)))
    }

    /// `self / other`: exact where the quotient ends, else to [`QUOTIENT_DIGITS`] significant
    /// digits. `None` for a division by zero and for a quotient too large to hold.
    pub(super) fn divided(self, other: Self) -> Option<Self> {
        let divisor = other.units.unsigned_abs();
        let mut quotient = self.units.unsigned_abs().checked_div(divisor)?;
        let mut rest = self.units.unsigned_abs() % divisor;
        let mut added = 0_u32;
        while rest != 0 && quotient < 10_u128.pow(QUOTIENT_DIGITS) {
            let Some(next) = rest.checked_mul(10) else {
                break;
            };
            quotient = quotient * 10 + next / divisor;
            rest = next % divisor;
            added += 1;
        }
        let negative = (self.units < 0) != (other.units < 0);
        let units = i128::try_from(quotient).ok()?;
        let units = if negative { -units } else { units };
        let exponent = i64::from(other.scale) - i64::from(self.scale) - i64::from(added);
        let quotient = Self::from_scaled(units, 0).shifted(i32::try_from(exponent).ok()?)?;
        Some(if rest == 0 {
            quotient
        } else {
            quotient.round_significant(QUOTIENT_DIGITS)
        })
    }

    /// `self + other`, dropping fraction digits where both do not fit at one scale.
    pub(super) fn added(self, other: Self) -> Option<Self> {
        let at = |scale| {
            let round = |value: Self| value.round(scale, Rounding::HalfExpand);
            round(self).checked_add(round(other))
        };
        self.checked_add(other)
            .or_else(|| at(24))
            .or_else(|| at(18))
    }

    /// Without trailing fraction zeros.
    const fn normalized(mut self) -> Self {
        if self.units == 0 {
            return Self::ZERO;
        }
        while self.scale > 0 && self.units % 10 == 0 {
            self.units /= 10;
            self.scale -= 1;
        }
        self
    }

    /// Both decimals as units of one scale, the larger of theirs.
    fn align(self, other: Self) -> Option<(i128, i128, u32)> {
        let scale = self.scale.max(other.scale);
        Some((self.to_scaled(scale)?, other.to_scaled(scale)?, scale))
    }

    /// `self + other`, exactly, or `None` past the digits a decimal holds.
    pub fn checked_add(self, other: Self) -> Option<Self> {
        let (a, b, scale) = self.align(other)?;
        let sum = Self::from_scaled(a.checked_add(b)?, scale);
        sum.fits().then_some(sum)
    }

    /// `self - other`, exactly.
    pub fn checked_sub(self, other: Self) -> Option<Self> {
        let (a, b, scale) = self.align(other)?;
        let difference = Self::from_scaled(a.checked_sub(b)?, scale);
        difference.fits().then_some(difference)
    }

    /// The smallest decimal with at most `scale` fraction digits that is not below `self`.
    pub(crate) fn round_up(self, scale: u32) -> Self {
        let cut = self.round(scale, Rounding::Trunc);
        if cut < self {
            Self::from_scaled(cut.to_scaled(scale).unwrap_or(cut.units) + 1, scale)
        } else {
            cut
        }
    }

    fn fits(self) -> bool {
        digit_count(self.units) <= MAX_DIGITS
    }

    /// The decimal with at most `scale` fraction digits, rounded by `mode`.
    #[must_use]
    pub fn round(self, scale: u32, mode: Rounding) -> Self {
        if self.scale <= scale {
            return self;
        }
        let Some(divisor) = pow10(self.scale - scale) else {
            // The divisor is at least 10^39, more than twice the magnitude of any i128.
            return Self::ZERO;
        };
        Self::from_scaled(divide_rounded(self.units, divisor, mode), scale)
    }
}

/// The first of the values `origin + n × step` with at most `digits` fraction digits, and the
/// distance between such values. The step is positive. Return `None` if the grid misses the
/// scale or the offset cannot be computed exactly.
pub(crate) fn first_multiple(
    origin: Decimal,
    step: Decimal,
    digits: u32,
) -> Option<(Decimal, Decimal)> {
    if origin.scale <= digits {
        if step.scale <= digits {
            return Some((origin, step));
        }
        // The origin already fits. In units of the requested scale the spacing is
        // step.units / gcd(step.units, 10^(step.scale - digits)). Cancel only factors present
        // in the positive step, even if the power of ten has billions of digits.
        let mut units = step.units;
        for factor in [2, 5] {
            for _ in digits..step.scale {
                if units % factor != 0 {
                    break;
                }
                units /= factor;
            }
        }
        return Some((origin, Decimal::from_scaled(units, digits)));
    }
    let (origin_units, step_units, scale) = origin.align(step)?;
    // In integer units, `origin + n × step` is to be divisible by `unit`. Solved directly, since
    // counting up from the origin may take arbitrarily many steps on a fine grid.
    let unit = pow10(scale - digits)?;
    // The coefficient of `step` in `gcd = step × coefficient + unit × k`, by extended Euclid.
    let (mut gcd, mut rest) = (step_units, unit);
    let (mut coefficient, mut next) = (1i128, 0i128);
    while rest != 0 {
        let quotient = gcd / rest;
        (gcd, rest) = (rest, gcd % rest);
        (coefficient, next) = (next, coefficient - quotient * next);
    }
    if origin_units % gcd != 0 {
        return None;
    }
    let period = unit / gcd;
    let offset = (origin_units.checked_neg()? / gcd).rem_euclid(period);
    let count = offset.checked_mul(coefficient.rem_euclid(period))? % period;
    let first = origin_units.checked_add(count.checked_mul(step_units)?)?;
    let first = Decimal::from_scaled(first, scale);
    let step = Decimal::from_scaled(step_units / gcd, digits);
    (first.fits() && step.fits()).then_some((first, step))
}

/// How many decimal digits an integer has.
fn digit_count(value: i128) -> usize {
    let log = value.unsigned_abs().checked_ilog10();
    log.map_or(1, |log| log as usize + 1)
}

/// `numerator / divisor` rounded to a whole number by `mode`; the divisor is above zero.
fn divide_rounded(numerator: i128, divisor: i128, mode: Rounding) -> i128 {
    let quotient = numerator / divisor;
    let remainder = numerator % divisor;
    if remainder == 0 || mode == Rounding::Trunc {
        return quotient;
    }
    let away = if numerator < 0 { -1 } else { 1 };
    let twice = remainder.unsigned_abs() * 2;
    let divisor = divisor.unsigned_abs();
    let toward_zero = match twice.cmp(&divisor) {
        Ordering::Greater => false,
        Ordering::Less => true,
        Ordering::Equal => mode == Rounding::HalfEven && quotient % 2 == 0,
    };
    if toward_zero {
        quotient
    } else {
        quotient + away
    }
}

/// Which whole number of steps a quotient rounds to.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum StepRounding {
    Floor,
    Ceil,
    Nearest,
    Trunc,
}

/// `numerator / divisor` rounded to a whole number; the divisor is above zero.
pub(crate) fn divide_steps(numerator: i128, divisor: i128, mode: StepRounding) -> i128 {
    match mode {
        StepRounding::Nearest => divide_rounded(numerator, divisor, Rounding::HalfExpand),
        StepRounding::Trunc => numerator / divisor,
        StepRounding::Floor => numerator.div_euclid(divisor),
        StepRounding::Ceil => -(-numerator).div_euclid(divisor),
    }
}

impl Decimal {
    /// How many `step`s `self` lies from zero, rounded by `mode`; `None` for a step that is not
    /// above zero, or past the digits a decimal holds.
    pub(crate) fn steps_of(self, step: Self, mode: StepRounding) -> Option<i128> {
        let (units, step, _) = self.align(step)?;
        (step > 0).then(|| divide_steps(units, step, mode))
    }

    /// `step` times `count`, exactly.
    pub(crate) fn times(self, count: i128) -> Option<Self> {
        let product = Self::from_scaled(self.units.checked_mul(count)?, self.scale);
        product.fits().then_some(product)
    }
}

impl std::ops::Neg for Decimal {
    type Output = Self;

    fn neg(self) -> Self {
        Self {
            // The lowest `i128` has no opposite; the highest is as near as units come.
            units: self.units.checked_neg().unwrap_or(i128::MAX),
            scale: self.scale,
        }
    }
}

impl PartialEq for Decimal {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Decimal {}

impl PartialOrd for Decimal {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Decimal {
    fn cmp(&self, other: &Self) -> Ordering {
        let (a, b) = (self.normalized(), other.normalized());
        match a.align(b) {
            Some((x, y, _)) => x.cmp(&y),
            None => compare_unaligned(a, b),
        }
    }
}

/// Compares two normalized decimals whose units overflow at one scale. The units of the one with
/// the smaller scale do, so of two with one sign it lies further from zero.
fn compare_unaligned(a: Decimal, b: Decimal) -> Ordering {
    let further = b.scale.cmp(&a.scale);
    let size = if a.units < 0 {
        further.reverse()
    } else {
        further
    };
    a.units.signum().cmp(&b.units.signum()).then(size)
}

impl std::hash::Hash for Decimal {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        let canonical = self.normalized();
        canonical.units.hash(state);
        canonical.scale.hash(state);
    }
}

/// Every whole number of these types is a decimal.
macro_rules! from_whole {
    ($($whole:ty),*) => { $(
        impl From<$whole> for Decimal {
            fn from(value: $whole) -> Self {
                Self::from_scaled(i128::from(value), 0)
            }
        }
    )* };
}
from_whole!(i8, i16, i32, i64, u8, u16, u32, u64);

impl TryFrom<f64> for Decimal {
    type Error = DecimalError;

    /// The shortest decimal that reads back as the same float: `0.1` is `0.1`, not the 55 digits a
    /// float holds. An error for a float that is no number and for one past 36 digits.
    fn try_from(value: f64) -> Result<Self, Self::Error> {
        Self::from_exponent_text(&format!("{value:e}"))
    }
}

impl FromStr for Decimal {
    type Err = DecimalError;

    /// Reads plain decimal text, `[+-]digits[.digits]` with digits on at least one side of the
    /// point, around optional spaces (UIC-NUMBER-FIELD-9.2's `toCanonicalDecimal`).
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let text = text.trim();
        let (negative, unsigned) = match text.as_bytes().first() {
            Some(b'-') => (true, str_part(text, 1..)),
            Some(b'+') => (false, str_part(text, 1..)),
            _ => (false, text),
        };
        let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
        let digits = || whole.bytes().chain(fraction.bytes());
        if whole.is_empty() && fraction.is_empty() || !digits().all(|byte| byte.is_ascii_digit()) {
            return Err(DecimalError::Unreadable);
        }
        let significant = digits().skip_while(|&byte| byte == b'0').count();
        if significant > MAX_DIGITS || fraction.len() > MAX_DIGITS {
            return Err(DecimalError::TooLong);
        }
        let units = digits().fold(0i128, |units, byte| units * 10 + i128::from(byte - b'0'));
        let scale =
            u32::try_from(fraction.len()).map_err(|_too_many_digits| DecimalError::TooLong)?;
        Ok(Self::from_scaled(
            if negative { -units } else { units },
            scale,
        ))
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { units, scale } = self.normalized();
        let digits = units.unsigned_abs().to_string();
        let scale = scale as usize;
        if units < 0 {
            f.write_str("-")?;
        }
        if scale == 0 {
            return f.write_str(&digits);
        }
        if let Some(at) = digits.len().checked_sub(scale).filter(|at| *at > 0) {
            let (whole, fraction) = digits.split_at(at);
            return write!(f, "{whole}.{fraction}");
        }
        // Zeros one by one: a formatter's width holds only 65535 of them.
        f.write_str("0.")?;
        for _ in digits.len()..scale {
            f.write_str("0")?;
        }
        f.write_str(&digits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> Decimal {
        text.parse().unwrap()
    }

    // RC-NUMBER-FIELD-1.1: canonical text, exact beyond a float's digits.
    #[test]
    fn reads_and_writes_canonical_text() {
        for (text, canonical) in [
            ("+1.50", "1.5"),
            ("-0", "0"),
            ("007", "7"),
            (".5", "0.5"),
            ("7.", "7"),
            ("-12.500", "-12.5"),
            ("9007199254740993", "9007199254740993"),
            ("0.000000000000000000001", "0.000000000000000000001"),
            (" 42 ", "42"),
        ] {
            assert_eq!(d(text).to_string(), canonical, "{text}");
        }
        for text in ["", "-", ".", "1,5", "1e3", "abc", "1.2.3", "--1", "1 000"] {
            assert_eq!(
                text.parse::<Decimal>(),
                Err(DecimalError::Unreadable),
                "{text}"
            );
        }
        assert_eq!(
            "1".repeat(37).parse::<Decimal>(),
            Err(DecimalError::TooLong)
        );
    }

    #[test]
    fn adds_compares_and_scales_exactly() {
        assert_eq!(d("0.1").checked_add(d("0.2")), Some(d("0.3")));
        assert_eq!(d("1.5"), d("1.50"));
        assert!(d("-2") < d("-1.99"));
        assert_eq!(d("1.25").to_scaled(3), Some(1250));
        assert_eq!(d("1.2345").to_scaled(3), None);
        assert_eq!(Decimal::from_scaled(-125, 2).to_string(), "-1.25");
    }

    // RC-NUMBER-FIELD-7.2: a float reads as its shortest decimal, and quotients end where they can.
    #[test]
    fn reads_floats_multiplies_and_divides() {
        let float = |value: f64| Decimal::try_from(value);
        assert_eq!(float(0.1), Ok(d("0.1")));
        assert_eq!(float(-1e-14), Ok(d("-0.00000000000001")));
        assert_eq!(float(5.8e7), Ok(d("58000000")));
        assert_eq!(float(-0.0), Ok(Decimal::ZERO));
        assert_eq!(float(f64::NAN), Err(DecimalError::Unreadable));
        assert_eq!(float(f64::INFINITY), Err(DecimalError::Unreadable));
        assert_eq!(float(1e300), Err(DecimalError::TooLong));
        assert_eq!(float(1e-300).map(Decimal::to_f64), Ok(1e-300));
        assert_eq!(d("0.00254").divided(d("0.0254")), Some(d("0.1")));
        assert_eq!(d("-7").divided(d("2")), Some(d("-3.5")));
        assert_eq!(d("1").divided(Decimal::ZERO), None);
        let third = d("1").divided(d("3")).unwrap();
        assert_eq!(third.to_string(), format!("0.{}", "3".repeat(24)));
        assert_eq!(
            third.multiplied(d("3")).unwrap().round_significant(18),
            d("1")
        );
        assert_eq!(d("1234.5678").round_significant(6), d("1234.57"));
        assert_eq!(d("0.00123456").round_significant(3), d("0.00123"));
        assert_eq!(d("123456").round_significant(3), d("123456"));
    }

    // RC-NUMBER-FIELD-1.1: zero converts exactly even when the scale factor exceeds i128.
    #[test]
    fn zero_is_exact_at_every_scale() {
        let zero = Decimal::from_scaled(0, u32::MAX);
        assert_eq!(zero.fraction_digits(), 0);
        assert_eq!(zero.to_scaled(u32::MAX), Some(0));
        assert_eq!(d("1").to_scaled(39), None);
        let tiny = Decimal::from_scaled(1, 39);
        assert_eq!(zero.checked_add(tiny), Some(tiny));
        assert_eq!(tiny.checked_sub(zero), Some(tiny));
    }

    // RC-NUMBER-FIELD-3.3: crossing the largest representable power of ten.
    #[test]
    fn rounds_extreme_units_by_the_difference_in_scales() {
        for (units, nearest) in [(i128::MIN, -2), (i128::MAX, 2)] {
            let value = Decimal::from_scaled(units, 39);
            for mode in [Rounding::HalfExpand, Rounding::HalfEven, Rounding::Trunc] {
                assert_eq!(value.round(0, mode), Decimal::ZERO);
            }
            assert_eq!(
                value.round(1, Rounding::HalfEven),
                Decimal::from_scaled(nearest, 1)
            );
            assert_eq!(
                value.round(1, Rounding::Trunc),
                Decimal::from_scaled(units.signum(), 1)
            );
        }
    }

    // RC-NUMBER-FIELD-1.1: units and scales past the digits a decimal reads still compare, and
    // never overflow.
    #[test]
    fn extreme_units_and_scales_compare() {
        let tiny = Decimal::from_scaled(1, 50);
        assert_ne!(tiny, d("1"));
        assert!(tiny > Decimal::ZERO && tiny < d("1"));
        assert!(-tiny < Decimal::ZERO && -tiny > d("-1"));
        assert!(Decimal::from_scaled(1, 90) < tiny);
        assert!(Decimal::from_scaled(-1, 90) > -tiny);
        let huge = "9".repeat(36);
        assert!(Decimal::from_scaled(5, 36) < d(&huge));
        let lowest = Decimal::from_scaled(i128::MIN, 0);
        assert!(-lowest > lowest);
        assert_eq!(d("1").checked_sub(lowest), None);
        assert_eq!(tiny.checked_add(d("1")), None);
        assert!(lowest < tiny);
    }

    // RC-NUMBER-FIELD-1.1: a decimal of any scale reads as text.
    #[test]
    fn a_long_fraction_is_written_whole() {
        let text = Decimal::from_scaled(-15, 70_000).to_string();
        assert_eq!(text.len(), "-0.".len() + 70_000);
        assert!(text.starts_with("-0.000") && text.ends_with("0015"));
        assert_eq!(Decimal::from_scaled(15, 2).to_string(), "0.15");
        assert_eq!(Decimal::from_scaled(-5, 0).to_string(), "-5");
        assert_eq!(Decimal::ZERO.to_string(), "0");
    }

    // RC-NUMBER-FIELD-3.3: rounding modes.
    #[test]
    fn rounds_by_mode() {
        assert_eq!(d("0.125").round(2, Rounding::HalfExpand), d("0.13"));
        assert_eq!(d("-0.125").round(2, Rounding::HalfExpand), d("-0.13"));
        assert_eq!(d("0.125").round(2, Rounding::HalfEven), d("0.12"));
        assert_eq!(d("0.135").round(2, Rounding::HalfEven), d("0.14"));
        assert_eq!(d("0.129").round(2, Rounding::Trunc), d("0.12"));
        assert_eq!(d("2.5").round(0, Rounding::HalfExpand), d("3"));
    }
}
