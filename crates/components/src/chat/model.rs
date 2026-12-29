//! What a chat is made of besides its messages: participants, presets and the outgoing message
//! (`chat-model.ts`).

use std::borrow::Cow;

use crate::{
    AttachmentData, AttachmentStatus, Avatar, AvatarShape, ChatAuthor, ChatMessageData, ChatPart,
    ChatTextFormat, ComposerMessage, MessageToken, PresenceStatus,
};

/// Who takes part: a person or an assistant (`ChatParticipant.kind`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ParticipantKind {
    /// A person: the default.
    #[default]
    Person,
    /// An assistant, an agent or a bot.
    Assistant,
}

/// One participant of a conversation (`ChatParticipant`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatParticipant {
    /// Identifies the participant; messages name it as their `author_id`.
    pub id: String,
    /// Their display name.
    pub name: String,
    /// A person or an assistant.
    pub kind: ParticipantKind,
    /// Their presence, when known.
    pub status: Option<PresenceStatus>,
}

impl ChatParticipant {
    /// A person `id` named `name`.
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            ..Self::default()
        }
    }

    /// An assistant `id` named `name`.
    pub fn assistant(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            kind: ParticipantKind::Assistant,
            ..Self::new(id, name)
        }
    }

    /// Their presence.
    #[must_use]
    pub fn status(mut self, status: PresenceStatus) -> Self {
        self.status = Some(status);
        self
    }

    /// The author a message of theirs shows.
    pub(crate) fn author(&self) -> ChatAuthor {
        ChatAuthor {
            status: self.status,
            shape: self.shape(),
            ..ChatAuthor::new(self.name.clone())
        }
    }

    /// Their avatar, colored by their name as everywhere else (RC-CHAT-1.13).
    pub(crate) fn avatar(&self) -> Avatar {
        Avatar::new(self.name.clone()).shape(self.shape())
    }

    /// The outline of their avatar: a rounded square for an assistant (`toMessageAuthor`).
    fn shape(&self) -> AvatarShape {
        match self.kind {
            ParticipantKind::Person => AvatarShape::Circle,
            ParticipantKind::Assistant => AvatarShape::Rounded,
        }
    }
}

/// A ready-made kind of chat (`preset`, RC-CHAT-1.6).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ChatPreset {
    /// Every option is the host's: the default.
    #[default]
    None,
    /// Two or more people talk, with or without assistants among them.
    Standard,
    /// The reader talks with an assistant.
    Assistant,
}

/// How long a streaming reply shows its thinking line (`thinkingUntil`, RC-CHAT-3.2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ThinkingUntil {
    /// Until the reply shows any part.
    Content,
    /// Until its text streams in: the default.
    #[default]
    Text,
    /// Until it ends, as a writing indicator while its text streams.
    End,
}

/// What the chat waits for the host to do (`data-action` of the progress line, RC-CHAT-4.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChatProgressAction {
    /// A message is sent.
    Send,
    /// A message sent while a reply runs is queued.
    Queue,
    /// A message steers the running reply.
    Steer,
    /// An edit is saved.
    Save,
    /// A queued message is removed.
    Remove,
}

/// A message the reader sent while a reply ran, waiting for it to end (`ChatQueuedMessage`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatQueuedMessage {
    /// Identifies the queued message.
    pub id: String,
    /// The text, pills as their text.
    pub text: String,
    /// The mentions and commands, by byte ranges of the text.
    pub tokens: Vec<MessageToken>,
    /// The message it replies to.
    pub reply_to: Option<String>,
    /// Its files, uploaded (RC-CHAT-4.8).
    pub attachments: Vec<AttachmentData>,
    /// The reader steered with it while the running reply could not take it, so it waits first in
    /// the queue for the reply to end; its Steer button shows a spinner meanwhile (RC-CHAT-4.14).
    pub steer: bool,
}

impl ChatQueuedMessage {
    /// A queued message `id` of plain `text`.
    pub fn new(id: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            ..Self::default()
        }
    }
}

/// What the reader did to the queue (`ChatQueueOperation`): the host applies it, or takes the
/// whole proposed queue the response carries beside it.
#[derive(Clone, Debug, PartialEq)]
pub enum ChatQueueOperation {
    /// A queued message's text was edited.
    Edit {
        /// The message.
        id: String,
        /// Its new text.
        text: String,
        /// Its new tokens.
        tokens: Vec<MessageToken>,
        /// Its files after the edit (RC-CHAT-4.8).
        attachments: Vec<AttachmentData>,
    },
    /// A queued message was removed.
    Remove {
        /// The message.
        id: String,
    },
    /// The queue was reordered: every id, in the new order.
    Reorder {
        /// The ids.
        ids: Vec<String>,
    },
}

/// The reader's message as the chat sends it (`ChatOutgoingMessage`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatOutgoingMessage {
    /// The text, pills as their text.
    pub text: String,
    /// The mentions and commands, by byte ranges of the text.
    pub tokens: Vec<MessageToken>,
    /// The message it replies to.
    pub reply_to: Option<String>,
    /// The composer's uploaded files, without their upload status; files still uploading or
    /// failed stay in the composer (RC-CHAT-4.8).
    pub attachments: Vec<AttachmentData>,
}

impl ChatOutgoingMessage {
    pub(crate) fn from_composer(message: ComposerMessage, reply_to: Option<String>) -> Self {
        Self {
            text: message.text,
            tokens: message.tokens,
            reply_to,
            attachments: Vec::new(),
        }
    }
}

/// The uploaded files of `files`, without their upload status, as a sent message carries them.
pub(crate) fn complete_files<'f>(
    files: impl IntoIterator<Item = &'f AttachmentData>,
) -> Vec<AttachmentData> {
    files
        .into_iter()
        .filter(|file| file.upload_status() == AttachmentStatus::Complete)
        .map(|file| AttachmentData {
            status: None,
            progress: None,
            error: None,
            ..file.clone()
        })
        .collect()
}

/// The message's parts, without its updates unless the chat shows `updates` (RC-CHAT-1.14).
pub(crate) fn shown_parts(
    message: &ChatMessageData,
    updates: bool,
) -> impl DoubleEndedIterator<Item = &ChatPart> {
    message
        .parts
        .iter()
        .filter(move |part| updates || !part.is_update())
}

/// The blocks [`read_message_text`] joins.
pub(crate) fn message_text_blocks(
    message: &ChatMessageData,
    updates: bool,
) -> impl Iterator<Item = &str> {
    shown_parts(message, updates).filter_map(|part| match part {
        ChatPart::Text(text) => Some(text.text.as_str()),
        ChatPart::Code(code) => Some(code.code.as_str()),
        ChatPart::Reasoning(_)
        | ChatPart::ToolCall(_)
        | ChatPart::Question(_)
        | ChatPart::Plan(_)
        | ChatPart::Compaction(_)
        | ChatPart::Sources(_)
        | ChatPart::Files(_)
        | ChatPart::Diff(_)
        | ChatPart::Custom(_) => None,
    })
}

/// A message's text as the chat shows it: its text parts, then its code, one block each
/// (`readMessageText`).
pub(crate) fn read_message_text(message: &ChatMessageData, updates: bool) -> Cow<'_, str> {
    let mut blocks = message_text_blocks(message, updates);
    let Some(first) = blocks.next() else {
        return Cow::Borrowed("");
    };
    let Some(second) = blocks.next() else {
        return Cow::Borrowed(first);
    };
    let mut text = [first, second].join("\n\n");
    for block in blocks {
        text.push_str("\n\n");
        text.push_str(block);
    }
    Cow::Owned(text)
}

/// The most characters a quote's excerpt keeps.
const EXCERPT_LENGTH: usize = 140;

/// One line of `text`, cut with an ellipsis past 140 characters (`toExcerpt`), between letters.
fn to_excerpt(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= EXCERPT_LENGTH {
        return line;
    }
    let cut = crate::common::whole_prefix(&line, EXCERPT_LENGTH - 1);
    format!("{}\u{2026}", cut.trim_end())
}

/// What a quote of the message says (RC-CHAT-2.3): an excerpt of its words, Markdown without its
/// marks (`format` is that of a part without one) and plain text and code as written, else the
/// names of its files. Its Markdown is read again only when the message changes.
pub(crate) fn message_excerpt(
    ctx: &egui::Context,
    message: &ChatMessageData,
    format: ChatTextFormat,
    updates: bool,
) -> String {
    let said: Vec<_> = shown_parts(message, updates)
        .filter_map(|part| match part {
            ChatPart::Text(text) => Some((text.format.unwrap_or(format), text.text.as_str())),
            ChatPart::Code(code) => Some((ChatTextFormat::Plain, code.code.as_str())),
            ChatPart::Files(_)
            | ChatPart::Reasoning(_)
            | ChatPart::ToolCall(_)
            | ChatPart::Question(_)
            | ChatPart::Plan(_)
            | ChatPart::Compaction(_)
            | ChatPart::Sources(_)
            | ChatPart::Diff(_)
            | ChatPart::Custom(_) => None,
        })
        .collect();
    let id = egui::Id::unique(("chat-excerpt", &message.id));
    let excerpt = crate::common::memory::memo(ctx, id, &said, || excerpt_of(&said));
    if !excerpt.is_empty() {
        return excerpt;
    }
    let files: Vec<_> = message
        .parts
        .iter()
        .filter_map(|part| {
            if let ChatPart::Files(part) = part {
                Some(part.attachments.iter().map(|file| file.name.as_str()))
            } else {
                None
            }
        })
        .flatten()
        .collect();
    to_excerpt(&files.join(", "))
}

/// An excerpt of what a message `said`, each part in its format.
fn excerpt_of(said: &[(ChatTextFormat, &str)]) -> String {
    let words: Vec<_> = said
        .iter()
        .map(|(format, text)| match format {
            ChatTextFormat::Markdown => Cow::Owned(crate::markdown::document_plain_text(
                &crate::parse_markdown(text),
            )),
            ChatTextFormat::Plain => Cow::Borrowed(*text),
        })
        .collect();
    to_excerpt(&words.join(" "))
}

/// Whether the message has written text: a text part holding more than spaces.
pub(crate) fn has_written_text(message: &ChatMessageData, updates: bool) -> bool {
    shown_parts(message, updates)
        .any(|part| matches!(part, ChatPart::Text(text) if !text.text.trim().is_empty()))
}

/// The message's first text part as the composer edits it.
pub(crate) fn editable_text(message: &ChatMessageData) -> Option<ComposerMessage> {
    message.parts.iter().find_map(|part| match part {
        ChatPart::Text(text) => Some(ComposerMessage {
            text: text.text.clone(),
            tokens: text.tokens.clone(),
        }),
        ChatPart::Reasoning(_)
        | ChatPart::ToolCall(_)
        | ChatPart::Question(_)
        | ChatPart::Plan(_)
        | ChatPart::Compaction(_)
        | ChatPart::Sources(_)
        | ChatPart::Files(_)
        | ChatPart::Code(_)
        | ChatPart::Diff(_)
        | ChatPart::Custom(_) => None,
    })
}

/// Every message the reader wrote, oldest first, as the composer recalls it (`listPrompts`):
/// deleted messages are left out, and a message's text parts are joined by a blank line with
/// their pills moved to their place in the joined text (RC-CHAT-4.2).
pub fn chat_prompts(messages: &[ChatMessageData], current_user: &str) -> Vec<ComposerMessage> {
    messages
        .iter()
        .filter(|m| m.author_id.as_deref() == Some(current_user) && !m.deleted)
        .filter_map(read_prompt)
        .collect()
}

/// A message's text parts as one composer message, none when it has no text.
fn read_prompt(message: &ChatMessageData) -> Option<ComposerMessage> {
    let mut prompt = ComposerMessage::default();
    for part in &message.parts {
        let ChatPart::Text(part) = part else { continue };
        if part.text.is_empty() {
            continue;
        }
        if !prompt.text.is_empty() {
            prompt.text.push_str("\n\n");
        }
        let offset = prompt.text.len();
        prompt
            .tokens
            .extend(part.tokens.iter().map(|token| MessageToken {
                range: token.range.start + offset..token.range.end + offset,
                ..token.clone()
            }));
        prompt.text.push_str(&part.text);
    }
    (!prompt.text.is_empty()).then_some(prompt)
}

/// Whether a streaming reply waits for the reader: a call asks for approval or a question card
/// waits for answers (RC-CHAT-1.2).
pub(crate) fn awaits_reader(message: &ChatMessageData) -> bool {
    message.parts.iter().any(crate::is_awaiting_reader)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excerpts_are_one_line_and_cut() {
        assert_eq!(to_excerpt("  two\n lines  "), "two lines");
        let long = "word ".repeat(40);
        let cut = to_excerpt(&long);
        assert!(cut.chars().count() <= 140);
        assert!(cut.ends_with('\u{2026}'));
        // An accent stays with its letter.
        let accented = format!("{}e\u{301}{}", "a".repeat(138), "b".repeat(9));
        assert_eq!(
            to_excerpt(&accented),
            format!("{}\u{2026}", "a".repeat(138))
        );
    }
}
