//! The queue of follow-ups above the composer: what waits for the running reply to end, each
//! with a drag handle, Steer, a menu to edit or move it, and Remove (RC-CHAT-4.5).

use egui::{Frame, Key, Margin, Rect, Response, Ui, vec2};
use rusty_theme::{Size, Theme, Weight};

use super::model::{ChatQueueOperation, ChatQueuedMessage};
use crate::{
    AttachmentList, Button, DragHandle, DropdownMenu, Glyph, MenuItem, Variant,
    common::{
        memory,
        reorder::{RowDrag, alt_step, drop_line, row_under_pointer},
    },
    fit::one_line,
    strings,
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
    let radius = rusty_theme::radius(tokens.radius_xl);
    let members = crate::common::access::Members::of(ui);
    let drag_id = memory::own_id(ui, "chat-queue-drag");
    let mut drag: RowDrag = memory::load(ui.ctx(), drag_id).unwrap_or_default();
    let response = Frame::new()
        .fill(theme.surface())
        .stroke(egui::Stroke::new(1.0, theme.border()))
        .corner_radius(egui::CornerRadius {
            nw: radius.nw,
            ne: radius.ne,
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
            // The count names the list for assistive technology only (`.ui-chat__queue-label` is
            // visually hidden).
            let mut rows = Vec::with_capacity(queue.len());
            for (index, message) in queue.iter().enumerate() {
                let top = ui.cursor().min.y;
                // Keyed by the message within this queue, so that its handle keeps the focus as it
                // moves; another chat's queue beside this one may list a message of the same id.
                let keyed = egui::UiBuilder::new().scope_id(drag_id.with(("queued", &message.id)));
                ui.scope_builder(keyed, |ui| {
                    if drag.is(&message.id) {
                        ui.set_opacity(tokens.dragging_opacity);
                    }
                    let place = Place {
                        queue,
                        index,
                        editing,
                        steers,
                        changes,
                        enabled,
                    };
                    row(ui, &place, &mut drag, &mut action);
                    // Its files, under its row (RC-CHAT-4.8).
                    if !message.attachments.is_empty() {
                        AttachmentList::new(&message.attachments)
                            .id_salt(("queued-files", &message.id))
                            .show(ui);
                    }
                });
                let bottom = ui.min_rect().max.y;
                rows.push(Rect::from_x_y_ranges(ui.max_rect().x_range(), top..=bottom));
            }
            if changes && enabled && action.change.is_none() {
                action.change = drag_feedback(ui, queue, &rows, &mut drag);
            } else {
                drag = RowDrag::default();
            }
        });
    crate::common::access::info_labeled(
        &response.response,
        egui::accesskit::Role::List,
        true,
        &label,
    );
    members.join(&response.response);
    memory::store(ui.ctx(), drag_id, drag);
    action
}

/// A queued message among the others, and what the queue offers on it.
struct Place<'a> {
    queue: &'a [ChatQueuedMessage],
    index: usize,
    editing: Option<&'a str>,
    steers: bool,
    changes: bool,
    enabled: bool,
}

/// Follows a handle drag: the row under the pointer shows where the dragged message lands (after
/// it when dragged down, before it when dragged up), and the drop reorders the queue.
fn drag_feedback(
    ui: &Ui,
    queue: &[ChatQueuedMessage],
    rows: &[Rect],
    drag: &mut RowDrag,
) -> Option<(Vec<ChatQueuedMessage>, ChatQueueOperation)> {
    let (key, dropped) = drag.moving()?;
    // A message that left the queue during the drag is never moved.
    let from = queue.iter().position(|message| message.id == key)?;
    let to = row_under_pointer(ui, rows.iter().copied()).filter(|to| *to != from)?;
    if dropped {
        return Some(reorder(queue, from, to));
    }
    // `.ui-chat__queue-item[data-drop-position]`: `box-shadow: 0 ±2px accent`, outside the row.
    let rect = *rows.get(to)?;
    drop_line(ui, rect.expand2(vec2(0.0, 1.0)), to > from, (2.0, 0.0));
    None
}

fn row(ui: &mut Ui, place: &Place<'_>, drag: &mut RowDrag, action: &mut QueueAction) {
    let &Place {
        queue,
        index,
        editing,
        steers,
        changes,
        enabled,
    } = place;
    let Some(message) = queue.get(index) else {
        return;
    };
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
            // `.ui-chat__queue-handle`: the row's drag handle comes first, while the queue changes.
            let handle = changes.then(|| {
                ui.add(
                    DragHandle::new(strings::chat_reorder_queued(position))
                        .tab_stop(true)
                        .enabled(enabled),
                )
            });
            let handle_width = handle
                .as_ref()
                .map_or(0.0, |handle| handle.rect.width() + 2.0);
            let buttons = (f32::from(u8::from(steers && !edited))
                + f32::from(u8::from(changes)) * 2.0)
                * (height + 2.0);
            let text_width = (width - handle_width - buttons - 4.0).max(0.0);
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
            if let Some(handle) = &handle {
                follow_handle(ui, handle, place, drag, action);
            }
            if steers && !edited {
                let steer = ui.add_enabled(
                    enabled,
                    // A steer the running reply cannot take yet waits first in the queue: its glyph
                    // gives way to the spinner until it goes out (RC-CHAT-4.14).
                    Button::icon(Glyph::PaperAirplane, strings::chat_steer_queued(position))
                        .variant(Variant::Ghost)
                        .size(Size::Sm)
                        .pending(message.steer),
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
                let (_, chosen) = crate::common::enabled_ui(ui, enabled, |ui| {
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

/// Starts and ends the row's drag from its handle; Alt+ArrowUp and Alt+ArrowDown on the focused
/// handle move the message one place.
fn follow_handle(
    ui: &Ui,
    handle: &Response,
    place: &Place<'_>,
    drag: &mut RowDrag,
    action: &mut QueueAction,
) {
    let Some(message) = place.queue.get(place.index) else {
        return;
    };
    drag.follow(handle, &message.id);
    if !place.enabled || !handle.has_focus() {
        return;
    }
    let to = match alt_step(ui, Key::ArrowUp, Key::ArrowDown) {
        Some(true) => Some(place.index + 1).filter(|to| *to < place.queue.len()),
        Some(false) => place.index.checked_sub(1),
        None => None,
    };
    if let Some(to) = to {
        action.change = Some(reorder(place.queue, place.index, to));
    }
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
