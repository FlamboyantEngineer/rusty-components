//! How much of what the model reads the conversation takes, and when it is time to condense it
//! (RC-CHAT-CONTROLLER-6).

use super::ChatController;
use crate::{ChatContextUsage, ChatPart, ChatStreamEvent, CompactionStatus};

/// The share of the model's window at which a conversation should be condensed, by default: what is
/// left has room for a long reply with a round of tool results.
const DEFAULT_SHARE: f32 = 0.8;

/// The room the conversation has left.
#[derive(Debug)]
pub(super) struct Room {
    usage: Option<ChatContextUsage>,
    share: f32,
}

impl Default for Room {
    fn default() -> Self {
        Self {
            usage: None,
            share: DEFAULT_SHARE,
        }
    }
}

impl Room {
    /// Notes what an event says about the room. Whether that is all the event says.
    pub(super) fn follow(&mut self, event: &ChatStreamEvent) -> bool {
        if let ChatStreamEvent::Usage(usage) = event {
            self.usage = Some(*usage);
            return true;
        }
        if let ChatStreamEvent::Compaction(part) = event
            && part.status == CompactionStatus::Complete
        {
            // What the last reply measured is gone; without a new figure none is known.
            self.usage = self.usage.and_then(|usage| {
                part.tokens_after.map(|tokens| ChatContextUsage {
                    tokens,
                    window: usage.window,
                })
            });
        }
        false
    }

    pub(super) fn forget(&mut self) {
        self.usage = None;
    }
}

impl ChatController {
    /// How much of what the model can read the conversation takes, as the last
    /// [`ChatStreamEvent::Usage`] or completed compaction said; none before
    /// (RC-CHAT-CONTROLLER-6.1).
    pub fn context_usage(&self) -> Option<ChatContextUsage> {
        self.context.usage
    }

    /// Puts back the usage of a stored conversation, or forgets it, as when another model with
    /// another window takes over (RC-CHAT-CONTROLLER-6.1).
    pub fn set_context_usage(&mut self, usage: Option<ChatContextUsage>) {
        self.context.usage = usage;
    }

    /// Condenses the conversation once it takes this share of the model's window, from 0 to 1; 0.8
    /// at first (RC-CHAT-CONTROLLER-6.2).
    #[must_use]
    pub fn compacts_at(mut self, share: f32) -> Self {
        self.context.share = share.clamp(0.0, 1.0);
        self
    }

    /// Whether the host should condense the conversation before the next request to the model
    /// (RC-CHAT-CONTROLLER-6.2). Never while it already does, nor while the usage or the model's
    /// window is not known.
    pub fn needs_compaction(&self) -> bool {
        let Some(ChatContextUsage {
            tokens,
            window: Some(window),
        }) = self.context.usage
        else {
            return false;
        };
        #[expect(clippy::cast_precision_loss, reason = "a share of a token count")]
        let full = tokens as f32 / window as f32 >= self.context.share;
        window > 0 && full && !self.is_compacting()
    }

    /// Whether the running reply condenses the conversation now (RC-CHAT-CONTROLLER-6.3).
    pub fn is_compacting(&self) -> bool {
        self.pending
            && self
                .current_reply_index()
                .and_then(|index| self.messages.get(index))
                .is_some_and(|reply| {
                    reply.parts.iter().any(|part| {
                        matches!(part, ChatPart::Compaction(part)
                            if part.status == CompactionStatus::Running)
                    })
                })
    }
}
