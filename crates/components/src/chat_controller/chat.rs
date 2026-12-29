//! The controller in a [`Chat`]: everything a chat needs from it, and what the reader did there
//! applied back (`props`, RC-CHAT-CONTROLLER-3.4).

use super::{ChatController, ChatFile, ChatSendOptions};
use crate::{Chat, ChatParticipant, ChatQueueOperation, ChatQueuedMessage, ChatResponse};

/// The composer is the gate for blank messages: what it sends is meant to be sent.
const COMPOSER_SEND: ChatSendOptions = ChatSendOptions { allows_empty: true };

impl ChatController {
    /// A chat of the controller's conversation among `participants`, set up with everything it
    /// needs from the controller (`props`): the messages and session, the composer with the
    /// pending reply, queue, steering, Send now, recall history and files, Retry on the failed
    /// reply, approvals and question cards. Set the rest on the chat, then hand its response to
    /// [`ChatController::apply`].
    pub fn chat<'a>(
        &'a self,
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        participants: &'a [ChatParticipant],
    ) -> Chat<'a> {
        Chat::new(id_salt, &self.messages, participants, &self.current_user)
            .session(&self.conversation)
            .updates(self.shows_updates)
            .now(self.now().as_millisecond() as f64 / 1000.0)
            .composer(true)
            .pending(self.pending)
            .queue(&self.queue)
            .queue_changes(true)
            .queue_steers(true)
            .sends_now(true)
            .history(&self.history)
            .retries(true)
            .can_retry(|message| self.can_retry(message))
            .approvals(true, true, true)
            .questions(true, true)
            .approval(self.approval())
            .accepts_files(self.upload_fn.is_some())
            .attachments(&self.attachments)
    }

    /// The reader's changed queue as it stands now: a message that left the queue since the chat
    /// drew it stays out, and one that joined it stays in (RC-CHAT-CONTROLLER-1.5).
    fn current_queue(
        &self,
        changed: &[ChatQueuedMessage],
        operation: &ChatQueueOperation,
    ) -> Vec<ChatQueuedMessage> {
        let removed = match operation {
            ChatQueueOperation::Remove { id } => Some(id),
            ChatQueueOperation::Edit { .. } | ChatQueueOperation::Reorder { .. } => None,
        };
        let held = |id: &String, queue: &[ChatQueuedMessage]| queue.iter().any(|m| &m.id == id);
        let kept = changed.iter().filter(|m| held(&m.id, &self.queue));
        let joined = self
            .queue
            .iter()
            .filter(|m| Some(&m.id) != removed && !held(&m.id, changed));
        kept.chain(joined).cloned().collect()
    }

    /// Applies what the reader did in a chat set up by [`ChatController::chat`]: sends, Send
    /// now, Stop, Retry, Steer, queue changes and edits, approvals, the approval level, question cards, and files
    /// dropped, pasted, removed or retried. What the controller does not own stays with the host: edits
    /// and deletions of messages, the reader's reactions (apply them with
    /// [`ChatController::update_messages`]), copies, ratings, the "+" menu and the file
    /// chooser that `attach` asks for (hand its files to [`ChatController::attach`]).
    pub fn apply(&mut self, response: &ChatResponse) {
        if let Some(id) = &response.queued_edit_changed {
            self.set_editing_queued(id.clone());
        }
        if let Some((queue, operation)) = &response.queue_change {
            let queue = self.current_queue(queue, operation);
            self.set_queue(queue, Some(operation));
        }
        if let Some(message) = &response.sent {
            self.send(message.clone(), COMPOSER_SEND);
        }
        if let Some(message) = &response.sent_now {
            self.send_now(message.clone(), COMPOSER_SEND);
        }
        if let Some(id) = &response.steered {
            self.steer(id);
        }
        if response.stopped {
            self.stop();
        }
        if let Some(id) = &response.retried {
            self.retry_message(Some(id));
        }
        if let Some(target) = &response.approved {
            self.approve(target);
        }
        if let Some(target) = &response.always_allowed {
            self.always_allow(target);
        }
        if let Some((target, denial)) = &response.denied {
            self.deny(target, denial.reason.clone());
        }
        if let Some(level) = &response.approval_level_changed {
            self.set_approval_level(level);
        }
        if let Some((target, answers)) = &response.answered {
            self.answer_question(target, answers.clone());
        }
        if let Some(target) = &response.dismissed_question {
            self.dismiss_question(target);
        }
        if !response.dropped.is_empty() || !response.pasted_files.is_empty() {
            let files = response
                .dropped
                .iter()
                .cloned()
                .map(ChatFile::from_dropped)
                .chain(response.pasted_files.iter().cloned())
                .collect();
            self.attach(files);
        }
        if let Some(id) = &response.attachment_removed {
            self.remove_attachment(id);
        }
        if let Some(id) = &response.attachment_retried {
            self.retry_attachment(id);
        }
    }
}
