//! The color strings a swatch reads and the names it gives them: React Aria's `parseColor` and
//! `Color.getColorName` in English (hex, `rgb()`, `hsl()` and `hsb()` strings; names from the
//! OKLCH lightness, chroma and hue).

use egui::Color32;

/// A color a swatch can draw: red, green and blue from 0 to 255, alpha from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SwatchColor {
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    pub alpha: f64,
}

impl SwatchColor {
    /// Reads a hex (`#369`, `#336699`, with or without alpha), comma-separated `rgb()`/`rgba()`,
    /// `hsl()`/`hsla()` or `hsb()`/`hsba()` string; anything else is no color.
    pub fn parse(text: &str) -> Option<Self> {
        text.strip_prefix('#')
            .and_then(Self::from_hex)
            .or_else(|| parse_rgb(text))
            .or_else(|| parse_cylinder(text, "hsb").map(|[h, s, b, a]| hsb_to_rgb(h, s, b, a)))
            .or_else(|| parse_cylinder(text, "hsl").map(|[h, s, l, a]| hsl_to_rgb(h, s, l, a)))
    }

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
            u8::from_str_radix(doubled.get(at..at + 2).unwrap_or_default(), 16)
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

    /// The color's English name, such as `dark grayish cyan blue` (`getColorName('en-US')`).
    pub fn name(self) -> String {
        let [lightness, chroma, hue] = to_oklch(self.red, self.green, self.blue);
        if lightness > 0.999 {
            return "white".to_owned();
        }
        if lightness < 0.001 {
            return "black".to_owned();
        }
        let (hue_name, lightness) = hue_name(lightness, chroma, hue);
        let chroma_word = if (GRAY_THRESHOLD..=0.1).contains(&chroma) {
            if lightness >= 0.7 { "pale" } else { "grayish" }
        } else if chroma >= 0.15 {
            "vibrant"
        } else {
            ""
        };
        let lightness_word = if lightness < 0.3 {
            "very dark"
        } else if lightness < MAX_DARK_LIGHTNESS {
            "dark"
        } else if lightness < 0.7 {
            ""
        } else if lightness < 0.85 {
            "light"
        } else {
            "very light"
        };
        let mut name = [lightness_word, chroma_word, &hue_name]
            .into_iter()
            .filter(|word| !word.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        if self.alpha < 1.0 {
            let percent = ((1.0 - self.alpha) * 100.0).round();
            name = format!("{name}, {percent}% transparent");
        }
        name
    }
}

// Lightness threshold between orange and brown.
const ORANGE_LIGHTNESS_THRESHOLD: f64 = 0.68;
// Lightness threshold between pure yellow and "yellow green".
const YELLOW_GREEN_LIGHTNESS_THRESHOLD: f64 = 0.85;
// The maximum lightness considered to be "dark".
const MAX_DARK_LIGHTNESS: f64 = 0.55;
// The chroma threshold between gray and color.
const GRAY_THRESHOLD: f64 = 0.001;
const OKLCH_HUES: [(f64, &str); 10] = [
    (0.0, "pink"),
    (15.0, "red"),
    (48.0, "orange"),
    (94.0, "yellow"),
    (135.0, "green"),
    (175.0, "cyan"),
    (264.0, "blue"),
    (284.0, "purple"),
    (320.0, "magenta"),
    (349.0, "pink"),
];

/// The hue's name, and the lightness the name's words go by (`getOklchHue`).
fn hue_name(lightness: f64, chroma: f64, hue: f64) -> (String, f64) {
    if chroma < GRAY_THRESHOLD {
        return ("gray".to_owned(), lightness);
    }
    let mut lightness = lightness;
    for (index, (start, name)) in OKLCH_HUES.iter().enumerate() {
        let (next, next_name) = OKLCH_HUES
            .get(index + 1)
            .copied()
            .unwrap_or((360.0, "pink"));
        if hue >= *start && hue < next {
            let mut name = (*name).to_owned();
            // Orange splits into brown and orange by lightness.
            if name == "orange" {
                if lightness < ORANGE_LIGHTNESS_THRESHOLD {
                    "brown".clone_into(&mut name);
                } else {
                    lightness = lightness - ORANGE_LIGHTNESS_THRESHOLD + MAX_DARK_LIGHTNESS;
                }
            }
            // At least halfway to the next hue adds the next hue's name.
            if hue > start + (next - start) / 2.0 && name != next_name {
                name = format!("{name} {next_name}");
            } else if name == "yellow" && lightness < YELLOW_GREEN_LIGHTNESS_THRESHOLD {
                "yellow green".clone_into(&mut name);
            }
            return (name, lightness);
        }
    }
    ("pink".to_owned(), lightness)
}

/// A JavaScript `Number()` of a trimmed part: finite decimal text, never empty.
fn number(part: &str) -> Option<f64> {
    let part = part.trim();
    if part.is_empty() {
        return None;
    }
    part.parse::<f64>().ok().filter(|value| value.is_finite())
}

fn parse_rgb(text: &str) -> Option<SwatchColor> {
    let inner = text
        .strip_prefix("rgba(")
        .or_else(|| text.strip_prefix("rgb("))?
        .strip_suffix(')')?;
    let parts = inner.split(',').map(number).collect::<Option<Vec<f64>>>()?;
    if parts.len() < 3 {
        return None;
    }
    let channel = |at: usize| parts.get(at).copied().unwrap_or_default().clamp(0.0, 255.0);
    Some(SwatchColor {
        red: channel(0),
        green: channel(1),
        blue: channel(2),
        alpha: parts.get(3).map_or(1.0, |alpha| alpha.clamp(0.0, 1.0)),
    })
}

/// `hsl(h, s%, l%)`, `hsla(h, s%, l%, a)` and the same for `hsb`: hue, two percentages and alpha.
fn parse_cylinder(text: &str, name: &str) -> Option<[f64; 4]> {
    let (inner, with_alpha) = if let Some(rest) = text.strip_prefix(&format!("{name}a(")) {
        (rest.strip_suffix(')')?, true)
    } else {
        (
            text.strip_prefix(&format!("{name}("))?.strip_suffix(')')?,
            false,
        )
    };
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    let (&[hue, first, second], rest) = parts.split_first_chunk::<3>()?;
    let alpha = match (with_alpha, rest) {
        (true, &[alpha]) => number(alpha)?,
        (false, []) => 1.0,
        _ => return None,
    };
    let hue = number(hue)?;
    let first = number(first.strip_suffix('%')?)?;
    let second = number(second.strip_suffix('%')?)?;
    let hue = if (hue - 360.0).abs() < f64::EPSILON {
        hue
    } else {
        hue.rem_euclid(360.0)
    };
    Some([
        hue,
        first.clamp(0.0, 100.0),
        second.clamp(0.0, 100.0),
        alpha.clamp(0.0, 1.0),
    ])
}

fn hsb_to_rgb(hue: f64, saturation: f64, brightness: f64, alpha: f64) -> SwatchColor {
    let (s, v) = (saturation / 100.0, brightness / 100.0);
    let f = |n: f64| {
        let k = (n + hue / 60.0) % 6.0;
        (v - s * v * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0
    };
    SwatchColor {
        red: f(5.0).round(),
        green: f(3.0).round(),
        blue: f(1.0).round(),
        alpha,
    }
}

fn hsl_to_rgb(hue: f64, saturation: f64, lightness: f64, alpha: f64) -> SwatchColor {
    let (s, l) = (saturation / 100.0, lightness / 100.0);
    let a = s * l.min(1.0 - l);
    let f = |n: f64| {
        let k = (n + hue / 30.0) % 12.0;
        (l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0
    };
    SwatchColor {
        red: f(0.0).round(),
        green: f(8.0).round(),
        blue: f(4.0).round(),
        alpha,
    }
}

fn multiply(m: [f64; 9], [x, y, z]: [f64; 3]) -> [f64; 3] {
    [
        m[0] * x + m[1] * y + m[2] * z,
        m[3] * x + m[4] * y + m[5] * z,
        m[6] * x + m[7] * y + m[8] * z,
    ]
}

fn linear(value: f64) -> f64 {
    let magnitude = value.abs();
    if magnitude <= 0.04045 {
        value / 12.92
    } else {
        value.signum() * ((magnitude + 0.055) / 1.055).powf(2.4)
    }
}

/// sRGB channels from 0 to 255 as OKLCH lightness, chroma and hue in degrees.
fn to_oklch(red: f64, green: f64, blue: f64) -> [f64; 3] {
    let linear_rgb = [red, green, blue].map(|channel| linear(channel / 255.0));
    #[expect(
        clippy::unreadable_literal,
        reason = "the exact fractions of the sRGB to OKLCH matrices, written as the CSS Color 4 reference gives them"
    )]
    let to_xyz = [
        506752.0 / 1228815.0,
        87881.0 / 245763.0,
        12673.0 / 70218.0,
        87098.0 / 409605.0,
        175762.0 / 245763.0,
        12673.0 / 175545.0,
        7918.0 / 409605.0,
        87881.0 / 737289.0,
        1001167.0 / 1053270.0,
    ];
    let xyz = multiply(to_xyz, linear_rgb);
    #[expect(
        clippy::unreadable_literal,
        reason = "the exact fractions of the sRGB to OKLCH matrices, written as the CSS Color 4 reference gives them"
    )]
    let to_lms = [
        0.819022437996703,
        0.3619062600528904,
        -0.1288737815209879,
        0.0329836539323885,
        0.9292868615863434,
        0.0361446663506424,
        0.0481771893596242,
        0.2642395317527308,
        0.6335478284694309,
    ];
    #[expect(
        clippy::unreadable_literal,
        reason = "the exact fractions of the sRGB to OKLCH matrices, written as the CSS Color 4 reference gives them"
    )]
    let to_oklab = [
        0.210454268309314,
        0.7936177747023054,
        -0.0040720430116193,
        1.9779985324311684,
        -2.42859224204858,
        0.450593709617411,
        0.0259040424655478,
        0.7827717124575296,
        -0.8086757549230774,
    ];
    let lms = multiply(to_lms, xyz).map(f64::cbrt);
    let [lightness, green_red, blue_yellow] = multiply(to_oklab, lms);
    let hue = blue_yellow.atan2(green_red).to_degrees();
    [
        lightness,
        green_red.hypot(blue_yellow),
        if hue >= 0.0 { hue } else { hue + 360.0 },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(text: &str) -> Option<String> {
        SwatchColor::parse(text).map(SwatchColor::name)
    }

    #[test]
    fn reads_the_notations_react_aria_reads() {
        assert_eq!(
            SwatchColor::parse("#369").map(SwatchColor::key),
            Some([51, 102, 153, 255])
        );
        assert_eq!(
            SwatchColor::parse("rgb(51, 102, 153)").map(SwatchColor::key),
            Some([51, 102, 153, 255])
        );
        assert_eq!(
            SwatchColor::parse("hsl(210, 50%, 40%)").map(SwatchColor::key),
            Some([51, 102, 153, 255])
        );
        assert_eq!(SwatchColor::parse("red"), None);
        assert_eq!(SwatchColor::parse("rgb(1 2 3)"), None);
        assert_eq!(SwatchColor::parse(""), None);
    }

    #[test]
    fn names_colors_as_react_aria_does() {
        assert_eq!(name("#336699").as_deref(), Some("dark grayish cyan blue"));
        assert_eq!(name("#ff0000").as_deref(), Some("vibrant red"));
        assert_eq!(name("#ffffff").as_deref(), Some("white"));
        assert_eq!(name("#00000080").as_deref(), Some("black"));
        assert_eq!(name("#80808080").as_deref(), Some("gray, 50% transparent"));
    }
}
