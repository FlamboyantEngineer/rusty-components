//! What the reader and the host do to the conversation: send, queue, steer, stop, retry,
//! respond, edit and replace it (`chat-engine.ts`, `chat-responses.ts`).

use super::reply::{self, is_awaiting_reader, to_dismissal};
use super::uploads::pasted_pictures;
use super::{ChatController, ChatControllerReaction, ChatReaderResponse, ChatSendOptions};
use crate::chat::to_uploaded;
use crate::{
    ApprovalDecision, AttachmentStatus, ChatMessageData, ChatOutgoingMessage, ChatPart,
    ChatQuestionAnswer, ChatQuestionStatus, ChatQueueOperation, ChatQueuedMessage,
    ChatReactionChange, ChatReplyOutcome, ChatRequestTarget, ChatStatus, ChatStreamContext,
    cancel_unfinished_calls, end_chat_reply, set_message_reaction,
};

impl ChatController {
    /// The reply the controller answers for: the one it streams or last streamed into, wherever
    /// the host's updates put it, or, before it streamed any, the conversation's last message.
    pub(super) fn current_reply(&self) -> Option<&ChatMessageData> {
        match &self.reply_id {
            Some(id) => self.message(id),
            // Speech answers nothing: a restored reply stays the last one under it.
            None => self.messages.iter().rev().find(|message| !message.spoken),
        }
    }

    /// Denies the approvals and dismisses the questions the reply `id` waits for, without
    /// continuing it; a reply that is not running then never continues, so its unfinished
    /// calls are cancelled.
    fn dismiss_reply(&mut self, id: &str) {
        self.continuations.remove(id);
        let Some(message) = self.message(id) else {
            return;
        };
        let waiting: Vec<(String, ChatReaderResponse)> = message
            .parts
            .iter()
            .filter(|part| is_awaiting_reader(part))
            .filter_map(|part| Some((part.id()?.to_owned(), to_dismissal(part))))
            .collect();
        for (part_id, response) in waiting {
            let target = ChatRequestTarget {
                message_id: id.to_owned(),
                part_id,
            };
            self.respond(&target, response, false);
        }
        if self.run.as_ref().is_none_or(|run| !run.holds(id)) {
            self.call_starts.remove(id);
            if let Some(message) = self.message_mut(id) {
                cancel_unfinished_calls(message);
            }
        }
    }

    /// A ready continuation can have run while an earlier question still holds the queue.
    fn dismiss_waiting(&mut self) {
        // What the running reply asked before a steer holds it as much as what it asks now.
        let earlier = self.run.as_ref().map(|run| run.earlier.clone());
        for id in earlier.unwrap_or_default() {
            self.dismiss_reply(&id);
        }
        if let Some(message) = self.current_reply() {
            let id = message.id.clone();
            self.dismiss_reply(&id);
        }
        for id in self.continuations.keys() {
            let waits = self
                .message(&id)
                .is_some_and(|message| message.parts.iter().any(is_awaiting_reader));
            if waits {
                self.dismiss_reply(&id);
            }
        }
    }

    /// The reader's message with the uploaded files, which leave the composer, and then the
    /// message's own (RC-CHAT-CONTROLLER-3.2); nothing when it is blank, unless `allows_empty`.
    fn take_outgoing(
        &mut self,
        message: ChatOutgoingMessage,
        options: ChatSendOptions,
    ) -> Option<ChatQueuedMessage> {
        // The message's own files go too, each once: the chat names the controller's uploads.
        let mut attachments = self.take_uploaded_files();
        for file in message.attachments {
            if file.upload_status() == AttachmentStatus::Complete
                && !attachments.iter().any(|sent| sent.id == file.id)
            {
                attachments.push(to_uploaded(file));
            }
        }
        if !options.allows_empty && message.text.trim().is_empty() && attachments.is_empty() {
            return None;
        }
        Some(ChatQueuedMessage {
            id: self.new_id(),
            text: message.text,
            tokens: message.tokens,
            reply_to: message.reply_to,
            attachments,
            steer: false,
        })
    }

    /// Sends the reader's message, or queues it while a reply runs, quoting the message it
    /// replies to (RC-CHAT-CONTROLLER-1.1, RC-CHAT-CONTROLLER-1.5). A blank message without
    /// files is dropped unless `options.allows_empty`. A voice session that takes text can take it
    /// instead (RC-CHAT-CONTROLLER-8.5).
    pub fn send(&mut self, message: ChatOutgoingMessage, options: ChatSendOptions) {
        // What was said before stands before it, and a session that is over takes no text.
        self.drain_voice();
        self.drain();
        let Some(outgoing) = self.take_outgoing(message, options) else {
            return;
        };
        if self.voice_takes(&outgoing) {
            self.send_voice_text(outgoing);
            return;
        }
        self.dismiss_waiting();
        if self.run.is_none() && self.queue.is_empty() && self.voice.waiting.is_empty() {
            self.start_turn(outgoing);
            return;
        }
        self.queue.push(outgoing);
        if self.run.is_none() {
            self.send_next_queued();
        }
    }

    /// A steer goes into the running reply now rather than waiting in the queue.
    pub(super) fn delivers_steers(&self) -> bool {
        self.run
            .as_ref()
            .is_some_and(|run| run.shared.takes_steers())
    }

    /// Puts a steer the running reply cannot take first in the queue, marked as waiting to steer
    /// (RC-CHAT-CONTROLLER-1.9).
    fn wait_to_steer(&mut self, outgoing: ChatQueuedMessage) {
        self.queue.insert(
            0,
            ChatQueuedMessage {
                steer: true,
                ..outgoing
            },
        );
    }

    /// Sends the reader's message at once without stopping anything (RC-CHAT-CONTROLLER-1.9):
    /// into the running reply when its host takes steers, else first in the queue, which goes
    /// out as soon as the reply ends; with no reply running, it goes out now.
    fn steer_with(&mut self, outgoing: ChatQueuedMessage) {
        match &self.run {
            Some(_) if self.delivers_steers() => self.insert_steer(outgoing),
            Some(_) => self.wait_to_steer(outgoing),
            None => {
                self.dismiss_waiting();
                if self.run.is_none() {
                    self.start_turn(outgoing);
                }
            }
        }
    }

    /// Sends the reader's message at once, ahead of the queue, as a steer: the running reply goes
    /// on (`sendNow`, RC-CHAT-CONTROLLER-1.5, RC-CHAT-CONTROLLER-1.9).
    pub fn send_now(&mut self, message: ChatOutgoingMessage, options: ChatSendOptions) {
        let Ok(()) = self.try_send_now(message, options, |_| Ok::<_, std::convert::Infallible>(()));
    }

    /// Like [`Self::send_now`], with a chance to prepare the exact message (including completed
    /// uploads) before it goes into a running reply whose host takes steers.
    /// An idle send, a steer that waits in the queue or a blank message that would be dropped
    /// needs no preparation (RC-CHAT-CONTROLLER-1.10).
    ///
    /// # Errors
    /// Returns the error from `prepare` and keeps the message first in the queue, where a steer
    /// the reply cannot take waits.
    pub fn try_send_now<E>(
        &mut self,
        message: ChatOutgoingMessage,
        options: ChatSendOptions,
        prepare: impl FnOnce(&ChatQueuedMessage) -> Result<(), E>,
    ) -> Result<(), E> {
        self.drain_voice();
        self.drain();
        if let Some(outgoing) = self.take_outgoing(message, options) {
            if self.delivers_steers()
                && let Err(error) = prepare(&outgoing)
            {
                self.wait_to_steer(outgoing);
                return Err(error);
            }
            self.steer_with(outgoing);
        }
        Ok(())
    }

    /// Takes the queued message `id` out of the queue and steers with it as
    /// [`ChatController::send_now`] does; the message the reader edits does not steer
    /// (RC-CHAT-CONTROLLER-1.5).
    pub fn steer(&mut self, id: &str) {
        let Ok(()) = self.try_steer(id, |_| Ok::<_, std::convert::Infallible>(()));
    }

    /// Like [`Self::steer`], preparing the selected message before it goes into a running reply
    /// whose host takes steers. Missing or edited rows are left alone (RC-CHAT-CONTROLLER-1.10).
    ///
    /// # Errors
    /// Returns the error from `prepare` and keeps the message in place with its files.
    pub fn try_steer<E>(
        &mut self,
        id: &str,
        prepare: impl FnOnce(&ChatQueuedMessage) -> Result<(), E>,
    ) -> Result<(), E> {
        self.drain();
        if self.editing_queued.as_deref() == Some(id) {
            return Ok(());
        }
        let Some((at, row)) = self.queue.iter().enumerate().find(|(_, row)| row.id == id) else {
            return Ok(());
        };
        if self.delivers_steers() {
            prepare(row)?;
        }
        let outgoing = self.queue.remove(at);
        self.steer_with(outgoing);
        Ok(())
    }

    /// Stops the running reply, keeping what it streamed (RC-CHAT-CONTROLLER-1.3).
    pub fn stop(&mut self) {
        if let Some(serial) = self.run_serial() {
            // A pending Finish can start the next queued turn during the drain.
            self.drain();
            self.end_run(serial, &ChatReplyOutcome::Cancelled);
        }
    }

    /// Records the queued message the reader edits, or the edit's end, when the queue goes on
    /// from where it waited for the edit (`onQueuedEditChange`).
    pub fn set_editing_queued(&mut self, id: Option<String>) {
        self.editing_queued = id;
        self.resume_edited_queue();
    }

    pub(super) fn resume_edited_queue(&mut self) {
        if self.held_for_edit && self.run.is_none() {
            self.send_next_queued();
        }
    }

    fn release_queued_pictures(&mut self, queue: &[ChatQueuedMessage]) {
        let files = queue.iter().flat_map(|message| &message.attachments);
        self.released.extend(pasted_pictures(files));
    }

    /// Replaces the queue, as the reader edits, reorders or removes queued messages
    /// (`onQueueChange`); a saved edit takes the completed uploads it names.
    pub fn set_queue(
        &mut self,
        queue: Vec<ChatQueuedMessage>,
        operation: Option<&ChatQueueOperation>,
    ) {
        if let Some(ChatQueueOperation::Edit {
            id, attachments, ..
        }) = operation
            && queue.iter().any(|row| row.id == *id)
        {
            self.take_edited_files(attachments);
        }
        let before = std::mem::replace(&mut self.queue, queue);
        self.release_queued_pictures(&before);
        self.resume_edited_queue();
    }

    /// A restored conversation can end with a failed message by someone else.
    fn retryable_reply(&self) -> Option<&ChatMessageData> {
        if self.run.is_some() {
            return None;
        }
        self.current_reply().filter(|reply| {
            reply.author_id.as_deref() == Some(self.assistant())
                && reply.status == ChatStatus::Error
                && !reply.deleted
        })
    }

    /// Whether the message is the controller's failed reply and it can run again now
    /// (`canRetry`, RC-CHAT-CONTROLLER-1.4).
    pub fn can_retry(&self, message: &ChatMessageData) -> bool {
        message.status == ChatStatus::Error
            && !message.deleted
            && self
                .retryable_reply()
                .is_some_and(|reply| reply.id == message.id)
    }

    /// Runs the failed turn again (RC-CHAT-CONTROLLER-1.4): a new reply in place of the failed
    /// one, or, when the failed run continued an earlier reply, that reply as it stood,
    /// continued again. Nothing happens while a reply runs or when the reply did not fail.
    pub fn retry(&mut self) {
        self.retry_message(None);
    }

    /// Retries only when `message_id` is the failed reply (`onRetry`).
    pub fn retry_message(&mut self, message_id: Option<&str>) {
        self.drain();
        let Some(reply) = self.retryable_reply() else {
            return;
        };
        if message_id.is_some_and(|id| id != reply.id) {
            return;
        }
        let base = self
            .last_run
            .as_ref()
            .filter(|last| last.reply_id == reply.id)
            .and_then(|last| last.base_parts.clone());
        match base {
            Some(parts) => self.continue_reply(ChatMessageData {
                parts,
                ..reply.clone()
            }),
            None => self.restart_reply(&reply.id.clone()),
        }
    }

    /// Edits the conversation as it stands, such as to add a reaction or older messages; the
    /// running reply, the queue and the uploads carry on (`updateMessages`,
    /// RC-CHAT-CONTROLLER-3.3). An edit that changes what a requested call does is refused and
    /// fails that reply; one that takes away a part the stream awaits fails the run.
    pub fn update_messages(&mut self, update: impl FnOnce(&mut Vec<ChatMessageData>)) {
        self.drain();
        let mut next = self.messages.clone();
        update(&mut next);
        if let Some(changed) = reply::find_changed_approval(&self.requests, &next) {
            let outcome = self.failure();
            let running = self
                .run
                .as_ref()
                .filter(|run| run.holds(&changed))
                .and(self.run_serial());
            if let Some(serial) = running {
                self.end_run(serial, &outcome);
            } else {
                self.continuations.remove(&changed);
                self.call_starts.remove(&changed);
                if let Some(message) = self.message_mut(&changed) {
                    end_chat_reply(message, &outcome, &ChatStreamContext::default());
                }
            }
            return;
        }
        reply::remember_requests(&mut self.requests, &next);
        self.messages = next;
        self.refresh_history();
        self.check_awaited_targets();
    }

    /// Adds the assistant's reaction to a message, or takes it back; with `participant_id`,
    /// another participant's, such as another agent's (`setReaction`, RC-CHAT-CONTROLLER-1.8).
    pub fn set_reaction(&mut self, reaction: ChatControllerReaction) {
        self.drain();
        let change = ChatReactionChange {
            emoji: reaction.emoji,
            participant_id: reaction
                .participant_id
                .unwrap_or_else(|| self.assistant.clone()),
            reacted: reaction.reacted,
        };
        set_message_reaction(&mut self.messages, &reaction.message_id, &change);
    }

    /// Replaces the conversation, such as to clear it or load another one, and drops at once
    /// what the old one owned: the running reply, its waiters, the queue and its edit, the
    /// composer's files and their uploads, the retry record, the tools always allowed and the voice
    /// session with the spoken turns not taken yet
    /// (`resetConversation`, RC-CHAT-CONTROLLER-3.3).
    pub fn reset_conversation(&mut self, messages: Vec<ChatMessageData>) {
        self.abandon_run();
        self.reset_voice();
        self.abort_uploads();
        self.requests.clear();
        reply::remember_requests(&mut self.requests, &messages);
        self.last_run = None;
        self.continuations.clear();
        self.call_starts.clear();
        self.editing_queued = None;
        self.held_for_edit = false;
        self.messages = messages;
        self.conversation = self.new_id();
        self.own_allowed.clear();
        self.context.forget();
        self.session.info = crate::ChatSessionInfo::default();
        self.pending = false;
        self.reply_id = None;
        let queue = std::mem::take(&mut self.queue);
        self.release_queued_pictures(&queue);
        self.released.extend(pasted_pictures(&self.attachments));
        self.attachments.clear();
        self.refresh_history();
    }

    /// The name of the tool whose call `target` waits for the reader's decision.
    fn waiting_tool(&self, target: &ChatRequestTarget) -> Option<String> {
        let message = self
            .messages
            .iter()
            .find(|message| message.id == target.message_id)?;
        if reply::is_closed(message) {
            return None;
        }
        let waiting = message.parts.iter().filter(|part| is_awaiting_reader(part));
        let mut calls = waiting.filter_map(ChatPart::as_tool_call);
        let call = calls.find(|call| call.id == target.part_id)?;
        Some(call.name.clone())
    }

    fn approve_with(&mut self, target: &ChatRequestTarget, decision: ApprovalDecision) {
        // A result can take the request away before it is answered.
        self.drain();
        let Some(name) = self.waiting_tool(target) else {
            return;
        };
        if decision == ApprovalDecision::Always && !self.always_allowed().contains(&name) {
            let mut next = self.always_allowed().to_vec();
            next.push(name);
            if self.held_allowed.is_none() {
                self.own_allowed.clone_from(&next);
            }
            if let Some(change) = self.on_allowed_change.as_mut() {
                change(&next);
            }
        }
        let response = ChatReaderResponse::Approval {
            decision,
            reason: None,
            auto_approved: false,
        };
        self.respond(target, response, true);
    }

    /// Lets the tool call run once (`onApprove`, RC-CHAT-CONTROLLER-2.1).
    pub fn approve(&mut self, target: &ChatRequestTarget) {
        self.approve_with(target, ApprovalDecision::Approved);
    }

    /// Lets the tool call run, and its tool run from then on without asking (`onAlwaysAllow`,
    /// RC-CHAT-CONTROLLER-2.3).
    pub fn always_allow(&mut self, target: &ChatRequestTarget) {
        self.approve_with(target, ApprovalDecision::Always);
    }

    /// Refuses the tool call, with the reader's reason (`onDeny`).
    pub fn deny(&mut self, target: &ChatRequestTarget, reason: Option<String>) {
        let response = ChatReaderResponse::Approval {
            decision: ApprovalDecision::Denied,
            reason,
            auto_approved: false,
        };
        self.respond(target, response, true);
    }

    /// Records the reader's answers to the question card (`onAnswerQuestion`).
    pub fn answer_question(
        &mut self,
        target: &ChatRequestTarget,
        answers: Vec<ChatQuestionAnswer>,
    ) {
        let response = ChatReaderResponse::Question {
            status: ChatQuestionStatus::Answered,
            answers,
        };
        self.respond(target, response, true);
    }

    /// Dismisses the question card (`onDismissQuestion`).
    pub fn dismiss_question(&mut self, target: &ChatRequestTarget) {
        let response = ChatReaderResponse::Question {
            status: ChatQuestionStatus::Dismissed,
            answers: Vec::new(),
        };
        self.respond(target, response, true);
    }
}
