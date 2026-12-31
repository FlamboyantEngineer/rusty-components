//! What the reader has seen of a conversation and what arrived since, new messages and new tool
//! calls apart, for a tab's badge or a notification, as ui-components' `chat-seen` and
//! `useChatSeen` (RC-CHAT-46).

use std::{cmp::Ordering, collections::HashSet};

use crate::{ChatMessageData, ChatPart, chat_transcript::chat_timestamp};

/// How far the reader has seen a conversation: every message up to `message_id`, and of that one
/// whether its content had arrived and how many of its tool calls (RC-CHAT-46.1). Plain data, so a
/// host can store it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ChatSeen {
    /// The last message seen.
    pub message_id: String,
    /// When it was written, to place the position once the message is gone.
    pub created_at: String,
    /// Whether its content (anything besides tool calls and reasoning) had arrived.
    pub has_content: bool,
    /// How many of its tool calls had arrived.
    pub tool_calls: usize,
}

/// What the reader has not seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChatUnseenKind {
    /// A new message.
    Message,
    /// A new tool call in a message.
    ToolCall,
}

/// One thing the reader has not seen.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ChatUnseenItem {
    /// What it is.
    pub kind: ChatUnseenKind,
    /// The message it is, or holds it.
    pub message_id: String,
    /// The tool call's id, for a [`ChatUnseenKind::ToolCall`].
    pub tool_call_id: Option<String>,
    /// Who wrote the message.
    pub author_id: String,
}

/// How many unseen messages and tool calls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ChatUnseenCount {
    /// New messages.
    pub messages: usize,
    /// New tool calls.
    pub tool_calls: usize,
}

/// Whether a part is content the reader reads as the message, rather than its activity.
fn is_content(part: &ChatPart) -> bool {
    match part {
        ChatPart::Text(text) => !text.text.trim().is_empty(),
        ChatPart::ToolCall(_) | ChatPart::Reasoning(_) | ChatPart::Compaction(_) => false,
        ChatPart::Question(_)
        | ChatPart::Plan(_)
        | ChatPart::Sources(_)
        | ChatPart::Files(_)
        | ChatPart::Code(_)
        | ChatPart::Diff(_)
        | ChatPart::Custom(_) => true,
    }
}

/// A message's tool call ids, in order.
fn tool_call_ids(message: &ChatMessageData) -> impl Iterator<Item = &str> {
    message.parts.iter().filter_map(|part| match part {
        ChatPart::ToolCall(call) => Some(call.call.id.as_str()),
        ChatPart::Text(_)
        | ChatPart::Reasoning(_)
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

/// When the seen message is gone, parse its timestamp once for the entire history.
/// Different offsets or fractions can put RFC 3339 strings out of chronological order.
fn compare_to_seen(seen: &ChatSeen) -> impl Fn(&str) -> Ordering {
    let instant = chat_timestamp(&seen.created_at, &jiff::tz::TimeZone::UTC);
    move |created_at| match instant.zip(chat_timestamp(created_at, &jiff::tz::TimeZone::UTC)) {
        Some((then, now)) => now.cmp(&then),
        None => created_at.cmp(&seen.created_at),
    }
}

/// Visit unseen content and calls in transcript order. Counting badges needs only
/// their kinds, so keep IDs borrowed until a caller actually needs an owned item.
fn visit_unseen(
    messages: &[ChatMessageData],
    seen: Option<&ChatSeen>,
    current_user: &str,
    visit: &mut dyn FnMut(&str, &str, Option<&str>),
) {
    let index = seen.and_then(|s| messages.iter().rposition(|m| m.id == s.message_id));
    let after = seen.filter(|_| index.is_none()).map(compare_to_seen);
    for (at, message) in messages.iter().enumerate().skip(index.unwrap_or(0)) {
        let Some(author) = message.author_id.as_deref() else {
            continue;
        };
        if author == current_user
            || message.deleted
            || after
                .as_ref()
                .is_some_and(|compare| compare(&message.created_at).is_le())
        {
            continue;
        }
        let partial = seen.filter(|_| index == Some(at));
        if partial.is_none_or(|s| !s.has_content) && message.parts.iter().any(is_content) {
            visit(&message.id, author, None);
        }
        for id in tool_call_ids(message).skip(partial.map_or(0, |s| s.tool_calls)) {
            visit(&message.id, author, Some(id));
        }
    }
}

/// Everything in `messages` (oldest first) the reader has not seen past `seen`, oldest first;
/// with no `seen`, everything. When the seen message is gone, what was written after it is
/// unseen (RC-CHAT-46.2).
pub fn list_unseen_chat_items(
    messages: &[ChatMessageData],
    seen: Option<&ChatSeen>,
    current_user: &str,
) -> Vec<ChatUnseenItem> {
    let mut items = Vec::new();
    visit_unseen(
        messages,
        seen,
        current_user,
        &mut |message, author, call| {
            items.push(ChatUnseenItem {
                kind: if call.is_some() {
                    ChatUnseenKind::ToolCall
                } else {
                    ChatUnseenKind::Message
                },
                message_id: message.to_owned(),
                tool_call_id: call.map(str::to_owned),
                author_id: author.to_owned(),
            });
        },
    );
    items
}

/// How many of `items` are messages and how many tool calls.
pub fn count_chat_items(items: &[ChatUnseenItem]) -> ChatUnseenCount {
    let messages = items
        .iter()
        .filter(|item| item.kind == ChatUnseenKind::Message)
        .count();
    ChatUnseenCount {
        messages,
        tool_calls: items.len() - messages,
    }
}

/// How many messages and tool calls the reader has not seen.
pub fn count_unseen_chat_items(
    messages: &[ChatMessageData],
    seen: Option<&ChatSeen>,
    current_user: &str,
) -> ChatUnseenCount {
    let mut count = ChatUnseenCount::default();
    visit_unseen(messages, seen, current_user, &mut |_, _, call| {
        if call.is_some() {
            count.tool_calls += 1;
        } else {
            count.messages += 1;
        }
    });
    count
}

/// The position once the reader has seen the message `through` with everything it holds now and
/// every message before it. It never moves back: a `seen` further on, or the same message with more
/// seen, stays; an id that is not among the messages leaves `seen` (RC-CHAT-46.1).
pub fn mark_chat_seen(
    messages: &[ChatMessageData],
    through: &str,
    seen: Option<&ChatSeen>,
) -> Option<ChatSeen> {
    let Some(index) = messages.iter().rposition(|m| m.id == through) else {
        return seen.cloned();
    };
    let message = messages.get(index)?;
    let next = ChatSeen {
        message_id: message.id.clone(),
        created_at: message.created_at.clone(),
        has_content: message.parts.iter().any(is_content),
        tool_calls: tool_call_ids(message).count(),
    };
    let Some(seen) = seen else {
        return Some(next);
    };
    match messages.iter().rposition(|m| m.id == seen.message_id) {
        None => {
            let compare = compare_to_seen(seen);
            if compare(&next.created_at).is_lt() {
                Some(seen.clone())
            } else {
                Some(next)
            }
        }
        Some(at) if at < index => Some(next),
        Some(at) if at > index => Some(seen.clone()),
        Some(_) => Some(ChatSeen {
            has_content: next.has_content || seen.has_content,
            tool_calls: next.tool_calls.max(seen.tool_calls),
            ..next
        }),
    }
}

/// The position after every message there is: everything seen.
pub fn mark_all_chat_seen(
    messages: &[ChatMessageData],
    seen: Option<&ChatSeen>,
) -> Option<ChatSeen> {
    match messages.last() {
        Some(last) => mark_chat_seen(messages, &last.id, seen),
        None => seen.cloned(),
    }
}

/// Keeps what the reader has seen of one conversation for its host, wherever its [`crate::Chat`]
/// shows, as ui-components' `useChatSeen` (RC-CHAT-46.4). Each frame, pass the chat
/// [`Self::seen`] and hand its [`crate::ChatResponse::seen`] to [`Self::apply`]. Call
/// [`Self::update`] once per frame, even if the chat was hidden. Skip discarded layout passes
/// ([`egui::Context::will_discard`]) so a visible arrival cannot trigger a notification
/// before its frame finishes.
/// [`Self::count`] gives a tab's count.
#[derive(Clone, Debug, Default)]
pub struct ChatSeenTracker {
    seen: Option<ChatSeen>,
    /// Whether a position was set or taken from the first history.
    started: bool,
    /// Items already reported, or unseen when the tracker started.
    known: Option<HashSet<ChatUnseenItem>>,
    /// Items unseen at the last update, reported once they stay unseen through the next.
    pending: HashSet<ChatUnseenItem>,
}

impl ChatSeenTracker {
    /// A tracker for which the first messages it gets (the history) count as seen.
    pub fn new() -> Self {
        Self::default()
    }

    /// A tracker starting from a stored position, or from nothing seen with `None`.
    pub fn starting_at(seen: Option<ChatSeen>) -> Self {
        Self {
            seen,
            started: true,
            ..Self::default()
        }
    }

    /// The position, to pass to the chat and to store.
    pub fn seen(&self) -> Option<&ChatSeen> {
        self.seen.as_ref()
    }

    /// Takes the position the chat reported; returns whether it moved.
    pub fn apply(&mut self, seen: Option<ChatSeen>) -> bool {
        match seen {
            Some(next) if self.seen.as_ref() != Some(&next) => {
                self.seen = Some(next);
                self.started = true;
                true
            }
            Some(_) | None => false,
        }
    }

    /// Counts everything there is as seen, as a "Mark as read" command does.
    pub fn mark_all_seen(&mut self, messages: &[ChatMessageData]) {
        self.apply(mark_all_chat_seen(messages, self.seen.as_ref()));
    }

    /// What the reader has not seen, oldest first; filter it by kind.
    pub fn unseen(&self, messages: &[ChatMessageData], current_user: &str) -> Vec<ChatUnseenItem> {
        list_unseen_chat_items(messages, self.seen.as_ref(), current_user)
    }

    /// How many unseen messages and tool calls, for a badge.
    pub fn count(&self, messages: &[ChatMessageData], current_user: &str) -> ChatUnseenCount {
        count_unseen_chat_items(messages, self.seen.as_ref(), current_user)
    }

    /// Brings the tracker up to date with `messages` and returns what has just arrived unseen,
    /// oldest first, each item once. An item is reported at the second update that finds it
    /// unseen, so a message the shown chat sees on its first frame is never reported, and what was
    /// unseen when the tracker started is not reported.
    pub fn update(
        &mut self,
        messages: &[ChatMessageData],
        current_user: &str,
    ) -> Vec<ChatUnseenItem> {
        if !self.started && !messages.is_empty() {
            self.seen = mark_all_chat_seen(messages, None);
            self.started = true;
        }
        let unseen = self.unseen(messages, current_user);
        let Some(known) = self.known.as_mut() else {
            self.known = Some(unseen.into_iter().collect());
            return Vec::new();
        };
        // Use the current order, even if the host re-sorted messages between frames.
        let previous = std::mem::take(&mut self.pending);
        let mut fresh = Vec::new();
        for item in unseen {
            if known.contains(&item) {
                continue;
            }
            if previous.contains(&item) {
                known.insert(item.clone());
                fresh.push(item);
            } else {
                self.pending.insert(item);
            }
        }
        fresh
    }
}
