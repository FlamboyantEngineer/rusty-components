//! The ground shared by QR codes and barcodes: white with black ink in both themes, since
//! scanners need that contrast, inside a token border; a dashed surface frame when the value has
//! no symbol (ui-components `labs/reference/qr-code.css`, `barcode.css`).

use egui::{Color32, Painter, Rect, Shape, Stroke, StrokeKind};
use rusty_theme::Theme;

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
    let outer = rect.expand(0.5);
    let corners = [
        outer.left_top(),
        outer.right_top(),
        outer.right_bottom(),
        outer.left_bottom(),
        outer.left_top(),
    ];
    // `outline-style: dashed`: browsers draw dashes about three times the line's width.
    let dash = 3.0;
    let shapes = Shape::dashed_line(&corners, frame.border, dash, dash);
    painter.extend(shapes);
}
