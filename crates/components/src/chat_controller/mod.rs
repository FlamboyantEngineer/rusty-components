//! The chat controller: the conversation, its streaming reply, the queue of follow-ups, the
//! reader's responses, prompt history and uploads, kept for a [`Chat`](crate::Chat) over a
//! host's send function (`useChatController`, `specs/CHAT-CONTROLLER.md`).
//!
//! The host's send function streams the assistant's reply as [`ChatStreamEvent`]s through a
//! [`ChatSendContext`]; the controller folds them into the reply with
//! [`reduce_chat_stream`](crate::reduce_chat_stream) when it polls, once a frame. It has no backend
//! of its own.

mod approval;
mod chat;
mod context;
mod engine;
mod reply;
mod run;
mod session;
mod spoken;
mod transport;
mod uploads;
mod voice;
mod voice_context;

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::hash::{BuildHasher, Hasher as _};
use std::sync::mpsc::{self, Receiver, Sender};

pub use reply::is_awaiting_reader;
pub use transport::{
    ChatFile, ChatReaderResponse, ChatReplyEnded, ChatSendContext, ChatSendFn, ChatUploadContext,
    ChatUploadFn, ChatUploadResult, ChatWaiter,
};
pub use voice_context::ChatVoiceContext;

use crate::{
    AttachmentData, ChatMessageData, ChatQueuedMessage, ChatReplyOutcome, ComposerMessage,
    chat_prompts, common::setters, strings,
};
use reply::Requests;
use run::{LastRun, Run};
use transport::{UploadReport, Wake};
use uploads::Upload;

/// How [`ChatController::send`] and [`ChatController::send_now`] take a message
/// (`ChatSendOptions`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChatSendOptions {
    /// Sends a blank message without files too, as when context the host adds carries the
    /// request. The chat's composer sends this way.
    pub allows_empty: bool,
}

/// A reaction the controller sets: the assistant's unless it names another participant
/// (`ChatControllerReaction`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatControllerReaction {
    /// The message reacted to.
    pub message_id: String,
    /// The emoji.
    pub emoji: String,
    /// Whether the participant now reacts with it.
    pub reacted: bool,
    /// Who reacts; the assistant by default.
    pub participant_id: Option<String>,
}

type Clock = Box<dyn Fn() -> jiff::Timestamp>;
type AllowedChange = Box<dyn FnMut(&[String])>;

/// The replies waiting to continue once the running one ends, in the order their responses came,
/// each with the parts responded to.
#[derive(Debug, Default)]
struct Continuations(Vec<(String, HashSet<String>)>);

impl Continuations {
    fn contains(&self, id: &str) -> bool {
        self.0.iter().any(|(key, _)| key == id)
    }

    fn get(&self, id: &str) -> Option<&HashSet<String>> {
        self.0
            .iter()
            .find_map(|(key, targets)| (key == id).then_some(targets))
    }

    /// Adds the reply `id` at the end when it is not waiting yet.
    fn add(&mut self, id: &str) {
        if !self.contains(id) {
            self.0.push((id.to_owned(), HashSet::new()));
        }
    }

    /// Notes the part `target` as responded to in the reply `id`, adding the reply if needed.
    fn insert(&mut self, id: &str, target: String) {
        self.add(id);
        if let Some((_, targets)) = self.0.iter_mut().find(|(key, _)| key == id) {
            targets.insert(target);
        }
    }

    fn remove(&mut self, id: &str) {
        self.0.retain(|(key, _)| key != id);
    }

    fn keys(&self) -> Vec<String> {
        self.0.iter().map(|(key, _)| key.clone()).collect()
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn clear(&mut self) {
        self.0.clear();
    }
}

/// Ids unique across sessions, so stored messages never clash with new ones: a counter after
/// 16 random hexadecimal digits (`createIdFactory`).
#[derive(Debug)]
struct Ids {
    prefix: String,
    count: u64,
}

impl Ids {
    /// Ids of a session that starts at `at`. On the web the standard library's random state is
    /// the same on every page load, so the time makes the digits differ.
    fn new(random: &impl BuildHasher, at: jiff::Timestamp) -> Self {
        let mut hasher = random.build_hasher();
        hasher.write_usize(std::ptr::from_ref(&hasher).addr());
        hasher.write_i128(at.as_nanosecond());
        Self {
            prefix: format!("chat-{:016x}", hasher.finish()),
            count: 0,
        }
    }

    /// The next id that `taken` does not know.
    fn next(&mut self, taken: impl Fn(&str) -> bool) -> String {
        loop {
            self.count += 1;
            let id = format!("{}-{}", self.prefix, self.count);
            if !taken(&id) {
                return id;
            }
        }
    }
}

/// A chat's state over the host's send function (`useChatController`, RC-CHAT-CONTROLLER-1):
/// the messages with their streaming reply, stop, retry, errors, a queue of follow-ups,
/// approvals, questions, the reader's prompt history and uploads.
///
/// Each frame, poll it, draw the chat it sets up and hand the chat's response back:
///
/// ```ignore
/// controller.poll(ui.ctx());
/// let response = controller.chat("assistant", &participants).height(560.0).show(ui);
/// controller.apply(&response);
/// ```
pub struct ChatController {
    current_user: String,
    assistant: String,
    send_fn: ChatSendFn,
    upload_fn: Option<ChatUploadFn>,
    clock: Clock,
    failure_text: String,
    held_allowed: Option<Vec<String>>,
    shows_updates: bool,
    on_allowed_change: Option<AllowedChange>,
    wake: Wake,
    ids: Ids,
    serial: u64,

    messages: Vec<ChatMessageData>,
    conversation: String,
    pending: bool,
    reply_id: Option<String>,
    queue: Vec<ChatQueuedMessage>,
    attachments: Vec<AttachmentData>,
    own_allowed: Vec<String>,
    approval: approval::Levels,
    context: context::Room,
    session: session::Session,
    voice: voice::Voice,
    history: Vec<ComposerMessage>,

    run: Option<Run>,
    requests: Requests,
    continuations: Continuations,
    /// First events of unfinished calls, by reply then call id, in milliseconds.
    call_starts: HashMap<String, HashMap<String, i64>>,
    editing_queued: Option<String>,
    held_for_edit: bool,
    last_run: Option<LastRun>,
    uploads: HashMap<String, Upload>,
    /// The addresses of pasted pictures that left a file, let go at the next poll.
    released: Vec<String>,
    upload_reports: Receiver<(String, u64, UploadReport)>,
    upload_sender: Sender<(String, u64, UploadReport)>,
}

impl fmt::Debug for ChatController {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChatController")
            .field("current_user", &self.current_user)
            .field("assistant", &self.assistant)
            .field("messages", &self.messages.len())
            .field("pending", &self.pending)
            .field("queue", &self.queue)
            .field("attachments", &self.attachments)
            .field("voice", self.voice_status())
            .finish_non_exhaustive()
    }
}

impl ChatController {
    /// A controller for `current_user` (`currentUserId`) talking with `assistant`
    /// (`assistantId`), streaming each reply through `send`.
    pub fn new(
        current_user: impl Into<String>,
        assistant: impl Into<String>,
        send: impl FnMut(&[ChatMessageData], ChatSendContext) + 'static,
    ) -> Self {
        let random = std::collections::hash_map::RandomState::new();
        let mut ids = Ids::new(&random, jiff::Timestamp::now());
        let conversation = ids.next(|_| false);
        let (upload_sender, upload_reports) = mpsc::channel();
        Self {
            current_user: current_user.into(),
            assistant: assistant.into(),
            send_fn: Box::new(send),
            upload_fn: None,
            clock: Box::new(jiff::Timestamp::now),
            failure_text: strings::CHAT_REPLY_FAILED.to_owned(),
            held_allowed: None,
            shows_updates: true,
            on_allowed_change: None,
            wake: Wake::default(),
            ids,
            serial: 0,
            messages: Vec::new(),
            conversation,
            pending: false,
            reply_id: None,
            queue: Vec::new(),
            attachments: Vec::new(),
            own_allowed: Vec::new(),
            approval: approval::Levels::default(),
            context: context::Room::default(),
            session: session::Session::default(),
            voice: voice::Voice::default(),
            history: Vec::new(),
            run: None,
            requests: Requests::new(),
            continuations: Continuations::default(),
            call_starts: HashMap::new(),
            editing_queued: None,
            held_for_edit: false,
            last_run: None,
            uploads: HashMap::new(),
            released: Vec::new(),
            upload_reports,
            upload_sender,
        }
    }

    /// The conversation at first (`initialMessages`).
    #[must_use]
    pub fn messages_at_first(mut self, messages: Vec<ChatMessageData>) -> Self {
        reply::remember_requests(&mut self.requests, &messages);
        self.messages = messages;
        self.refresh_history();
        self
    }

    setters! {
        /// Uploads the files the reader attaches (`upload`); without it, the reader cannot attach
        /// files.
        #[must_use]
        upload(upload: impl FnMut(ChatFile, ChatUploadContext) + 'static)
            => upload_fn = Some(Box::new(upload));
        /// The wall clock that dates the messages the controller adds and times reasoning and tool
        /// calls (the provider's `getNow`); `jiff::Timestamp::now` by default. On the web without
        /// a clock of jiff's, give one.
        #[must_use]
        clock(clock: impl Fn() -> jiff::Timestamp + 'static) = Box::new(clock);
        /// Receives the tools the reader always allows when Always allow adds one
        /// (`onAlwaysAllowedChange`).
        #[must_use]
        on_always_allowed_change(change: impl FnMut(&[String]) + 'static)
            => on_allowed_change = Some(Box::new(change));
    }

    /// Holds the tools the reader always allows (`alwaysAllowed`, controlled), or `None` to
    /// let the controller keep them until [`ChatController::reset_conversation`].
    pub fn set_always_allowed(&mut self, tools: Option<Vec<String>>) {
        self.held_allowed = tools;
    }

    /// Shows the assistant's updates between its steps ([`ChatTextPart::update`]), as at first, or
    /// leaves them out of the chat, at any time (RC-CHAT-CONTROLLER-1.11). The conversation keeps
    /// them either way, so they come back in their place.
    ///
    /// [`ChatTextPart::update`]: crate::ChatTextPart::update
    pub fn set_shows_updates(&mut self, shown: bool) {
        self.shows_updates = shown;
    }

    /// Whether the chat shows the assistant's updates between its steps.
    pub fn shows_updates(&self) -> bool {
        self.shows_updates
    }

    /// The conversation, with its streaming reply.
    pub fn messages(&self) -> &[ChatMessageData] {
        &self.messages
    }

    /// Whether a reply is running (`isPending`).
    pub fn is_pending(&self) -> bool {
        self.pending
    }

    /// The messages waiting for the running reply to end.
    pub fn queue(&self) -> &[ChatQueuedMessage] {
        &self.queue
    }

    /// What the assistant is doing while its reply runs, such as `Searching recipes…`
    /// (`statusText`).
    pub fn status_text(&self) -> Option<&str> {
        if !self.pending {
            return None;
        }
        self.current_reply()?.status_text.as_deref()
    }

    /// The reader's messages, oldest first, for the composer's Up-arrow recall (`history`,
    /// RC-CHAT-CONTROLLER-1.6).
    pub fn history(&self) -> &[ComposerMessage] {
        &self.history
    }

    /// The files the composer holds for the next message.
    pub fn attachments(&self) -> &[AttachmentData] {
        &self.attachments
    }

    /// Identifies the conversation: it changes on every reset, even when the new one reuses
    /// every id (`sessionKey`).
    pub fn session_key(&self) -> &str {
        &self.conversation
    }

    /// The tools the reader always allows: the host's, else the controller's own.
    pub fn always_allowed(&self) -> &[String] {
        self.held_allowed.as_deref().unwrap_or(&self.own_allowed)
    }

    /// The reader's participant id.
    pub fn current_user(&self) -> &str {
        &self.current_user
    }

    /// The assistant's participant id.
    pub fn assistant(&self) -> &str {
        &self.assistant
    }

    /// A new id for a message, a file or the conversation, unlike any the conversation holds.
    fn new_id(&mut self) -> String {
        let (messages, queue) = (&self.messages, &self.queue);
        self.ids.next(|id| {
            messages.iter().any(|message| message.id == id)
                || queue.iter().any(|message| message.id == id)
                || self.voice.places.contains_key(id)
        })
    }

    fn now(&self) -> jiff::Timestamp {
        (self.clock)()
    }

    fn now_ms(&self) -> i64 {
        self.now().as_millisecond()
    }

    fn refresh_history(&mut self) {
        let next = chat_prompts(&self.messages, &self.current_user);
        if next != self.history {
            self.history = next;
        }
    }

    fn index_of(&self, id: &str) -> Option<usize> {
        self.messages.iter().rposition(|message| message.id == id)
    }

    fn message(&self, id: &str) -> Option<&ChatMessageData> {
        self.messages.iter().rev().find(|message| message.id == id)
    }

    /// A reply that failed for a reason the host did not give.
    fn failure(&self) -> ChatReplyOutcome {
        ChatReplyOutcome::Error(self.failure_text.clone())
    }

    fn message_mut(&mut self, id: &str) -> Option<&mut ChatMessageData> {
        self.messages
            .iter_mut()
            .rev()
            .find(|message| message.id == id)
    }
}

impl Drop for ChatController {
    /// Stops the running reply and the uploads and ends the voice session, as when the hook's component unmounts.
    #[expect(
        clippy::iter_over_hash_type,
        reason = "every upload stops; the order they stop in is not observable"
    )]
    fn drop(&mut self) {
        if let Some(run) = self.run.take() {
            run.shared.stop();
        }
        for upload in self.uploads.values() {
            upload.attempt.stop();
        }
        self.abandon_voice();
    }
}

#[cfg(test)]
mod tests {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::BuildHasherDefault;

    use super::*;

    // RC-CHAT-CONTROLLER-1.1: a random state that is the same on every start, as on the web,
    // still gives each session ids of its own.
    #[test]
    fn sessions_differ_without_a_random_source() {
        let fixed = BuildHasherDefault::<DefaultHasher>::default();
        let start = |ms| {
            let at = jiff::Timestamp::from_millisecond(ms).expect("a valid time");
            Ids::new(&fixed, at).prefix
        };
        assert_ne!(start(1_772_445_900_000), start(1_772_445_900_001));
    }
}
