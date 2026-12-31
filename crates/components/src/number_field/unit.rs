//! The units of a number field (RC-NUMBER-FIELD-8): how much one is, the common lengths and
//! angles, and the way from the unit a value is kept in to the one it shows in.

use super::decimal::Decimal;

/// A unit of a [`NumberField`](super::NumberField): how it is written and how much one of it is in
/// the reference unit of its table, which is whatever the table's factors count.
///
/// ```
/// use rusty_components::{Decimal, NumberUnit};
/// // Volumes counted in litres.
/// const VOLUMES: [NumberUnit<'static>; 3] = [
///     NumberUnit::new("l", Decimal::from_scaled(1, 0)),
///     NumberUnit::new("ml", Decimal::from_scaled(1, 3)),
///     NumberUnit::new("gal", Decimal::from_scaled(3_785_411_784, 9)).aliases(&["gallon", "gallons"]),
/// ];
/// assert_eq!(VOLUMES[1].symbol(), "ml");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NumberUnit<'a> {
    symbol: &'a str,
    aliases: &'a [&'a str],
    factor: Decimal,
    offset: Decimal,
}

/// One, as a factor.
const ONE: Decimal = Decimal::from_scaled(1, 0);

impl<'a> NumberUnit<'a> {
    /// Millimetres, the reference of [`LENGTH_UNITS`].
    pub const MM: NumberUnit<'static> = NumberUnit::new("mm", ONE);
    /// Centimetres.
    pub const CM: NumberUnit<'static> = NumberUnit::new("cm", Decimal::from_scaled(10, 0));
    /// Metres.
    pub const M: NumberUnit<'static> = NumberUnit::new("m", Decimal::from_scaled(1000, 0));
    /// Micrometres, also typed as `um`.
    pub const UM: NumberUnit<'static> =
        NumberUnit::new("µm", Decimal::from_scaled(1, 3)).aliases(&["um", "\u{3bc}m"]);
    /// Nanometres.
    pub const NM: NumberUnit<'static> = NumberUnit::new("nm", Decimal::from_scaled(1, 6));
    /// Inches.
    pub const INCH: NumberUnit<'static> = NumberUnit::new("in", Decimal::from_scaled(254, 1))
        .aliases(&["inch", "inches", "\"", "\u{201d}", "\u{2033}"]);
    /// Thousandths of an inch.
    pub const MIL: NumberUnit<'static> =
        NumberUnit::new("mil", Decimal::from_scaled(254, 4)).aliases(&["mils", "thou"]);
    /// Feet.
    pub const FOOT: NumberUnit<'static> = NumberUnit::new("ft", Decimal::from_scaled(3048, 1))
        .aliases(&["foot", "feet", "'", "\u{2019}", "\u{2032}"]);
    /// Degrees, the reference of [`ANGLE_UNITS`].
    pub const DEGREE: NumberUnit<'static> =
        NumberUnit::new("°", ONE).aliases(&["deg", "degree", "degrees"]);
    /// Radians.
    pub const RADIAN: NumberUnit<'static> = NumberUnit::new(
        "rad",
        Decimal::from_scaled(57_295_779_513_082_320_876_798, 21),
    )
    .aliases(&["radian", "radians"]);
    /// Full turns.
    pub const TURN: NumberUnit<'static> =
        NumberUnit::new("turn", Decimal::from_scaled(360, 0)).aliases(&["turns"]);
    /// Hundredths, for a fraction that shows as a percentage.
    pub const PERCENT: NumberUnit<'static> = NumberUnit::new("%", Decimal::from_scaled(1, 2));

    /// The unit written `symbol`, one of which is `factor` of the reference unit. The factor is
    /// above zero.
    pub const fn new(symbol: &'a str, factor: Decimal) -> Self {
        Self {
            symbol,
            aliases: &[],
            factor,
            offset: Decimal::ZERO,
        }
    }

    /// Other ways a reader types the unit. Capital and small letters are told apart only where two
    /// units of a table differ by nothing else.
    #[must_use]
    pub const fn aliases(mut self, aliases: &'a [&'a str]) -> Self {
        self.aliases = aliases;
        self
    }

    /// What zero of the unit is in the reference unit, for a scale with a zero of its own: with
    /// degrees Celsius as the reference, Fahrenheit has the factor 5/9 and the offset −160/9.
    #[must_use]
    pub const fn offset(mut self, offset: Decimal) -> Self {
        self.offset = offset;
        self
    }

    /// How the unit is written.
    pub const fn symbol(&self) -> &'a str {
        self.symbol
    }

    /// The symbol, then the aliases.
    pub(super) fn names(&self) -> impl Iterator<Item = &'a str> {
        std::iter::once(self.symbol).chain(self.aliases.iter().copied())
    }

    /// The factor while the unit counts from the zero of the reference, `None` for a scale with a
    /// zero of its own, whose numbers cannot be added up.
    pub(super) fn plain_factor(&self) -> Option<Decimal> {
        (self.offset == Decimal::ZERO).then_some(self.factor)
    }

    pub(super) fn reference_of(self, number: Decimal) -> Option<Decimal> {
        number.multiplied(self.factor)?.added(self.offset)
    }

    pub(super) fn at_reference(self, amount: Decimal) -> Option<Decimal> {
        amount.added(-self.offset)?.divided(self.factor)
    }
}

/// The reference unit itself, without a name.
impl Default for NumberUnit<'_> {
    fn default() -> Self {
        Self::new("", ONE)
    }
}

/// Lengths a reader types, counted in millimetres.
pub const LENGTH_UNITS: [NumberUnit<'static>; 8] = [
    NumberUnit::MM,
    NumberUnit::CM,
    NumberUnit::M,
    NumberUnit::UM,
    NumberUnit::NM,
    NumberUnit::INCH,
    NumberUnit::MIL,
    NumberUnit::FOOT,
];

/// Angles a reader types, counted in degrees.
pub const ANGLE_UNITS: [NumberUnit<'static>; 3] =
    [NumberUnit::DEGREE, NumberUnit::RADIAN, NumberUnit::TURN];

/// The significant digits kept of a number on its way to the value: more than a float holds, and
/// fewer than a converted number is worked out to, so that a whole number of one unit comes back
/// whole from another.
const KEPT_DIGITS: u32 = 18;

/// From the unit a value is kept in to the unit it shows in, and back (RC-NUMBER-FIELD-8.1).
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Conversion<'a> {
    /// The unit of the value.
    pub value: NumberUnit<'a>,
    /// The unit the reader sees and types.
    pub shown: NumberUnit<'a>,
}

impl Conversion<'_> {
    /// Whether the two are the same, so that a number passes as it is.
    pub fn is_plain(&self) -> bool {
        self.value.factor == self.shown.factor && self.value.offset == self.shown.offset
    }

    /// The number shown for `number` of the value.
    pub fn to_shown(self, number: Decimal) -> Option<Decimal> {
        if self.is_plain() {
            return Some(number);
        }
        self.shown.at_reference(self.value.reference_of(number)?)
    }

    /// The number of the value for one `shown`.
    pub fn to_value(self, shown: Decimal) -> Option<Decimal> {
        if self.is_plain() {
            return Some(shown);
        }
        let number = self.value.at_reference(self.shown.reference_of(shown)?)?;
        Some(number.round_significant(KEPT_DIGITS))
    }
}

/// `number` without the digits that a quotient or a constant leaves at its end.
pub(super) fn settled(number: Decimal) -> Decimal {
    number.round_significant(KEPT_DIGITS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> Decimal {
        text.parse().unwrap()
    }

    // RC-NUMBER-FIELD-8.1: a number goes to another unit and back without loss.
    #[test]
    fn converts_there_and_back() {
        let through = |value, shown, number: &str| {
            let conversion = Conversion { value, shown };
            let there = conversion.to_shown(d(number)).unwrap();
            assert_eq!(conversion.to_value(there), Some(d(number)), "{number}");
            there
        };
        assert_eq!(through(NumberUnit::MM, NumberUnit::INCH, "25.4"), d("1"));
        assert_eq!(
            through(NumberUnit::MM, NumberUnit::MIL, "0.00254"),
            d("0.1")
        );
        assert_eq!(through(NumberUnit::NM, NumberUnit::MM, "1500000"), d("1.5"));
        for number in ["1", "0.001", "123456.789", "-7", "0.0000001"] {
            for unit in LENGTH_UNITS {
                through(NumberUnit::MM, unit, number);
                through(unit, NumberUnit::INCH, number);
            }
            through(NumberUnit::DEGREE, NumberUnit::RADIAN, number);
            through(NumberUnit::default(), NumberUnit::PERCENT, number);
        }
        let celsius = NumberUnit::new("°C", ONE).offset(d("273.15"));
        let fahrenheit = NumberUnit::new("°F", d("5").divided(d("9")).unwrap())
            .offset(d("459.67").divided(d("1.8")).unwrap());
        let shown = Conversion {
            value: celsius,
            shown: fahrenheit,
        };
        assert_eq!(shown.to_shown(d("100")).map(settled), Some(d("212")));
        assert_eq!(shown.to_value(d("-40")), Some(d("-40")));
    }
}
