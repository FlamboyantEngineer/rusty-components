//! What several widgets share: tones, focus rings, overlay frames and text layout.

use std::sync::Arc;

use egui::{
    Color32, CornerRadius, FocusDirection, FontId, Frame, Galley, Margin, Painter, Rect, Response,
    Stroke, StrokeKind, Ui, WidgetText,
};
use rusty_theme::Theme;

/// The tone of a badge or menu item (`data-tone` in ui-components).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tone {
    /// Muted, the default.
    #[default]
    Neutral,
    /// `--ref-info`.
    Info,
    /// `--ref-success`.
    Success,
    /// `--ref-warning`, filled with the bright `--ref-warning-fill`.
    Warning,
    /// `--ref-danger`.
    Danger,
}

impl Tone {
    /// Every tone.
    pub const ALL: [Self; 5] = [
        Self::Neutral,
        Self::Info,
        Self::Success,
        Self::Warning,
        Self::Danger,
    ];

    /// The tone's color for text, borders and marks on the canvas (`--ref-tone`).
    pub fn color(self, theme: &Theme) -> Color32 {
        let tokens = theme.tokens;
        match self {
            Self::Neutral => theme.muted(),
            Self::Info => tokens.info.color(),
            Self::Success => tokens.success.color(),
            Self::Warning => tokens.warning.color(),
            Self::Danger => tokens.danger.color(),
        }
    }

    /// What the tone fills with (`--ref-tone-fill`): the tone, but warning's bright gold.
    pub fn fill(self, theme: &Theme) -> Color32 {
        match self {
            Self::Warning => theme.tokens.warning_fill.color(),
            _ => self.color(theme),
        }
    }

    /// Text on the tone's fill (`--ref-on-tone-fill`).
    pub fn on_fill(self, theme: &Theme) -> Color32 {
        match self {
            Self::Warning => theme.tokens.on_warning_fill.color(),
            _ => theme.canvas(),
        }
    }

    /// The tone's name, as labs print it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Info => "info",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Danger => "danger",
        }
    }
}

/// Whether the widget has keyboard focus that the keyboard moved there, the egui reading of
/// CSS `:focus-visible`: a click focuses without a ring (RC-FOCUS-1.1).
pub fn focus_visible(response: &Response) -> bool {
    response
        .focused_via()
        .is_some_and(|direction| direction != FocusDirection::None)
}

/// `--ref-focus-halo`: a ring outside the widget, clear of it by a gap (RC-FOCUS-1.2).
pub fn paint_focus_halo(painter: &Painter, rect: Rect, corner: CornerRadius, theme: &Theme) {
    let grow = |amount: f32| {
        let add = amount.round() as u8;
        CornerRadius {
            nw: corner.nw.saturating_add(add),
            ne: corner.ne.saturating_add(add),
            sw: corner.sw.saturating_add(add),
            se: corner.se.saturating_add(add),
        }
    };
    match theme.flavor {
        rusty_theme::Flavor::Reference => {
            painter.rect_stroke(
                rect.expand(2.0),
                grow(2.0),
                Stroke::new(2.0, theme.focus()),
                StrokeKind::Inside,
            );
        }
        rusty_theme::Flavor::Shadcn => {
            painter.rect_stroke(
                rect.expand(3.0),
                grow(3.0),
                Stroke::new(2.0, theme.focus().gamma_multiply(0.45)),
                StrokeKind::Inside,
            );
            painter.rect_stroke(
                rect.expand(1.0),
                grow(1.0),
                Stroke::new(1.0, theme.focus()),
                StrokeKind::Inside,
            );
        }
    }
}

/// `--ref-focus-inset`: a ring inside the widget, for rows that fill their container.
pub fn paint_focus_inset(painter: &Painter, rect: Rect, corner: CornerRadius, theme: &Theme) {
    painter.rect_stroke(
        rect,
        corner,
        Stroke::new(2.0, theme.focus()),
        StrokeKind::Inside,
    );
}

/// The frame of a menu, list box or popover: raised, bordered, shadowed (RC-MENU-1.1).
pub fn overlay_frame(theme: &Theme) -> Frame {
    Frame::new()
        .fill(theme.raised())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(rusty_theme::radius(theme.tokens.radius))
        .shadow(rusty_theme::shadow(theme))
        .inner_margin(Margin::same(4))
}

/// Lays out one line of text without wrapping; paint it with the widget's text color as the
/// fallback, which a `RichText` color overrides.
pub fn galley(ui: &Ui, text: impl Into<WidgetText>, font: FontId) -> Arc<Galley> {
    text.into().into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::FontSelection::FontId(font),
    )
}
