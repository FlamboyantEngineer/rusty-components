//! A tool call's body: its error, then its arguments and result as copyable JSON, or the host's
//! own body (RC-CHAT-TOOL-CALL-2).

use egui::{Frame, Margin, Sense, Stroke, Ui, accesskit::Role, vec2};
use rusty_theme::{Theme, Weight};

use super::{ToolCallData, ToolCallStatus, format_tool_value};
use crate::common::memory::memo;
use crate::{CopyButton, Glyph, ScrollAxis, ScrollRegion, Size, strings};

/// Draws the body under the trigger.
pub(super) fn show(ui: &mut Ui, data: &ToolCallData, row: bool, custom: Option<super::BodyFn<'_>>) {
    let theme = Theme::of(ui);
    let frame = if row {
        // margin-block: 4px 2px; margin-inline-start: 7px; padding-inline: 14px 0; rule at start
        Frame::new().inner_margin(Margin {
            left: 21,
            right: 0,
            top: 4,
            bottom: 2,
        })
    } else {
        // .ui-disclosure__panel { padding-inline: 28px 6px }, which wins over the body's own 10px;
        // .ui-chat-tool-call__body > :last-child { margin-bottom: 6px }
        Frame::new().inner_margin(Margin {
            left: 28,
            right: 6,
            top: 0,
            bottom: 6,
        })
    };
    let shown = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 8.0;
        if row {
            ui.style_mut().override_font_id =
                Some(theme.font(theme.tokens.font_size_sm, Weight::Regular));
        }
        if data.status == ToolCallStatus::Failed
            && let Some(error) = data.error.as_deref().filter(|error| !error.is_empty())
        {
            error_line(ui, error);
        }
        if let Some(custom) = custom {
            custom(ui);
            return;
        }
        let parts = [
            (
                data.args.as_deref(),
                strings::TOOL_CALL_ARGUMENTS,
                strings::COPY_TOOL_CALL_ARGUMENTS,
            ),
            (
                data.result.as_deref(),
                strings::TOOL_CALL_RESULT,
                strings::COPY_TOOL_CALL_RESULT,
            ),
        ];
        let mut any = false;
        for (value, title, copy) in parts {
            if let Some(value) = value {
                any = true;
                part(ui, data, value, (title, copy), row);
            }
        }
        if !any {
            ui.label(
                crate::common::rich_body(ui, strings::TOOL_CALL_NO_DETAILS).color(theme.muted()),
            );
        }
    });
    if row {
        let rect = shown.response.rect;
        ui.painter().vline(
            rect.min.x + 7.5,
            rect.top() + 4.0..=rect.bottom() - 2.0,
            Stroke::new(1.0, theme.border()),
        );
    }
}

/// The error with its glyph, in the danger color (`.ui-chat-tool-call__error`).
fn error_line(ui: &mut Ui, error: &str) {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let danger = tokens.danger.color();
    ui.horizontal_top(|ui| {
        // gap: 6px; .ui-glyph { icon-size-lg }
        ui.spacing_mut().item_spacing.x = 6.0;
        let size = tokens.icon_size_lg;
        let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
        Glyph::ExclamationCircle.paint(ui.painter(), rect, danger);
        ui.add(egui::Label::new(crate::common::rich_body(ui, error).color(danger)).wrap());
    });
}

/// The tallest a part's text gets before it scrolls, but for a call that waits for approval.
const PART_HEIGHT: f32 = 240.0;

/// One part: its title and copy button over its text in a box, which scrolls once it is tall.
fn part(ui: &mut Ui, data: &ToolCallData, value: &str, (title, copy): (&str, &str), row: bool) {
    // What the reader decides on, or decided on, is there to read from end to end.
    let wraps = data.approval.is_some() || data.status == ToolCallStatus::ApprovalRequested;
    // Until the reader decides nothing of it is hidden behind a scroll bar of its own.
    let waits = data.status == ToolCallStatus::ApprovalRequested
        && (data.approval.as_ref()).is_none_or(|approval| approval.decision.is_none());
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    // Formatted once while the part is drawn (RC-CHAT-TOOL-CALL-2.1).
    let text_id = egui::Id::unique(("chat-tool-value", value));
    let text = memo(ui.ctx(), text_id, value, || format_tool_value(value));
    let card = if row {
        // padding: 6px 4px 8px 12px; radius-xl; background: surface
        Frame::new()
            .inner_margin(Margin {
                left: 12,
                right: 4,
                top: 6,
                bottom: 8,
            })
            .corner_radius(rusty_theme::radius(tokens.radius_xl))
            .fill(theme.surface())
    } else {
        Frame::new()
    };
    card.show(ui, |ui| {
        ui.set_width(ui.available_width());
        // .ui-chat-tool-call__part { gap: 2px }
        ui.spacing_mut().item_spacing.y = 2.0;
        // .ui-chat-tool-call__part-header: the title, and the copy button at the end, one small
        // control high.
        let height = tokens.control_height_sm;
        let (header, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let font = theme.font(tokens.font_size_sm, Weight::Strong);
        let heading = crate::common::rich(&theme, title, font.clone());
        let title_galley = crate::common::galley(ui, heading.color(theme.muted()), font);
        ui.painter().galley(
            egui::pos2(
                header.min.x,
                header.center().y - title_galley.size().y / 2.0,
            ),
            title_galley,
            theme.muted(),
        );
        let button =
            egui::Rect::from_min_max(egui::pos2(header.max.x - height, header.min.y), header.max);
        let mut button_ui = ui.new_child(crate::common::row_in(button));
        CopyButton::new(text.as_str())
            .label(copy)
            .size(Size::Sm)
            .show(&mut button_ui);
        let boxed = if row {
            Frame::new()
        } else {
            Frame::new()
                .stroke(Stroke::new(1.0, theme.border()))
                .corner_radius(rusty_theme::radius(tokens.radius_sm))
                .fill(theme.canvas())
        };
        let members = crate::common::access::Members::of(ui);
        let inner = boxed.show(ui, |ui| {
            let draw = |ui: &mut Ui| {
                // pre { padding: 6px 8px; font: font-size-sm / 1.45 mono }
                Frame::new()
                    .inner_margin(Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        let font = theme.mono(tokens.font_size_sm);
                        let value = crate::common::rich(&theme, &text, font);
                        let label = egui::Label::new(value.color(theme.text()));
                        ui.add(if wraps { label.wrap() } else { label.extend() });
                    });
            };
            if waits {
                ui.set_width(ui.available_width());
                draw(ui);
                return;
            }
            crate::common::keep_bars_shown(&mut ui.spacing_mut().scroll);
            ScrollRegion::new((data.id.as_str(), title))
                .axis(if wraps {
                    ScrollAxis::Y
                } else {
                    ScrollAxis::Both
                })
                .max_height(PART_HEIGHT)
                // The height left in a card that grows with its content is no bound.
                .min_scrolled_height(PART_HEIGHT)
                .max_width(ui.available_width())
                .show(ui, draw);
        });
        let group = inner.response;
        crate::common::access::info_labeled(&group, Role::Group, true, title);
        members.join(&group);
    });
}
