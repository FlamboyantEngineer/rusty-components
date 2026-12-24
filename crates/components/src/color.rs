//! A color as a text gives it, with its fractions, and its conversions from hex, HSB and HSL, which
//! the swatches, the color field and the math preview share.

mod names;

use crate::common::part::str_part;
use egui::Color32;

/// A color in RGB: red, green and blue from 0 to 255, alpha from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rgba {
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    pub alpha: f64,
}

impl Rgba {
    /// Three, four, six or eight hex digits.
    pub fn from_hex(digits: &str) -> Option<Self> {
        if !matches!(digits.len(), 3 | 4 | 6 | 8) || !digits.bytes().all(|c| c.is_ascii_hexdigit())
        {
            return None;
        }
        let doubled: String = if digits.len() < 6 {
            digits.chars().flat_map(|c| [c, c]).collect()
        } else {
            digits.to_owned()
        };
        let channel = |at: usize| {
            u8::from_str_radix(str_part(&doubled, at..at + 2), 16)
                .ok()
                .map(f64::from)
        };
        Some(Self {
            red: channel(0)?,
            green: channel(2)?,
            blue: channel(4)?,
            alpha: if doubled.len() == 8 {
                channel(6)? / 255.0
            } else {
                1.0
            },
        })
    }

    /// The color a CSS name gives, in lower case.
    pub fn named(name: &str) -> Option<Self> {
        let at = names::CSS_COLOR_NAMES.binary_search_by(|(known, _)| (*known).cmp(name));
        let (_, digits) = names::CSS_COLOR_NAMES.get(at.ok()?)?;
        Self::from_hex(digits)
    }

    /// From a hue in degrees, a saturation and a brightness from 0 to 100, without rounding.
    pub fn from_hsb(hue: f64, saturation: f64, brightness: f64, alpha: f64) -> Self {
        let (s, v) = (saturation / 100.0, brightness / 100.0);
        let f = |n: f64| {
            let k = (n + hue / 60.0) % 6.0;
            (v - s * v * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0
        };
        Self {
            red: f(5.0),
            green: f(3.0),
            blue: f(1.0),
            alpha,
        }
    }

    /// From a hue in degrees, a saturation and a lightness from 0 to 100, without rounding.
    pub fn from_hsl(hue: f64, saturation: f64, lightness: f64, alpha: f64) -> Self {
        let (s, l) = (saturation / 100.0, lightness / 100.0);
        let a = s * l.min(1.0 - l);
        let f = |n: f64| {
            let k = (n + hue / 30.0) % 12.0;
            (l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0
        };
        Self {
            red: f(0.0),
            green: f(8.0),
            blue: f(4.0),
            alpha,
        }
    }

    /// The color with each channel a whole number, as React Aria converts one.
    pub fn rounded(self) -> Self {
        Self {
            red: self.red.round(),
            green: self.green.round(),
            blue: self.blue.round(),
            alpha: self.alpha,
        }
    }

    /// The color to paint.
    pub fn color32(self) -> Color32 {
        let [red, green, blue, alpha] = self.key();
        Color32::from_rgba_unmultiplied(red, green, blue, alpha)
    }

    /// The canonical form, which compares colors whatever their spelling (`toString('hexa')`).
    /// It does not go through [`Color32`], whose channels are multiplied by the alpha.
    pub fn key(self) -> [u8; 4] {
        [self.red, self.green, self.blue, self.alpha * 255.0]
            .map(|value| value.round().clamp(0.0, 255.0) as u8)
    }
}
