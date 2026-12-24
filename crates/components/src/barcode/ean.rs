//! EAN-13, UPC-A and EAN-8 (ISO/IEC 15420): the check digit and the bar patterns
//! (ui-components `ean.ts`; RC-BARCODE-1.3).

use crate::common::part::slice_part;

/// The left-hand odd-parity (set A) pattern of each digit; set C is its complement, set B its
/// mirror.
const SET_A: [&str; 10] = [
    "0001101", "0011001", "0010011", "0111101", "0100011", "0110001", "0101111", "0111011",
    "0110111", "0001011",
];
/// The sets of the six left-hand digits of an EAN-13 symbol, from its first digit.
const PARITIES: [&str; 10] = [
    "AAAAAA", "AABABB", "AABBAB", "AABBBA", "ABAABB", "ABBAAB", "ABBBAA", "ABABAB", "ABABBA",
    "ABBABA",
];

const SIDE_GUARD: &str = "101";
const CENTRE_GUARD: &str = "01010";

fn digit(character: u8) -> usize {
    usize::from(character.saturating_sub(b'0')).min(9)
}

/// The check digit of `digits` (ASCII digits): weights of 3 and 1 alternate from the rightmost
/// digit.
pub fn ean_check_digit(digits: &str) -> u8 {
    let sum: usize = digits
        .bytes()
        .rev()
        .enumerate()
        .map(|(index, character)| digit(character) * if index % 2 == 0 { 3 } else { 1 })
        .sum();
    ((10 - sum % 10) % 10) as u8
}

fn digit_pattern(character: u8, set: u8) -> String {
    let odd = SET_A.get(digit(character)).copied().unwrap_or_default();
    let right: String = odd
        .chars()
        .map(|bit| if bit == '1' { '0' } else { '1' })
        .collect();
    match set {
        b'C' => right,
        b'B' => right.chars().rev().collect(),
        _ => odd.to_owned(),
    }
}

/// The modules of an EAN-13 symbol (13 digits, a UPC-A code with a leading 0) or an EAN-8 symbol
/// (8 digits), check digit included, `true` for a bar.
pub(super) fn ean_modules(digits: &str) -> Vec<bool> {
    let bytes = digits.as_bytes();
    let eight = bytes.len() == 8;
    let half = if eight { 4 } else { 6 };
    let left = if eight {
        slice_part(bytes, ..4)
    } else {
        slice_part(bytes, 1..7)
    };
    let right = slice_part(bytes, bytes.len() - half..);
    let sets = if eight {
        "AAAA"
    } else {
        bytes
            .first()
            .and_then(|&first| PARITIES.get(digit(first)))
            .copied()
            .unwrap_or_default()
    }
    .as_bytes();
    let mut bits = String::from(SIDE_GUARD);
    for (&character, &set) in left.iter().zip(sets) {
        bits.push_str(&digit_pattern(character, set));
    }
    bits.push_str(CENTRE_GUARD);
    for &character in right {
        bits.push_str(&digit_pattern(character, b'C'));
    }
    bits.push_str(SIDE_GUARD);
    bits.chars().map(|bit| bit == '1').collect()
}
