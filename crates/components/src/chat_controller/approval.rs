//! The approval levels a controller keeps for its chat (RC-CHAT-CONTROLLER-5).

use super::ChatController;
use crate::{ChatApproval, ChatApprovalLevel, chat_approval_picker::current_level};

/// The host's levels and the id of the one the reader chose.
#[derive(Debug, Default)]
pub(super) struct Levels {
    levels: Vec<ChatApprovalLevel>,
    chosen: Option<String>,
}

impl Levels {
    fn current(&self) -> Option<&ChatApprovalLevel> {
        current_level(&self.levels, self.chosen.as_deref())
    }

    pub(super) fn level(&self) -> Option<&str> {
        self.current().map(|level| level.id.as_str())
    }

    /// Whether the level in force approves on its own: an unavailable one never does (5.3).
    pub(super) fn auto_approves(&self) -> bool {
        self.current()
            .is_some_and(|level| level.auto_approves && !level.disabled)
    }
}

impl ChatController {
    /// Offers the reader `levels` of approval in the composer, the first available one in force
    /// until they choose (RC-CHAT-CONTROLLER-5.1). Without levels no menu shows.
    #[must_use]
    pub fn approval_levels(mut self, levels: Vec<ChatApprovalLevel>) -> Self {
        self.set_approval_levels(levels);
        self
    }

    /// Replaces the levels, such as when what one does changes; the choice stays while listed.
    pub fn set_approval_levels(&mut self, levels: Vec<ChatApprovalLevel>) {
        self.approval.levels = levels;
    }

    /// The approval level in force, by id; none without levels.
    pub fn approval_level(&self) -> Option<&str> {
        self.approval.level()
    }

    /// Puts the listed level `id` in force, such as the one stored with the conversation. An
    /// unlisted id changes nothing.
    pub fn set_approval_level(&mut self, id: &str) {
        let listed = self.approval.levels.iter().any(|level| level.id == id);
        if listed && self.approval.chosen.as_deref() != Some(id) {
            // Requests that arrived under the old level are settled by it.
            self.drain();
            self.approval.chosen = Some(id.to_owned());
        }
    }

    /// The approval picker [`ChatController::chat`] gives its chat: hand
    /// [`Chat::approval`](crate::Chat::approval) a changed copy to name or lock it.
    pub fn approval(&self) -> ChatApproval<'_> {
        ChatApproval::new(&self.approval.levels, self.approval.level())
    }
}
