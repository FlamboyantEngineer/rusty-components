//! Tooltip (`specs/TOOLTIP.md`).

use crate::common::memory;
use crate::overlay::{keeper, out_of_sight};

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

/// The whole of a text that `response` shows cut short, in a tooltip while `cut`.
pub(crate) fn whole_text(response: &Response, cut: bool, text: &str) {
    if cut {
        let _ = tooltip(response.clone(), text);
    }
}

/// [`tooltip`] in a chosen variant.
pub fn tooltip_with(
    response: Response,
    text: impl Into<WidgetText>,
    variant: TooltipVariant,
) -> Response {
    if out_of_sight(&response) {
        // Scrolled away, its hint would stand at the edge of what shows (RC-TOOLTIP-1.6).
        return response;
    }
    let text = text.into();
    let keyboard_focus = crate::common::focus_visible(&response);
    // RC-TOOLTIP-1.3: a press of the widget (`shouldCloseOnPress`) or Escape hides the hint until
    // the pointer and the keyboard focus have both left the widget.
    let hidden_id = response.id.with("rusty-tooltip-hidden");
    let engaged = response.hovered() || response.has_focus();
    let escape = keyboard_focus && response.ctx.input(|input| input.key_pressed(Key::Escape));
    let pressed = response.clicked() || response.is_pointer_button_down_on();
    let mut hidden = memory::load::<bool>(&response.ctx, hidden_id).unwrap_or(false);
    // The pointer still shows the hint of a widget that focus went back to.
    let back_id = response.id.with("rusty-tooltip-back");
    let mut given_back = memory::load::<bool>(&response.ctx, back_id).unwrap_or(false);
    if keyboard_focus && !given_back && keeper::gives_back(&response.ctx, response.id) {
        memory::store(&response.ctx, back_id, true);
        given_back = true;
    } else if given_back && !response.has_focus() {
        response.ctx.data_mut(|data| data.remove::<bool>(back_id));
        given_back = false;
    }
    if pressed || escape {
        if !hidden {
            memory::store(&response.ctx, hidden_id, true);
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
    if (!keyboard_focus || given_back) && !EguiTooltip::should_show_tooltip(&response, false) {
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
        // Its own id: a menu of the same trigger takes egui's.
        .id(response.id.with("rusty-tooltip"))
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
            crate::common::text(ui, text.text(), font, color);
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
