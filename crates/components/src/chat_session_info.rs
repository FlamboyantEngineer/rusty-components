//! What a conversation's replies used, and the composer's information button that shows it: the
//! providers and models that answered, the model's work time and the tokens it consumed
//! (`ChatSessionInfo`, RC-CHAT-4.17, RC-CHAT-CONTROLLER-9).

use egui::{Response, Ui};
use rusty_theme::Size;

use crate::{
    Button, DescriptionList, DescriptionRow, Glyph, Placement, PlacementAlign, Popover, Variant,
    format, strings,
};

/// A model that wrote replies of the conversation, and who serves it when the host says
/// (`ChatSessionModel`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ChatSessionModel {
    /// The model's name, as the host reports it.
    pub model: String,
    /// Who serves the model, such as the company or service the host calls.
    pub provider: Option<String>,
}

/// Tokens a model consumed, by kind (`ChatSessionTokens`): what a
/// [`ChatStreamEvent::Tokens`](crate::ChatStreamEvent::Tokens) adds, and the session's totals.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ChatSessionTokens {
    /// Tokens the model read: the messages, instructions and tool results it was sent.
    pub input: u64,
    /// Tokens the model spent thinking before it answered.
    pub reasoning: u64,
    /// Tokens the model wrote.
    pub output: u64,
}

impl ChatSessionTokens {
    /// These tokens with `other` added, each kind capped at the largest count.
    #[must_use]
    pub fn plus(self, other: Self) -> Self {
        Self {
            input: self.input.saturating_add(other.input),
            reasoning: self.reasoning.saturating_add(other.reasoning),
            output: self.output.saturating_add(other.output),
        }
    }
}

/// What the conversation's replies used, summed since it started or was put back
/// (`ChatSessionInfo`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatSessionInfo {
    /// The models that wrote the replies, each once, in the order they first did.
    pub models: Vec<ChatSessionModel>,
    /// How long the model worked, in milliseconds, without the time it waited for the reader.
    pub work_ms: u64,
    /// When the model started the work it is doing now, in the clock's milliseconds.
    pub working_since: Option<i64>,
    /// The tokens the model consumed.
    pub tokens: ChatSessionTokens,
}

impl ChatSessionInfo {
    /// How long the model worked by `now_ms`, with the work it is doing.
    #[must_use]
    pub fn work_ms_at(&self, now_ms: i64) -> u64 {
        let running = self.working_since.map_or(0, |since| {
            u64::try_from(now_ms.saturating_sub(since)).unwrap_or(0)
        });
        self.work_ms.saturating_add(running)
    }

    /// Notes `model` among the models that answered, once.
    pub(crate) fn add_model(&mut self, model: &str, provider: Option<&str>) {
        if model.is_empty() {
            return;
        }
        let known = self
            .models
            .iter()
            .any(|entry| entry.model == model && entry.provider.as_deref() == provider);
        if !known {
            self.models.push(ChatSessionModel {
                model: model.to_owned(),
                provider: provider.map(str::to_owned),
            });
        }
    }

    /// The model starts to work at `now_ms`, unless it already does.
    pub(crate) fn start_work(&mut self, now_ms: i64) {
        self.working_since.get_or_insert(now_ms);
    }

    /// The model stops working at `now_ms`, as when its reply ends or waits for the reader.
    pub(crate) fn stop_work(&mut self, now_ms: i64) {
        self.work_ms = self.work_ms_at(now_ms);
        self.working_since = None;
    }
}

/// Each text once, in the order it first stands, joined as an English list: `a`, `a and b`,
/// `a, b, and c`.
fn join_distinct<'a>(texts: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut seen: Vec<&str> = Vec::new();
    for text in texts.filter(|text| !text.is_empty()) {
        if !seen.contains(&text) {
            seen.push(text);
        }
    }
    match seen.as_slice() {
        [] => None,
        [one] => Some((*one).to_owned()),
        [first, second] => Some(format!("{first} and {second}")),
        [rest @ .., last] => Some(format!("{}, and {last}", rest.join(", "))),
    }
}

/// Milliseconds as whole hours, minutes and seconds, the larger units left out while they are 0.
fn work_time(milliseconds: u64) -> String {
    let whole = milliseconds / 1000;
    let (hours, minutes, seconds) = (whole / 3600, whole / 60 % 60, whole % 60);
    strings::chat_session_duration(hours, minutes, seconds)
}

/// The rows of the details, read at `now_ms` so the work under way counts.
fn rows(info: &ChatSessionInfo, now_ms: i64) -> Vec<DescriptionRow> {
    let providers = join_distinct(info.models.iter().filter_map(|m| m.provider.as_deref()));
    let models = join_distinct(info.models.iter().map(|m| m.model.as_str()));
    let unknown = || strings::CHAT_SESSION_UNKNOWN.to_owned();
    let ChatSessionTokens {
        input,
        reasoning,
        output,
    } = info.tokens;
    vec![
        DescriptionRow::new(
            strings::CHAT_SESSION_PROVIDER,
            providers.unwrap_or_else(unknown),
        ),
        DescriptionRow::new(strings::CHAT_SESSION_MODEL, models.unwrap_or_else(unknown)),
        DescriptionRow::new(
            strings::CHAT_SESSION_WORK_TIME,
            work_time(info.work_ms_at(now_ms)),
        ),
        DescriptionRow::new(strings::CHAT_SESSION_INPUT_TOKENS, format::integer(input)),
        DescriptionRow::new(
            strings::CHAT_SESSION_THINKING_TOKENS,
            format::integer(reasoning),
        ),
        DescriptionRow::new(strings::CHAT_SESSION_OUTPUT_TOKENS, format::integer(output)),
    ]
}

/// The composer's information button, a circled i named "Session info", and the popover of the
/// session's details it opens (RC-CHAT-4.17).
pub(crate) fn session_info_button(ui: &mut Ui, info: &ChatSessionInfo, now_ms: i64) -> Response {
    let button = ui.add(
        Button::icon(Glyph::InformationCircle, strings::CHAT_SESSION_INFO)
            .variant(Variant::Ghost)
            .size(Size::Sm),
    );
    let _ = Popover::new("session-info")
        .title(strings::CHAT_SESSION_INFO)
        .placement(Placement::TOP.align(PlacementAlign::End))
        .show(&button, |ui, _| {
            // `.ui-chat__session-info-panel { width: min(280px, …) }`.
            ui.set_width(280.0 - 2.0 * 12.0);
            ui.add(DescriptionList::new(rows(info, now_ms)).name(strings::CHAT_SESSION_INFO));
        });
    button
}
