//! A tool call's approval: the prompt with Approve, Deny (with an optional reason) and Always
//! allow while it waits, the decision once made (RC-CHAT-TOOL-CALL-4).

use egui::{
    Frame, Id, Key, Margin, Modifiers, Rect, Sense, Stroke, Ui, WidgetInfo, accesskit::Role, vec2,
};
use rusty_theme::{Theme, Weight};

use super::{ApprovalDecision, Kept, ToolApproval, ToolCallData};
use crate::common::access::accesskit_node;
use crate::common::memory;
use crate::{Button, Input, Size, Variant, strings};

/// Which actions the host handles.
#[derive(Clone, Copy)]
pub(super) struct Actions {
    pub approve: bool,
    pub deny: bool,
    pub always: bool,
}

/// The approval's keys pressed this frame while focus was in the card.
#[derive(Clone, Copy, Default)]
pub(super) struct Keys {
    /// Ctrl+Enter or Cmd+Enter.
    submit: bool,
    /// Escape.
    escape: bool,
}

impl Keys {
    /// Takes Ctrl+Enter (or Cmd+Enter) and Escape from the input when the card handles them, so
    /// the focused control does not see them (RC-CHAT-TOOL-CALL-4.3). Escape on the Deny button of
    /// the card `id` stays for what is around the card.
    pub(super) fn read(ui: &Ui, id: Id, (approve, deny): (bool, bool), form: bool) -> Self {
        let submit = (approve || form) && ui.input_mut(crate::common::keys::consume_submit);
        let on_deny = memory::load::<Id>(ui.ctx(), deny_id(id))
            .is_some_and(|button| crate::common::keys::has_or_had_focus(ui.ctx(), button));
        let escape = (form || (deny && !on_deny))
            && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
        Self { submit, escape }
    }
}

/// How long after a decision on one call the others wait for theirs, in seconds: the second press
/// of a double click belongs to the first card, also where the next one took its place.
const SETTLE: f64 = 0.7;

/// The last decision on any call: whose it was, and when.
#[derive(Clone, Copy)]
struct Decided {
    call: Id,
    at: f64,
}

fn decided_id() -> Id {
    Id::unique("rusty-components/tool-call-decided")
}

/// Whether the call `id` waits for the press that decided another to be over
/// (RC-CHAT-TOOL-CALL-4.6).
fn is_settling(ui: &Ui, id: Id) -> bool {
    let now = ui.input(|input| input.time);
    let left = memory::load::<Decided>(ui.ctx(), decided_id())
        .filter(|decided| decided.call != id)
        .map_or(0.0, |decided| decided.at + SETTLE - now);
    if left > 0.0 {
        ui.ctx().request_repaint_after_secs(left as f32);
    }
    left > 0.0
}

/// Where the call `id` keeps the id of its Deny button.
fn deny_id(id: Id) -> Id {
    id.with("deny")
}

/// What the approval did this frame.
pub(super) struct Shown {
    pub approved: bool,
    pub denied: Option<super::Denial>,
    pub always: bool,
    pub rect: Rect,
}

/// Draws the approval after the disclosure, under a rule, 8 by 10 px in. `held` keeps the buttons
/// of a just resolved approval, disabled, while focus stays in it.
#[expect(
    clippy::too_many_arguments,
    reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
)]
pub(super) fn show(
    ui: &mut Ui,
    id: Id,
    data: &ToolCallData,
    label: &str,
    approval: &ToolApproval,
    actions: Actions,
    kept: &mut Kept,
    keys: Keys,
    held: bool,
) -> Shown {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let pending = data.approval_pending();
    let settling = pending && is_settling(ui, id);
    let deny_id = deny_id(id);
    let reason_id = id.with("reason");
    let mut shown = Shown {
        approved: false,
        denied: None,
        always: false,
        rect: Rect::NOTHING,
    };
    // Keys first: they act on last frame's state.
    if pending {
        if keys.submit && !settling {
            match kept.reason.take() {
                Some(reason) => {
                    shown.denied = Some(super::Denial {
                        reason: trimmed(&reason),
                    });
                    kept.focus_deny = true;
                }
                None => shown.approved = true,
            }
        }
        if keys.escape {
            // Escape cancels an open form, else moves focus to Deny.
            kept.reason = None;
            kept.focus_deny = true;
        }
    }
    let frame = Frame::new().inner_margin(Margin::symmetric(10, 8));
    let rule_y = ui.cursor().min.y;
    let members = crate::common::access::Members::of(ui);
    let inner = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 8.0;
        let prompt = strings::tool_call_approval_prompt(label);
        let group_label = match approval.decision {
            None => prompt.clone(),
            Some(decision) => decision_text(decision, approval.reason.as_deref()),
        };
        if pending {
            ui.label(
                crate::common::rich(
                    &theme,
                    &prompt,
                    theme.font(tokens.font_size_md, Weight::Medium),
                )
                .color(theme.text()),
            );
        }
        let buttons = pending || held;
        if buttons && kept.reason.is_some() && pending {
            let mut reason = kept.reason.take().unwrap_or_default();
            let mut send = false;
            let mut cancel = false;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let field = ui.add(
                    Input::new(&mut reason)
                        .label(strings::TOOL_CALL_DENY_REASON)
                        .placeholder(strings::TOOL_CALL_DENY_REASON)
                        .id_salt(reason_id)
                        .width(200.0),
                );
                if kept.focus_reason {
                    field.request_focus();
                    kept.focus_reason = false;
                }
                if field.has_focus()
                    && ui.input(|input| crate::common::press::down(input, Key::Enter))
                {
                    send = true;
                }
                if ui
                    .add(
                        Button::new(strings::SEND_FORM)
                            .size(Size::Sm)
                            .variant(Variant::Primary),
                    )
                    .clicked()
                {
                    send = true;
                }
                if ui
                    .add(Button::new(strings::CANCEL).size(Size::Sm))
                    .clicked()
                {
                    cancel = true;
                }
            });
            if send {
                shown.denied = Some(super::Denial {
                    reason: trimmed(&reason),
                });
                kept.focus_deny = true;
            } else if cancel {
                kept.focus_deny = true;
            } else {
                kept.reason = Some(reason);
            }
        } else if buttons {
            // One id whatever stands above, so a button keeps its focus once the prompt goes.
            // One row's height: a row centred across it would take all the room below.
            let room = vec2(ui.available_width(), Size::Sm.control_height(tokens));
            let row = egui::UiBuilder::new()
                .scope_id(id.with("approval-buttons"))
                .max_rect(Rect::from_min_size(ui.cursor().min, room))
                .layout(egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true));
            ui.scope_builder(row, |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let enabled = pending && !settling;
                if actions.approve {
                    let keys = crate::common::keys::submit_label(ui.ctx());
                    let button = ui.add(
                        Button::new(strings::APPROVE)
                            .size(Size::Sm)
                            .variant(Variant::Primary)
                            .enabled(enabled)
                            .focusable_when_disabled(true)
                            .tooltip(keys.clone()),
                    );
                    shortcut(ui, &button, &keys);
                    if button.clicked() && enabled {
                        shown.approved = true;
                    }
                }
                if actions.deny {
                    let button = ui.push_id(deny_id, |ui| {
                        ui.add(
                            Button::new(strings::TOOL_CALL_DENY)
                                .size(Size::Sm)
                                .enabled(enabled)
                                .focusable_when_disabled(true)
                                .tooltip("Escape"),
                        )
                    });
                    let button = button.inner;
                    shortcut(ui, &button, "Escape");
                    memory::store(ui.ctx(), deny_id, button.id);
                    if button.clicked() && enabled {
                        kept.reason = Some(String::new());
                        kept.focus_reason = true;
                        ui.ctx().request_repaint();
                    }
                }
                if actions.always {
                    let text = strings::tool_call_always_allow(approval.scope_label.as_deref());
                    if ui
                        .add(
                            Button::new(text)
                                .size(Size::Sm)
                                .enabled(enabled)
                                .focusable_when_disabled(true),
                        )
                        .clicked()
                        && enabled
                    {
                        shown.always = true;
                    }
                }
            });
        }
        if let Some(decision) = approval.decision {
            let color = match decision {
                ApprovalDecision::Approved | ApprovalDecision::Always => tokens.success.color(),
                ApprovalDecision::Denied => tokens.danger.color(),
            };
            let text = decision_text(decision, approval.reason.as_deref());
            let response = ui.label(
                crate::common::rich(
                    &theme,
                    &text,
                    theme.font(tokens.font_size_sm, Weight::Medium),
                )
                .color(color),
            );
            crate::common::access::widget_info(&response, &|| {
                let mut info = WidgetInfo::labeled(Role::Status, true, &text);
                info.label = Some(text.clone());
                info
            });
        }
        (group_label, pending)
    });
    let (group_label, pending) = inner.inner;
    let rect = inner.response.rect;
    ui.painter().hline(
        rect.x_range(),
        rule_y + 0.5,
        Stroke::new(1.0, theme.border()),
    );
    let group = ui.interact(rect, id.with("approval"), Sense::hover());
    crate::common::access::info_labeled(&group, Role::Group, true, &group_label);
    members.join(&group);
    // Focus moves to Deny after the form closes, once Deny exists again.
    if kept.focus_deny && kept.reason.is_none() {
        if let Some(button) = memory::load::<Id>(ui.ctx(), deny_id) {
            ui.memory_mut(|memory| memory.request_focus(button));
        }
        kept.focus_deny = false;
        ui.ctx().request_repaint();
    }
    if !pending {
        kept.reason = None;
    }
    if shown.approved || shown.always || shown.denied.is_some() {
        let at = ui.input(|input| input.time);
        memory::store(ui.ctx(), decided_id(), Decided { call: id, at });
    }
    shown.rect = rect;
    shown
}

/// Publishes a button's key shortcut (`aria-keyshortcuts`).
fn shortcut(ui: &Ui, button: &egui::Response, keys: &str) {
    accesskit_node(ui.ctx(), button.id, &mut |node| {
        node.set_keyboard_shortcut(keys);
    });
}

fn decision_text(decision: ApprovalDecision, reason: Option<&str>) -> String {
    let key = match decision {
        ApprovalDecision::Approved => "approved",
        ApprovalDecision::Denied => "denied",
        ApprovalDecision::Always => "always",
    };
    strings::tool_call_decision(key, reason)
}

/// The reason trimmed, or none when blank.
fn trimmed(reason: &str) -> Option<String> {
    let reason = reason.trim();
    (!reason.is_empty()).then(|| reason.to_owned())
}
