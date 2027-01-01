//! The numbers a number field edits (RC-NUMBER-FIELD-7): the trait that turns a value into the
//! decimal the field shows and back, for every numeric type of the language and their options.

use super::decimal::{Decimal, DecimalError, Rounding};

/// A type a [`NumberField`](super::NumberField) edits. It is implemented for `f32`, `f64`, every
/// integer type, [`Decimal`] and the [`Option`] of each, which is `None` while the field is empty.
///
/// Implement it for a number of your own, such as a length kept in whole nanometres:
///
/// ```
/// use rusty_components::{Decimal, DecimalError, NumberValue};
///
/// #[derive(Clone)]
/// struct Nanometres(i64);
///
/// impl NumberValue for Nanometres {
///     const SCALE: Option<u32> = Some(0);
///
///     fn to_number(&self) -> Result<Option<Decimal>, DecimalError> {
///         self.0.to_number()
///     }
///
///     fn from_number(number: Decimal) -> Option<Self> {
///         i64::from_number(number).map(Self)
///     }
/// }
/// assert_eq!(Nanometres::from_number(Decimal::from(250)).map(|length| length.0), Some(250));
/// ```
pub trait NumberValue: Clone + Send + Sync + 'static {
    /// The fraction digits the type keeps: 0 for a whole number. `None`, the default, for a type
    /// that keeps as many as a reader types.
    const SCALE: Option<u32> = None;

    /// The significant digits the type is good for, which the field shows at most: a sum of floats
    /// then reads as `0.3` instead of `0.30000000000000004`. `None`, the default, shows every
    /// digit.
    const SHOWN_DIGITS: Option<u32> = None;

    /// The number the value stands for, `None` for no value.
    ///
    /// # Errors
    ///
    /// [`DecimalError`] for a value no decimal spells, such as a float that is no number. The
    /// field shows it as an invalid empty text.
    fn to_number(&self) -> Result<Option<Decimal>, DecimalError>;

    /// The value nearest to `number`, `None` where the type cannot hold one.
    fn from_number(number: Decimal) -> Option<Self>;

    /// What an emptied field holds. `None`, the default, for a type that always is a number: the
    /// field then refuses an empty text.
    fn empty() -> Option<Self> {
        None
    }

    /// The smallest and the largest number the type holds, where it ends before a decimal does.
    fn limits() -> (Option<Decimal>, Option<Decimal>) {
        (None, None)
    }
}

impl NumberValue for Decimal {
    fn to_number(&self) -> Result<Option<Decimal>, DecimalError> {
        Ok(Some(*self))
    }

    fn from_number(number: Decimal) -> Option<Self> {
        Some(number)
    }
}

impl<T: NumberValue> NumberValue for Option<T> {
    const SCALE: Option<u32> = T::SCALE;
    const SHOWN_DIGITS: Option<u32> = T::SHOWN_DIGITS;

    fn to_number(&self) -> Result<Option<Decimal>, DecimalError> {
        self.as_ref().map_or(Ok(None), T::to_number)
    }

    fn from_number(number: Decimal) -> Option<Self> {
        T::from_number(number).map(Some)
    }

    fn empty() -> Option<Self> {
        Some(None)
    }

    fn limits() -> (Option<Decimal>, Option<Decimal>) {
        T::limits()
    }
}

/// Floats, read and written through their shortest decimal text.
macro_rules! float_value {
    ($($float:ty, $digits:literal;)*) => { $(
        impl NumberValue for $float {
            const SHOWN_DIGITS: Option<u32> = Some($digits);

            fn to_number(&self) -> Result<Option<Decimal>, DecimalError> {
                Decimal::from_exponent_text(&format!("{self:e}")).map(Some)
            }

            fn from_number(number: Decimal) -> Option<Self> {
                let float: Self = number.exponent_text().parse().ok()?;
                float.is_finite().then_some(float)
            }
        }
    )* };
}
// The digits a float keeps of a decimal typed into it.
float_value! {
    f32, 7;
    f64, 15;
}

/// The whole number nearest to `number`.
fn whole(number: Decimal) -> Option<i128> {
    number.round(0, Rounding::HalfExpand).to_scaled(0)
}

/// The decimal of a whole number, where it fits.
fn of_whole<T: TryInto<i128>>(whole: T) -> Option<Decimal> {
    whole
        .try_into()
        .ok()
        .map(|units| Decimal::from_scaled(units, 0))
}

/// Integers, exactly; a number between two rounds to the nearer one.
macro_rules! whole_value {
    ($($whole:ty),*) => { $(
        impl NumberValue for $whole {
            const SCALE: Option<u32> = Some(0);

            fn to_number(&self) -> Result<Option<Decimal>, DecimalError> {
                of_whole(*self).map(Some).ok_or(DecimalError::TooLong)
            }

            fn from_number(number: Decimal) -> Option<Self> {
                whole(number)?.try_into().ok()
            }

            fn limits() -> (Option<Decimal>, Option<Decimal>) {
                (of_whole(Self::MIN), of_whole(Self::MAX))
            }
        }
    )* };
}
whole_value!(
    i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize
);

/// Whether two values stand for the same number, a float that is no number being itself.
pub(super) fn is_same<V: NumberValue>(a: &V, b: &V) -> bool {
    a.to_number() == b.to_number()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> Decimal {
        text.parse().unwrap()
    }

    // RC-NUMBER-FIELD-7.1: every numeric type goes to a decimal and back without loss.
    #[test]
    fn numbers_go_to_decimals_and_back() {
        for float in [0.1_f64, -2.5e-9, 1.0 / 3.0, 9_007_199_254_740_992.0] {
            let number = float.to_number().unwrap().unwrap();
            assert_eq!(
                f64::from_number(number).map(f64::to_bits),
                Some(float.to_bits())
            );
        }
        assert_eq!(0.1_f32.to_number(), Ok(Some(d("0.1"))));
        assert_eq!(
            f32::from_number(d("0.1")).map(f32::to_bits),
            Some(0.1_f32.to_bits())
        );
        assert_eq!(f64::NAN.to_number(), Err(DecimalError::Unreadable));
        assert_eq!(i64::MIN.to_number(), Ok(Some(Decimal::from(i64::MIN))));
        assert_eq!(u8::from_number(d("254.5")), Some(255));
        assert_eq!(u8::from_number(d("256")), None);
        assert_eq!(u32::from_number(d("-1")), None);
        assert_eq!(u128::MAX.to_number(), Err(DecimalError::TooLong));
        assert_eq!(Option::<u8>::empty(), Some(None));
        assert_eq!(u8::empty(), None);
        assert_eq!(None::<f64>.to_number(), Ok(None));
        assert_eq!(<Option<i8>>::limits(), (Some(d("-128")), Some(d("127"))));
        assert!(is_same(&f64::NAN, &f64::NAN) && !is_same(&Some(f64::NAN), &None));
    }
}
