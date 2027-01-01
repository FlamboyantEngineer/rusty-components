//! The controller in a [`Chat`]: everything a chat needs from it, and what the reader did there
//! applied back (`props`, RC-CHAT-CONTROLLER-3.4).

use super::uploads::pasted_pictures;
use super::{ChatController, ChatFile, ChatSendOptions};
use crate::{Chat, ChatParticipant, ChatQueueOperation, ChatResponse};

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
            .session_info(self.session.shown.then_some(&self.session.info))
            .accepts_files(self.upload_fn.is_some())
            .attachments(&self.attachments)
            .voice(self.voice_view())
    }

    /// Apply only the operation to the current rows. Other rows may have changed or
    /// left the queue since the chat drew them (RC-CHAT-CONTROLLER-1.5).
    fn apply_queue_operation(&mut self, operation: &ChatQueueOperation) {
        match operation {
            ChatQueueOperation::Remove { id } => {
                if let Some(index) = self.queue.iter().position(|row| row.id == *id) {
                    let removed = self.queue.remove(index);
                    self.released.extend(pasted_pictures(&removed.attachments));
                }
            }
            ChatQueueOperation::Edit {
                id,
                text,
                tokens,
                attachments,
            } => {
                if let Some(row) = self.queue.iter_mut().find(|row| row.id == *id) {
                    self.released.extend(pasted_pictures(&row.attachments));
                    row.text.clone_from(text);
                    row.tokens.clone_from(tokens);
                    row.attachments.clone_from(attachments);
                    self.take_edited_files(attachments);
                }
            }
            ChatQueueOperation::Reorder { ids } => {
                // A drag moves one row. Walk the matching prefix in place and leave
                // rows that arrived after the drag in their original order at the end.
                let mut next = 0;
                for id in ids {
                    let Some(rows) = self.queue.get_mut(next..) else {
                        break;
                    };
                    let Some(offset) = rows.iter().position(|row| row.id == *id) else {
                        continue;
                    };
                    if let Some(moved) = rows.get_mut(..=offset) {
                        moved.rotate_right(1);
                    }
                    next += 1;
                }
            }
        }
    }

    /// Applies what the reader did in a chat set up by [`ChatController::chat`]: sends, Send
    /// now, Stop, Retry, Steer, queue changes and edits, approvals, the approval level, question cards, voice
    /// controls, and files dropped, pasted, removed or retried. What the controller does not own stays with the host: edits
    /// and deletions of messages, the reader's reactions (apply them with
    /// [`ChatController::update_messages`]), copies, ratings, the "+" menu and the file
    /// chooser that `attach` asks for (hand its files to [`ChatController::attach`]).
    pub fn apply(&mut self, response: &ChatResponse) {
        // A frame can both change a held row and end the edit. Do both before sending.
        if let Some((_, operation)) = &response.queue_change {
            self.apply_queue_operation(operation);
        }
        if let Some(id) = &response.queued_edit_changed {
            self.set_editing_queued(id.clone());
        } else if response.queue_change.is_some() {
            self.resume_edited_queue();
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
        if let Some(request) = &response.voice {
            self.apply_voice(request);
        }
    }
}
