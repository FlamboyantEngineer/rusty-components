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
use crate::common::part::slice_part;
use crate::{
    ApprovalDecision, ChatMessageData, ChatPart, ChatQueuedMessage, ChatReactionChange,
    ChatReplyOutcome, ChatRequestTarget, ChatStatus, ChatStreamContext, ChatStreamEvent,
    ToolCallData, ToolCallStatus, cancel_unfinished_calls, end_chat_reply, reduce_chat_stream,
    set_message_reaction,
};

/// One running reply.
pub(super) struct Run {
    serial: u64,
    pub(super) reply_id: String,
    /// The replies this run streamed into before the reader steered, oldest first: their
    /// calls and reasoning go on there (RC-CHAT-CONTROLLER-1.9).
    pub(super) earlier: Vec<String>,
    events: Receiver<ChatStreamEvent>,
    pub(super) shared: Arc<RunShared>,
    /// The parts the stream asked with `awaits`, by id.
    awaited: HashMap<String, ResponseKind>,
    /// When each reasoning part and tool call started, in milliseconds.
    starts: HashMap<String, i64>,
}

impl Run {
    /// Whether the run streams into the message `id`, now or from before a steer.
    pub(super) fn holds(&self, id: &str) -> bool {
        self.reply_id == id || self.earlier.iter().any(|earlier| earlier == id)
    }
}

/// The part an event changes by its id, when it can name one a reply already holds.
fn event_part_id(event: &ChatStreamEvent) -> Option<&str> {
    match event {
        ChatStreamEvent::UpdateDelta { id, .. }
        | ChatStreamEvent::ReasoningDelta { id, .. }
        | ChatStreamEvent::ReasoningEnd { id, .. }
        | ChatStreamEvent::ToolResult { id, .. }
        | ChatStreamEvent::ApprovalRequest { id, .. }
        | ChatStreamEvent::Plan { id, .. }
        | ChatStreamEvent::Compaction(crate::ChatCompactionPart { id, .. })
        | ChatStreamEvent::ToolCall(crate::ToolCallEvent { id, .. }) => Some(id),
        ChatStreamEvent::PlanStep { plan_id, .. } => Some(plan_id),
        ChatStreamEvent::TextDelta(_)
        | ChatStreamEvent::Question { .. }
        | ChatStreamEvent::Usage(_)
        | ChatStreamEvent::Model { .. }
        | ChatStreamEvent::Tokens(_)
        | ChatStreamEvent::Source(_)
        | ChatStreamEvent::File(_)
        | ChatStreamEvent::Code(_)
        | ChatStreamEvent::Diff(_)
        | ChatStreamEvent::Custom(_)
        | ChatStreamEvent::Reaction { .. }
        | ChatStreamEvent::Status(_)
        | ChatStreamEvent::Finish
        | ChatStreamEvent::Error(_) => None,
    }
}

/// The message an event goes to: the earlier reply of the run that holds the part it names,
/// else the run's current reply.
fn route(messages: &[ChatMessageData], run: &Run, event: &ChatStreamEvent) -> Option<usize> {
    let find = |id: &str| messages.iter().rposition(|message| message.id == id);
    let earlier = event_part_id(event).and_then(|part| {
        run.earlier.iter().rev().find_map(|reply| {
            let index = find(reply)?;
            let message = messages.get(index)?;
            message
                .parts
                .iter()
                .any(|entry| entry.id() == Some(part))
                .then_some(index)
        })
    });
    earlier.or_else(|| find(&run.reply_id))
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

/// The reducer's context: the tools always allowed, whether the level approves the rest, and the run's clock.
fn with_context<R>(
    (allowed, auto_approves): (&[String], bool),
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
        auto_approves,
        elapsed: Some(&elapsed),
    })
}

/// The first events of the calls of `reply` that can still take a result in a later run of it.
fn unfinished_starts(
    reply: &ChatMessageData,
    starts: &HashMap<String, i64>,
) -> HashMap<String, i64> {
    let unfinished = |call: &&ToolCallData| {
        matches!(
            call.status,
            ToolCallStatus::Running | ToolCallStatus::ApprovalRequested
        )
    };
    let calls = reply.parts.iter().filter_map(ChatPart::as_tool_call);
    calls
        .filter(unfinished)
        .filter_map(|call| Some((call.id.clone(), *starts.get(&call.id)?)))
        .collect()
}

impl ChatController {
    /// Folds every event the running reply streamed since the last poll into it, ends it when
    /// it finished or failed, and applies what the voice session and the uploads reported
    /// (RC-CHAT-CONTROLLER-1.1, 7.3);
    /// from now on, every event and upload report wakes `ctx`, from any thread. It also frees the
    /// pasted pictures no file shows any more (RC-CHAT-CONTROLLER-3.7). Call it once a
    /// frame, before drawing the chat. Returns whether anything arrived.
    pub fn poll(&mut self, ctx: &egui::Context) -> bool {
        self.wake.set(ctx);
        let streamed = self.drain();
        let spoke = self.drain_voice();
        let uploaded = self.drain_uploads();
        self.forget_released_pictures(ctx);
        streamed || spoke || uploaded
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
                    | ChatStreamEvent::Model { .. }
                    | ChatStreamEvent::Tokens(_)
                    | ChatStreamEvent::Source(_)
                    | ChatStreamEvent::File(_)
                    | ChatStreamEvent::Code(_)
                    | ChatStreamEvent::Diff(_)
                    | ChatStreamEvent::Custom(_)
                    | ChatStreamEvent::Reaction { .. }
                    | ChatStreamEvent::Status(_)) => {
                        if self.apply_event(&event).is_err() {
                            let error = self.failure();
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
        if self.context.follow(event) || self.session.follow(event) {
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
        let index = route(&self.messages, run, event);
        let request = reply::event_request(event);
        if let ChatStreamEvent::ToolResult { id, .. } = event
            && run.awaited.get(id) == Some(&ResponseKind::Approval)
        {
            return Err(());
        }
        if let Some(details) = request
            && !reply::register_request(
                &mut self.requests,
                index.and_then(|index| self.messages.get(index)),
                run.earlier.iter().chain([&run.reply_id]),
                details,
            )
        {
            return Err(());
        }
        let Some((index, reply)) =
            index.and_then(|index| Some((index, self.messages.get_mut(index)?)))
        else {
            return Ok(());
        };
        let allowed = (
            self.held_allowed.as_deref().unwrap_or(&self.own_allowed),
            self.approval.auto_approves(),
        );
        if let ChatStreamEvent::ToolCall(call) = event
            && let Some(original) = self
                .requests
                .get(&reply.id)
                .and_then(|known| known.get(&call.id))
                .and_then(Option::as_ref)
        {
            // Only a previously requested call needs a copy to check against its saved inputs.
            let mut next = reply.clone();
            with_context(allowed, &run.starts, now, |context| {
                reduce_chat_stream(&mut next, event, context)
            })
            .map_err(|_changed_approved_call| ())?;
            let mut calls = next.parts.iter().filter_map(ChatPart::as_tool_call);
            if !calls.any(|next| next.id == call.id && original.same_as(next)) {
                return Err(());
            }
            *reply = next;
            return Ok(());
        }
        with_context(allowed, &run.starts, now, |context| {
            reduce_chat_stream(reply, event, context)
        })
        .map_err(|_changed_approved_call| ())?;
        if let Some((id, awaits, kind)) = request {
            self.note_request(index, id, awaits, kind);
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
            // The model waits for the reader until the response comes (RC-CHAT-CONTROLLER-9.2).
            self.stop_work();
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
            slice_part(&self.messages, ..end)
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
        // An awaited part stays in the reply that asked, before a steer too.
        let holds = run.awaited.iter().all(|(id, kind)| {
            self.messages
                .iter()
                .filter(|message| run.holds(&message.id) && !message.deleted)
                .flat_map(|message| &message.parts)
                .any(|part| {
                    part.id() == Some(id.as_str())
                        && match kind {
                            ResponseKind::Approval => matches!(part, ChatPart::ToolCall(_)),
                            ResponseKind::Question => matches!(part, ChatPart::Question(_)),
                        }
                        && is_awaiting_reader(part)
                })
        });
        if !holds {
            let serial = run.serial;
            let error = self.failure();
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
        let allowed = (
            self.held_allowed.as_deref().unwrap_or(&self.own_allowed),
            self.approval.auto_approves(),
        );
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
                let starts = unfinished_starts(reply, &run.starts);
                if !starts.is_empty() {
                    self.call_starts.insert(reply.id.clone(), starts);
                }
            }
        }
        for id in &run.earlier {
            self.close_earlier(id, outcome, &run.starts);
        }
        self.stop_work();
        self.pending = false;
        self.settle(&run.reply_id, complete);
        if self.run.is_none() {
            // Nothing is left to steer: what waited to is an ordinary queued message.
            for queued in &mut self.queue {
                queued.steer = false;
            }
        }
        if !complete {
            run.shared.stop();
        }
    }

    /// Settles a reply the run streamed into before a steer as the run ends. The reply stays
    /// complete: a stop or a failure shows on the run's current reply and cancels what this one
    /// left unfinished. After a complete run it goes on as any reply does: it waits for the
    /// reader, continues with their response, or has nothing left to finish
    /// (RC-CHAT-CONTROLLER-1.9, 2.2).
    fn close_earlier(
        &mut self,
        id: &str,
        outcome: &ChatReplyOutcome,
        starts: &HashMap<String, i64>,
    ) {
        let complete = matches!(outcome, ChatReplyOutcome::Complete);
        if !complete {
            self.continuations.remove(id);
        }
        let responded = self.continuations.contains(id);
        let Some(reply) = self.message_mut(id) else {
            return;
        };
        end_chat_reply(reply, outcome, &ChatStreamContext::default());
        reply.status = ChatStatus::Complete;
        reply.error = None;
        let waits = reply.parts.iter().any(is_awaiting_reader);
        if !waits && !responded {
            cancel_unfinished_calls(reply);
            return;
        }
        let starts = unfinished_starts(reply, starts);
        if !starts.is_empty() {
            self.call_starts.insert(id.to_owned(), starts);
        }
        self.continuations.add(id);
    }

    /// Drops the run without settling it, as when the conversation is replaced: its signal
    /// fires and its waiters fail, and nothing it streams later arrives.
    pub(super) fn abandon_run(&mut self) {
        if let Some(run) = self.run.take() {
            run.shared.stop();
        }
    }

    /// Streams the host's reply to the first `count` messages into the conversation's reply
    /// `reply_id`; `base_parts` are its parts before, when the run continues it.
    pub(super) fn start_run(
        &mut self,
        reply_id: String,
        count: usize,
        base_parts: Option<Vec<ChatPart>>,
    ) {
        self.last_run = Some(LastRun {
            reply_id: reply_id.clone(),
            base_parts,
        });
        self.serial += 1;
        let (sender, events) = mpsc::channel();
        let shared = RunShared::new(self.wake.clone());
        let starts = self.call_starts.remove(&reply_id).unwrap_or_default();
        self.run = Some(Run {
            serial: self.serial,
            reply_id: reply_id.clone(),
            earlier: Vec::new(),
            events,
            shared: Arc::clone(&shared),
            awaited: HashMap::new(),
            starts,
        });
        // The queue now waits on this reply: how it ends decides whether the queue goes on.
        self.held_for_edit = false;
        self.pending = true;
        self.start_work();
        self.reply_id = Some(reply_id);
        let level = self.approval.level().map(str::to_owned);
        let sent = self.messages.get(..count).unwrap_or(&self.messages);
        (self.send_fn)(sent, ChatSendContext::new(sender, shared, level));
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
            && run.holds(&message_id)
            && run.awaited.get(&target.part_id) == Some(&kind)
        {
            run.awaited.remove(&target.part_id);
            run.shared.resolve(&target.part_id, response);
            if run.awaited.is_empty() {
                self.start_work();
            }
        } else if continues
            && matches!(response, ChatReaderResponse::Question { .. })
            && self
                .run
                .as_ref()
                .is_some_and(|run| run.holds(&message_id) && run.shared.takes_steers())
        {
            self.steer_answer(&message_id, &target.part_id);
        } else if continues {
            self.continuations
                .insert(&message_id, target.part_id.clone());
            if self.run.is_none() {
                self.settle(&message_id, true);
            }
        }
    }

    /// Hands the reader's response to a question card in the running reply to the host's steer
    /// handler at once, so the reply goes on with it (RC-CHAT-CONTROLLER-2.6): a steer by the
    /// reader that quotes the reply and carries the card as answered or dismissed. It joins no
    /// transcript, where the card already shows the answer, and the reply does not split; once
    /// delivered, nothing continues the reply for it.
    fn steer_answer(&mut self, message_id: &str, part_id: &str) {
        let Some(card) = self
            .message(message_id)
            .and_then(|message| message.parts.iter().find(|part| part.id() == Some(part_id)))
            .cloned()
        else {
            return;
        };
        let id = self.new_id();
        let mut answer = ChatMessageData::new(
            id,
            Some(&self.current_user),
            self.now().to_string(),
            vec![card],
        );
        answer.steer = true;
        answer.reply_to = Some(message_id.to_owned());
        if let Some(run) = self.run.as_ref() {
            let shared = Arc::clone(&run.shared);
            shared.steer(&answer);
        }
    }

    /// A new, empty reply by the assistant, streaming.
    pub(super) fn create_reply(&mut self) -> ChatMessageData {
        let id = self.new_id();
        ChatMessageData::streaming_reply(id, &self.assistant, self.now().to_string())
    }

    /// Append a turn and return the reader's position and the ID of the new reply.
    /// Earlier prompts did not change, even when this turn was queued or steered.
    fn append_turn(&mut self, outgoing: ChatQueuedMessage, steer: bool) -> (usize, String) {
        let mut sent =
            create_outgoing_message(outgoing, &self.current_user, self.now().to_string());
        sent.steer = steer;
        self.history.extend(crate::chat::read_prompt(&sent));
        let index = self.messages.len();
        self.messages.push(sent);
        let reply = self.create_reply();
        let reply_id = reply.id.clone();
        self.messages.push(reply);
        (index, reply_id)
    }

    /// Sends the reader's message and streams the reply to it.
    pub(super) fn start_turn(&mut self, outgoing: ChatQueuedMessage) {
        let (index, reply_id) = self.append_turn(outgoing, false);
        self.start_run(reply_id, index + 1, None);
    }

    /// Inserts the reader's steer into the running reply without stopping it
    /// (RC-CHAT-CONTROLLER-1.9): the reply so far stays where it is, complete, with its calls
    /// and reasoning going on there; the reader's message follows it, then a new reply the run
    /// streams on into, and the host's steer handler receives the message.
    pub(super) fn insert_steer(&mut self, outgoing: ChatQueuedMessage) {
        let (index, reply_id) = self.append_turn(outgoing, true);
        self.deliver_steer(index, reply_id);
    }

    /// A spoken or typed steer splits the reply and reaches the same running handler.
    pub(super) fn deliver_steer(&mut self, index: usize, reply_id: String) {
        let Some(run) = self.run.as_mut() else { return };
        let earlier = std::mem::replace(&mut run.reply_id, reply_id.clone());
        if let Some(reply) = self
            .messages
            .iter_mut()
            .rev()
            .find(|message| message.id == earlier)
        {
            reply.status = ChatStatus::Complete;
            reply.status_text = None;
        }
        self.reply_id = Some(reply_id);
        run.earlier.push(earlier);
        if let Some(sent) = self.messages.get(index) {
            run.shared.steer(sent);
        }
    }

    /// Streams on into `reply` where it stands, from the conversation up to and including it;
    /// messages the host added after it stay after it.
    pub(super) fn continue_reply(&mut self, mut reply: ChatMessageData) {
        let Some(index) = self.index_of(&reply.id) else {
            return;
        };
        // The host receives the reply as complete, then it streams on.
        reply.status = ChatStatus::Complete;
        reply.error = None;
        let id = reply.id.clone();
        let parts = reply.parts.clone();
        if let Some(slot) = self.messages.get_mut(index) {
            *slot = reply;
        }
        self.start_run(id.clone(), index + 1, Some(parts));
        if let Some(reply) = self.message_mut(&id) {
            reply.status = ChatStatus::Streaming;
        }
    }

    /// Streams a new reply in place of the failed one, to the conversation before it.
    pub(super) fn restart_reply(&mut self, failed_id: &str) {
        let Some(index) = self.index_of(failed_id) else {
            return;
        };
        let reply = self.create_reply();
        let reply_id = reply.id.clone();
        if let Some(failed) = self.messages.get_mut(index) {
            *failed = reply;
        }
        self.start_run(reply_id, index, None);
    }

    /// Runs a spoken request that waits, else sends the first queued message, or waits while the
    /// reader edits it.
    pub(super) fn send_next_queued(&mut self) {
        if self.start_spoken() {
            return;
        }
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
        let reply = self.message(id)?;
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
