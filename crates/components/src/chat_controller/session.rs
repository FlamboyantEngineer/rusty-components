//! What the conversation's replies used: the models that answered, the model's work time and the
//! tokens it consumed (RC-CHAT-CONTROLLER-9).

use super::ChatController;
use crate::{ChatSessionInfo, ChatStreamEvent};

/// The session's details and whether the chat shows them.
#[derive(Debug, Default)]
pub(super) struct Session {
    pub(super) info: ChatSessionInfo,
    pub(super) shown: bool,
}

impl Session {
    /// Notes what an event says about what the replies used. Whether that is all the event says.
    pub(super) fn follow(&mut self, event: &ChatStreamEvent) -> bool {
        match event {
            ChatStreamEvent::Model { model, provider } => {
                self.info.add_model(model, provider.as_deref());
                true
            }
            ChatStreamEvent::Tokens(tokens) => {
                self.info.tokens = self.info.tokens.plus(*tokens);
                true
            }
            ChatStreamEvent::TextDelta(_)
            | ChatStreamEvent::UpdateDelta { .. }
            | ChatStreamEvent::ReasoningDelta { .. }
            | ChatStreamEvent::ReasoningEnd { .. }
            | ChatStreamEvent::ToolCall(_)
            | ChatStreamEvent::ToolResult { .. }
            | ChatStreamEvent::ApprovalRequest { .. }
            | ChatStreamEvent::Question { .. }
            | ChatStreamEvent::Plan { .. }
            | ChatStreamEvent::PlanStep { .. }
            | ChatStreamEvent::Compaction(_)
            | ChatStreamEvent::Usage(_)
            | ChatStreamEvent::Source(_)
            | ChatStreamEvent::File(_)
            | ChatStreamEvent::Code(_)
            | ChatStreamEvent::Diff(_)
            | ChatStreamEvent::Custom(_)
            | ChatStreamEvent::Reaction { .. }
            | ChatStreamEvent::Status(_)
            | ChatStreamEvent::Finish
            | ChatStreamEvent::Error(_) => false,
        }
    }
}

impl ChatController {
    /// What the replies used since the conversation started or was put back: the models that
    /// answered, the model's work time and the tokens it consumed, as `Model` and `Tokens` events
    /// said (RC-CHAT-CONTROLLER-9.1, 9.2).
    pub fn session_info(&self) -> &ChatSessionInfo {
        &self.session.info
    }

    /// Puts back the details of a stored conversation, or starts them over with `None`; the work
    /// under way is counted on from now (RC-CHAT-CONTROLLER-9.3).
    pub fn set_session_info(&mut self, info: Option<ChatSessionInfo>) {
        let working = self.session.info.working_since.is_some();
        self.session.info = info.unwrap_or_default();
        self.session.info.working_since = working.then(|| self.now_ms());
    }

    /// Offers the session's details in the composer, behind a Session info item of its "+" menu
    /// (RC-CHAT-CONTROLLER-9.4, RC-CHAT-4.17); off at first.
    #[must_use]
    pub fn show_session_info(mut self, shown: bool) -> Self {
        self.set_shows_session_info(shown);
        self
    }

    /// Shows or hides the Session info item at any time (RC-CHAT-CONTROLLER-9.4).
    pub fn set_shows_session_info(&mut self, shown: bool) {
        self.session.shown = shown;
    }

    /// The model starts to work now, unless it already does.
    pub(super) fn start_work(&mut self) {
        let now = self.now_ms();
        self.session.info.start_work(now);
    }

    /// The model stops working now, as when its reply ends or waits for the reader.
    pub(super) fn stop_work(&mut self) {
        let now = self.now_ms();
        self.session.info.stop_work(now);
    }
}
