//! The ground shared by QR codes and barcodes: white with black ink in both themes, since
//! scanners need that contrast, inside a token border; a dashed surface frame when the value has
//! no symbol (ui-components `labs/reference/qr-code.css`, `barcode.css`).

use egui::{Color32, Mesh, Painter, Rect, Stroke, StrokeKind, Vec2, emath::GuiRounding as _};
use rusty_theme::Theme;

use crate::common::dashed_rect;

/// The colors and outline of a symbol's frame.
pub(crate) struct SymbolFrame {
    /// The ground: white for a symbol, the surface for an invalid value.
    pub(crate) ground: Color32,
    /// The bars, modules and human-readable value.
    pub(crate) ink: Color32,
    pub(crate) border: Stroke,
    pub(crate) corner: f32,
    pub(crate) dashed: bool,
}

impl SymbolFrame {
    pub(crate) fn new(theme: &Theme, invalid: bool) -> Self {
        Self {
            // `background: #ffffff` (token-exempt: scanners need white quiet zones); an invalid
            // value takes `--ref-surface`.
            ground: if invalid {
                theme.surface()
            } else {
                Color32::WHITE
            },
            // `fill: #000000` (token-exempt: scanners need black bars).
            ink: Color32::BLACK,
            // `outline: 1px solid var(--ref-border)`, dashed when invalid.
            border: Stroke::new(1.0, theme.border()),
            corner: theme.tokens.radius,
            dashed: invalid,
        }
    }
}

/// Paints the ground and its outline.
pub(crate) fn paint_symbol_frame(painter: &Painter, rect: Rect, frame: &SymbolFrame) {
    painter.rect_filled(rect, frame.corner, frame.ground);
    if !frame.dashed {
        painter.rect_stroke(rect, frame.corner, frame.border, StrokeKind::Outside);
        return;
    }
    // `outline-style: dashed`: browsers draw dashes about three times the line's width.
    painter.extend(dashed_rect(
        rect.expand(0.5),
        rusty_theme::radius(frame.corner),
        frame.border,
        3.0,
        3.0,
    ));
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

/// Fills the dark `runs` of a symbol as one shape, however many there are, each cut to whole
/// pixels as a filled rectangle is, and at least one wide.
pub(crate) fn paint_runs(painter: &Painter, runs: impl Iterator<Item = Rect>, ink: Color32) {
    let pixels_per_point = painter.pixels_per_point();
    let mut mesh = Mesh::default();
    for run in runs {
        let mut run = run.round_to_pixels(pixels_per_point);
        run.max = run.max.max(run.min + Vec2::splat(1.0 / pixels_per_point));
        mesh.add_colored_rect(run, ink);
    }
    painter.add(mesh);
}
