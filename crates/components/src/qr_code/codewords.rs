//! QR codewords: capacities, byte-mode data, Reed–Solomon error correction blocks and
//! interleaving (ui-components `qr-codewords.ts`, `qr-reed-solomon.ts`; RC-QR-CODE-1.1, 1.2).

use super::QrErrorCorrection;
use crate::common::part::slice_part;

/// The largest QR version.
pub(super) const MAX_VERSION: usize = 40;

/// Error correction codewords per block, by level, indexed by version (index 0 unused).
#[rustfmt::skip]
const ECC_PER_BLOCK: [[u8; 41]; 4] = [
    // low
    [0, 7, 10, 15, 20, 26, 18, 20, 24, 30, 18, 20, 24, 26, 30, 22, 24, 28, 30, 28, 28, 28, 28, 30, 30, 26, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30],
    // medium
    [0, 10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24, 28, 28, 26, 26, 26, 26, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28],
    // quartile
    [0, 13, 22, 18, 26, 18, 24, 18, 22, 20, 24, 28, 26, 24, 20, 30, 24, 28, 28, 26, 30, 28, 30, 30, 30, 30, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30],
    // high
    [0, 17, 28, 22, 16, 22, 28, 26, 26, 24, 28, 24, 28, 22, 24, 24, 30, 28, 28, 26, 28, 30, 24, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30],
];

/// Error correction blocks, by level, indexed by version (index 0 unused).
#[rustfmt::skip]
const BLOCK_COUNT: [[u8; 41]; 4] = [
    // low
    [0, 1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 6, 6, 6, 6, 7, 8, 8, 9, 9, 10, 12, 12, 12, 13, 14, 15, 16, 17, 18, 19, 19, 20, 21, 22, 24, 25],
    // medium
    [0, 1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10, 10, 11, 13, 14, 16, 17, 17, 18, 20, 21, 23, 25, 26, 28, 29, 31, 33, 35, 37, 38, 40, 43, 45, 47, 49],
    // quartile
    [0, 1, 1, 2, 2, 4, 4, 6, 6, 8, 8, 8, 10, 12, 16, 12, 17, 16, 18, 21, 20, 23, 23, 25, 27, 29, 34, 34, 35, 38, 40, 43, 45, 48, 51, 53, 56, 59, 62, 65, 68],
    // high
    [0, 1, 1, 2, 4, 4, 4, 5, 6, 8, 8, 11, 11, 16, 16, 18, 16, 19, 21, 25, 25, 25, 34, 30, 32, 35, 37, 40, 42, 45, 48, 51, 54, 57, 60, 63, 66, 70, 74, 77, 81],
];

const BYTE_MODE_INDICATOR: u32 = 0b0100;
const PAD_CODEWORDS: [u8; 2] = [0xec, 0x11];
/// The field's reducing polynomial, x^8 + x^4 + x^3 + x^2 + 1.
const FIELD_POLYNOMIAL: u32 = 0x11d;

fn level_index(level: QrErrorCorrection) -> usize {
    match level {
        QrErrorCorrection::Low => 0,
        QrErrorCorrection::Medium => 1,
        QrErrorCorrection::Quartile => 2,
        QrErrorCorrection::High => 3,
    }
}

fn ecc_per_block(version: usize, level: QrErrorCorrection) -> usize {
    ECC_PER_BLOCK
        .get(level_index(level))
        .and_then(|row| row.get(version))
        .map_or(0, |&count| usize::from(count))
}

fn block_count(version: usize, level: QrErrorCorrection) -> usize {
    BLOCK_COUNT
        .get(level_index(level))
        .and_then(|row| row.get(version))
        .map_or(0, |&count| usize::from(count))
}

/// The modules of a version left for codewords once the function patterns are drawn.
pub(super) fn count_raw_data_modules(version: usize) -> usize {
    let mut modules = (16 * version + 128) * version + 64;
    if version >= 2 {
        let alignments = version / 7 + 2;
        modules -= (25 * alignments - 10) * alignments - 55;
        if version >= 7 {
            modules -= 36;
        }
    }
    modules
}

/// The data codewords a version holds at a level, once error correction takes its share.
pub(super) fn count_data_codewords(version: usize, level: QrErrorCorrection) -> usize {
    count_raw_data_modules(version) / 8
        - ecc_per_block(version, level) * block_count(version, level)
}

/// The width of the byte-mode character count: 8 bits up to version 9, then 16.
fn count_bits(version: usize) -> usize {
    if version < 10 { 8 } else { 16 }
}

/// The most UTF-8 bytes a byte-mode symbol can hold at this level, after its mode and length.
pub(super) fn max_byte_length(level: QrErrorCorrection) -> usize {
    count_data_codewords(MAX_VERSION, level) - (4 + count_bits(MAX_VERSION)).div_ceil(8)
}

/// The smallest version whose data codewords hold `length` bytes at `level`, if any does.
pub(super) fn select_version(length: usize, level: QrErrorCorrection) -> Option<usize> {
    (1..=MAX_VERSION).find(|&version| {
        4 + count_bits(version) + 8 * length <= count_data_codewords(version, level) * 8
    })
}

/// Appends the low `length` bits of `value` to `bits`, most significant first.
fn append_bits(bits: &mut Vec<bool>, value: u32, length: usize) {
    for bit in (0..length).rev() {
        bits.push((value >> bit) & 1 == 1);
    }
}

/// The data codewords of `bytes` in one byte-mode segment: the mode, the count, the bytes, a
/// terminator, zero bits to a whole codeword, then alternating pad codewords to fill the version.
pub(super) fn encode_data_codewords(
    bytes: &[u8],
    version: usize,
    level: QrErrorCorrection,
) -> Vec<u8> {
    let capacity = count_data_codewords(version, level) * 8;
    let mut bits = Vec::with_capacity(capacity);
    append_bits(&mut bits, BYTE_MODE_INDICATOR, 4);
    // select_version keeps the length within the count's 16 bits.
    append_bits(
        &mut bits,
        u32::try_from(bytes.len()).unwrap_or(0),
        count_bits(version),
    );
    for &byte in bytes {
        append_bits(&mut bits, u32::from(byte), 8);
    }
    let terminator = 4.min(capacity - bits.len());
    append_bits(&mut bits, 0, terminator);
    let fill = (8 - bits.len() % 8) % 8;
    append_bits(&mut bits, 0, fill);
    let mut codewords: Vec<u8> = bits
        .chunks(8)
        .map(|byte| {
            byte.iter()
                .fold(0u8, |acc, &bit| (acc << 1) | u8::from(bit))
        })
        .collect();
    let missing = (capacity / 8).saturating_sub(codewords.len());
    codewords.extend(PAD_CODEWORDS.iter().cycle().take(missing));
    codewords
}

/// The product of two field elements, by shift-and-add with reduction.
fn multiply_field(x: u8, y: u8) -> u8 {
    let mut product: u32 = 0;
    for bit in (0..8).rev() {
        product = (product << 1) ^ ((product >> 7) * FIELD_POLYNOMIAL);
        product ^= ((u32::from(y) >> bit) & 1) * u32::from(x);
    }
    // The reduction keeps the product below 256.
    u8::try_from(product).unwrap_or(0)
}

/// The generator polynomial of `degree`, highest coefficient first, without its leading 1.
pub(super) fn create_generator(degree: usize) -> Vec<u8> {
    let mut coefficients = vec![0u8; degree];
    if degree == 0 {
        return coefficients;
    }
    if let Some(last) = coefficients.last_mut() {
        *last = 1;
    }
    let mut root = 1u8;
    for _ in 0..degree {
        for index in 0..degree {
            let next = coefficients.get(index + 1).copied().unwrap_or(0);
            if let Some(coefficient) = coefficients.get_mut(index) {
                *coefficient = multiply_field(*coefficient, root) ^ next;
            }
        }
        root = multiply_field(root, 2);
    }
    coefficients
}

/// The remainder of a data block divided by the generator shared by every block of the symbol.
pub(super) fn compute_error_correction(data: &[u8], generator: &[u8]) -> Vec<u8> {
    let mut remainder = vec![0u8; generator.len()];
    for &codeword in data {
        let factor = codeword ^ remainder.first().copied().unwrap_or(0);
        if !remainder.is_empty() {
            remainder.remove(0);
            remainder.push(0);
        }
        for (slot, &coefficient) in remainder.iter_mut().zip(generator) {
            *slot ^= multiply_field(coefficient, factor);
        }
    }
    remainder
}

/// Splits the data codewords into the version's blocks, appends each block's error correction
/// codewords, and interleaves the blocks column by column into the final codeword sequence.
pub(super) fn interleave_codewords(
    data: &[u8],
    version: usize,
    level: QrErrorCorrection,
) -> Vec<u8> {
    let blocks = block_count(version, level).max(1);
    let ecc_length = ecc_per_block(version, level);
    let total = count_raw_data_modules(version) / 8;
    let short_blocks = blocks - total % blocks;
    let short_length = total / blocks - ecc_length;
    let generator = create_generator(ecc_length);
    let mut data_blocks = Vec::with_capacity(blocks);
    let mut ecc_blocks = Vec::with_capacity(blocks);
    let mut start = 0;
    for block in 0..blocks {
        let length = short_length + usize::from(block >= short_blocks);
        let end = (start + length).min(data.len());
        let slice = slice_part(data, start.min(end)..end);
        start += length;
        ecc_blocks.push(compute_error_correction(slice, &generator));
        data_blocks.push(slice);
    }
    let mut sequence = Vec::with_capacity(total);
    for column in 0..=short_length {
        for block in &data_blocks {
            if let Some(&codeword) = block.get(column) {
                sequence.push(codeword);
            }
        }
    }
    for column in 0..ecc_length {
        for block in &ecc_blocks {
            sequence.push(block.get(column).copied().unwrap_or(0));
        }
    }
    sequence
}
