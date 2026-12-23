//! The Native embedded conversation section (`chat-native-cases.tsx`): a chat filling a host's
//! panel with a long mixed history, a blocking loading region, a reorderable queue and faded
//! sending messages.

use egui::Ui;
use rusty_components::{
    Button, Chat, ChatDelivery, ChatMessageData, ChatModelPicker, ChatOutgoingMessage, ChatPart,
    ChatQueueOperation, ChatQueuedMessage, ChatTextPart, ChatToolKind, ChatVariant, Checkbox,
    DeliveryPresentation, LoadingCard, LoadingRegion, ScrollMode, Size, StatusLineIcon,
    ThinkingUntil, TimePlacement, ToolCallStatus, TranscriptPresentation,
};

use super::{ChatLab, PLANNER, READER, assistant_people, narrow, queued, text_message, tool_part};
use crate::conversation_labs::chat_lab_models;
use crate::section::{caption, section};

/// A thousand messages: questions and answers, every tenth answer a standalone search.
fn history() -> Vec<ChatMessageData> {
    let mut messages = Vec::with_capacity(1002);
    for n in 0..500 {
        let minute = n % 60;
        let time = format!("2026-05-01T{:02}:{minute:02}:00", 1 + n / 60);
        messages.push(text_message(
            &format!("native-q{n}"),
            READER,
            &time,
            &format!("Entry {n}: is the ferry still running at this hour?"),
        ));
        let mut answer = text_message(
            &format!("native-a{n}"),
            PLANNER,
            &time,
            &format!("Entry {n}: yes, every forty minutes until midnight."),
        );
        if n % 10 == 0 {
            answer.parts.insert(
                0,
                tool_part(
                    &format!("native-search-{n}"),
                    "search",
                    Some("Searched the timetable"),
                    Some("ferry times"),
                    ChatToolKind::Search,
                    ToolCallStatus::Succeeded,
                ),
            );
        }
        messages.push(answer);
    }
    messages
}

/// What the host did to the queue last.
fn describe(operation: &ChatQueueOperation) -> String {
    match operation {
        ChatQueueOperation::Edit {
            id,
            tokens,
            attachments,
            ..
        } => format!(
            "Saved {id} with {} tokens and {} files",
            tokens.len(),
            attachments.len()
        ),
        ChatQueueOperation::Remove { id } => format!("Removed {id}"),
        ChatQueueOperation::Reorder { ids } => format!("New order · {}", ids.join(" → ")),
    }
}

#[derive(Debug)]
pub(crate) struct NativeState {
    messages: Vec<ChatMessageData>,
    queue: Vec<ChatQueuedMessage>,
    loading: bool,
    other: bool,
    last_change: String,
    sent: usize,
}

impl NativeState {
    fn new() -> Self {
        Self {
            messages: history(),
            queue: vec![
                queued(
                    "queued-a",
                    "Check the remaining entries and keep all of their literal detail, even when this instruction is too long for the row.",
                ),
                queued("queued-b", "Then summarize the count."),
            ],
            loading: false,
            other: false,
            last_change: "Edit, remove or reorder a queued message".to_owned(),
            sent: 0,
        }
    }

    /// The reader's message, sending until settled.
    fn append(
        &mut self,
        text: String,
        tokens: Vec<rusty_components::MessageToken>,
        reply_to: Option<String>,
    ) {
        self.sent += 1;
        let mut message = ChatMessageData::new(
            format!("native-sent-{}", self.sent),
            Some(READER),
            "2026-05-01T12:02:00Z",
            vec![ChatPart::Text(ChatTextPart {
                text,
                tokens,
                ..ChatTextPart::default()
            })],
        );
        message.delivery = Some(ChatDelivery::Sending);
        message.reply_to = reply_to;
        self.messages.push(message);
    }

    fn send_now(&mut self, sent: ChatOutgoingMessage) {
        self.append(sent.text, sent.tokens, sent.reply_to);
    }
}

/// The Native embedded conversation section.
pub(crate) fn native_embedded(ui: &mut Ui, lab: &mut ChatLab) {
    let state = lab.native.get_or_insert_with(NativeState::new);
    section(
        ui,
        "Native embedded conversation",
        "A loading region around 1,002 mixed messages: text-only status, no header identity, standalone result rows, plain received messages, times in tooltips, an embedded transcript that follows the latest message, a queue attached to the composer that the reader can edit, remove and reorder, quoted immediate sends, and faded sending messages. Settle delivery marks them sent.",
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add(Checkbox::new(&mut state.loading, "Block while loading"));
                ui.add(Checkbox::new(
                    &mut state.other,
                    "Another conversation with reused IDs",
                ));
                if ui
                    .add(Button::new("Add later messages").size(Size::Sm))
                    .clicked()
                {
                    let n = state.messages.len();
                    for index in 0..2 {
                        state.messages.push(text_message(
                            &format!("later-{n}-{index}"),
                            READER,
                            "2026-05-01T12:03:00",
                            &format!("A later message {}", index + 1),
                        ));
                    }
                }
                if ui
                    .add(Button::new("Settle delivery").size(Size::Sm))
                    .clicked()
                {
                    for message in &mut state.messages {
                        if message.delivery == Some(ChatDelivery::Sending) {
                            message.delivery = Some(ChatDelivery::Sent);
                        }
                    }
                }
            });
            let people = assistant_people();
            let models = chat_lab_models();
            let conversation = if state.other {
                "native-other"
            } else {
                "native-main"
            };
            let out = narrow(ui, 720.0, |ui| {
                LoadingRegion::new("lab-native-loading")
                    .loading(state.loading)
                    .card(LoadingCard::new().label("Loading conversation"))
                    .show(ui, |ui| {
                        Chat::new("lab-native", &state.messages, &people, READER)
                            .conversation(conversation)
                            .title("A conversation with a very long title that stays constrained while search and header actions remain available in a narrow panel")
                            .show_header_identity(false)
                            .show_avatars(false)
                            .show_author_names(false)
                            .thinking_until(ThinkingUntil::Content)
                            .thinking_icon(StatusLineIcon::Hidden)
                            .searchable(true)
                            .variants(ChatVariant::Bubble, ChatVariant::Plain)
                            .activity_time_placement(TimePlacement::None)
                            .time_placement(TimePlacement::Tooltip)
                            .presentation(TranscriptPresentation::Embedded)
                            .scroll_mode(ScrollMode::Follow)
                            .delivery_presentation(DeliveryPresentation::Fade)
                            .height(620.0)
                            .composer(true)
                            .pending(true)
                            .queue(&state.queue)
                            .queue_changes(true)
                            .queue_steers(true)
                            .sends_now(true)
                            .replies(true)
                            .show_send_options(true)
                            .placeholder_with(|hint| format!("Write a follow-up · {}", hint.text))
                            .composer_end_controls(|ui, controls| {
                                let _ = controls.model_picker(
                                    ui,
                                    ChatModelPicker::new("lab-native-picker", models.get(..1).unwrap_or_default()),
                                );
                            })
                            .show(ui)
                    })
                    .0
            });
            if let Some((next, operation)) = out.queue_change {
                state.last_change = describe(&operation);
                state.queue = next;
            }
            if let Some(sent) = out.sent {
                let id = format!("queued-{}-{}", state.messages.len(), state.queue.len());
                state.queue.push(ChatQueuedMessage {
                    id,
                    text: sent.text,
                    tokens: sent.tokens,
                    reply_to: sent.reply_to,
                    ..ChatQueuedMessage::default()
                });
            }
            if let Some(sent) = out.sent_now {
                state.send_now(sent);
            }
            if let Some(id) = out.steered
                && let Some(index) = state.queue.iter().position(|q| q.id == id)
            {
                let entry = state.queue.remove(index);
                state.append(entry.text, entry.tokens, entry.reply_to);
            }
            caption(ui, &state.last_change);
        },
    );
}
