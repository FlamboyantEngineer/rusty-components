//! The overlays a message's commands open: the feedback details, the emoji to react with and the
//! delete confirmation (RC-CHAT-MESSAGE-ACTIONS-3).

use egui::{Context, Frame, Layout, Margin, Ui, WidgetInfo, accesskit::Role, vec2};

use super::{
    ChatFeedback, ChatFeedbackRating, ChatMessageActions, ChatMessageActionsResponse, Overlay,
    State,
};
use crate::{
    Button, ConfirmDialog, ConfirmOutcome, Density, EmojiPicker, Popover, Submission, TextField,
    Tone, Variant,
    overlay::{InitialFocus, Placement, PlacementAlign},
    reaction_bar::emoji_row,
    strings,
};

/// `.ui-chat-message-actions__feedback`: 300 px wide, less the popover body's 12 px padding.
const WIDTH: f32 = 300.0 - 24.0;

/// A small control's height.
fn theme_height(ui: &Ui) -> f32 {
    rusty_theme::Size::Sm.control_height(rusty_theme::Theme::of(ui).tokens)
}

impl ChatMessageActions<'_> {
    /// Draws the open overlay, placed against the control or message that opened it.
    pub(crate) fn overlays(&self, ctx: &Context) -> ChatMessageActionsResponse {
        let mut out = ChatMessageActionsResponse::default();
        if !self.has_commands() {
            return out;
        }
        // Nothing open: nothing to read, draw or store.
        if !self.is_open(ctx) {
            return out;
        }
        let mut state = self.state(ctx);
        let Some(open) = state.open.clone() else {
            self.store(ctx, state);
            return out;
        };
        match open.overlay {
            Overlay::Feedback => self.feedback_details(ctx, &mut state, &mut out),
            Overlay::React => self.react_popover(ctx, &mut state, &mut out),
            Overlay::Delete => self.delete_confirmation(ctx, &mut state, &mut out),
        }
        if let Some(open) = &mut state.open {
            open.focus_passes = open.focus_passes.saturating_sub(1);
        }
        out.open = state.open.is_some();
        self.store(ctx, state);
        out
    }

    /// The details that follow a rating: reason chips, an optional comment, then Skip and Submit
    /// (RC-CHAT-MESSAGE-ACTIONS-3.1). Closing it any other way reports the rating alone.
    fn feedback_details(
        &self,
        ctx: &Context,
        state: &mut State,
        out: &mut ChatMessageActionsResponse,
    ) {
        let Some(open) = state.open.clone() else {
            return;
        };
        let rating = open.rating.unwrap_or(ChatFeedbackRating::Up);
        let reasons: &[String] = self.feedback_reasons.as_deref().unwrap_or_default();
        let mut is_open = true;
        let mut finish: Option<bool> = None;
        let shown = Popover::new(self.id.with("feedback"))
            .title(strings::feedback_details(rating == ChatFeedbackRating::Up))
            .placement(Placement::BOTTOM.align(PlacementAlign::Start))
            .show_open(ctx, &mut is_open, None, open.anchor, |ui, close| {
                // `.ui-chat-message-actions__feedback`: 300 px wide, its parts 10 px apart.
                ui.set_width(WIDTH);
                ui.spacing_mut().item_spacing.y = 10.0;
                if !reasons.is_empty() {
                    let group = ui.horizontal_wrapped(|ui| {
                        // `.ui-chat-message-actions__reasons { gap: 6px }`
                        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                        for reason in reasons {
                            let chosen = state.chosen.contains(reason);
                            let response = ui.add(
                                Button::new(reason.as_str())
                                    .variant(Variant::Chip)
                                    .size(rusty_theme::Size::Sm)
                                    .selected(chosen),
                            );
                            crate::common::access::widget_info(&response, &|| {
                                WidgetInfo::selected(Role::Button, true, chosen, reason)
                            });
                            if response.clicked() {
                                if chosen {
                                    state.chosen.retain(|r| r != reason);
                                } else {
                                    state.chosen.push(reason.clone());
                                }
                            }
                        }
                    });
                    crate::common::access::widget_info(&group.response, &|| {
                        WidgetInfo::labeled(Role::Group, true, strings::FEEDBACK_REASONS)
                    });
                }
                // The comment is never saved on its own, so it is never dirty: no restore, and
                // Escape closes the details.
                let saved = state.comment.clone();
                let comment = TextField::new(strings::FEEDBACK_COMMENT, &mut state.comment)
                    .multiline(true)
                    .rows(2, Some(6))
                    .committed(&saved)
                    .width(WIDTH)
                    .density(Density::Compact)
                    .id_salt(self.id.with("comment"))
                    .show(ui)
                    .response;
                if open.focus_passes > 0 && reasons.is_empty() && !comment.has_focus() {
                    comment.request_focus();
                }
                let row = vec2(WIDTH, theme_height(ui));
                ui.allocate_ui_with_layout(row, Layout::right_to_left(egui::Align::Center), |ui| {
                    // `.ui-chat-message-actions__feedback-actions { gap: 8px }`, Submit last.
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let submit = ui.add(
                        Button::new(strings::SUBMIT_FEEDBACK)
                            .variant(Variant::Primary)
                            .size(rusty_theme::Size::Sm),
                    );
                    let skip = ui.add(Button::new(strings::SKIP).size(rusty_theme::Size::Sm));
                    if submit.clicked() {
                        finish = Some(true);
                        close.close();
                    } else if skip.clicked() {
                        finish = Some(false);
                        close.close();
                    }
                });
            });
        if shown.closed.is_some() || !is_open {
            let details = finish == Some(true);
            let mut feedback = ChatFeedback {
                rating: Some(rating),
                ..ChatFeedback::default()
            };
            if details {
                // The reasons in their offered order.
                feedback.reasons = reasons
                    .iter()
                    .filter(|reason| state.chosen.contains(reason))
                    .cloned()
                    .collect();
                let comment = state.comment.trim();
                if !comment.is_empty() {
                    feedback.comment = Some(comment.to_owned());
                }
            }
            state.open = None;
            Self::report(state, feedback, out);
        }
    }

    /// The emoji picker, with focus in its search, under the host's quick emoji
    /// (RC-CHAT-MESSAGE-ACTIONS-3.2).
    fn react_popover(
        &self,
        ctx: &Context,
        state: &mut State,
        out: &mut ChatMessageActionsResponse,
    ) {
        let Some(open) = state.open.clone() else {
            return;
        };
        let mut is_open = true;
        let (popover, picker) = EmojiPicker::new(self.id.with("react"))
            .auto_focus(true)
            .in_popover(Placement::BOTTOM.align(PlacementAlign::Start));
        // The picker takes focus into its search itself, past the quick emoji.
        let popover = popover.initial_focus(InitialFocus::None);
        let shown = popover.show_open(ctx, &mut is_open, None, open.anchor, |ui, close| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let quick = self.quick_emoji.as_deref().unwrap_or_default();
            let mut chosen = None;
            if !quick.is_empty() {
                // `.ui-emoji-picker__search { margin: 8px 8px 4px }`, as the search below it.
                let margin = Margin {
                    left: 8,
                    right: 8,
                    top: 8,
                    bottom: 0,
                };
                chosen = Frame::new()
                    .inner_margin(margin)
                    .show(ui, |ui| emoji_row(ui, quick))
                    .inner;
            }
            let searched = picker.show(ui).chosen.map(|selection| selection.text());
            let chosen = chosen.or(searched);
            if chosen.is_some() {
                close.close();
            }
            chosen
        });
        out.reacted = shown.inner.flatten();
        if shown.closed.is_some() || !is_open || out.reacted.is_some() {
            state.open = None;
        }
    }

    /// The confirmation before Delete reports (RC-CHAT-MESSAGE-ACTIONS-3.3).
    fn delete_confirmation(
        &self,
        ctx: &Context,
        state: &mut State,
        out: &mut ChatMessageActionsResponse,
    ) {
        // The host answers a confirmed delete: pending waits, failed shows why, idle closes.
        if state.deleting {
            match self.delete_request {
                Submission::Pending => {}
                Submission::Failed => {
                    state.deleting = false;
                    state.delete_failed = true;
                }
                Submission::Idle => {
                    state.deleting = false;
                    state.open = None;
                    return;
                }
            }
        }
        let mut is_open = true;
        let pending = state.deleting;
        let outcome = ConfirmDialog::new(self.id.with("delete"), strings::DELETE_MESSAGE)
            .message(strings::DELETE_MESSAGE_DESCRIPTION)
            .tone(Tone::Danger)
            .confirm_label(strings::DELETE)
            .pending(pending)
            .error(state.delete_failed.then_some(strings::ACTION_FAILED))
            .show(ctx, &mut is_open);
        match outcome {
            Some(ConfirmOutcome::Confirm) if !pending => {
                out.deleted = true;
                state.deleting = true;
                state.delete_failed = false;
                ctx.request_repaint();
            }
            Some(ConfirmOutcome::Cancel) => state.open = None,
            _ => {}
        }
        if !is_open && !state.deleting {
            state.open = None;
        }
    }
}
