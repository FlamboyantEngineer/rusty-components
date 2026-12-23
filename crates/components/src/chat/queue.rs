//! The queue of follow-ups above the composer: what waits for the running reply to end, each
//! with Steer, a menu to edit or move it, and Remove (RC-CHAT-4.5).

use egui::{Frame, Margin, Ui, vec2};
use rusty_theme::{Size, Theme, Weight};

use super::model::{ChatQueueOperation, ChatQueuedMessage};
use crate::{
    AttachmentList, Button, DropdownMenu, Glyph, MenuItem, Variant, fit::one_line, strings,
};

/// What the reader did in the queue this frame.
#[derive(Debug, Default)]
pub(super) struct QueueAction {
    pub(super) steer: Option<String>,
    pub(super) edit: Option<String>,
    pub(super) change: Option<(Vec<ChatQueuedMessage>, ChatQueueOperation)>,
}

/// Draws the queue: a label naming the list and one row per queued message.
pub(super) fn show(
    ui: &mut Ui,
    queue: &[ChatQueuedMessage],
    editing: Option<&str>,
    steers: bool,
    changes: bool,
    enabled: bool,
) -> QueueAction {
    let mut action = QueueAction::default();
    if queue.is_empty() {
        return action;
    }
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let label = strings::chat_queued_messages(queue.len());
    // .ui-chat__queue: a box 12px narrower than the composer on each side, on its top edge,
    // top corners rounded; padding 6px 8px 6px 4px; gap 4px.
    let radius = tokens.radius_xl;
    let response = Frame::new()
        .fill(theme.surface())
        .stroke(egui::Stroke::new(1.0, theme.border()))
        .corner_radius(egui::CornerRadius {
            nw: radius_u8(radius),
            ne: radius_u8(radius),
            sw: 0,
            se: 0,
        })
        .inner_margin(Margin {
            left: 4,
            right: 8,
            top: 6,
            bottom: 6,
        })
        .outer_margin(Margin::symmetric(12, 0))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.label(
                egui::RichText::new(&label)
                    .font(theme.font(tokens.font_size_xs, Weight::Regular))
                    .color(theme.muted()),
            );
            for (index, message) in queue.iter().enumerate() {
                row(
                    ui,
                    queue,
                    index,
                    message,
                    editing,
                    steers,
                    changes,
                    enabled,
                    &mut action,
                );
                // Its files, under its row (RC-CHAT-4.8).
                if !message.attachments.is_empty() {
                    AttachmentList::new(&message.attachments)
                        .id_salt(("queued-files", &message.id))
                        .show(ui);
                }
            }
        });
    crate::common::access::info_labeled(
        &response.response,
        egui::accesskit::Role::List,
        true,
        &label,
    );
    ui.ctx()
        .accesskit_node_builder(response.response.id, |node| {
            node.set_role(egui::accesskit::Role::List);
            node.set_label(label.clone());
        });
    action
}

fn radius_u8(radius: f32) -> u8 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a small radius"
    )]
    let r = radius.round().clamp(0.0, 255.0) as u8;
    r
}

#[expect(
    clippy::too_many_arguments,
    reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
)]
fn row(
    ui: &mut Ui,
    queue: &[ChatQueuedMessage],
    index: usize,
    message: &ChatQueuedMessage,
    editing: Option<&str>,
    steers: bool,
    changes: bool,
    enabled: bool,
    action: &mut QueueAction,
) {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let position = index + 1;
    let edited = editing == Some(message.id.as_str());
    let height = Size::Sm.control_height(tokens);
    let width = ui.available_width();
    ui.allocate_ui_with_layout(
        vec2(width, height),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let buttons = (f32::from(u8::from(steers && !edited))
                + f32::from(u8::from(changes)) * 2.0)
                * (height + 2.0);
            let text_width = (width - buttons - 4.0).max(0.0);
            let font = theme.font(tokens.font_size_sm, Weight::Regular);
            let line = message
                .text
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            let (galley, _) = one_line(ui, &line, font, theme.text(), text_width);
            let (rect, _) = ui.allocate_exact_size(vec2(text_width, height), egui::Sense::hover());
            ui.painter().galley(
                egui::pos2(rect.min.x, rect.center().y - galley.size().y / 2.0),
                galley,
                theme.text(),
            );
            if steers && !edited {
                let steer = ui.add_enabled(
                    enabled,
                    Button::icon(Glyph::PaperAirplane, strings::chat_steer_queued(position))
                        .variant(Variant::Ghost)
                        .size(Size::Sm),
                );
                if steer.clicked() {
                    action.steer = Some(message.id.clone());
                }
            }
            if changes {
                let trigger = Button::icon(
                    Glyph::EllipsisHorizontal,
                    strings::chat_queue_actions(position),
                )
                .variant(Variant::Ghost)
                .size(Size::Sm);
                let (_, chosen) = ui
                    .add_enabled_ui(enabled, |ui| {
                        DropdownMenu::from_button(trigger).show(ui, |menu| {
                            if menu
                                .add(
                                    MenuItem::new(strings::chat_edit_queued(position))
                                        .glyph(Glyph::PencilSquare),
                                )
                                .clicked()
                            {
                                return Some(Move::Edit);
                            }
                            if menu
                                .add(MenuItem::new(strings::CHAT_MOVE_UP).enabled(index > 0))
                                .clicked()
                            {
                                return Some(Move::Up);
                            }
                            if menu
                                .add(
                                    MenuItem::new(strings::CHAT_MOVE_DOWN)
                                        .enabled(index + 1 < queue.len()),
                                )
                                .clicked()
                            {
                                return Some(Move::Down);
                            }
                            None
                        })
                    })
                    .inner;
                match chosen.flatten() {
                    Some(Move::Edit) => action.edit = Some(message.id.clone()),
                    Some(Move::Up) => action.change = Some(reorder(queue, index, index - 1)),
                    Some(Move::Down) => action.change = Some(reorder(queue, index, index + 1)),
                    None => {}
                }
                let remove = ui.add_enabled(
                    enabled,
                    Button::icon(Glyph::Trash, strings::chat_remove_queued(position))
                        .variant(Variant::Ghost)
                        .size(Size::Sm),
                );
                if remove.clicked() {
                    let next = queue
                        .iter()
                        .filter(|m| m.id != message.id)
                        .cloned()
                        .collect();
                    action.change = Some((
                        next,
                        ChatQueueOperation::Remove {
                            id: message.id.clone(),
                        },
                    ));
                }
            }
        },
    );
}

#[derive(Clone, Copy)]
enum Move {
    Edit,
    Up,
    Down,
}

/// The queue with the message at `from` moved to `to`.
fn reorder(
    queue: &[ChatQueuedMessage],
    from: usize,
    to: usize,
) -> (Vec<ChatQueuedMessage>, ChatQueueOperation) {
    let mut next = queue.to_vec();
    let moved = next.remove(from);
    next.insert(to, moved);
    let ids = next.iter().map(|m| m.id.clone()).collect();
    (next, ChatQueueOperation::Reorder { ids })
}
