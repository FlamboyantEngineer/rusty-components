//! A scripted assistant for the chat labs: a `ChatController` over a service that plays a script
//! of stream events from the lab's frame loop, one step every 60 ms, as ui-components' labs fake
//! their agents with `useChatController` and timed generators.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

use egui::Ui;
use rusty_components::{
    ApprovalDecision, ChatController, ChatMessageData, ChatPart, ChatReaderResponse,
    ChatSendContext, ChatStreamEvent, ChatToolKind, ChatUploadContext, ChatUploadResult,
    ChatWaiter, ToolCallEvent,
};

/// One scripted event every 60 ms.
const STEP: f64 = 0.06;
/// A file takes a second and a half to upload.
const UPLOAD_TIME: f64 = 1.5;

/// One step of a scripted reply.
pub(crate) enum Step {
    /// Emits the event.
    Emit(ChatStreamEvent),
    /// Waits for the reader's decision on the call `id`, then goes on with `approved` or `denied`.
    AwaitApproval {
        id: String,
        approved: Vec<Step>,
        denied: Vec<Step>,
    },
    /// Waits for the reader's answers to the card `id`, then goes on.
    AwaitAnswers(String),
}

/// The words of `text` as text deltas, one per step.
pub(crate) fn words(text: &str) -> impl Iterator<Item = Step> + '_ {
    text.split_inclusive(' ')
        .map(|word| Step::Emit(ChatStreamEvent::TextDelta(word.to_owned())))
}

/// `count` steps that only repeat the status line, as a pause of `count` × 60 ms.
pub(crate) fn pause(status: &str, count: usize) -> impl Iterator<Item = Step> + '_ {
    (0..count).map(move |_| Step::Emit(ChatStreamEvent::Status(status.to_owned())))
}

/// A tool call starting.
pub(crate) fn tool(id: &str, name: &str, target: &str, kind: ChatToolKind) -> Step {
    Step::Emit(ChatStreamEvent::ToolCall(ToolCallEvent {
        id: id.to_owned(),
        name: name.to_owned(),
        target: Some(target.to_owned()),
        kind: Some(kind),
        args: Some(format!("{{\"target\":\"{target}\"}}")),
        ..ToolCallEvent::default()
    }))
}

/// A tool call's result.
pub(crate) fn result(id: &str, text: &str) -> Step {
    Step::Emit(ChatStreamEvent::ToolResult {
        id: id.to_owned(),
        result: Some(text.to_owned()),
        error: None,
        duration_ms: None,
    })
}

/// The text the reader wrote last, lower-cased: what a script answers.
pub(crate) fn last_words(messages: &[ChatMessageData]) -> String {
    messages
        .last()
        .map(|message| {
            message
                .parts
                .iter()
                .filter_map(|part| match part {
                    ChatPart::Text(text) => Some(text.text.to_lowercase()),
                    ChatPart::Reasoning(_)
                    | ChatPart::ToolCall(_)
                    | ChatPart::Question(_)
                    | ChatPart::Plan(_)
                    | ChatPart::Compaction(_)
                    | ChatPart::Sources(_)
                    | ChatPart::Files(_)
                    | ChatPart::Code(_)
                    | ChatPart::Diff(_)
                    | ChatPart::Custom(_) => None,
                })
                .collect::<String>()
        })
        .unwrap_or_default()
}

/// The reader's note as the agent reads it: its text, the names of its files and the options
/// an answered card chose, so a steer with a file or an answer alone still says something.
fn message_text(message: &ChatMessageData) -> String {
    let mut words = Vec::new();
    for part in &message.parts {
        match part {
            ChatPart::Text(text) => words.push(text.text.trim()),
            ChatPart::Files(files) => {
                words.extend(files.attachments.iter().map(|file| file.name.as_str()));
            }
            ChatPart::Question(card) => {
                for answer in &card.answers {
                    let options = card
                        .questions
                        .iter()
                        .filter(|item| item.id == answer.question_id)
                        .flat_map(|item| &item.options)
                        .filter(|option| answer.option_ids.contains(&option.id));
                    words.extend(options.map(|option| option.label.as_str()));
                    words.extend(answer.other_text.as_deref());
                }
            }
            ChatPart::Reasoning(_)
            | ChatPart::ToolCall(_)
            | ChatPart::Plan(_)
            | ChatPart::Compaction(_)
            | ChatPart::Sources(_)
            | ChatPart::Code(_)
            | ChatPart::Diff(_)
            | ChatPart::Custom(_) => {}
        }
    }
    words.join(" ")
}

/// The reader's steers a reply took while it ran, by text, as the host's agent reads them.
type Steers = Arc<Mutex<Vec<String>>>;

/// A reply the service streams.
struct Reply {
    context: ChatSendContext,
    script: VecDeque<Step>,
    next: f64,
    waiter: Option<(ChatWaiter, Vec<Step>, Vec<Step>)>,
    /// The steers it took and has not answered yet.
    steers: Steers,
}

/// A file the service uploads.
struct Upload {
    context: ChatUploadContext,
    name: String,
    started: f64,
}

/// What the service holds between frames.
#[derive(Default)]
struct Service {
    replies: Vec<Reply>,
    uploads: Vec<Upload>,
    /// The lab's time, for the scripts and the controller's clock.
    now: f64,
}

/// A controller with its scripted service and the lab's clock.
pub(crate) struct ScriptedAgent {
    pub(crate) controller: ChatController,
    service: Rc<RefCell<Service>>,
    clock: Rc<Cell<f64>>,
    /// Holds every reply where it is.
    pub(crate) hold: bool,
    /// Each new reply takes the reader's steers while it runs (`on_steer`); off, a steer waits
    /// first in the queue.
    pub(crate) takes_steers: Rc<Cell<bool>>,
    /// Wall-clock seconds the lab's time starts from.
    start: f64,
}

impl std::fmt::Debug for ScriptedAgent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScriptedAgent").finish_non_exhaustive()
    }
}

impl ScriptedAgent {
    /// `reader` talking with `assistant`, whose replies play `script`; the controller's clock
    /// starts at `start` (seconds since 1970) and uploads take a second and a half.
    pub(crate) fn new(
        reader: &str,
        assistant: &str,
        start: f64,
        messages: Vec<ChatMessageData>,
        mut script: impl FnMut(&[ChatMessageData], usize) -> VecDeque<Step> + 'static,
    ) -> Self {
        let service = Rc::new(RefCell::new(Service::default()));
        let clock = Rc::new(Cell::new(0.0));
        let sends = Rc::clone(&service);
        let uploads = Rc::clone(&service);
        let time = Rc::clone(&clock);
        let takes_steers = Rc::new(Cell::new(true));
        let takes = Rc::clone(&takes_steers);
        let mut turn = 0;
        let controller = ChatController::new(reader, assistant, move |messages, context| {
            turn += 1;
            let steers = Steers::default();
            if takes.get() {
                let inbox = Arc::clone(&steers);
                context.on_steer(move |message| {
                    let mut inbox = inbox.lock().unwrap_or_else(PoisonError::into_inner);
                    // A dismissed card says nothing to note.
                    let text = message_text(message);
                    inbox.push(if text.is_empty() {
                        "No answer".to_owned()
                    } else {
                        text
                    });
                });
            }
            let mut service = sends.borrow_mut();
            let next = service.now + 0.4;
            service.replies.push(Reply {
                context,
                script: script(messages, turn),
                next,
                waiter: None,
                steers,
            });
        })
        .upload(move |file, context| {
            let mut service = uploads.borrow_mut();
            let started = service.now;
            service.uploads.push(Upload {
                context,
                name: file.name,
                started,
            });
        })
        .clock(move || {
            let seconds = start + time.get();
            let millis = (seconds * 1000.0) as i64;
            jiff::Timestamp::from_millisecond(millis).unwrap_or(jiff::Timestamp::UNIX_EPOCH)
        })
        .messages_at_first(messages);
        Self {
            controller,
            service,
            clock,
            hold: false,
            takes_steers,
            start,
        }
    }

    /// The lab's time now, in seconds since 1970.
    pub(crate) fn now(&self) -> f64 {
        self.start + self.clock.get()
    }

    /// Plays the scripts and uploads up to this frame, polls the controller and keeps frames
    /// coming while anything runs.
    pub(crate) fn tick(&mut self, ui: &Ui) {
        let now = ui.input(|input| input.time);
        self.advance(now);
        self.controller.poll(ui.ctx());
        if self.busy() {
            ui.ctx().request_repaint();
        }
    }

    fn advance(&self, now: f64) {
        self.clock.set(now);
        let mut service = self.service.borrow_mut();
        service.now = now;
        for upload in &service.uploads {
            if upload.context.is_stopped() {
                continue;
            }
            let share = ((now - upload.started) / UPLOAD_TIME).min(1.0);
            upload.context.progress(share as f32);
            if share >= 1.0 {
                upload.context.complete(ChatUploadResult {
                    remote_id: Some(format!("stored-{}", upload.name)),
                    ..ChatUploadResult::default()
                });
            }
        }
        service
            .uploads
            .retain(|upload| now - upload.started < UPLOAD_TIME && !upload.context.is_stopped());
        if self.hold {
            return;
        }
        for reply in &mut service.replies {
            play(reply, now);
        }
        service
            .replies
            .retain(|reply| !reply.script.is_empty() && !reply.context.is_stopped());
    }

    fn busy(&self) -> bool {
        let service = self.service.borrow();
        !service.uploads.is_empty()
            || service
                .replies
                .iter()
                .any(|reply| reply.waiter.is_none() && !self.hold)
    }
}

/// Answers the steers `reply` took before its next step: it notes each one, then goes on with
/// its script where it was.
fn take_steers(reply: &mut Reply) {
    let steers = std::mem::take(&mut *reply.steers.lock().unwrap_or_else(PoisonError::into_inner));
    if steers.is_empty() {
        return;
    }
    let mut notes = VecDeque::new();
    for text in &steers {
        let text = text.trim_end_matches('.');
        let note = format!("Steered: **{text}**. I'll take that into account as I go on.\n\n");
        notes.extend(words(&note));
    }
    notes.append(&mut reply.script);
    reply.script = notes;
}

/// Plays `reply`'s steps due by `now`.
fn play(reply: &mut Reply, now: f64) {
    while now >= reply.next {
        if reply.waiter.is_none() {
            take_steers(reply);
        }
        if let Some((waiter, approved, denied)) = &mut reply.waiter {
            let next = match waiter.try_take() {
                None => break,
                Some(Ok(ChatReaderResponse::Approval {
                    decision: ApprovalDecision::Denied,
                    ..
                })) => std::mem::take(denied),
                Some(_) => std::mem::take(approved),
            };
            for step in next.into_iter().rev() {
                reply.script.push_front(step);
            }
            reply.waiter = None;
        }
        let Some(step) = reply.script.pop_front() else {
            break;
        };
        reply.next += STEP;
        match step {
            Step::Emit(event) => {
                reply.context.emit(event);
            }
            Step::AwaitApproval {
                id,
                approved,
                denied,
            } => {
                reply.waiter = Some((reply.context.wait_for(id), approved, denied));
            }
            Step::AwaitAnswers(id) => {
                reply.waiter = Some((reply.context.wait_for(id), Vec::new(), Vec::new()));
            }
        }
    }
}

/// ui-components' lab agent `answer`: a status, a thought, then the answer a word at a time.
pub(crate) fn answer_script(_messages: &[ChatMessageData], turn: usize) -> VecDeque<Step> {
    let thought = format!("answer-thought-{turn}");
    let mut steps = VecDeque::new();
    steps.push_back(Step::Emit(ChatStreamEvent::Status(
        "Looking up the trip notes…".to_owned(),
    )));
    steps.push_back(Step::Emit(ChatStreamEvent::ReasoningDelta {
        id: thought,
        text: "The reader wants a short, practical answer.".to_owned(),
    }));
    steps.extend(pause("Looking up the trip notes…", 8));
    steps.push_back(Step::Emit(ChatStreamEvent::Status(String::new())));
    steps.extend(words(
        "Take the morning train to the coast, walk the cliff path to the lighthouse and have \
         lunch at the harbour. The last ferry back leaves at six, so keep an eye on the time.",
    ));
    steps.push_back(Step::Emit(ChatStreamEvent::Finish));
    steps
}
