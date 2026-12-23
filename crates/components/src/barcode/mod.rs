//! Linear barcodes: a pure encoder for Code 128, EAN-13, UPC-A and EAN-8, and the widget that
//! draws its bars (ui-components `Barcode`; specs/BARCODE.md).

mod code128;
mod ean;

use std::sync::Arc;

use egui::{Align2, Rect, Response, Sense, Ui, Widget, WidgetInfo, accesskit::Role, vec2};
use rusty_theme::Theme;

use crate::common::access::widget_info;
use crate::qr_code::dark_runs;
use crate::strings;
use crate::symbol::{SymbolFrame, paint_symbol_frame};

pub use code128::code128_values;
pub use ean::ean_check_digit;

/// The symbologies [`encode_barcode`] draws (`BarcodeFormat`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BarcodeFormat {
    /// Code 128: 1 to 80 ASCII characters. The default.
    #[default]
    Code128,
    /// EAN-13: 12 digits and a check digit.
    Ean13,
    /// UPC-A: 11 digits and a check digit.
    UpcA,
    /// EAN-8: 7 digits and a check digit.
    Ean8,
}

impl BarcodeFormat {
    /// The name readers know; the same in every language.
    pub fn name(self) -> &'static str {
        match self {
            Self::Code128 => "Code 128",
            Self::Ean13 => "EAN-13",
            Self::UpcA => "UPC-A",
            Self::Ean8 => "EAN-8",
        }
    }

    /// The digits an EAN or UPC format holds, check digit included, and its quiet zones.
    fn digits(self) -> Option<(usize, [usize; 2])> {
        match self {
            Self::Code128 => None,
            Self::Ean13 => Some((13, [11, 7])),
            Self::UpcA => Some((12, [9, 9])),
            Self::Ean8 => Some((8, [7, 7])),
        }
    }
}

/// Why a value has no symbol (`BarcodeInvalidReason`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BarcodeInvalid {
    /// A character the format cannot hold.
    Characters,
    /// A length the format does not take.
    Length,
    /// A check digit that does not match the others.
    Checksum,
}

/// An encoded linear symbol (`BarcodeSymbol`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BarcodeSymbol {
    /// The symbology.
    pub format: BarcodeFormat,
    /// The human-readable value: the text, or the digits with their check digit.
    pub text: String,
    /// The modules from the first bar to the last, `true` for a bar, without the quiet zones.
    pub modules: Vec<bool>,
    /// The light modules the format requires before and after the bars.
    pub quiet_zone: [usize; 2],
}

/// Code 128's quiet zone on each side, in modules.
const CODE128_QUIET_ZONE: [usize; 2] = [10, 10];
/// The widest light margin drawn, in modules: far beyond what any reader needs.
const MAX_QUIET_ZONE: usize = 1000;

fn encode_code128(value: &str) -> Result<BarcodeSymbol, BarcodeInvalid> {
    let length = value.chars().count();
    if length == 0 || length > code128::CODE128_MAX_LENGTH {
        return Err(BarcodeInvalid::Length);
    }
    // Code sets A and B hold ASCII; Latin-1 through FNC4 is left out, as readers vary in reading
    // it.
    if !value.is_ascii() {
        return Err(BarcodeInvalid::Characters);
    }
    let modules = code128::code128_modules(&code128_values(value));
    Ok(BarcodeSymbol {
        format: BarcodeFormat::Code128,
        text: value.to_owned(),
        modules,
        quiet_zone: CODE128_QUIET_ZONE,
    })
}

fn encode_digits(
    value: &str,
    format: BarcodeFormat,
    (length, quiet_zone): (usize, [usize; 2]),
) -> Result<BarcodeSymbol, BarcodeInvalid> {
    if !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(BarcodeInvalid::Characters);
    }
    if value.len() != length && value.len() != length - 1 {
        return Err(BarcodeInvalid::Length);
    }
    let data = value.get(..length - 1).unwrap_or_default();
    let text = format!("{data}{}", ean_check_digit(data));
    if value.len() == length && value != text {
        return Err(BarcodeInvalid::Checksum);
    }
    // A UPC-A symbol is the EAN-13 symbol of its digits after a leading 0.
    let modules = if format == BarcodeFormat::UpcA {
        ean::ean_modules(&format!("0{text}"))
    } else {
        ean::ean_modules(&text)
    };
    Ok(BarcodeSymbol {
        format,
        text,
        modules,
        quiet_zone,
    })
}

/// Encodes `value` as a linear barcode (RC-BARCODE-1). Code 128 takes 1 to 80 ASCII characters.
/// EAN-13, UPC-A and EAN-8 take 12, 11 and 7 digits and add the check digit, or 13, 12 and 8
/// digits whose last is a check digit that must match. Never panics.
///
/// # Errors
///
/// [`BarcodeInvalid`] says why the format cannot hold `value`.
pub fn encode_barcode(value: &str, format: BarcodeFormat) -> Result<BarcodeSymbol, BarcodeInvalid> {
    match format.digits() {
        None => encode_code128(value),
        Some(digits) => encode_digits(value, format, digits),
    }
}

/// `moduleWidth`: the drawn width of the narrowest bar, in whole points.
const DEFAULT_MODULE_WIDTH: f32 = 2.0;
/// `height`: the drawn height of the bars, in points.
const DEFAULT_HEIGHT: f32 = 64.0;
/// `.ui-barcode { min-width: 120px; min-height: 48px }`
const MIN_SIZE: egui::Vec2 = vec2(120.0, 48.0);
/// `.ui-barcode__value { padding: 2px 4px 4px }`
const VALUE_PADDING_TOP: f32 = 2.0;
const VALUE_PADDING_BOTTOM: f32 = 4.0;
/// `.ui-barcode__value { letter-spacing: 0.08em }`
const VALUE_TRACKING: f32 = 0.08;

/// A linear barcode for a value: its bars between light quiet zones, black on white in both
/// themes, with the human-readable value under them on request, named for assistive technology
/// (`Barcode`; RC-BARCODE-2, RC-BARCODE-3).
#[derive(Clone, Debug)]
#[must_use = "add it with `ui.add(barcode)`"]
pub struct Barcode {
    value: String,
    format: BarcodeFormat,
    module_width: f32,
    height: f32,
    quiet_zone: usize,
    show_value: bool,
    label: Option<String>,
}

type Encoded = Arc<Result<BarcodeSymbol, BarcodeInvalid>>;

impl Barcode {
    /// A Code 128 barcode for `value`.
    pub fn new(value: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            format: BarcodeFormat::Code128,
            module_width: DEFAULT_MODULE_WIDTH,
            height: DEFAULT_HEIGHT,
            quiet_zone: 0,
            show_value: false,
            label: None,
        }
    }

    /// The symbology; Code 128 by default.
    pub fn format(mut self, format: BarcodeFormat) -> Self {
        self.format = format;
        self
    }

    /// The width of the narrowest bar, a whole number of points from 1; 2 by default.
    pub fn module_width(mut self, width: f32) -> Self {
        if width.is_finite() && width >= 1.0 {
            self.module_width = width.trunc();
        }
        self
    }

    /// The height of the bars, in points; 64 by default.
    pub fn height(mut self, height: f32) -> Self {
        if height.is_finite() && height > 0.0 {
            self.height = height;
        }
        self
    }

    /// The light margin on each side, in modules; never less than the format requires, 1000 at
    /// most.
    pub fn quiet_zone(mut self, modules: usize) -> Self {
        self.quiet_zone = modules.min(MAX_QUIET_ZONE);
        self
    }

    /// Shows the human-readable value under the bars, check digit included.
    pub fn show_value(mut self, show: bool) -> Self {
        self.show_value = show;
        self
    }

    /// Names the image instead of `<format> barcode: <value>` (`aria-label`).
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The encoded value, encoded again only when the value or the format changes. One symbol
    /// is kept per barcode, so a barcode that follows typed text does not keep every value.
    fn encoded(&self, ui: &Ui) -> Encoded {
        type Kept = (String, BarcodeFormat, Encoded);
        let key = ui.next_auto_id().with("rusty-barcode");
        ui.ctx().memory_mut(|memory| {
            if let Some((value, format, encoded)) =
                memory.data.get_temp_mut_or_default::<Option<Kept>>(key)
                && *value == self.value
                && *format == self.format
            {
                return Arc::clone(encoded);
            }
            let encoded = Arc::new(encode_barcode(&self.value, self.format));
            memory.data.insert_temp::<Option<Kept>>(
                key,
                Some((self.value.clone(), self.format, Arc::clone(&encoded))),
            );
            encoded
        })
    }

    /// The name assistive technology reads for an encoding result's human-readable text.
    fn name(&self, text: Option<&str>) -> String {
        self.label.clone().unwrap_or_else(|| match text {
            Some(text) => strings::barcode_of(self.format.name(), text),
            None => strings::barcode_invalid(self.format.name()),
        })
    }
}

impl Widget for Barcode {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let encoded = self.encoded(ui);
        let symbol = encoded.as_ref().as_ref().ok();
        let zone = symbol.map_or([0, 0], |s| {
            [
                s.quiet_zone[0].max(self.quiet_zone),
                s.quiet_zone[1].max(self.quiet_zone),
            ]
        });
        let modules = symbol.map_or(0, |s| s.modules.len());
        let bars_width = (zone[0] + modules + zone[1]) as f32 * self.module_width;
        let value_font = theme.mono(theme.tokens.font_size_sm);
        let value_galley = symbol.filter(|_| self.show_value).map(|s| {
            let mut job = egui::text::LayoutJob::single_section(
                s.text.clone(),
                egui::TextFormat {
                    font_id: value_font.clone(),
                    color: egui::Color32::BLACK,
                    extra_letter_spacing: value_font.size * VALUE_TRACKING,
                    ..Default::default()
                },
            );
            job.wrap.max_width = f32::INFINITY;
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        });
        let bars_height = if symbol.is_some() { self.height } else { 0.0 };
        let value_height = value_galley.as_ref().map_or(0.0, |g| {
            VALUE_PADDING_TOP + g.size().y + VALUE_PADDING_BOTTOM
        });
        let size = vec2(bars_width, bars_height + value_height).max(MIN_SIZE);
        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            let frame = SymbolFrame::new(&theme, symbol.is_none());
            paint_symbol_frame(painter, rect, &frame);
            if let Some(symbol) = symbol {
                // `align-items: center`: the symbol and the value are centred across the frame.
                let left = rect.center().x - bars_width / 2.0 + zone[0] as f32 * self.module_width;
                for (start, end) in dark_runs(&symbol.modules) {
                    let bar = Rect::from_min_max(
                        egui::pos2(left + start as f32 * self.module_width, rect.top()),
                        egui::pos2(
                            left + end as f32 * self.module_width,
                            rect.top() + bars_height,
                        ),
                    );
                    painter.rect_filled(bar, 0.0, frame.ink);
                }
            }
            if let Some(galley) = value_galley {
                let top = rect.top() + bars_height + VALUE_PADDING_TOP;
                let at = Align2::CENTER_TOP
                    .anchor_size(egui::pos2(rect.center().x, top), galley.size())
                    .min;
                painter.galley(at, galley, frame.ink);
            }
        }
        let name = self.name(symbol.map(|s| s.text.as_str()));
        widget_info(&response, &|| WidgetInfo::labeled(Role::Image, true, &name));
        response
    }
}
