//! A running reply: folding the host's events into the reply, waiting for the reader, ending,
//! and the turns that start and continue replies (`chat-run.ts`, `chat-turns.ts`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use super::reply::{
    self, ResponseKind, create_outgoing_message, find_awaiting_message, has_current_response,
    is_awaiting_reader, record_response,
};
use super::transport::RunShared;
use super::{ChatController, ChatReaderResponse, ChatSendContext};
use crate::{
    ApprovalDecision, ChatMessageData, ChatPart, ChatQueuedMessage, ChatReactionChange,
    ChatReplyOutcome, ChatRequestTarget, ChatStatus, ChatStreamContext, ChatStreamEvent,
    ToolCallStatus, cancel_unfinished_calls, end_chat_reply, reduce_chat_stream,
    set_message_reaction,
};

/// One running reply.
pub(super) struct Run {
    serial: u64,
    pub(super) reply_id: String,
    events: Receiver<ChatStreamEvent>,
    pub(super) shared: Arc<RunShared>,
    /// The parts the stream asked with `awaits`, by id.
    awaited: HashMap<String, ResponseKind>,
    /// When each reasoning part and tool call started, in milliseconds.
    starts: HashMap<String, i64>,
}

/// The reply the last run streamed into, and its parts before, when it continued one.
pub(super) struct LastRun {
    pub(super) reply_id: String,
    pub(super) base_parts: Option<Vec<ChatPart>>,
}

/// How a run ended.
enum Read {
    Event(Box<ChatStreamEvent>),
    Empty,
    Ended,
}

/// The reducer's context: the tools always allowed and the run's clock.
fn with_context<R>(
    allowed: &[String],
    starts: &HashMap<String, i64>,
    now: i64,
    body: impl FnOnce(&ChatStreamContext<'_>) -> R,
) -> R {
    let elapsed = |id: &str| {
        starts
            .get(id)
            .map(|start| u64::try_from(now - start).unwrap_or(0))
    };
    body(&ChatStreamContext {
        always_allowed: allowed,
        elapsed: Some(&elapsed),
    })
}

impl ChatController {
    /// Folds every event the running reply streamed since the last poll into it, ends it when
    /// it finished or failed, and applies what the uploads reported (RC-CHAT-CONTROLLER-1.1);
    /// from now on, every event and upload report wakes `ctx`, from any thread. Call it once a
    /// frame, before drawing the chat. Returns whether anything arrived.
    pub fn poll(&mut self, ctx: &egui::Context) -> bool {
        self.wake.set(ctx);
        let streamed = self.drain();
        let uploaded = self.drain_uploads();
        streamed || uploaded
    }

    /// Applies the events the run has received, in order (`flushRun` and the stream loop).
    pub(super) fn drain(&mut self) -> bool {
        let mut any = false;
        loop {
            let Some(run) = &self.run else { return any };
            let serial = run.serial;
            let read = match run.events.try_recv() {
                Ok(event) => Read::Event(Box::new(event)),
                Err(TryRecvError::Empty) => Read::Empty,
                Err(TryRecvError::Disconnected) => Read::Ended,
            };
            match read {
                Read::Empty => return any,
                // Every context was dropped: the stream is exhausted and the reply complete.
                Read::Ended => self.end_run(serial, &ChatReplyOutcome::Complete),
                Read::Event(event) => match *event {
                    ChatStreamEvent::Error(message) => {
                        let message = if message.is_empty() {
                            self.failure_text.clone()
                        } else {
                            message
                        };
                        self.end_run(serial, &ChatReplyOutcome::Error(message));
                    }
                    ChatStreamEvent::Finish => {
                        self.end_run(serial, &ChatReplyOutcome::Complete);
                    }
                    event @ (ChatStreamEvent::TextDelta(_)
                    | ChatStreamEvent::ReasoningDelta { .. }
                    | ChatStreamEvent::ReasoningEnd { .. }
                    | ChatStreamEvent::ToolCall(_)
                    | ChatStreamEvent::ToolResult { .. }
                    | ChatStreamEvent::ApprovalRequest { .. }
                    | ChatStreamEvent::Question { .. }
                    | ChatStreamEvent::Plan { .. }
                    | ChatStreamEvent::PlanStep { .. }
                    | ChatStreamEvent::Source(_)
                    | ChatStreamEvent::File(_)
                    | ChatStreamEvent::Code(_)
                    | ChatStreamEvent::Diff(_)
                    | ChatStreamEvent::Custom(_)
                    | ChatStreamEvent::Reaction { .. }
                    | ChatStreamEvent::Status(_)) => {
                        if self.apply_event(&event).is_err() {
                            let error = ChatReplyOutcome::Error(self.failure_text.clone());
                            self.end_run(serial, &error);
                        }
                    }
                },
            }
            any = true;
        }
    }

    /// Folds one event into the running reply; `Err` fails the run: a refused request, a
    /// changed approved call, or a result for a call the stream awaits approval of.
    fn apply_event(&mut self, event: &ChatStreamEvent) -> Result<(), ()> {
        if let ChatStreamEvent::Reaction {
            emoji,
            message_id,
            reacted,
        } = event
        {
            self.apply_reaction(emoji, message_id.as_deref(), *reacted);
            return Ok(());
        }
        let now = self.now_ms();
        let Some(run) = self.run.as_mut() else {
            return Ok(());
        };
        if let ChatStreamEvent::ReasoningDelta { id, .. }
        | ChatStreamEvent::ToolCall(crate::ToolCallEvent { id, .. }) = event
        {
            run.starts.entry(id.clone()).or_insert(now);
        }
        let index = self
            .messages
            .iter()
            .rposition(|message| message.id == run.reply_id);
        let is_request = matches!(
            event,
            ChatStreamEvent::ApprovalRequest { .. } | ChatStreamEvent::Question { .. }
        );
        if is_request
            && !reply::register_request(
                &mut self.requests,
                index.and_then(|index| self.messages.get(index)),
                event,
            )
        {
            return Err(());
        }
        let Some((index, reply)) =
            index.and_then(|index| Some((index, self.messages.get_mut(index)?)))
        else {
            return Ok(());
        };
        let allowed = self.held_allowed.as_deref().unwrap_or(&self.own_allowed);
        if let ChatStreamEvent::ToolCall(call) = event {
            // A host's or the stream's change to a requested call is refused whole.
            let mut next = reply.clone();
            with_context(allowed, &run.starts, now, |context| {
                reduce_chat_stream(&mut next, event, context)
            })
            .map_err(|_changed_approved_call| ())?;
            let original = self
                .requests
                .get(&reply.id)
                .and_then(|known| known.get(&call.id))
                .and_then(Option::as_ref);
            if let Some(original) = original {
                let same = next.parts.iter().any(|part| match part {
                    ChatPart::ToolCall(tool) => {
                        tool.call.id == call.id && original.same_as(&tool.call)
                    }
                    ChatPart::Text(_)
                    | ChatPart::Reasoning(_)
                    | ChatPart::Question(_)
                    | ChatPart::Plan(_)
                    | ChatPart::Sources(_)
                    | ChatPart::Files(_)
                    | ChatPart::Code(_)
                    | ChatPart::Diff(_)
                    | ChatPart::Custom(_) => false,
                });
                if !same {
                    return Err(());
                }
            }
            *reply = next;
            return Ok(());
        }
        with_context(allowed, &run.starts, now, |context| {
            reduce_chat_stream(reply, event, context)
        })
        .map_err(|_changed_approved_call| ())?;
        match event {
            ChatStreamEvent::ApprovalRequest { id, awaits, .. } => {
                self.note_request(index, id, *awaits, ResponseKind::Approval);
            }
            ChatStreamEvent::Question { id, awaits, .. } => {
                self.note_request(index, id, *awaits, ResponseKind::Question);
            }
            ChatStreamEvent::ToolResult { id, .. }
                if run.awaited.get(id) == Some(&ResponseKind::Approval) =>
            {
                return Err(());
            }
            ChatStreamEvent::TextDelta(_)
            | ChatStreamEvent::ReasoningDelta { .. }
            | ChatStreamEvent::ReasoningEnd { .. }
            | ChatStreamEvent::ToolCall(_)
            | ChatStreamEvent::ToolResult { .. }
            | ChatStreamEvent::Plan { .. }
            | ChatStreamEvent::PlanStep { .. }
            | ChatStreamEvent::Source(_)
            | ChatStreamEvent::File(_)
            | ChatStreamEvent::Code(_)
            | ChatStreamEvent::Diff(_)
            | ChatStreamEvent::Custom(_)
            | ChatStreamEvent::Reaction { .. }
            | ChatStreamEvent::Status(_)
            | ChatStreamEvent::Finish
            | ChatStreamEvent::Error(_) => {}
        }
        Ok(())
    }

    /// After an approval request or a question: hands an automatic approval over, or notes an
    /// awaited request.
    fn note_request(&mut self, index: usize, id: &str, awaits: bool, kind: ResponseKind) {
        let Some(reply) = self.messages.get(index) else {
            return;
        };
        let auto = reply.parts.iter().any(|part| {
            matches!(part, ChatPart::ToolCall(tool) if tool.call.id == id
                && tool.call.approval.as_ref().is_some_and(|a| a.auto_approved))
        });
        let reply_id = reply.id.clone();
        let Some(run) = self.run.as_mut() else { return };
        if auto && awaits {
            run.shared.resolve(
                id,
                ChatReaderResponse::Approval {
                    decision: ApprovalDecision::Approved,
                    reason: None,
                    auto_approved: true,
                },
            );
        } else if auto {
            self.continuations.insert(&reply_id, id.to_owned());
        } else if awaits {
            run.awaited.insert(id.to_owned(), kind);
        }
    }

    /// The assistant's reaction, at once: to the message the event names, else to the reader's
    /// last message before the reply (RC-CHAT-CONTROLLER-1.8).
    fn apply_reaction(&mut self, emoji: &str, message_id: Option<&str>, reacted: bool) {
        let Some(run) = &self.run else { return };
        let end = self
            .messages
            .iter()
            .position(|message| message.id == run.reply_id)
            .unwrap_or(self.messages.len().saturating_sub(1));
        let target = message_id.map(str::to_owned).or_else(|| {
            self.messages
                .get(..end)
                .unwrap_or_default()
                .iter()
                .rev()
                .find(|message| message.author_id.as_deref() == Some(self.current_user.as_str()))
                .map(|message| message.id.clone())
        });
        let Some(target) = target else { return };
        let change = ChatReactionChange {
            emoji: emoji.to_owned(),
            participant_id: self.assistant.clone(),
            reacted,
        };
        set_message_reaction(&mut self.messages, &target, &change);
    }

    /// A host update may remove or settle a card while the stream awaits the reader: the run
    /// then fails.
    pub(super) fn check_awaited_targets(&mut self) {
        let Some(run) = &self.run else { return };
        if run.awaited.is_empty() {
            return;
        }
        let reply = self
            .messages
            .iter()
            .rev()
            .find(|message| message.id == run.reply_id);
        let holds = reply.is_some_and(|reply| {
            !reply.deleted
                && run.awaited.iter().all(|(id, kind)| {
                    reply.parts.iter().any(|part| {
                        part.id() == Some(id.as_str())
                            && match kind {
                                ResponseKind::Approval => matches!(part, ChatPart::ToolCall(_)),
                                ResponseKind::Question => matches!(part, ChatPart::Question(_)),
                            }
                            && is_awaiting_reader(part)
                    })
                })
        });
        if !holds {
            let serial = run.serial;
            let error = ChatReplyOutcome::Error(self.failure_text.clone());
            self.end_run(serial, &error);
        }
    }

    /// The serial of the running reply.
    pub(super) fn run_serial(&self) -> Option<u64> {
        self.run.as_ref().map(|run| run.serial)
    }

    /// Ends the run `serial` once: settles the reply, fails the waiters still open and, for a
    /// stopped or failed reply, fires the stop signal. Then the reply continues or the next
    /// queued message goes out.
    pub(super) fn end_run(&mut self, serial: u64, outcome: &ChatReplyOutcome) {
        if self.run_serial() != Some(serial) {
            return;
        }
        let Some(run) = self.run.take() else { return };
        run.shared.end();
        let complete = matches!(outcome, ChatReplyOutcome::Complete);
        let now = self.now_ms();
        let allowed = self.held_allowed.as_deref().unwrap_or(&self.own_allowed);
        if let Some(reply) = self
            .messages
            .iter_mut()
            .rev()
            .find(|message| message.id == run.reply_id)
        {
            with_context(allowed, &run.starts, now, |context| {
                end_chat_reply(reply, outcome, context);
            });
            if complete {
                // Only unfinished calls can take a result in a later run of this reply.
                let starts: HashMap<String, i64> = reply
                    .parts
                    .iter()
                    .filter_map(|part| match part {
                        ChatPart::ToolCall(tool)
                            if matches!(
                                tool.call.status,
                                ToolCallStatus::Running | ToolCallStatus::ApprovalRequested
                            ) =>
                        {
                            run.starts
                                .get(&tool.call.id)
                                .map(|start| (tool.call.id.clone(), *start))
                        }
                        ChatPart::Text(_)
                        | ChatPart::Reasoning(_)
                        | ChatPart::ToolCall(_)
                        | ChatPart::Question(_)
                        | ChatPart::Plan(_)
                        | ChatPart::Sources(_)
                        | ChatPart::Files(_)
                        | ChatPart::Code(_)
                        | ChatPart::Diff(_)
                        | ChatPart::Custom(_) => None,
                    })
                    .collect();
                if !starts.is_empty() {
                    self.call_starts.insert(reply.id.clone(), starts);
                }
            }
        }
        self.pending = false;
        self.settle(&run.reply_id, complete);
        if !complete {
            run.shared.stop();
        }
    }

    /// Drops the run without settling it, as when the conversation is replaced: its signal
    /// fires and its waiters fail, and nothing it streams later arrives.
    pub(super) fn abandon_run(&mut self) {
        if let Some(run) = self.run.take() {
            run.shared.stop();
        }
    }

    /// Streams the host's reply to `messages` into the conversation's reply `reply_id`, after
    /// publishing `transcript`.
    fn start_run(
        &mut self,
        reply_id: String,
        messages: &[ChatMessageData],
        transcript: Vec<ChatMessageData>,
    ) {
        self.serial += 1;
        let (sender, events) = mpsc::channel();
        let shared = RunShared::new(self.wake.clone());
        let starts = self.call_starts.remove(&reply_id).unwrap_or_default();
        self.run = Some(Run {
            serial: self.serial,
            reply_id: reply_id.clone(),
            events,
            shared: Arc::clone(&shared),
            awaited: HashMap::new(),
            starts,
        });
        // The queue now waits on this reply: how it ends decides whether the queue goes on.
        self.held_for_edit = false;
        self.messages = transcript;
        self.pending = true;
        self.reply_id = Some(reply_id);
        (self.send_fn)(messages, ChatSendContext::new(sender, shared));
    }

    /// Records the reader's response on the part while it waits for them and the response fits
    /// it; any other response changes nothing. An awaited part hands it to its waiter; any
    /// other continues its reply (`continues`) once nothing else waits (RC-CHAT-CONTROLLER-2).
    pub(super) fn respond(
        &mut self,
        target: &ChatRequestTarget,
        response: ChatReaderResponse,
        continues: bool,
    ) {
        self.drain();
        let Some(message) = find_awaiting_message(&self.messages, target, &response)
            .and_then(|index| self.messages.get_mut(index))
        else {
            return;
        };
        record_response(message, &target.part_id, &response);
        let message_id = message.id.clone();
        let kind = response.kind();
        if let Some(run) = self.run.as_mut()
            && run.reply_id == message_id
            && run.awaited.get(&target.part_id) == Some(&kind)
        {
            run.awaited.remove(&target.part_id);
            run.shared.resolve(&target.part_id, response);
        } else if continues {
            self.continuations
                .insert(&message_id, target.part_id.clone());
            if self.run.is_none() {
                self.settle(&message_id, true);
            }
        }
    }

    /// A new, empty reply by the assistant, streaming.
    fn create_reply(&mut self) -> ChatMessageData {
        let id = self.new_id();
        ChatMessageData::streaming_reply(id, &self.assistant, self.now().to_string())
    }

    /// Sends the reader's message and streams the reply to it.
    pub(super) fn start_turn(&mut self, outgoing: ChatQueuedMessage) {
        let sent = create_outgoing_message(outgoing, &self.current_user, self.now().to_string());
        let mut messages = self.messages.clone();
        messages.push(sent);
        let reply = self.create_reply();
        self.last_run = Some(LastRun {
            reply_id: reply.id.clone(),
            base_parts: None,
        });
        let mut transcript = messages.clone();
        let reply_id = reply.id.clone();
        transcript.push(reply);
        self.start_run(reply_id, &messages, transcript);
        self.refresh_history();
    }

    /// Streams on into `reply` where it stands, from the conversation up to and including it;
    /// messages the host added after it stay after it.
    pub(super) fn continue_reply(&mut self, reply: ChatMessageData) {
        let Some(index) = self.index_of(&reply.id) else {
            return;
        };
        let base = ChatMessageData {
            status: ChatStatus::Complete,
            error: None,
            ..reply
        };
        self.last_run = Some(LastRun {
            reply_id: base.id.clone(),
            base_parts: Some(base.parts.clone()),
        });
        let mut transcript = self.messages.clone();
        if let Some(streaming) = transcript.get_mut(index) {
            *streaming = ChatMessageData {
                status: ChatStatus::Streaming,
                ..base.clone()
            };
        }
        let mut conversation = self.messages.get(..index).unwrap_or_default().to_vec();
        let reply_id = base.id.clone();
        conversation.push(base);
        self.start_run(reply_id, &conversation, transcript);
    }

    /// Streams a new reply in place of the failed one, to the conversation before it.
    pub(super) fn restart_reply(&mut self, failed_id: &str) {
        let Some(index) = self.index_of(failed_id) else {
            return;
        };
        let reply = self.create_reply();
        self.last_run = Some(LastRun {
            reply_id: reply.id.clone(),
            base_parts: None,
        });
        let conversation = self.messages.get(..index).unwrap_or_default().to_vec();
        let mut transcript = self.messages.clone();
        let reply_id = reply.id.clone();
        if let Some(failed) = transcript.get_mut(index) {
            *failed = reply;
        }
        self.start_run(reply_id, &conversation, transcript);
    }

    /// Sends the first queued message, or waits while the reader edits it.
    pub(super) fn send_next_queued(&mut self) {
        let Some(next) = self.queue.first() else {
            self.held_for_edit = false;
            return;
        };
        self.held_for_edit = self.editing_queued.as_ref() == Some(&next.id);
        if self.held_for_edit {
            return;
        }
        let next = self.queue.remove(0);
        self.start_turn(next);
    }

    /// The reply `id` when it can still continue: it waits for the reader, or holds a response
    /// to a scheduled part.
    fn continuation_reply(&self, id: &str, targets: &HashSet<String>) -> Option<ChatMessageData> {
        let reply = self.messages.get(self.index_of(id)?)?;
        if reply::is_closed(reply) {
            return None;
        }
        (reply.parts.iter().any(is_awaiting_reader) || has_current_response(reply, targets))
            .then(|| reply.clone())
    }

    fn cancel_continuations(&mut self) {
        for id in self.continuations.keys() {
            self.call_starts.remove(&id);
            let targets = self.continuations.get(&id).cloned().unwrap_or_default();
            if self.continuation_reply(&id, &targets).is_some()
                && let Some(reply) = self.message_mut(&id)
            {
                end_chat_reply(
                    reply,
                    &ChatReplyOutcome::Cancelled,
                    &ChatStreamContext::default(),
                );
            }
        }
        self.continuations.clear();
    }

    /// After a reply settles: a stopped or failed one cancels what waited to continue; a
    /// finished one continues, waits for the reader, or lets the next queued message go out.
    pub(super) fn settle(&mut self, reply_id: &str, complete: bool) {
        if self.run.is_some() {
            return;
        }
        if !complete {
            self.continuations.remove(reply_id);
            self.cancel_continuations();
            return;
        }
        let index = self.index_of(reply_id);
        let waits = index
            .and_then(|index| self.messages.get(index))
            .is_some_and(|message| message.parts.iter().any(is_awaiting_reader));
        if waits && !self.continuations.contains(reply_id) {
            self.continuations.add(reply_id);
        }
        if !self.continuations.contains(reply_id) {
            self.call_starts.remove(reply_id);
            if let Some(message) = index.and_then(|index| self.messages.get_mut(index)) {
                cancel_unfinished_calls(message);
            }
        }
        self.resume_next();
    }

    fn resume_next(&mut self) {
        for id in self.continuations.keys() {
            let Some(targets) = self.continuations.get(&id).cloned() else {
                continue;
            };
            let Some(next) = self.continuation_reply(&id, &targets) else {
                self.continuations.remove(&id);
                self.call_starts.remove(&id);
                continue;
            };
            if next.parts.iter().any(is_awaiting_reader) {
                continue;
            }
            self.continuations.remove(&id);
            self.continue_reply(next);
            return;
        }
        if self.continuations.is_empty() {
            self.send_next_queued();
        }
    }
}
