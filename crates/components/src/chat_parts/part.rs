//! The parts of a message, as ui-components' `chat-part.ts`: one variant per kind, each carrying
//! the data of the widget that draws it.

use std::{any::Any, fmt, sync::Arc};

use crate::{
    AttachmentData, ChatPlanStep, ChatQuestionData, ChatSource, CodeBlockVariant, CompactionStatus,
    MessageToken, ReasoningFormat, ReasoningStatus, ToolCallData,
};

/// How a text part draws: as Markdown, or as plain text with its line breaks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ChatTextFormat {
    /// Markdown: the default.
    #[default]
    Markdown,
    /// As written, with its line breaks.
    Plain,
}

/// Whether a text part still streams in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextStatus {
    /// Still coming in: the text is busy.
    Streaming,
    /// Written out: the default.
    #[default]
    Complete,
}

/// Text: Markdown by default, with its mention and command pills.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatTextPart {
    /// Keys the part; its position when absent.
    pub id: Option<String>,
    /// The text.
    pub text: String,
    /// Overrides the message's text format for this part.
    pub format: Option<ChatTextFormat>,
    /// Whether it still streams.
    pub status: TextStatus,
    /// Mentions and commands, as byte ranges of the text, drawn as pills.
    pub tokens: Vec<MessageToken>,
    /// The assistant's word on its work between its steps, rather than its answer: a chat can
    /// leave it out (RC-CHAT-PARTS-1.2).
    pub update: bool,
}

/// The agent's reasoning, shown as a disclosure.
#[derive(Clone, Debug, PartialEq)]
pub struct ChatReasoningPart {
    /// Keys the part and the reader's choice.
    pub id: String,
    /// The reasoning.
    pub text: String,
    /// What it is thinking about, while it streams.
    pub title: Option<String>,
    /// Whether it streams.
    pub status: ReasoningStatus,
    /// How long it took.
    pub duration_ms: Option<u64>,
    /// How its text draws.
    pub format: ReasoningFormat,
}

/// How a tool call joins the steps around it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ToolGrouping {
    /// Folds into a group with the reasoning and calls beside it: the default.
    #[default]
    Auto,
    /// Stands alone, its row's label in view.
    Standalone,
}

/// A tool call, with its approval while it waits for the reader.
#[derive(Clone, Debug, PartialEq)]
pub struct ChatToolCallPart {
    /// The call; its `id` keys the part.
    pub call: ToolCallData,
    /// How it groups.
    pub grouping: ToolGrouping,
    /// Whether its details show before the reader chooses; by default while its approval waits.
    pub default_expanded: Option<bool>,
}

/// A plan whose steps advance as the agent works.
#[derive(Clone, Debug, PartialEq)]
pub struct ChatPlanPart {
    /// Keys the part.
    pub id: String,
    /// Its heading.
    pub title: Option<String>,
    /// Its steps.
    pub steps: Vec<ChatPlanStep>,
}

/// The place where the assistant's host condensed the conversation so far, because it had outgrown
/// what the model reads at once (RC-CHAT-PARTS-3.6).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatCompactionPart {
    /// Keys the part.
    pub id: String,
    /// Where it stands.
    pub status: CompactionStatus,
    /// The tokens the conversation took before, when known.
    pub tokens_before: Option<u64>,
    /// The tokens it takes now, when known.
    pub tokens_after: Option<u64>,
}

/// The sources an answer cites; `[n]` markers in the message's text parts link to them.
#[derive(Clone, Debug, PartialEq)]
pub struct ChatSourcesPart {
    /// Keeps the reader's open or closed choice when present.
    pub id: Option<String>,
    /// The sources, numbered on from earlier sources parts.
    pub sources: Vec<ChatSource>,
}

/// Files and images attached to or made by the message.
#[derive(Clone, Debug, PartialEq)]
pub struct ChatFilesPart {
    /// Keys the part; its position when absent.
    pub id: Option<String>,
    /// The files.
    pub attachments: Vec<AttachmentData>,
}

/// A block of code, or terminal output.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatCodePart {
    /// Keys the part; its position when absent.
    pub id: Option<String>,
    /// The code.
    pub code: String,
    /// Its language, which highlights it.
    pub language: Option<String>,
    /// Its title, such as a file name.
    pub title: Option<String>,
    /// Code or terminal.
    pub variant: CodeBlockVariant,
}

/// A change to a text, such as a file, shown as a diff.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatDiffPart {
    /// Keys the part; its position when absent.
    pub id: Option<String>,
    /// Names what changed, such as a file name.
    pub title: Option<String>,
    /// The text before.
    pub old_text: String,
    /// The text after.
    pub new_text: String,
}

/// A part the host draws itself (`renderPart`).
#[derive(Clone)]
pub struct ChatCustomPart {
    /// Keys the part; its position when absent.
    pub id: Option<String>,
    /// What kind of custom part it is, for the host's drawing.
    pub name: String,
    /// The host's data.
    pub data: Option<Arc<dyn Any + Send + Sync>>,
}

impl fmt::Debug for ChatCustomPart {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChatCustomPart")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("data", &self.data.as_ref().map(|_| ".."))
            .finish()
    }
}

/// One part of a message, in the order it was written (RC-CHAT-PARTS-1).
#[derive(Clone, Debug)]
pub enum ChatPart {
    /// Text.
    Text(ChatTextPart),
    /// Reasoning.
    Reasoning(ChatReasoningPart),
    /// A tool call.
    ToolCall(ChatToolCallPart),
    /// Questions for the reader.
    Question(ChatQuestionData),
    /// A plan.
    Plan(ChatPlanPart),
    /// The place where the earlier conversation was condensed to make room.
    Compaction(ChatCompactionPart),
    /// Sources.
    Sources(ChatSourcesPart),
    /// Files.
    Files(ChatFilesPart),
    /// Code.
    Code(ChatCodePart),
    /// A diff.
    Diff(ChatDiffPart),
    /// A part the host draws.
    Custom(ChatCustomPart),
}

impl ChatPart {
    /// Plain or Markdown text.
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text(ChatTextPart {
            text: text.into(),
            ..ChatTextPart::default()
        })
    }

    /// Whether this is an update between the assistant's steps ([`ChatTextPart::update`]).
    #[must_use]
    pub fn is_update(&self) -> bool {
        matches!(self, Self::Text(part) if part.update)
    }

    /// The part's kind, as ui-components' `type`.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Text(_) => "text",
            Self::Reasoning(_) => "reasoning",
            Self::ToolCall(_) => "tool-call",
            Self::Question(_) => "question",
            Self::Plan(_) => "plan",
            Self::Compaction(_) => "compaction",
            Self::Sources(_) => "sources",
            Self::Files(_) => "files",
            Self::Code(_) => "code",
            Self::Diff(_) => "diff",
            Self::Custom(_) => "custom",
        }
    }

    /// The part's id, when it has one.
    #[must_use]
    pub fn id(&self) -> Option<&str> {
        match self {
            Self::Text(part) => part.id.as_deref(),
            Self::Reasoning(part) => Some(&part.id),
            Self::ToolCall(part) => Some(&part.call.id),
            Self::Question(part) => Some(&part.id),
            Self::Plan(part) => Some(&part.id),
            Self::Compaction(part) => Some(&part.id),
            Self::Sources(part) => part.id.as_deref(),
            Self::Files(part) => part.id.as_deref(),
            Self::Code(part) => part.id.as_deref(),
            Self::Diff(part) => part.id.as_deref(),
            Self::Custom(part) => part.id.as_deref(),
        }
    }

    /// The call of a tool call.
    #[must_use]
    pub(crate) fn as_tool_call(&self) -> Option<&ToolCallData> {
        match self {
            Self::ToolCall(part) => Some(&part.call),
            Self::Text(_)
            | Self::Reasoning(_)
            | Self::Question(_)
            | Self::Plan(_)
            | Self::Compaction(_)
            | Self::Sources(_)
            | Self::Files(_)
            | Self::Code(_)
            | Self::Diff(_)
            | Self::Custom(_) => None,
        }
    }

    /// The questions of a question card.
    #[must_use]
    pub(crate) fn as_question(&self) -> Option<&ChatQuestionData> {
        match self {
            Self::Question(part) => Some(part),
            Self::Text(_)
            | Self::Reasoning(_)
            | Self::ToolCall(_)
            | Self::Plan(_)
            | Self::Compaction(_)
            | Self::Sources(_)
            | Self::Files(_)
            | Self::Code(_)
            | Self::Diff(_)
            | Self::Custom(_) => None,
        }
    }

    /// The part's key: its kind and id, or its kind and position (RC-CHAT-PARTS-1.1).
    #[must_use]
    pub fn key(&self, index: usize) -> String {
        match self.id() {
            Some(id) => format!("{}:{id}", self.kind()),
            None => format!("{}@{index}", self.kind()),
        }
    }
}
