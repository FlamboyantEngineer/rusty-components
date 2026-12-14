//! Tooltip (`specs/TOOLTIP.md`).

use egui::{Frame, Margin, Response, WidgetText, containers::Tooltip as EguiTooltip};
use rusty_theme::{Theme, Weight};

/// How a tooltip draws (`data-variant` in ui-components).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TooltipVariant {
    /// Inverted: canvas-colored medium text on the text color. The default.
    #[default]
    Label,
    /// A raised, bordered card in the text color, for longer explanations.
    Info,
}

/// Shows `text` in a tooltip while `response` is hovered or focused by the keyboard, after egui's
/// tooltip delay, and returns the response (RC-TOOLTIP-1.1).
pub fn tooltip(response: Response, text: impl Into<WidgetText>) -> Response {
    tooltip_with(response, text, TooltipVariant::Label)
}

/// [`tooltip`] in a chosen variant.
pub fn tooltip_with(
    response: Response,
    text: impl Into<WidgetText>,
    variant: TooltipVariant,
) -> Response {
    let text = text.into();
    let keyboard_focus = crate::common::focus_visible(&response);
    if !keyboard_focus && !EguiTooltip::should_show_tooltip(&response, false) {
        return response;
    }
    let theme = Theme::of_ctx(&response.ctx);
    let tokens = theme.tokens;
    let (fill, color, stroke, weight) = match variant {
        TooltipVariant::Label => (
            theme.text(),
            theme.canvas(),
            egui::Stroke::NONE,
            Weight::Medium,
        ),
        TooltipVariant::Info => (
            theme.raised(),
            theme.text(),
            egui::Stroke::new(1.0, theme.border()),
            Weight::Regular,
        ),
    };
    let frame = Frame::new()
        .fill(fill)
        .stroke(stroke)
        .corner_radius(rusty_theme::radius(tokens.radius_sm))
        .inner_margin(Margin::symmetric(8, 4))
        .shadow(rusty_theme::shadow(&theme));
    let font = theme.font(tokens.font_size_sm, weight);
    egui::Popup::from_response(&response)
        .kind(egui::PopupKind::Tooltip)
        .open(true)
        .gap(6.0)
        .frame(frame)
        .interactable(false)
        .width(280.0)
        .show(|ui| {
            ui.style_mut().interaction.selectable_labels = false;
            ui.add(
                egui::Label::new(egui::RichText::new(text.text()).color(color).font(font)).wrap(),
            );
        });
    response
}

/// A fluent way to add a themed tooltip: `ui.add(button).tooltip("Save")`.
pub trait TooltipExt {
    /// Shows `text` in a tooltip; see [`tooltip`].
    #[must_use]
    fn tooltip(self, text: impl Into<WidgetText>) -> Self;
}

impl TooltipExt for Response {
    fn tooltip(self, text: impl Into<WidgetText>) -> Self {
        tooltip(self, text)
    }
}
