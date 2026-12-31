//! What the host's functions receive: the channel a reply streams its events through, the
//! reader's responses it waits for, and the stop signal (`ChatSendContext`, `ChatUploadContext`,
//! RC-CHAT-CONTROLLER-1.2, RC-CHAT-CONTROLLER-3.1).
//!
//! Both contexts are `Send + Sync` and cheap to clone, so the host can stream from a thread, an
//! async task or its own frame loop; each event wakes the controller's [`egui::Context`].

use std::any::Any;
use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};

use crate::{
    ApprovalDecision, AttachmentData, ChatMessageData, ChatQuestionAnswer, ChatQuestionStatus,
    ChatStreamEvent, common::setters,
};

/// Streams the assistant's reply to the conversation, which ends with the reader's message
/// (`ChatSendFunction`): emit [`ChatStreamEvent`]s through the context, from anywhere, until
/// `Finish` or `Error`, or drop every clone of the context to end the reply as complete.
pub type ChatSendFn = Box<dyn FnMut(&[ChatMessageData], ChatSendContext)>;

/// Uploads a file the reader attaches (`ChatUploadFunction`): report progress through the
/// context and settle it with [`ChatUploadContext::complete`] or [`ChatUploadContext::fail`].
pub type ChatUploadFn = Box<dyn FnMut(ChatFile, ChatUploadContext)>;

/// Locks a mutex whose holder never panics mid-update: the data stays whole either way.
pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Wakes the frame loop when a reply or an upload changes (`request_repaint`).
#[derive(Clone, Default)]
pub(super) struct Wake(Arc<Mutex<Option<egui::Context>>>);

impl Wake {
    pub(super) fn set(&self, ctx: &egui::Context) {
        let mut slot = lock(&self.0);
        if slot.is_none() {
            *slot = Some(ctx.clone());
        }
    }

    pub(super) fn wake(&self) {
        if let Some(ctx) = lock(&self.0).as_ref() {
            ctx.request_repaint();
        }
    }
}

/// Callbacks to run once when a reply or an upload stops.
type StopCallbacks = Mutex<Vec<Box<dyn FnOnce() + Send>>>;

/// What takes the reader's steers into a running reply.
type SteerHandler = Box<dyn FnMut(&ChatMessageData) + Send>;

/// The stop signal both contexts share (`AbortSignal`).
#[derive(Default)]
struct Signal {
    stopped: AtomicBool,
    on_stop: StopCallbacks,
}

impl Signal {
    fn stop(&self) {
        if self.stopped.swap(true, Ordering::SeqCst) {
            return;
        }
        let callbacks = std::mem::take(&mut *lock(&self.on_stop));
        for callback in callbacks {
            callback();
        }
    }

    fn on_stop(&self, callback: Box<dyn FnOnce() + Send>) {
        let mut callbacks = lock(&self.on_stop);
        if self.stopped.load(Ordering::SeqCst) {
            drop(callbacks);
            callback();
        } else {
            callbacks.push(callback);
        }
    }
}

/// The reader's decision on an approval request, or their answers to a question card, as a
/// waiter receives it (`ChatReaderResponse`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatReaderResponse {
    /// A decision on a tool call (`ChatApprovalResponse`).
    Approval {
        /// Approved once, always, or denied.
        decision: ApprovalDecision,
        /// The reader's reason for a denial.
        reason: Option<String>,
        /// Approved without asking, because the reader always allows the tool.
        auto_approved: bool,
    },
    /// Answers to a question card, or its dismissal (`ChatQuestionResponse`).
    Question {
        /// `Answered` or `Dismissed`.
        status: ChatQuestionStatus,
        /// One answer per question when answered; empty when dismissed.
        answers: Vec<ChatQuestionAnswer>,
    },
}

/// The reply ended (stopped, failed, finished or replaced) before the reader responded: a
/// waiter's error (`AbortError`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChatReplyEnded;

impl fmt::Display for ChatReplyEnded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the reply ended")
    }
}

impl std::error::Error for ChatReplyEnded {}

/// What a waiter holds.
enum Slot {
    Waiting(Vec<Waker>),
    Done(Result<ChatReaderResponse, ChatReplyEnded>),
}

/// The state a running reply shares with its host.
pub(super) struct RunShared {
    signal: Signal,
    /// The reply ended: new waiters fail at once.
    ended: AtomicBool,
    waiters: Mutex<HashMap<String, Slot>>,
    settled: Condvar,
    wake: Wake,
    /// Takes the reader's steers while the reply runs, once the host gives one.
    steer: Mutex<Option<SteerHandler>>,
}

impl RunShared {
    pub(super) fn new(wake: Wake) -> Arc<Self> {
        Arc::new(Self {
            signal: Signal::default(),
            ended: AtomicBool::new(false),
            waiters: Mutex::new(HashMap::new()),
            settled: Condvar::new(),
            wake,
            steer: Mutex::new(None),
        })
    }

    /// Whether the host takes steers into the reply while it runs.
    pub(super) fn takes_steers(&self) -> bool {
        !self.ended.load(Ordering::SeqCst) && lock(&self.steer).is_some()
    }

    /// Hands the reader's steer to the host's handler, without holding the lock while it runs,
    /// so the handler may give the context another one.
    pub(super) fn steer(&self, message: &ChatMessageData) {
        let Some(mut handler) = lock(&self.steer).take() else {
            return;
        };
        handler(message);
        let mut slot = lock(&self.steer);
        if slot.is_none() {
            *slot = Some(handler);
        }
    }

    /// Hands the response to the waiter `id`, made now when the host has not asked yet; a waiter
    /// settles once.
    pub(super) fn resolve(&self, id: &str, response: ChatReaderResponse) {
        let mut waiters = lock(&self.waiters);
        let slot = waiters
            .entry(id.to_owned())
            .or_insert_with(|| Slot::Waiting(Vec::new()));
        if let Slot::Waiting(wakers) = slot {
            let wakers = std::mem::take(wakers);
            *slot = Slot::Done(Ok(response));
            drop(waiters);
            self.settled.notify_all();
            wakers.into_iter().for_each(Waker::wake);
        }
    }

    /// Ends the reply: every open waiter fails, and so does every later one, and the steer
    /// handler goes.
    #[expect(
        clippy::iter_over_hash_type,
        reason = "every waiter fails; the order they fail in is not observable"
    )]
    pub(super) fn end(&self) {
        self.ended.store(true, Ordering::SeqCst);
        let handler = lock(&self.steer).take();
        drop(handler);
        let mut wakers = Vec::new();
        for slot in lock(&self.waiters).values_mut() {
            if let Slot::Waiting(waiting) = slot {
                wakers.append(waiting);
                *slot = Slot::Done(Err(ChatReplyEnded));
            }
        }
        self.settled.notify_all();
        wakers.into_iter().for_each(Waker::wake);
    }

    /// Stops the reply: its signal fires, after which nothing it sends arrives.
    pub(super) fn stop(&self) {
        self.end();
        self.signal.stop();
    }
}

/// Wakes the interface once the last context is gone, whose next frame then sees the reply end.
struct WakeOnDrop(Wake);

impl Drop for WakeOnDrop {
    fn drop(&mut self) {
        self.0.wake();
    }
}

/// What the host's send function receives (`ChatSendContext`): where the reply's events go, the
/// stop signal and the reader's responses.
#[derive(Clone)]
pub struct ChatSendContext {
    events: Sender<ChatStreamEvent>,
    shared: Arc<RunShared>,
    level: Option<Arc<str>>,
    /// Declared after `events`, so the channel is closed by the time it wakes the interface.
    _last: Arc<WakeOnDrop>,
}

impl fmt::Debug for ChatSendContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChatSendContext")
            .field("stopped", &self.is_stopped())
            .finish_non_exhaustive()
    }
}

impl ChatSendContext {
    pub(super) fn new(
        events: Sender<ChatStreamEvent>,
        shared: Arc<RunShared>,
        level: Option<String>,
    ) -> Self {
        let last = Arc::new(WakeOnDrop(shared.wake.clone()));
        Self {
            events,
            shared,
            level: level.map(Arc::from),
            _last: last,
        }
    }

    /// The approval level in force when the reply started, by id; none without
    /// [levels](crate::ChatController::approval_levels) (RC-CHAT-CONTROLLER-5.2).
    pub fn approval_level(&self) -> Option<&str> {
        self.level.as_deref()
    }

    /// Streams one event into the reply; `false` once the reply has ended, when the event is
    /// dropped. `Finish` or `Error` ends it.
    pub fn emit(&self, event: ChatStreamEvent) -> bool {
        if self.shared.ended.load(Ordering::SeqCst) {
            return false;
        }
        let sent = self.events.send(event).is_ok();
        self.shared.wake.wake();
        sent
    }

    /// Whether the reader stopped the reply, or it failed or was replaced (`signal.aborted`).
    pub fn is_stopped(&self) -> bool {
        self.shared.signal.stopped.load(Ordering::SeqCst)
    }

    /// Runs `callback` once when the reply stops, fails or is replaced; at once if it already
    /// has (`signal.addEventListener('abort')`). A reply that finishes runs none.
    pub fn on_stop(&self, callback: impl FnOnce() + Send + 'static) {
        self.shared.signal.on_stop(Box::new(callback));
    }

    /// Takes the reader's steers into this reply while it runs (`onSteer`,
    /// RC-CHAT-CONTROLLER-1.9): from now on, Steer and Send now insert the reader's message into
    /// the conversation without stopping the reply, hand it to `handler`, and the reply's events
    /// stream on into a new reply after it. Calls and reasoning the reply started before go on
    /// where they are. `handler` runs on the thread that applies the reader's action, and should
    /// only pass the message on, such as to the agent's own input. A later handler replaces this
    /// one; once the reply ends, none runs.
    pub fn on_steer(&self, handler: impl FnMut(&ChatMessageData) + Send + 'static) {
        if self.shared.ended.load(Ordering::SeqCst) {
            return;
        }
        *lock(&self.shared.steer) = Some(Box::new(handler));
    }

    /// The reader's response to the approval request or question `id` that the stream asked
    /// with `awaits: true` (`waitFor`); it fails once the reply ends without one.
    pub fn wait_for(&self, id: impl Into<String>) -> ChatWaiter {
        let id = id.into();
        let mut waiters = lock(&self.shared.waiters);
        if self.shared.ended.load(Ordering::SeqCst) && !waiters.contains_key(&id) {
            waiters.insert(id.clone(), Slot::Done(Err(ChatReplyEnded)));
        }
        waiters
            .entry(id.clone())
            .or_insert_with(|| Slot::Waiting(Vec::new()));
        drop(waiters);
        ChatWaiter {
            id,
            shared: Arc::clone(&self.shared),
        }
    }
}

/// The reader's response to one request, as it arrives (`waitFor`'s promise): poll it with
/// [`ChatWaiter::try_take`], block a thread on [`ChatWaiter::wait`], or `.await` it.
#[derive(Clone)]
pub struct ChatWaiter {
    id: String,
    shared: Arc<RunShared>,
}

impl fmt::Debug for ChatWaiter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChatWaiter")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl ChatWaiter {
    /// The response or the reply's end, once either has come; `None` while the reader has not
    /// responded.
    pub fn try_take(&self) -> Option<Result<ChatReaderResponse, ChatReplyEnded>> {
        match lock(&self.shared.waiters).get(&self.id) {
            Some(Slot::Done(result)) => Some(result.clone()),
            _ => None,
        }
    }

    /// Blocks the thread until the reader responds or the reply ends. Never call it on the
    /// thread that draws the chat.
    ///
    /// # Errors
    ///
    /// [`ChatReplyEnded`] when the reply ended first.
    pub fn wait(&self) -> Result<ChatReaderResponse, ChatReplyEnded> {
        let mut waiters = lock(&self.shared.waiters);
        loop {
            if let Some(Slot::Done(result)) = waiters.get(&self.id) {
                return result.clone();
            }
            waiters = self
                .shared
                .settled
                .wait(waiters)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

impl Future for ChatWaiter {
    type Output = Result<ChatReaderResponse, ChatReplyEnded>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut waiters = lock(&self.shared.waiters);
        match waiters
            .entry(self.id.clone())
            .or_insert_with(|| Slot::Waiting(Vec::new()))
        {
            Slot::Done(result) => Poll::Ready(result.clone()),
            Slot::Waiting(wakers) => {
                if !wakers.iter().any(|waker| waker.will_wake(cx.waker())) {
                    wakers.push(cx.waker().clone());
                }
                Poll::Pending
            }
        }
    }
}

/// A file the reader attaches, for the host's upload function (`File`).
#[derive(Clone, Default)]
pub struct ChatFile {
    /// The file's name.
    pub name: String,
    /// Its media type; empty when unknown, when its name's extension tells its kind.
    pub media_type: String,
    /// Its size in bytes.
    pub size: Option<u64>,
    /// The file egui reports dropped, to read its contents from.
    pub dropped: Option<egui::DroppedFileHandle>,
    /// The host's own handle, such as the path its file chooser picked.
    pub data: Option<Arc<dyn Any + Send + Sync>>,
    /// An image to show for the file while it uploads, such as the address the composer gives a
    /// pasted picture (RC-MESSAGE-COMPOSER-3.12).
    pub thumbnail_url: Option<String>,
    /// An image's width and height in pixels.
    pub dimensions: Option<egui::Vec2>,
}

impl fmt::Debug for ChatFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChatFile")
            .field("name", &self.name)
            .field("media_type", &self.media_type)
            .field("size", &self.size)
            .field("dropped", &self.dropped)
            .field("thumbnail_url", &self.thumbnail_url)
            .field("dimensions", &self.dimensions)
            .finish_non_exhaustive()
    }
}

impl ChatFile {
    /// A file `name`.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    setters! {
        /// Its media type.
        #[must_use]
        media_type(media_type: impl Into<String>) = media_type.into();
        /// Its size in bytes.
        #[must_use]
        size(size: u64) = Some(size);
        /// The host's own handle to the file.
        #[must_use]
        data(data: Arc<dyn Any + Send + Sync>) = Some(data);
        /// An image to show for the file before the host stores it.
        #[must_use]
        thumbnail_url(url: impl Into<String>) = Some(url.into());
        /// An image's width and height in pixels.
        #[must_use]
        dimensions(dimensions: egui::Vec2) = Some(dimensions);
    }

    /// The attachment `id` for the file: its name, type, size, and the thumbnail and dimensions
    /// it shows before the host stores it (RC-CHAT-CONTROLLER-3.6). Set its upload status while
    /// the host uploads it.
    pub fn attachment(&self, id: impl Into<String>) -> AttachmentData {
        AttachmentData {
            size: self.size,
            thumbnail_url: self.thumbnail_url.clone(),
            dimensions: self.dimensions,
            ..AttachmentData::new(id, &self.name, &self.media_type)
        }
    }

    /// A file dropped on the chat, named by its path's last part.
    pub fn from_dropped(file: egui::DroppedFileHandle) -> Self {
        let name = file
            .path()
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        Self {
            name,
            dropped: Some(file),
            ..Self::default()
        }
    }
}

/// The uploaded file's metadata, merged into the attachment (`ChatUploadResult`); the controller
/// owns its id and upload status.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatUploadResult {
    /// Identifies the stored file (`remoteId`).
    pub remote_id: Option<String>,
    /// A name in place of the file's.
    pub name: Option<String>,
    /// A media type in place of the file's.
    pub media_type: Option<String>,
    /// Its size in bytes.
    pub size: Option<u64>,
    /// Where it opens.
    pub url: Option<String>,
    /// Its thumbnail.
    pub thumbnail_url: Option<String>,
    /// An image's size.
    pub dimensions: Option<egui::Vec2>,
}

impl ChatUploadResult {
    pub(super) fn merge_into(self, file: &mut AttachmentData) {
        if self.remote_id.is_some() {
            file.remote_id = self.remote_id;
        }
        if let Some(name) = self.name {
            file.name = name;
        }
        if let Some(media_type) = self.media_type {
            file.media_type = media_type;
        }
        if self.size.is_some() {
            file.size = self.size;
        }
        if self.url.is_some() {
            file.url = self.url;
        }
        if self.thumbnail_url.is_some() {
            file.thumbnail_url = self.thumbnail_url;
        }
        if self.dimensions.is_some() {
            file.dimensions = self.dimensions;
        }
    }
}

/// What an upload reports.
#[derive(Debug)]
pub(super) enum UploadReport {
    Progress(f32),
    Complete(ChatUploadResult),
    /// Failed, with the reason; also when every context was dropped unsettled.
    Failed(Option<String>),
}

/// One attempt to upload a file, which its contexts share.
pub(super) struct UploadAttempt {
    pub(super) id: String,
    pub(super) serial: u64,
    reports: Sender<(String, u64, UploadReport)>,
    settled: AtomicBool,
    signal: Signal,
    wake: Wake,
}

impl UploadAttempt {
    pub(super) fn new(
        id: String,
        serial: u64,
        reports: Sender<(String, u64, UploadReport)>,
        wake: Wake,
    ) -> Arc<Self> {
        Arc::new(Self {
            id,
            serial,
            reports,
            settled: AtomicBool::new(false),
            signal: Signal::default(),
            wake,
        })
    }

    pub(super) fn stop(&self) {
        self.settled.store(true, Ordering::SeqCst);
        self.signal.stop();
    }

    fn report(&self, report: UploadReport) {
        if self.signal.stopped.load(Ordering::SeqCst) {
            return;
        }
        let settles = !matches!(report, UploadReport::Progress(_));
        if settles && self.settled.swap(true, Ordering::SeqCst) {
            return;
        }
        if !settles && self.settled.load(Ordering::SeqCst) {
            return;
        }
        // A controller that is gone has nobody to wake.
        if self
            .reports
            .send((self.id.clone(), self.serial, report))
            .is_ok()
        {
            self.wake.wake();
        }
    }
}

/// The host's hold on an attempt, which its contexts share.
struct UploadHandle(Arc<UploadAttempt>);

impl Drop for UploadHandle {
    fn drop(&mut self) {
        // An upload whose host let go without settling it failed: Retry can try again.
        self.0.report(UploadReport::Failed(None));
    }
}

/// What the host's upload function receives (`ChatUploadContext`): progress and the outcome go
/// back through it, and its stop signal fires when the reader removes the file.
#[derive(Clone)]
pub struct ChatUploadContext {
    handle: Arc<UploadHandle>,
}

impl fmt::Debug for ChatUploadContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChatUploadContext")
            .field("id", &self.attempt().id)
            .field("stopped", &self.is_stopped())
            .finish_non_exhaustive()
    }
}

impl ChatUploadContext {
    pub(super) fn new(attempt: Arc<UploadAttempt>) -> Self {
        Self {
            handle: Arc::new(UploadHandle(attempt)),
        }
    }

    fn attempt(&self) -> &UploadAttempt {
        &self.handle.0
    }

    /// Reports the uploaded share, from 0 to 1 (`onProgress`).
    pub fn progress(&self, progress: f32) {
        self.attempt()
            .report(UploadReport::Progress(progress.clamp(0.0, 1.0)));
    }

    /// The file is uploaded, with what the host stored (the promise resolves).
    pub fn complete(&self, result: ChatUploadResult) {
        self.attempt().report(UploadReport::Complete(result));
    }

    /// The upload failed, with the reason to show (the promise rejects). Dropping every clone
    /// of the context without settling it fails the upload too.
    pub fn fail(&self, reason: Option<String>) {
        self.attempt().report(UploadReport::Failed(reason));
    }

    /// Whether the reader removed the file or the conversation was replaced (`signal.aborted`).
    pub fn is_stopped(&self) -> bool {
        self.attempt().signal.stopped.load(Ordering::SeqCst)
    }

    /// Runs `callback` once when the upload is stopped; at once if it already is.
    pub fn on_stop(&self, callback: impl FnOnce() + Send + 'static) {
        self.attempt().signal.on_stop(Box::new(callback));
    }
}
