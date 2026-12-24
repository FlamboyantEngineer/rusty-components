//! Code 128 (ISO/IEC 15417): symbol values, code set changes, the check symbol and the bar
//! patterns (ui-components `code-128.ts`; RC-BARCODE-1.2).

use crate::common::part::slice_part;

/// The bar and space widths of symbol values 0 to 106, in modules; 106 is the stop pattern.
#[rustfmt::skip]
const PATTERNS: [&str; 107] = [
    "212222", "222122", "222221", "121223", "121322", "131222", "122213", "122312", "132212", "221213",
    "221312", "231212", "112232", "122132", "122231", "113222", "123122", "123221", "223211", "221132",
    "221231", "213212", "223112", "312131", "311222", "321122", "321221", "312212", "322112", "322211",
    "212123", "212321", "232121", "111323", "131123", "131321", "112313", "132113", "132311", "211313",
    "231113", "231311", "112133", "112331", "132131", "113123", "113321", "133121", "313121", "211331",
    "231131", "213113", "213311", "213131", "311123", "311321", "331121", "312113", "312311", "332111",
    "314111", "221411", "431111", "111224", "111422", "121124", "121421", "141122", "141221", "112214",
    "112412", "122114", "122411", "142112", "142211", "241211", "221114", "413111", "241112", "134111",
    "111242", "121142", "121241", "114212", "124112", "124211", "411212", "421112", "421211", "212141",
    "214121", "412121", "111143", "111341", "131141", "114113", "114311", "411113", "411311", "113141",
    "114131", "311141", "411131", "211412", "211214", "211232", "2331112",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum CodeSet {
    A,
    B,
    C,
}

impl CodeSet {
    fn start(self) -> u32 {
        match self {
            Self::A => 103,
            Self::B => 104,
            Self::C => 105,
        }
    }

    /// The value that switches to this set (C to A and C to B share 101 and 100).
    fn switch(self) -> u32 {
        match self {
            Self::A => 101,
            Self::B => 100,
            Self::C => 99,
        }
    }
}

const STOP_VALUE: u32 = 106;

/// The longest value Code 128 takes here, in characters.
pub(super) const CODE128_MAX_LENGTH: usize = 80;

fn count_digits(text: &[u8], from: usize) -> usize {
    text.get(from..).map_or(0, |rest| {
        rest.iter().take_while(|c| c.is_ascii_digit()).count()
    })
}

/// Code set A holds the control characters and B the lower case: the first of them ahead
/// decides.
fn choose_letter_set(text: &[u8], from: usize) -> CodeSet {
    for &code in slice_part(text, from..) {
        if code < 32 {
            return CodeSet::A;
        }
        if code >= 96 {
            return CodeSet::B;
        }
    }
    CodeSet::B
}

/// The value of a character in code set A or B; the caller has switched to a set that holds it.
fn letter_value(code: u8, set: CodeSet) -> u32 {
    if set == CodeSet::A && code < 32 {
        u32::from(code) + 64
    } else {
        u32::from(code) - 32
    }
}

/// Whether the remaining run goes into digit pairs: at least four at the end, six in the middle.
fn opens_digit_run(text: &[u8], from: usize) -> bool {
    let run = count_digits(text, from);
    run.is_multiple_of(2) && (run >= 6 || (run >= 4 && from + run == text.len()))
}

/// The symbol values for `text` (ASCII only), start to check symbol, before the stop pattern:
/// code set C for the whole text when it is all digits (two or more), or for a leading run of
/// four; otherwise A or B by the characters ahead, switching to C for runs of digits worth it and
/// between A and B as needed.
pub fn code128_values(text: &str) -> Vec<u32> {
    let text = text.as_bytes();
    let leading = count_digits(text, 0);
    let mut set = if (leading == text.len() && leading >= 2) || leading >= 4 {
        CodeSet::C
    } else {
        choose_letter_set(text, 0)
    };
    let mut values = vec![set.start()];
    let mut index = 0;
    while let Some(&code) = text.get(index) {
        if set == CodeSet::C {
            let pair = text.get(index..index + 2);
            if let Some(&[high, low]) = pair
                && high.is_ascii_digit()
                && low.is_ascii_digit()
            {
                values.push(u32::from(high - b'0') * 10 + u32::from(low - b'0'));
                index += 2;
                continue;
            }
            set = choose_letter_set(text, index);
            values.push(set.switch());
            continue;
        }
        if opens_digit_run(text, index) {
            set = CodeSet::C;
            values.push(set.switch());
            continue;
        }
        let needed = if code < 32 {
            CodeSet::A
        } else if code >= 96 {
            CodeSet::B
        } else {
            set
        };
        if needed != set {
            set = needed;
            values.push(set.switch());
            continue;
        }
        values.push(letter_value(code, set));
        index += 1;
    }
    let weighted: u64 = values
        .iter()
        .enumerate()
        .map(|(position, &value)| u64::from(value) * position.max(1) as u64)
        .sum();
    values.push((weighted % 103) as u32);
    values
}

/// The modules of a run of symbol values and the stop pattern, `true` for a bar.
pub(super) fn code128_modules(values: &[u32]) -> Vec<bool> {
    let mut modules = Vec::new();
    for &value in values.iter().chain(std::iter::once(&STOP_VALUE)) {
        let pattern = PATTERNS.get(value as usize).copied().unwrap_or_default();
        for (element, width) in pattern.bytes().enumerate() {
            for _ in 0..(width - b'0') {
                modules.push(element % 2 == 0);
            }
        }
    }
    modules
}
