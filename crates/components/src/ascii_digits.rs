//! Decimal digits of every script read as the ASCII digits a code or a mask stores
//! (ui-components' `src/utils/ascii-digits.ts`).

use unicode_general_category::{GeneralCategory, get_general_category};

fn is_decimal_digit(character: char) -> bool {
    get_general_category(character) == GeneralCategory::DecimalNumber
}

/// One character with a decimal digit of any script (`٤`, `４`, `४`) written as its ASCII digit.
/// Unicode places each script's digits as runs of ten, zero to nine, and runs that touch (as the
/// mathematical digits do) start at a zero too, so the digits before it in its run, counted modulo
/// ten, are its value.
pub(crate) fn to_ascii_digit(character: char) -> char {
    if character.is_ascii_digit() || !is_decimal_digit(character) {
        return character;
    }
    let mut code = u32::from(character);
    let mut before = 0_u32;
    while let Some(previous) = code.checked_sub(1).and_then(char::from_u32) {
        if !is_decimal_digit(previous) {
            break;
        }
        code -= 1;
        before += 1;
    }
    char::from_digit(before % 10, 10).unwrap_or(character)
}

/// A text with every decimal digit of any script written as its ASCII digit; the rest stays.
pub(crate) fn to_ascii_digits(text: &str) -> String {
    text.chars().map(to_ascii_digit).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_of_other_scripts_read_as_ascii() {
        assert_eq!(to_ascii_digits("٤２४𝟗7a"), "42497a");
        assert_eq!(to_ascii_digit('x'), 'x');
    }
}
