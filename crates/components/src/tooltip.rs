//! Tooltip (`specs/TOOLTIP.md`).

use egui::{
    Context, Frame, Id, Key, Margin, Response, WidgetText, containers::Tooltip as EguiTooltip,
};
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
    // RC-TOOLTIP-1.3: a press of the widget (`shouldCloseOnPress`) or Escape hides the hint until
    // the pointer and the keyboard focus have both left the widget.
    let hidden_id = response.id.with("rusty-tooltip-hidden");
    let engaged = response.hovered() || response.has_focus();
    let escape = keyboard_focus && response.ctx.input(|input| input.key_pressed(Key::Escape));
    let pressed = response.clicked() || response.is_pointer_button_down_on();
    let mut hidden = response
        .ctx
        .data(|data| data.get_temp::<bool>(hidden_id).unwrap_or(false));
    if pressed || escape {
        if !hidden {
            response
                .ctx
                .data_mut(|data| data.insert_temp(hidden_id, true));
        }
        hidden = true;
    } else if !engaged && hidden {
        // Only a set flag is cleared: an idle widget costs a read, not a write.
        response.ctx.data_mut(|data| data.remove::<bool>(hidden_id));
        hidden = false;
    }
    if hidden {
        return response;
    }
    if !keyboard_focus && !EguiTooltip::should_show_tooltip(&response, false) {
        return response;
    }
    only_open(&response.ctx, hidden_id);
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
        // `placement = 'top'` and `TOOLTIP_OFFSET` (8 px) in ui-components; egui flips the
        // tooltip below the widget when there is no room above.
        .align(egui::RectAlign::TOP)
        .gap(8.0)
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

/// Hides the tooltip that showed before the one hidden under `hidden_id`, as a press would: one
/// shows at a time (RC-TOOLTIP-1.4).
fn only_open(ctx: &Context, hidden_id: Id) {
    let open_id = Id::unique("rusty-components/tooltip-open");
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|data| {
        if let Some((other, seen)) = data.get_temp::<(Id, u64)>(open_id)
            && other != hidden_id
            && seen + 1 >= pass
        {
            data.insert_temp(other, true);
        }
        data.insert_temp(open_id, (hidden_id, pass));
    });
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
