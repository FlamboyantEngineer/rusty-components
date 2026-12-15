//! What a chat list shows: its conversations and their parts.

use crate::{Avatar, Glyph, PresenceStatus};

/// One person in a conversation (`ChatListParticipant`).
#[derive(Clone, Debug)]
#[must_use]
pub struct ChatListParticipant {
    /// Stable id.
    pub id: String,
    /// Their picture or initials.
    pub avatar: Avatar,
    /// Their presence, drawn on the avatar of a one-to-one conversation.
    pub presence: Option<PresenceStatus>,
    /// The presence in words, read after the title; the status's own words by default.
    pub presence_label: Option<String>,
}

impl ChatListParticipant {
    /// The person `id` called `name`.
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            avatar: Avatar::new(name),
            presence: None,
            presence_label: None,
        }
    }

    /// Their presence.
    pub fn presence(mut self, presence: PresenceStatus) -> Self {
        self.presence = Some(presence);
        self
    }

    /// Their presence in words, in place of the status's own.
    pub fn presence_label(mut self, label: impl Into<String>) -> Self {
        self.presence_label = Some(label.into());
        self
    }

    /// Their avatar, such as one with a picture.
    pub fn avatar(mut self, avatar: Avatar) -> Self {
        self.avatar = avatar;
        self
    }
}

/// A host's mark on a conversation: its glyph and what it means in words
/// (`ChatConversationStatus`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatConversationStatus {
    /// The glyph drawn after the title.
    pub glyph: Glyph,
    /// What the mark means, read in the row's name.
    pub label: String,
}

/// One conversation in a [`ChatList`](crate::ChatList) (`ChatConversation`).
#[derive(Clone, Debug, Default)]
#[must_use]
pub struct ChatConversation {
    /// Stable id, reported on selection.
    pub id: String,
    /// The conversation's name: the other person's, or the group's.
    pub title: String,
    /// The last message, shown on one line.
    pub last_message: Option<String>,
    /// When the last message arrived: an ISO 8601 date and time, read relative to now.
    pub time: Option<String>,
    /// How many messages the reader has not read; a count shows above zero.
    pub unread_count: u32,
    /// Who takes part: one shows their avatar and presence, several stack their avatars.
    pub participants: Vec<ChatListParticipant>,
    /// A picture or initials for the conversation itself; wins over the participants.
    pub avatar: Option<Avatar>,
    /// A glyph at the row's start, for a conversation without an avatar or participants.
    pub glyph: Option<Glyph>,
    /// The reader turned the conversation's notifications off.
    pub muted: bool,
    /// A mark the host gives the conversation, drawn after the title and read in its name.
    pub status: Option<ChatConversationStatus>,
    /// What a participant is doing right now, such as "Typing": dots after the title.
    pub activity: Option<String>,
}

impl ChatConversation {
    /// The conversation `id` titled `title`.
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            ..Self::default()
        }
    }

    /// Its last message.
    pub fn last_message(mut self, text: impl Into<String>) -> Self {
        self.last_message = Some(text.into());
        self
    }

    /// When its last message arrived (ISO 8601).
    pub fn time(mut self, time: impl Into<String>) -> Self {
        self.time = Some(time.into());
        self
    }

    /// How many messages the reader has not read.
    pub fn unread(mut self, count: u32) -> Self {
        self.unread_count = count;
        self
    }

    /// Who takes part.
    pub fn participants(mut self, people: impl IntoIterator<Item = ChatListParticipant>) -> Self {
        self.participants = people.into_iter().collect();
        self
    }

    /// Its own avatar.
    pub fn avatar(mut self, avatar: Avatar) -> Self {
        self.avatar = Some(avatar);
        self
    }

    /// A glyph at its start.
    pub fn glyph(mut self, glyph: Glyph) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// Whether its notifications are off.
    pub fn muted(mut self, muted: bool) -> Self {
        self.muted = muted;
        self
    }

    /// The host's mark: `glyph`, read as `label`.
    pub fn status(mut self, glyph: Glyph, label: impl Into<String>) -> Self {
        self.status = Some(ChatConversationStatus {
            glyph,
            label: label.into(),
        });
        self
    }

    /// What a participant is doing right now.
    pub fn activity(mut self, activity: impl Into<String>) -> Self {
        self.activity = Some(activity.into());
        self
    }

    /// The one participant whose presence the row shows and reads: none for a conversation with
    /// its own avatar or several participants.
    pub(crate) fn only_participant(&self) -> Option<&ChatListParticipant> {
        match self.participants.as_slice() {
            [only] if self.avatar.is_none() => Some(only),
            _ => None,
        }
    }
}

/// The shape of the placeholder rows while conversations load (`ChatListLoadingRows`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChatListLoadingRows {
    /// A title line.
    #[default]
    Titles,
    /// A glyph and a title line.
    Icons,
    /// An avatar, a title and a last message.
    Avatars,
}
