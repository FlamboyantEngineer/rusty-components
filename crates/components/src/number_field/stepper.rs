//! The step buttons of a number field (RC-NUMBER-FIELD-1.3, 5): what they draw, how they are
//! named and what their tooltips say.

use egui::{CursorIcon, Rect, Response, Stroke, Ui, Vec2, pos2};
use rusty_theme::{Size, Theme};

use super::decimal::Decimal;
use super::text::{self, Format};
use crate::{Glyph, strings};

/// What the step buttons of a [`NumberField`](super::NumberField) draw, and which side steps up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Stepper {
    /// Minus at the start, plus at the end. The default.
    #[default]
    Amount,
    /// For an angle that grows counterclockwise: a counterclockwise arrow at the start, which
    /// steps up, and a clockwise arrow at the end, which steps down.
    Turn,
}

/// A counterclockwise arrow, in the manner of the built-in glyphs.
const COUNTERCLOCKWISE: Glyph = Glyph::outline(
    "turnCounterclockwise",
    "M4.5 4.5V9H9M4.9 9A7.7 7.7 0 1 1 6.6 17.4",
);
/// Its mirror image.
const CLOCKWISE: Glyph = Glyph::outline(
    "turnClockwise",
    "M19.5 4.5V9H15M19.1 9A7.7 7.7 0 1 0 17.4 17.4",
);

impl Stepper {
    /// Whether the button at the start of the field steps up.
    pub(super) const fn start_steps_up(self) -> bool {
        match self {
            Self::Amount => false,
            Self::Turn => true,
        }
    }

    pub(super) const fn glyph(self, up: bool) -> Glyph {
        match (self, up) {
            (Self::Amount, true) => Glyph::Plus,
            (Self::Amount, false) => Glyph::Minus,
            (Self::Turn, true) => COUNTERCLOCKWISE,
            (Self::Turn, false) => CLOCKWISE,
        }
    }

    /// The accessible name of the button of the field `label` that steps up or down.
    pub(super) fn name(self, label: &str, up: bool) -> String {
        match (self, up) {
            (Self::Amount, true) => strings::number_increase(label),
            (Self::Amount, false) => strings::number_decrease(label),
            (Self::Turn, true) => strings::number_turn_counterclockwise(label),
            (Self::Turn, false) => strings::number_turn_clockwise(label),
        }
    }
}

/// What the tooltip of a step button says: its name and, signed, how far a press goes and how far
/// one with Shift goes (RC-NUMBER-FIELD-5.3).
pub(super) fn hint(
    name: &str,
    up: bool,
    by: Decimal,
    fine: Option<Decimal>,
    unit: &str,
    format: Format,
) -> String {
    let signed = |by: Decimal| {
        let sign = if up { '+' } else { '\u{2212}' };
        // A degree sign follows its number, a unit of letters stands apart.
        let gap = if unit.starts_with(char::is_alphabetic) {
            " "
        } else {
            ""
        };
        format!("{sign}{}{gap}{unit}", text::write(by, format))
    };
    strings::number_step_hint(name, &signed(by), fine.map(signed).as_deref())
}

/// How one step button looks.
pub(super) struct StepButton {
    pub glyph: Glyph,
    /// The button at the start of the field, whose outer corners are on the left.
    pub at_start: bool,
    pub active: bool,
    pub size: Size,
}

impl StepButton {
    /// Draws the surface fill, a border toward the input, hover and press fills, and the glyph at
    /// the field's icon size (`labs/reference/number-field.css`).
    pub fn paint(&self, ui: &Ui, theme: &Theme, response: &Response, rect: Rect) {
        let painter = ui.painter();
        let fill = if response.is_pointer_button_down_on() {
            theme.pressed()
        } else if response.hovered() && self.active {
            theme.hover()
        } else {
            theme.surface()
        };
        let fill = theme.faded(fill, ui.is_enabled());
        let corner = rusty_theme::radius(theme.tokens.radius - 1.0);
        let rounding = if self.at_start {
            egui::CornerRadius {
                ne: 0,
                se: 0,
                ..corner
            }
        } else {
            egui::CornerRadius {
                nw: 0,
                sw: 0,
                ..corner
            }
        };
        painter.rect_filled(rect, rounding, fill);
        // `border-inline-start/end: 1px solid var(--ref-border)`.
        let x = if self.at_start {
            rect.max.x + 0.5
        } else {
            rect.min.x - 0.5
        };
        painter.line_segment(
            [pos2(x, rect.min.y), pos2(x, rect.max.y)],
            Stroke::new(1.0, theme.border()),
        );
        // `--ref-number-field-icon`: sm for xs and sm fields, md for md, lg for lg.
        let icon = match self.size {
            Size::Xs | Size::Sm => theme.tokens.icon_size_sm,
            Size::Md => theme.tokens.icon_size_md,
            Size::Lg => theme.tokens.icon_size_lg,
        };
        let color = if self.active {
            theme.text()
        } else {
            theme.muted()
        };
        let color = theme.faded(color, ui.is_enabled());
        self.glyph.paint(
            painter,
            Rect::from_center_size(rect.center(), Vec2::splat(icon)),
            color,
        );
        if self.active && response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
    }
}
