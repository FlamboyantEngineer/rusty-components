//! The conversation model the chat components share: a message as plain data
//! (`chat-conversation.ts`, RC-CHAT-STREAM-1).

use crate::{
    ChatDelivery, ChatPart, ChatReaction, ChatReactionChange, ChatStatus, set_chat_reaction,
};

/// One message of a conversation, as plain data (`ChatMessageData`).
#[derive(Clone, Debug, Default)]
pub struct ChatMessageData {
    /// Identifies the message.
    pub id: String,
    /// The participant who wrote it; none for a system notice.
    pub author_id: Option<String>,
    /// When it was written, as an RFC 3339 date and time.
    pub created_at: String,
    /// Its content, in the order it was written.
    pub parts: Vec<ChatPart>,
    /// Where it stands: complete by default.
    pub status: ChatStatus,
    /// Why the message or its reply failed.
    pub error: Option<String>,
    /// Where a message the reader sent has got to.
    pub delivery: Option<ChatDelivery>,
    /// It was edited.
    pub edited: bool,
    /// The reader sent it into a reply that ran on after it (a steer), as the controller inserts
    /// it when the host takes steers: the transcript keeps the view where it is.
    pub steer: bool,
    /// It was said in a voice session rather than written.
    pub spoken: bool,
    /// It was deleted.
    pub deleted: bool,
    /// The id of the message it replies to.
    pub reply_to: Option<String>,
    /// The reactions, from the reader, other people and assistants.
    pub reactions: Vec<ChatReaction>,
    /// What the assistant is doing while the message streams, such as `Searching recipes…`.
    pub status_text: Option<String>,
}

impl ChatMessageData {
    /// A complete message `id` by `author_id`, written at `created_at`, of `parts`.
    pub fn new(
        id: impl Into<String>,
        author_id: Option<&str>,
        created_at: impl Into<String>,
        parts: Vec<ChatPart>,
    ) -> Self {
        Self {
            id: id.into(),
            author_id: author_id.map(str::to_owned),
            created_at: created_at.into(),
            parts,
            ..Self::default()
        }
    }

    /// An empty reply that streams in (`status: 'streaming'`), as a controller starts one.
    pub fn streaming_reply(
        id: impl Into<String>,
        author_id: &str,
        created_at: impl Into<String>,
    ) -> Self {
        Self {
            status: ChatStatus::Streaming,
            ..Self::new(id, Some(author_id), created_at, Vec::new())
        }
    }
}

/// Adds or takes back a participant's reaction to the message `message_id` in `messages`
/// (`setChatReaction`, RC-CHAT-STREAM-1.2). Returns whether anything changed: nothing does when
/// no message has the id, the participant already reacts that way, or the reaction is a summary.
pub fn set_message_reaction(
    messages: &mut [ChatMessageData],
    message_id: &str,
    change: &ChatReactionChange,
) -> bool {
    let Some(message) = messages.iter_mut().find(|m| m.id == message_id) else {
        return false;
    };
    match set_chat_reaction(&message.reactions, change) {
        Some(reactions) => {
            message.reactions = reactions;
            true
        }
        None => false,
    }
}
