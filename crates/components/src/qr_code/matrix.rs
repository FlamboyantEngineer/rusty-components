//! QR module grids: function patterns, codeword placement, masks and format information
//! (ui-components `qr-matrix.ts`; RC-QR-CODE-1.3).

use super::QrErrorCorrection;

/// A square grid of modules being drawn, with the modules that belong to function patterns.
pub(super) struct QrGrid {
    pub(super) size: usize,
    /// Rows of modules, top to bottom; true is dark.
    pub(super) modules: Vec<Vec<bool>>,
    /// Rows of flags marking function modules, which data and masks leave alone.
    reserved: Vec<Vec<bool>>,
}

/// The number of masks a symbol can use.
pub(super) const MASK_COUNT: u8 = 8;

/// The two bits each level writes in the format information.
fn format_level_bits(level: QrErrorCorrection) -> u32 {
    match level {
        QrErrorCorrection::Low => 1,
        QrErrorCorrection::Medium => 0,
        QrErrorCorrection::Quartile => 3,
        QrErrorCorrection::High => 2,
    }
}

/// Whether the mask's condition holds at column `x`, row `y`; such a data module is inverted.
fn mask_condition(mask: u8, x: usize, y: usize) -> bool {
    match mask {
        0 => (x + y).is_multiple_of(2),
        1 => y.is_multiple_of(2),
        2 => x.is_multiple_of(3),
        3 => (x + y).is_multiple_of(3),
        4 => (x / 3 + y / 2).is_multiple_of(2),
        5 => (x * y) % 2 + (x * y) % 3 == 0,
        6 => ((x * y) % 2 + (x * y) % 3).is_multiple_of(2),
        7 => ((x + y) % 2 + (x * y) % 3).is_multiple_of(2),
        _ => false,
    }
}

fn is_bit_set(value: u32, bit: usize) -> bool {
    (value >> bit) & 1 != 0
}

impl QrGrid {
    /// Draws a function module at column `x`, row `y`, and reserves it; positions outside the
    /// grid are left alone.
    fn set_function(&mut self, x: isize, y: isize, dark: bool) {
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
            return;
        };
        if x >= self.size || y >= self.size {
            return;
        }
        if let Some(module) = self.modules.get_mut(y).and_then(|row| row.get_mut(x)) {
            *module = dark;
        }
        if let Some(reserved) = self.reserved.get_mut(y).and_then(|row| row.get_mut(x)) {
            *reserved = true;
        }
    }

    /// Draws a square of rings around a centre, dark or light by their distance from it.
    fn draw_rings(&mut self, x: isize, y: isize, radius: isize) {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let distance = dx.abs().max(dy.abs());
                // Finders (radius 4, with their separator) are light at 2 and 4; alignments at 1.
                let dark = if radius == 4 {
                    distance != 2 && distance != 4
                } else {
                    distance != 1
                };
                self.set_function(x + dx, y + dy, dark);
            }
        }
    }

    /// Writes the 15 format bits (level and mask with their BCH code) in both copies, and the
    /// dark module beside the lower left finder.
    pub(super) fn draw_format_bits(&mut self, level: QrErrorCorrection, mask: u8) {
        let data = (format_level_bits(level) << 3) | u32::from(mask);
        let mut remainder = data;
        for _ in 0..10 {
            remainder = (remainder << 1) ^ ((remainder >> 9) * 0x537);
        }
        let bits = ((data << 10) | remainder) ^ 0x5412;
        let size = signed(self.size);
        for bit in 0..15isize {
            let dark = is_bit_set(bits, bit.unsigned_abs());
            let first = match bit {
                0..=5 => (8, bit),
                6..=7 => (8, bit + 1),
                8 => (7, 8),
                _ => (14 - bit, 8),
            };
            let second = if bit < 8 {
                (size - 1 - bit, 8)
            } else {
                (8, size - 15 + bit)
            };
            self.set_function(first.0, first.1, dark);
            self.set_function(second.0, second.1, dark);
        }
        self.set_function(8, size - 8, true);
    }

    /// Writes the 18 version bits (version 7 and up) next to the upper right and lower left
    /// finders.
    fn draw_version_bits(&mut self, version: usize) {
        if version < 7 {
            return;
        }
        let version = u32::try_from(version).unwrap_or(0);
        let mut remainder = version;
        for _ in 0..12 {
            remainder = (remainder << 1) ^ ((remainder >> 11) * 0x1f25);
        }
        let bits = (version << 12) | remainder;
        let size = signed(self.size);
        for bit in 0..18isize {
            let along = size - 11 + bit % 3;
            let across = bit / 3;
            let dark = is_bit_set(bits, bit.unsigned_abs());
            self.set_function(along, across, dark);
            self.set_function(across, along, dark);
        }
    }

    /// A blank grid of `version` with its timing, finder, alignment and reserved format modules
    /// drawn.
    pub(super) fn new(version: usize) -> Self {
        let size = version * 4 + 17;
        let mut grid = Self {
            size,
            modules: vec![vec![false; size]; size],
            reserved: vec![vec![false; size]; size],
        };
        let extent = signed(size);
        for index in 0..extent {
            grid.set_function(6, index, index % 2 == 0);
            grid.set_function(index, 6, index % 2 == 0);
        }
        for (x, y) in [(3, 3), (extent - 4, 3), (3, extent - 4)] {
            grid.draw_rings(x, y, 4);
        }
        let alignments = alignment_positions(version);
        let last = alignments.len().saturating_sub(1);
        for (row, &y) in alignments.iter().enumerate() {
            for (column, &x) in alignments.iter().enumerate() {
                // The three corners the finders already take.
                let finder_corner =
                    (row == 0 && (column == 0 || column == last)) || (row == last && column == 0);
                if !finder_corner {
                    grid.draw_rings(signed(x), signed(y), 2);
                }
            }
        }
        grid.draw_format_bits(QrErrorCorrection::Medium, 0);
        grid.draw_version_bits(version);
        grid
    }

    /// Writes the codewords' bits, most significant first, into the modules no function pattern
    /// holds.
    pub(super) fn place_codewords(&mut self, codewords: &[u8]) {
        let total = codewords.len() * 8;
        let mut index = 0;
        for (x, y) in placement_order(self.size) {
            let reserved = self
                .reserved
                .get(y)
                .and_then(|row| row.get(x))
                .is_none_or(|&reserved| reserved);
            if reserved || index >= total {
                continue;
            }
            let Some(module) = self.modules.get_mut(y).and_then(|row| row.get_mut(x)) else {
                continue;
            };
            let byte = codewords.get(index >> 3).copied().unwrap_or(0);
            *module = (byte >> (7 - (index & 7))) & 1 == 1;
            index += 1;
        }
    }

    /// Inverts the data modules whose mask condition holds; applying the same mask again undoes
    /// it.
    pub(super) fn apply_mask(&mut self, mask: u8) {
        for (y, (row, reserved)) in self.modules.iter_mut().zip(&self.reserved).enumerate() {
            for (x, (dark, &fixed)) in row.iter_mut().zip(reserved).enumerate() {
                if !fixed && mask_condition(mask, x, y) {
                    *dark = !*dark;
                }
            }
        }
    }
}

/// A grid coordinate as a signed number, for offsets that may fall outside the grid.
fn signed(value: usize) -> isize {
    isize::try_from(value).unwrap_or(isize::MAX)
}

/// The centres of the alignment patterns along each axis.
fn alignment_positions(version: usize) -> Vec<usize> {
    if version == 1 {
        return Vec::new();
    }
    let count = version / 7 + 2;
    let step = (version * 8 + count * 3 + 5) / (count * 4 - 4) * 2;
    let size = version * 4 + 17;
    let mut positions = vec![6];
    let mut position = size - 7;
    while positions.len() < count {
        positions.insert(1, position);
        position = position.saturating_sub(step);
    }
    positions
}

/// Every module position in codeword order: two-column strips from the right, alternately up
/// and down.
fn placement_order(size: usize) -> Vec<(usize, usize)> {
    let mut order = Vec::with_capacity(size * size);
    let mut right = size - 1;
    while right >= 1 {
        // The vertical timing pattern takes column 6, so the strip left of it shifts by one.
        let column = if right <= 6 { right - 1 } else { right };
        let upward = (column + 1) & 2 == 0;
        for step in 0..size {
            let y = if upward { size - 1 - step } else { step };
            order.push((column, y));
            order.push((column - 1, y));
        }
        if right < 2 {
            break;
        }
        right -= 2;
    }
    order
}
