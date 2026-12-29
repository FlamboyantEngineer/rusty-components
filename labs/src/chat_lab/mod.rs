//! The chat lab's sections ported from ui-components' Chat lab (`labs/src/chat.lab.tsx` and its
//! `chat-*-cases.tsx`), with its sample people and conversations.

pub(crate) mod agent;
mod display;
mod guide;
mod host;
mod hosting;
mod live;
mod look;
mod native;
mod people;
mod planner;
mod presets;
mod queue;
mod records;
mod states;
mod surfaces;
mod thinking;

use egui::Ui;
use rusty_components::{
    ChatMessageData, ChatPart, ChatParticipant, ChatQueuedMessage, ChatReasoningPart,
    ChatToolCallPart, ChatToolKind, PresenceStatus, ReasoningFormat, ReasoningStatus, ToolCallData,
    ToolCallStatus, ToolGrouping,
};

use crate::section::{at_width, caption};

pub(crate) use display::{display, long_conversation, wide_content};
pub(crate) use hosting::{
    answered_tabs, composer_hooks, draft_files, edit_and_reply, host_controls, menu_icons,
};
pub(crate) use live::{assistant_live, everything, typing_while_streaming};
pub(crate) use look::{look, look_pair};
pub(crate) use native::native_embedded;
pub(crate) use people::{between_two, chrome, group};
pub(crate) use presets::{header, presets};
pub(crate) use queue::{independent_queues, queue_files, shortcuts_and_queue, slow_host};
pub(crate) use records::{record_references, records_from_sidebar, search_marks};
pub(crate) use states::{starting, states};
pub(crate) use surfaces::surfaces;
pub(crate) use thinking::{streaming_caret, thinking, thinking_styles};

/// The reader of every sample conversation.
pub(crate) const READER: &str = "sam";
/// The trip planner, the samples' assistant.
pub(crate) const PLANNER: &str = "planner";
/// The lab's fixed clock, 2026-04-20 10:30 UTC (`getLabNow`).
pub(crate) const LAB_NOW: f64 = 1_776_681_000.0;
/// [`LAB_NOW`] as an RFC 3339 time.
pub(crate) const LAB_NOW_TEXT: &str = "2026-04-20T10:30:00Z";

/// What the chat lab's sections hold between frames.
#[derive(Debug, Default)]
pub(crate) struct ChatLab {
    presets: presets::PresetsState,
    look: look::LookState,
    thinking: thinking::ThinkingState,
    states: states::StatesState,
    display: display::DisplayState,
    people: people::PeopleState,
    surfaces: surfaces::SurfacesState,
    queue: queue::QueueState,
    hosting: hosting::HostingState,
    records: records::RecordsState,
    native: Option<native::NativeState>,
    live: live::LiveState,
}

pub(crate) fn reader() -> ChatParticipant {
    ChatParticipant::new(READER, "Sam Reed")
}

pub(crate) fn planner() -> ChatParticipant {
    ChatParticipant::assistant(PLANNER, "Trip planner")
}

pub(crate) fn ana() -> ChatParticipant {
    ChatParticipant::new("ana", "Ana Lopez").status(PresenceStatus::Active)
}

pub(crate) fn ben() -> ChatParticipant {
    ChatParticipant::new("ben", "Ben Carter").status(PresenceStatus::Away)
}

pub(crate) fn mia() -> ChatParticipant {
    ChatParticipant::new("mia", "Mia Chen")
}

/// The reader and the trip planner.
pub(crate) fn assistant_people() -> Vec<ChatParticipant> {
    vec![reader(), planner()]
}

/// The reader and the team.
pub(crate) fn team_people() -> Vec<ChatParticipant> {
    vec![reader(), ana(), ben(), mia()]
}

/// A text message written at `time` (`2026-04-20T10:00:00`, in UTC).
pub(crate) fn text_message(id: &str, author: &str, time: &str, text: &str) -> ChatMessageData {
    ChatMessageData::new(
        id,
        Some(author),
        format!("{time}Z"),
        vec![ChatPart::text(text)],
    )
}

/// The text of a message's text parts.
pub(crate) fn written_text(message: &ChatMessageData) -> String {
    let mut written = String::new();
    for part in &message.parts {
        if let ChatPart::Text(part) = part {
            written.push_str(&part.text);
        }
    }
    written
}

/// A tool call.
pub(crate) fn tool_call(
    id: &str,
    name: &str,
    label: Option<&str>,
    target: Option<&str>,
    kind: ChatToolKind,
    status: ToolCallStatus,
) -> ChatToolCallPart {
    let mut call = ToolCallData::new(id, name);
    call.label = label.map(str::to_owned);
    call.target = target.map(str::to_owned);
    call.kind = kind;
    call.status = status;
    ChatToolCallPart {
        call,
        grouping: ToolGrouping::Auto,
        default_expanded: None,
    }
}

/// [`tool_call`] as a part of a message.
pub(crate) fn tool_part(
    id: &str,
    name: &str,
    label: Option<&str>,
    target: Option<&str>,
    kind: ChatToolKind,
    status: ToolCallStatus,
) -> ChatPart {
    ChatPart::ToolCall(tool_call(id, name, label, target, kind, status))
}

/// A reasoning part; a complete one took `duration_ms`.
pub(crate) fn reasoning_part(
    id: &str,
    text: &str,
    title: Option<&str>,
    duration_ms: Option<u64>,
) -> ChatPart {
    ChatPart::Reasoning(ChatReasoningPart {
        id: id.to_owned(),
        text: text.to_owned(),
        title: title.map(str::to_owned),
        status: if duration_ms.is_some() {
            ReasoningStatus::Complete
        } else {
            ReasoningStatus::Streaming
        },
        duration_ms,
        format: ReasoningFormat::Markdown,
    })
}

/// A queued message.
pub(crate) fn queued(id: &str, text: &str) -> ChatQueuedMessage {
    ChatQueuedMessage {
        id: id.to_owned(),
        text: text.to_owned(),
        ..ChatQueuedMessage::default()
    }
}

/// A state matrix's cells (`StateMatrix`): each `label`ed cell `width` wide, wrapping into rows.
pub(crate) fn cells<T>(
    ui: &mut Ui,
    width: f32,
    items: impl IntoIterator<Item = (String, T)>,
    mut cell: impl FnMut(&mut Ui, T),
) {
    crate::section::row_top(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 16.0;
        for (label, item) in items {
            at_width(ui, width, |ui| {
                caption(ui, &label);
                cell(ui, item);
            });
        }
    });
}

/// `add` in a column `width` wide, or narrower when the page is.
pub(crate) fn narrow<R>(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let width = width.min(ui.available_width());
    at_width(ui, width, add)
}

/// The host's log under a demo: `label`, then what it received, or "none".
pub(crate) fn log_line(ui: &mut Ui, label: &str, log: &[String]) {
    let text = if log.is_empty() {
        "none".to_owned()
    } else {
        log.join(" · ")
    };
    caption(ui, &format!("{label}: {text}"));
}
