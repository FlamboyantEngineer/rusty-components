//! A color field's value model: reading color text in any CSS form, the formats it is written
//! and edited in, and the conversions between RGB, HSL and HSB (after ui-components'
//! `color-values.ts` and React Aria's color classes).

use super::names::CSS_COLOR_NAMES;

/// How a color is written and edited (RC-COLOR-FIELD-3): hex, RGB, HSL or HSB; alpha follows
/// from the color and transparency, not from the format.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ColorFormat {
    /// `#3366FF`, stored `#3366ff`.
    #[default]
    Hex,
    /// `rgb(51, 102, 255)`.
    Rgb,
    /// `hsl(220, 100%, 60%)`.
    Hsl,
    /// `hsb(220, 80%, 100%)`.
    Hsb,
}

impl ColorFormat {
    /// The format's name in upper case, as its segment shows it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Hex => "HEX",
            Self::Rgb => "RGB",
            Self::Hsl => "HSL",
            Self::Hsb => "HSB",
        }
    }

    /// The channels the format's inputs edit; hex has one input of its own.
    pub(super) fn channels(self) -> &'static [Channel] {
        match self {
            Self::Hex => &[],
            Self::Rgb => &[Channel::Red, Channel::Green, Channel::Blue],
            Self::Hsl => &[Channel::Hue, Channel::Saturation, Channel::Lightness],
            Self::Hsb => &[Channel::Hue, Channel::Saturation, Channel::Brightness],
        }
    }
}

/// A channel a color input edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Channel {
    Red,
    Green,
    Blue,
    Hue,
    Saturation,
    Lightness,
    Brightness,
    Alpha,
}

impl Channel {
    /// The channel's name, as React Aria gives it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Red => "Red",
            Self::Green => "Green",
            Self::Blue => "Blue",
            Self::Hue => "Hue",
            Self::Saturation => "Saturation",
            Self::Lightness => "Lightness",
            Self::Brightness => "Brightness",
            Self::Alpha => "Alpha",
        }
    }

    /// The highest value; every channel starts at 0.
    pub fn max(self) -> f64 {
        match self {
            Self::Red | Self::Green | Self::Blue => 255.0,
            Self::Hue => 360.0,
            Self::Saturation | Self::Lightness | Self::Brightness | Self::Alpha => 100.0,
        }
    }

    /// The text an input shows for the channel's value: degrees for the hue, a percent for
    /// saturation, lightness, brightness and alpha, a whole number for the others.
    pub fn text(self, value: f64) -> String {
        let value = number_text(value, 0);
        match self {
            Self::Red | Self::Green | Self::Blue => value,
            Self::Hue => format!("{value}°"),
            Self::Saturation | Self::Lightness | Self::Brightness | Self::Alpha => {
                format!("{value}%")
            }
        }
    }

    /// Reads an input's text: a number, with or without its sign, `°` or `deg` for the hue and
    /// `%` for the others.
    pub fn read(self, text: &str) -> Option<f64> {
        let text = text.trim();
        let number_part = match self {
            Self::Hue => text.strip_suffix('°').or_else(|| text.strip_suffix("deg")),
            Self::Red
            | Self::Green
            | Self::Blue
            | Self::Saturation
            | Self::Lightness
            | Self::Brightness
            | Self::Alpha => text.strip_suffix('%'),
        };
        let text = number_part.unwrap_or(text);
        number(text).map(|value| value.clamp(0.0, self.max()))
    }
}

/// A color the picker edits: hue in degrees, saturation and brightness from 0 to 100, alpha
/// from 0 to 1. The picker keeps HSB so a gray keeps the hue it was given.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Hsba {
    pub hue: f64,
    pub saturation: f64,
    pub brightness: f64,
    pub alpha: f64,
}

/// A color in RGB, each channel from 0 to 255, alpha from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Rgba {
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    pub alpha: f64,
}

impl Rgba {
    pub fn color32(self) -> egui::Color32 {
        let channel = |value: f64| value.round().clamp(0.0, 255.0) as u8;
        egui::Color32::from_rgba_unmultiplied(
            channel(self.red),
            channel(self.green),
            channel(self.blue),
            channel(self.alpha * 255.0),
        )
    }

    pub fn to_hsba(self) -> Hsba {
        let [red, green, blue] = [self.red, self.green, self.blue].map(|value| value / 255.0);
        let max = red.max(green).max(blue);
        let min = red.min(green).min(blue);
        let delta = max - min;
        Hsba {
            hue: hue_of(red, green, blue, max, delta),
            saturation: if max == 0.0 { 0.0 } else { delta / max * 100.0 },
            brightness: max * 100.0,
            alpha: self.alpha,
        }
    }
}

/// The hue of an RGB color from 0 to 1, given its largest channel and its range.
fn hue_of(red: f64, green: f64, blue: f64, max: f64, delta: f64) -> f64 {
    if delta == 0.0 {
        return 0.0;
    }
    let sector = if (max - red).abs() < f64::EPSILON {
        (green - blue) / delta + if green < blue { 6.0 } else { 0.0 }
    } else if (max - green).abs() < f64::EPSILON {
        (blue - red) / delta + 2.0
    } else {
        (red - green) / delta + 4.0
    };
    sector * 60.0
}

impl Hsba {
    /// RGB with each channel rounded to a whole number, as React Aria converts it.
    pub fn to_rgba(self) -> Rgba {
        let (s, v) = (self.saturation / 100.0, self.brightness / 100.0);
        let f = |n: f64| {
            let k = (n + self.hue / 60.0) % 6.0;
            ((v - s * v * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0).round()
        };
        Rgba {
            red: f(5.0),
            green: f(3.0),
            blue: f(1.0),
            alpha: self.alpha,
        }
    }

    /// Hue, saturation and lightness, the last two from 0 to 100.
    pub fn to_hsl(self) -> [f64; 3] {
        let (s, v) = (self.saturation / 100.0, self.brightness / 100.0);
        let lightness = v * (1.0 - s / 2.0);
        let saturation = if lightness <= 0.0 || lightness >= 1.0 {
            0.0
        } else {
            (v - lightness) / lightness.min(1.0 - lightness)
        };
        [self.hue, saturation * 100.0, lightness * 100.0]
    }

    pub fn from_hsl(hue: f64, saturation: f64, lightness: f64, alpha: f64) -> Self {
        let (s, l) = (saturation / 100.0, lightness / 100.0);
        let brightness = l + s * l.min(1.0 - l);
        let saturation = if brightness == 0.0 {
            0.0
        } else {
            2.0 * (1.0 - l / brightness)
        };
        Self {
            hue,
            saturation: saturation * 100.0,
            brightness: brightness * 100.0,
            alpha,
        }
    }

    /// The value of one channel in `format`'s space; alpha as a percent.
    pub fn channel(self, format: ColorFormat, channel: Channel) -> f64 {
        let rgba = self.to_rgba();
        let [_, hsl_saturation, lightness] = self.to_hsl();
        match channel {
            Channel::Red => rgba.red,
            Channel::Green => rgba.green,
            Channel::Blue => rgba.blue,
            Channel::Hue => self.hue,
            Channel::Saturation if format == ColorFormat::Hsl => hsl_saturation,
            Channel::Saturation => self.saturation,
            Channel::Brightness => self.brightness,
            Channel::Lightness => lightness,
            Channel::Alpha => self.alpha * 100.0,
        }
    }

    /// The color with one channel set in `format`'s space; alpha as a percent.
    pub fn with_channel(self, format: ColorFormat, channel: Channel, value: f64) -> Self {
        let value = value.clamp(0.0, channel.max());
        match (format, channel) {
            (_, Channel::Alpha) => Self {
                alpha: value / 100.0,
                ..self
            },
            (_, Channel::Red | Channel::Green | Channel::Blue) => {
                let mut rgba = self.to_rgba();
                match channel {
                    Channel::Red => rgba.red = value,
                    Channel::Green => rgba.green = value,
                    Channel::Blue
                    | Channel::Hue
                    | Channel::Saturation
                    | Channel::Lightness
                    | Channel::Brightness
                    | Channel::Alpha => rgba.blue = value,
                }
                let mut next = rgba.to_hsba();
                // A gray has no hue of its own: keep the one it had.
                if next.saturation == 0.0 {
                    next.hue = self.hue;
                }
                next
            }
            (ColorFormat::Hsl, _) => {
                let [hue, saturation, lightness] = self.to_hsl();
                let [hue, saturation, lightness] = match channel {
                    Channel::Hue => [value, saturation, lightness],
                    Channel::Saturation => [hue, value, lightness],
                    Channel::Red
                    | Channel::Green
                    | Channel::Blue
                    | Channel::Lightness
                    | Channel::Brightness
                    | Channel::Alpha => [hue, saturation, value],
                };
                Self::from_hsl(hue, saturation, lightness, self.alpha)
            }
            _ => match channel {
                Channel::Hue => Self { hue: value, ..self },
                Channel::Saturation => Self {
                    saturation: value,
                    ..self
                },
                Channel::Red
                | Channel::Green
                | Channel::Blue
                | Channel::Lightness
                | Channel::Brightness
                | Channel::Alpha => Self {
                    brightness: value,
                    ..self
                },
            },
        }
    }
}

/// A JavaScript `Number()` of trimmed decimal text, never empty.
fn number(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let text = match text.strip_prefix('.') {
        Some(rest) => format!("0.{rest}"),
        None => match text.strip_prefix("-.") {
            Some(rest) => format!("-0.{rest}"),
            None => text.to_owned(),
        },
    };
    text.parse::<f64>().ok().filter(|value| value.is_finite())
}

/// A number with at most `digits` fraction digits and no trailing zeros, as JavaScript prints a
/// rounded number.
pub(super) fn number_text(value: f64, digits: i32) -> String {
    let scale = 10f64.powi(digits);
    let rounded = (value * scale).round() / scale;
    let rounded = if rounded == 0.0 { 0.0 } else { rounded };
    let text = format!("{rounded:.prec$}", prec = digits.max(0) as usize);
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// Reads a color text in any form the field reads (RC-COLOR-FIELD-4.1): hex with or without
/// `#`, a CSS color name, or `rgb()`, `hsl()` or `hsb()` with or without `a`, with commas or with
/// spaces and an alpha after a slash. `None` when it is no color.
pub(super) fn parse_color(text: &str) -> Option<Rgba> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    if let Ok(at) = CSS_COLOR_NAMES.binary_search_by(|(name, _)| (*name).cmp(lower.as_str())) {
        return CSS_COLOR_NAMES.get(at).and_then(|(_, hex)| parse_hex(hex));
    }
    parse_function(&lower).or_else(|| parse_hex(lower.strip_prefix('#').unwrap_or(&lower)))
}

/// Three, four, six or eight hex digits.
fn parse_hex(digits: &str) -> Option<Rgba> {
    if !matches!(digits.len(), 3 | 4 | 6 | 8) || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let doubled: String = if digits.len() <= 4 {
        digits.chars().flat_map(|digit| [digit, digit]).collect()
    } else {
        digits.to_owned()
    };
    let channel = |at: usize| {
        u8::from_str_radix(doubled.get(at..at + 2).unwrap_or_default(), 16)
            .ok()
            .map(f64::from)
    };
    Some(Rgba {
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

/// `rgb(…)`, `hsl(…)` or `hsb(…)`, each with or without `a`, in lower case.
fn parse_function(text: &str) -> Option<Rgba> {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let (name, rest) = collapsed.split_once('(')?;
    let inner = rest.strip_suffix(')')?;
    let space = name.trim().strip_suffix('a').unwrap_or(name.trim());
    if !matches!(space, "rgb" | "hsl" | "hsb") {
        return None;
    }
    let mut parts = inner.split('/').map(str::trim);
    let channels = parts.next()?;
    let slash_alpha = parts.next();
    if parts.next().is_some() {
        return None;
    }
    let mut values: Vec<&str> = if channels.contains(',') {
        channels.split(',').map(str::trim).collect()
    } else {
        channels.split(' ').collect()
    };
    match slash_alpha {
        Some(alpha) if values.len() == 3 => values.push(alpha),
        Some(_) => return None,
        None => {}
    }
    let (&[a, b, c], rest) = values.split_first_chunk::<3>()?;
    if rest.len() > 1 {
        return None;
    }
    let alpha = match rest.first() {
        Some(text) => match text.strip_suffix('%') {
            Some(percent) => number(percent)? / 100.0,
            None => number(text)?,
        },
        None => 1.0,
    }
    .clamp(0.0, 1.0);
    if space == "rgb" {
        let channel = |text: &str| -> Option<f64> {
            let value = match text.strip_suffix('%') {
                Some(percent) => number(percent)? * 255.0 / 100.0,
                None => number(text)?,
            };
            Some(value.clamp(0.0, 255.0))
        };
        return Some(Rgba {
            red: channel(a)?,
            green: channel(b)?,
            blue: channel(c)?,
            alpha,
        });
    }
    let hue = number(a.strip_suffix("deg").unwrap_or(a))?;
    let hue = if (hue - 360.0).abs() < f64::EPSILON {
        hue
    } else {
        hue.rem_euclid(360.0)
    };
    let percent = |text: &str| {
        number(text.strip_suffix('%').unwrap_or(text)).map(|value| value.clamp(0.0, 100.0))
    };
    let (first, second) = (percent(b)?, percent(c)?);
    let hsba = if space == "hsl" {
        Hsba::from_hsl(hue, first, second, alpha)
    } else {
        Hsba {
            hue,
            saturation: first,
            brightness: second,
            alpha,
        }
    };
    Some(exact_rgba(hsba))
}

/// RGB without rounding, so a color read from HSL or HSB text converts back to the same text.
fn exact_rgba(color: Hsba) -> Rgba {
    let (s, v) = (color.saturation / 100.0, color.brightness / 100.0);
    let f = |n: f64| {
        let k = (n + color.hue / 60.0) % 6.0;
        (v - s * v * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0
    };
    Rgba {
        red: f(5.0),
        green: f(3.0),
        blue: f(1.0),
        alpha: color.alpha,
    }
}

/// Reads a color text as the picker edits it: HSB, with the hue the text names when it is HSL
/// or HSB, so a gray written `hsl(210, 0%, 50%)` keeps its hue.
pub(super) fn parse_hsba(text: &str) -> Option<Hsba> {
    let rgba = parse_color(text)?;
    let mut hsba = rgba.to_hsba();
    let lower = text.trim().to_ascii_lowercase();
    if lower.starts_with("hs")
        && let Some((_, rest)) = lower.split_once('(')
        && let Some(hue) = rest
            .split([',', ' ', '/'])
            .find(|part| !part.is_empty())
            .and_then(|part| number(part.strip_suffix("deg").unwrap_or(part)))
    {
        hsba.hue = if (hue - 360.0).abs() < f64::EPSILON {
            hue
        } else {
            hue.rem_euclid(360.0)
        };
    }
    Some(hsba)
}

/// How a color is written: for display (hex in upper case, alpha to two decimals) or for storage
/// (hex in lower case, the exact alpha).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Writing {
    Display,
    Stored,
}

/// The color written in `format`, with its alpha while transparency is allowed or the color is
/// translucent (RC-COLOR-FIELD-2.5, RC-COLOR-FIELD-3.3).
pub(super) fn write_color(
    color: Hsba,
    format: ColorFormat,
    allows_transparency: bool,
    writing: Writing,
) -> String {
    let with_alpha = allows_transparency || color.alpha < 1.0;
    let alpha = match writing {
        Writing::Display => number_text(color.alpha, 2),
        Writing::Stored => number_text(color.alpha, 6),
    };
    let suffix = |text: String| -> String {
        if with_alpha {
            format!("{text}, {alpha})")
        } else {
            format!("{text})")
        }
    };
    let a = if with_alpha { "a" } else { "" };
    match format {
        ColorFormat::Hex => {
            let rgba = color.to_rgba();
            let mut text = format!(
                "#{:02x}{:02x}{:02x}",
                rgba.red as u8, rgba.green as u8, rgba.blue as u8
            );
            if with_alpha {
                let byte = (color.alpha * 255.0).round() as u8;
                text = format!("{text}{byte:02x}");
            }
            match writing {
                Writing::Display => text.to_ascii_uppercase(),
                Writing::Stored => text,
            }
        }
        ColorFormat::Rgb => {
            let rgba = color.to_rgba();
            suffix(format!(
                "rgb{a}({}, {}, {}",
                number_text(rgba.red, 2),
                number_text(rgba.green, 2),
                number_text(rgba.blue, 2)
            ))
        }
        ColorFormat::Hsl => {
            let [hue, saturation, lightness] = color.to_hsl();
            suffix(format!(
                "hsl{a}({}, {}%, {}%",
                number_text(hue, 2),
                number_text(saturation, 2),
                number_text(lightness, 2)
            ))
        }
        ColorFormat::Hsb => suffix(format!(
            "hsb{a}({}, {}%, {}%",
            number_text(color.hue, 2),
            number_text(color.saturation, 2),
            number_text(color.brightness, 2)
        )),
    }
}

/// A color text written in `format` for display, or the text itself when it is no color.
pub(super) fn display_text(text: &str, format: ColorFormat, allows_transparency: bool) -> String {
    parse_hsba(text).map_or_else(
        || text.to_owned(),
        |color| write_color(color, format, allows_transparency, Writing::Display),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored(text: &str, format: ColorFormat) -> Option<String> {
        parse_hsba(text).map(|color| write_color(color, format, false, Writing::Stored))
    }

    #[test]
    fn reads_every_form_the_field_reads() {
        for text in [
            "#336699",
            "336699",
            "#369",
            "rgb(51, 102, 153)",
            "RGB(51 102 153)",
            "hsl(210, 50%, 40%)",
            "hsl(210deg 50% 40%)",
            "hsl(210 50 40)",
            "hsb(210, 66.67%, 60%)",
            "rgb(20% 40% 60%)",
        ] {
            assert_eq!(
                stored(text, ColorFormat::Hex).as_deref(),
                Some("#336699"),
                "{text}"
            );
        }
        assert_eq!(
            stored("rebeccapurple", ColorFormat::Hex).as_deref(),
            Some("#663399")
        );
        assert_eq!(
            stored("rgb(1 2 3 / 50%)", ColorFormat::Hex).as_deref(),
            Some("#01020380")
        );
        assert_eq!(
            stored("rgba(1, 2, 3, .5)", ColorFormat::Rgb).as_deref(),
            Some("rgba(1, 2, 3, 0.5)")
        );
        assert_eq!(parse_color("not a color"), None);
        assert_eq!(parse_color("#12345"), None);
        assert_eq!(parse_color("rgb(1, 2)"), None);
        assert_eq!(parse_color(""), None);
    }

    #[test]
    fn writes_each_format_as_react_aria_does() {
        let color = parse_hsba("#336699").unwrap();
        let display = |format| write_color(color, format, false, Writing::Display);
        assert_eq!(display(ColorFormat::Hex), "#336699".to_ascii_uppercase());
        assert_eq!(display(ColorFormat::Rgb), "rgb(51, 102, 153)");
        assert_eq!(display(ColorFormat::Hsl), "hsl(210, 50%, 40%)");
        assert_eq!(display(ColorFormat::Hsb), "hsb(210, 66.67%, 60%)");
        assert_eq!(
            write_color(color, ColorFormat::Hex, true, Writing::Display),
            "#336699FF"
        );
        let translucent = parse_hsba("#33669980").unwrap();
        assert_eq!(
            write_color(translucent, ColorFormat::Rgb, false, Writing::Display),
            "rgba(51, 102, 153, 0.5)"
        );
        assert_eq!(
            write_color(translucent, ColorFormat::Hex, false, Writing::Stored),
            "#33669980"
        );
    }

    #[test]
    fn keeps_the_hue_of_a_gray() {
        let gray = parse_hsba("hsl(210, 0%, 50%)").unwrap();
        assert!((gray.hue - 210.0).abs() < 1e-9);
        let edited = gray.with_channel(ColorFormat::Rgb, Channel::Red, 128.0);
        assert!((edited.hue - 210.0).abs() < 1e-9);
        let hsl = gray.with_channel(ColorFormat::Hsl, Channel::Lightness, 40.0);
        assert_eq!(number_text(hsl.to_hsl()[2], 2), "40");
    }
}
