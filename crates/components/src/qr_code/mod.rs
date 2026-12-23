//! QR codes: a pure encoder (byte mode, versions 1 to 40, Reed–Solomon error correction and
//! masking) and the widget that draws its symbol (ui-components `QrCode`; specs/QR-CODE.md).

mod codewords;
mod matrix;
mod penalty;

use std::sync::Arc;

use egui::{Response, Sense, Ui, Widget, WidgetInfo, accesskit::Role, vec2};
use rusty_theme::Theme;

use crate::common::access::widget_info;
use crate::strings;
use crate::symbol::{SymbolFrame, paint_symbol_frame};

/// How much of a symbol may be damaged and still read: about 7, 15, 25 or 30 percent
/// (`errorCorrection`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum QrErrorCorrection {
    /// About 7 percent.
    Low,
    /// About 15 percent. The default.
    #[default]
    Medium,
    /// About 25 percent.
    Quartile,
    /// About 30 percent.
    High,
}

impl QrErrorCorrection {
    /// The level's name, as ui-components publishes it in `data-error-correction`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::Quartile => "quartile",
            Self::High => "high",
        }
    }
}

/// An encoded QR symbol, without its quiet zone (`QrSymbol`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QrSymbol {
    /// The version, from 1 (21 × 21 modules) to 40 (177 × 177).
    pub version: usize,
    /// The error correction level.
    pub error_correction: QrErrorCorrection,
    /// The mask pattern applied, from 0 to 7.
    pub mask: u8,
    /// Modules along each side: `version × 4 + 17`.
    pub size: usize,
    /// Rows of modules, top to bottom; true is dark.
    pub modules: Vec<Vec<bool>>,
}

/// Encodes `text` as UTF-8 bytes in the smallest QR version that holds them at `level`, choosing
/// the mask with the lowest penalty (the first on a tie). Returns `None` when the text is too
/// long for version 40 (RC-QR-CODE-1.1 to 1.3).
pub fn encode_qr(text: &str, level: QrErrorCorrection) -> Option<QrSymbol> {
    let bytes = text.as_bytes();
    if bytes.len() > codewords::max_byte_length(level) {
        return None;
    }
    let version = codewords::select_version(bytes.len(), level)?;
    let data = codewords::encode_data_codewords(bytes, version, level);
    let sequence = codewords::interleave_codewords(&data, version, level);
    let mut grid = matrix::QrGrid::new(version);
    grid.place_codewords(&sequence);
    let mut best = (0, i64::MAX);
    for mask in 0..matrix::MASK_COUNT {
        grid.apply_mask(mask);
        grid.draw_format_bits(level, mask);
        let penalty = penalty::score_penalty(&grid.modules);
        if penalty < best.1 {
            best = (mask, penalty);
        }
        grid.apply_mask(mask);
    }
    grid.apply_mask(best.0);
    grid.draw_format_bits(level, best.0);
    Some(QrSymbol {
        version,
        error_correction: level,
        mask: best.0,
        size: grid.size,
        modules: grid.modules,
    })
}

/// The light margin readers expect around a symbol, in modules (`quietZone`).
const DEFAULT_QUIET_ZONE: usize = 4;
/// The widest light margin drawn, in modules: far beyond what any reader needs.
const MAX_QUIET_ZONE: usize = 1000;
/// The drawn size of one module, in points (`moduleSize`).
const DEFAULT_MODULE_SIZE: f32 = 4.0;
/// `.ui-qr-code { min-width: 84px; min-height: 84px }`
const MIN_SIDE: f32 = 84.0;

/// A QR code for a text, usually a URL: its dark modules inside a light quiet zone, black on
/// white in both themes as readers expect, named for assistive technology (`QrCode`;
/// RC-QR-CODE-2, RC-QR-CODE-3).
#[derive(Clone, Debug)]
#[must_use = "add it with `ui.add(qr_code)`"]
pub struct QrCode {
    value: String,
    error_correction: QrErrorCorrection,
    quiet_zone: usize,
    module_size: f32,
    label: Option<String>,
}

impl QrCode {
    /// A QR code for `value` at medium error correction.
    pub fn new(value: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            error_correction: QrErrorCorrection::Medium,
            quiet_zone: DEFAULT_QUIET_ZONE,
            module_size: DEFAULT_MODULE_SIZE,
            label: None,
        }
    }

    /// How much damage the code survives; medium by default.
    pub fn error_correction(mut self, level: QrErrorCorrection) -> Self {
        self.error_correction = level;
        self
    }

    /// The light margin around the symbol, in modules; 4 by default, 1000 at most.
    pub fn quiet_zone(mut self, modules: usize) -> Self {
        self.quiet_zone = modules.min(MAX_QUIET_ZONE);
        self
    }

    /// The drawn size of one module, in points; 4 by default. Other sizes keep the default.
    pub fn module_size(mut self, size: f32) -> Self {
        if size.is_finite() && size > 0.0 {
            self.module_size = size;
        }
        self
    }

    /// Names the image instead of `QR code: <value>` (`aria-label`).
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The symbol for the value, encoded again only when the value or the level changes. One
    /// symbol is kept per code, so a code that follows typed text does not keep every value.
    fn symbol(&self, ui: &Ui) -> Option<Arc<QrSymbol>> {
        type Kept = (String, QrErrorCorrection, Option<Arc<QrSymbol>>);
        let key = ui.next_auto_id().with("rusty-qr-code");
        ui.ctx().memory_mut(|memory| {
            if let Some((value, level, symbol)) =
                memory.data.get_temp_mut_or_default::<Option<Kept>>(key)
                && *value == self.value
                && *level == self.error_correction
            {
                return symbol.clone();
            }
            let symbol = encode_qr(&self.value, self.error_correction).map(Arc::new);
            memory.data.insert_temp::<Option<Kept>>(
                key,
                Some((self.value.clone(), self.error_correction, symbol.clone())),
            );
            symbol
        })
    }

    /// The name assistive technology reads.
    pub fn name(&self, encodable: bool) -> String {
        self.label.clone().unwrap_or_else(|| {
            if encodable {
                strings::qr_code_of(&self.value)
            } else {
                strings::QR_CODE_TOO_LONG.to_owned()
            }
        })
    }
}

impl Widget for QrCode {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let symbol = self.symbol(ui);
        let extent = symbol.as_ref().map_or(0, |s| s.size + self.quiet_zone * 2);
        let side = (extent as f32 * self.module_size).max(MIN_SIDE);
        let (rect, response) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            let frame = SymbolFrame::new(&theme, symbol.is_none());
            paint_symbol_frame(painter, rect, &frame);
            if let Some(symbol) = &symbol {
                let offset = self.quiet_zone as f32;
                let origin = rect.min + vec2(offset, offset) * self.module_size;
                for (y, row) in symbol.modules.iter().enumerate() {
                    for (start, end) in dark_runs(row) {
                        let run = egui::Rect::from_min_size(
                            origin + vec2(start as f32, y as f32) * self.module_size,
                            vec2((end - start) as f32, 1.0) * self.module_size,
                        );
                        painter.rect_filled(run, 0.0, frame.ink);
                    }
                }
            }
        }
        let name = self.name(symbol.is_some());
        widget_info(&response, &|| WidgetInfo::labeled(Role::Image, true, &name));
        response
    }
}

/// The runs of dark modules along a row, as half-open ranges: one rectangle per run.
pub(crate) fn dark_runs(row: &[bool]) -> Vec<(usize, usize)> {
    let mut runs = Vec::new();
    let mut start = None;
    for (index, &dark) in row.iter().enumerate() {
        match (dark, start) {
            (true, None) => start = Some(index),
            (false, Some(from)) => {
                runs.push((from, index));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(from) = start {
        runs.push((from, row.len()));
    }
    runs
}
