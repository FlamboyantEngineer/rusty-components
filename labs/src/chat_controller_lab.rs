//! The chat controller lab: an assistant chat whose conversation, replies, queue, approvals,
//! questions, recall history and uploads a `ChatController` keeps, over a scripted service that
//! streams one event every 60 ms from the lab's frame loop.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use egui::Ui;
use rusty_components::{
    ApprovalDecision, ChatController, ChatFile, ChatMessageData, ChatParticipant, ChatPreset,
    ChatQuestionItem, ChatQuestionOption, ChatReaderResponse, ChatSendContext, ChatStreamEvent,
    ChatToolKind, ChatUploadContext, ChatUploadResult, ChatWaiter, QuestionSelection, Switch,
    ToolCallEvent,
};

use crate::section::{caption, section};

/// 2026-03-02 10:05 UTC, in seconds: the lab's wall clock starts here.
const LAB_START: f64 = 1_772_445_900.0;
/// One scripted event every 60 ms.
const STEP: f64 = 0.06;
/// A file takes a second and a half to upload.
const UPLOAD_TIME: f64 = 1.5;

/// One step of the lab service's script.
enum Step {
    Emit(ChatStreamEvent),
    /// Waits for the reader's decision on the call, then reports its result or its denial.
    AwaitApproval(String),
    /// Waits for the reader's answers to the card, then goes on.
    AwaitAnswers(String),
}

/// A reply the lab service streams.
struct Reply {
    context: ChatSendContext,
    script: VecDeque<Step>,
    next: f64,
    waiter: Option<ChatWaiter>,
}

/// A file the lab service uploads.
struct Upload {
    context: ChatUploadContext,
    name: String,
    started: f64,
}

/// What the lab service holds between frames.
#[derive(Default)]
struct Service {
    replies: Vec<Reply>,
    uploads: Vec<Upload>,
    /// The lab's time, for the scripted service and the controller's clock.
    now: f64,
    files: usize,
}

/// The controller lab's state.
pub struct ControllerLab {
    controller: ChatController,
    service: Rc<RefCell<Service>>,
    clock: Rc<Cell<f64>>,
    hold: bool,
    allowed: Vec<String>,
}

impl std::fmt::Debug for ControllerLab {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ControllerLab").finish_non_exhaustive()
    }
}

fn words(text: &str) -> impl Iterator<Item = Step> + '_ {
    text.split_inclusive(' ')
        .map(|word| Step::Emit(ChatStreamEvent::TextDelta(word.to_owned())))
}

fn tool(id: &str, name: &str, target: &str, kind: ChatToolKind) -> ChatStreamEvent {
    ChatStreamEvent::ToolCall(ToolCallEvent {
        id: id.to_owned(),
        name: name.to_owned(),
        target: Some(target.to_owned()),
        kind: Some(kind),
        args: Some(format!("{{\"path\":\"{target}\"}}")),
        ..ToolCallEvent::default()
    })
}

fn result(id: &str, text: &str) -> ChatStreamEvent {
    ChatStreamEvent::ToolResult {
        id: id.to_owned(),
        result: Some(text.to_owned()),
        error: None,
        duration_ms: None,
    }
}

/// The service's script for a reply to the conversation, by the words of its last message.
fn script(messages: &[ChatMessageData], turn: usize) -> VecDeque<Step> {
    let last = messages.last();
    let asked = last
        .map(|message| {
            message
                .parts
                .iter()
                .filter_map(|part| match part {
                    rusty_components::ChatPart::Text(text) => Some(text.text.to_lowercase()),
                    _ => None,
                })
                .collect::<String>()
        })
        .unwrap_or_default();
    let mut steps = VecDeque::new();
    // A continuation: the reply ends the conversation once the reader answered its card.
    if last.is_some_and(|message| message.author_id.as_deref() == Some("assistant")) {
        steps.extend(words(
            "Thanks, Saturday it is. I will plan the walk around the tide.",
        ));
        steps.push_back(Step::Emit(ChatStreamEvent::Finish));
        return steps;
    }
    let thinking = format!("think-{turn}");
    steps.push_back(Step::Emit(ChatStreamEvent::ReasoningDelta {
        id: thinking.clone(),
        text: "The reader wants a plan; check the notes first.".to_owned(),
    }));
    steps.extend((0..8).map(|_| Step::Emit(ChatStreamEvent::Status("Thinking…".to_owned()))));
    steps.push_back(Step::Emit(ChatStreamEvent::ReasoningEnd {
        id: thinking,
        duration_ms: None,
    }));
    steps.push_back(Step::Emit(ChatStreamEvent::Status(String::new())));
    if asked.contains("delete") || asked.contains("remove") {
        let id = format!("delete-{turn}");
        steps.push_back(Step::Emit(tool(
            &id,
            "delete_file",
            "old-route.txt",
            ChatToolKind::Edit,
        )));
        steps.push_back(Step::Emit(ChatStreamEvent::ApprovalRequest {
            id: id.clone(),
            scope_label: Some("Deleting files".to_owned()),
            awaits: true,
        }));
        steps.push_back(Step::AwaitApproval(id));
        steps.extend(words("Done: the old route is gone from the notes."));
    } else if asked.contains("day") || asked.contains("when") {
        let id = format!("card-{turn}");
        steps.extend(words("One question first. "));
        steps.push_back(Step::Emit(ChatStreamEvent::Question {
            id: id.clone(),
            questions: vec![ChatQuestionItem {
                options: vec![
                    ChatQuestionOption::new("sat", "Saturday"),
                    ChatQuestionOption::new("sun", "Sunday"),
                ],
                ..ChatQuestionItem::new("day", "Which day suits you?", QuestionSelection::Single)
            }],
            awaits: true,
        }));
        steps.push_back(Step::AwaitAnswers(id));
        steps.extend(words(
            "Thanks, I will plan the walk around that day's tide.",
        ));
    } else {
        let id = format!("search-{turn}");
        steps.push_back(Step::Emit(tool(
            &id,
            "search_notes",
            "coastal path",
            ChatToolKind::Search,
        )));
        steps.extend(
            (0..16).map(|_| Step::Emit(ChatStreamEvent::Status("Searching the notes…".to_owned()))),
        );
        steps.push_back(Step::Emit(result(&id, "3 notes")));
        steps.push_back(Step::Emit(ChatStreamEvent::Status(String::new())));
        steps.extend(words(
            "The coastal path is about twelve kilometres a day, with a café at each end. ",
        ));
        if asked.contains("fail") {
            steps.push_back(Step::Emit(ChatStreamEvent::Error(
                "The trail service did not answer.".to_owned(),
            )));
            return steps;
        }
        steps.extend(words(
            "Start early to catch the low tide at the second cove.",
        ));
        if asked.contains("thank") {
            steps.push_back(Step::Emit(ChatStreamEvent::Reaction {
                emoji: "❤️".to_owned(),
                message_id: None,
                reacted: true,
            }));
        }
    }
    steps.push_back(Step::Emit(ChatStreamEvent::Finish));
    steps
}

impl ControllerLab {
    fn new() -> Self {
        let service = Rc::new(RefCell::new(Service::default()));
        let clock = Rc::new(Cell::new(0.0));
        let sends = Rc::clone(&service);
        let uploads = Rc::clone(&service);
        let time = Rc::clone(&clock);
        let mut turn = 0;
        let controller = ChatController::new("me", "assistant", move |messages, context| {
            turn += 1;
            let mut service = sends.borrow_mut();
            let next = service.now + 0.4;
            service.replies.push(Reply {
                context,
                script: script(messages, turn),
                next,
                waiter: None,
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
            let seconds = LAB_START + time.get();
            // The lab's clock never leaves jiff's range.
            #[allow(clippy::cast_possible_truncation, reason = "milliseconds of 2026 fit")]
            let millis = (seconds * 1000.0) as i64;
            jiff::Timestamp::from_millisecond(millis).unwrap_or(jiff::Timestamp::UNIX_EPOCH)
        })
        .messages_at_first(vec![ChatMessageData::new(
            "welcome",
            Some("assistant"),
            "2026-03-02T10:00:00Z",
            vec![rusty_components::ChatPart::text(
                "Hello! Ask me about the coastal walk. Try “delete the old route” for an approval, \
                 “which day?” for a question, “fail” for an error to retry, and attach a file.",
            )],
        )]);
        Self {
            controller,
            service,
            clock,
            hold: false,
            allowed: Vec::new(),
        }
    }

    /// Plays the service's scripts and uploads up to `now`.
    fn tick(&mut self, now: f64) {
        self.clock.set(now);
        let mut service = self.service.borrow_mut();
        service.now = now;
        for upload in &service.uploads {
            if upload.context.is_stopped() {
                continue;
            }
            let share = ((now - upload.started) / UPLOAD_TIME).min(1.0);
            #[allow(clippy::cast_possible_truncation, reason = "a share from 0 to 1")]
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
            while now >= reply.next {
                if let Some(waiter) = &reply.waiter {
                    match waiter.try_take() {
                        None => break,
                        Some(Ok(ChatReaderResponse::Approval {
                            decision: ApprovalDecision::Denied,
                            ..
                        })) => {
                            reply.script.retain(|step| !matches!(step, Step::Emit(_)));
                            reply
                                .script
                                .extend(words("All right, I left the old route."));
                            reply.script.push_back(Step::Emit(ChatStreamEvent::Finish));
                        }
                        Some(_) => {}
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
                    Step::AwaitApproval(id) => {
                        reply.waiter = Some(reply.context.wait_for(id.clone()));
                        reply.script.push_front(Step::Emit(result(&id, "Deleted")));
                    }
                    Step::AwaitAnswers(id) => {
                        reply.waiter = Some(reply.context.wait_for(id));
                    }
                }
            }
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

/// The chat controller lab.
pub fn chat_controller(ui: &mut Ui, lab: &mut Option<ControllerLab>) {
    let lab = lab.get_or_insert_with(ControllerLab::new);
    let now = ui.input(|input| input.time);
    lab.tick(now);
    if lab.busy() {
        ui.ctx().request_repaint();
    }
    section(
        ui,
        "Assistant chat over a controller",
        "useChatController's port: the controller keeps the conversation, folds each reply the host streams through its send context, queues messages sent while a reply runs (steer, edit, move or remove them), dismisses a waiting question when the reader sends instead, and lists the reader's messages for Up-arrow recall. Ask anything for a search and an answer; “delete the old route” asks to approve a call (Always allow skips the next ask); “which day?” asks a question card; “fail” fails the reply for Retry; “thanks” earns a reaction. Attach files with the paperclip: each uploads for a second and a half, and the next message carries the uploaded ones. New chat resets the conversation.",
        |ui| {
            let people = [
                ChatParticipant::new("me", "Sam Rivera"),
                ChatParticipant::assistant("assistant", "Trip planner"),
            ];
            lab.controller.poll(ui.ctx());
            let response = lab
                .controller
                .chat("lab-chat-controller", &people)
                .conversation("walk")
                .preset(ChatPreset::Assistant)
                .now(LAB_START + now)
                .height(560.0)
                .placeholder("Ask the planner")
                .replies(true)
                .new_chat_button(true)
                .label("Conversation with the trip planner")
                .composer_start_controls(|ui, controls| {
                    controls.attach(ui);
                })
                .show(ui);
            lab.controller.apply(&response);
            if response.attach {
                let mut service = lab.service.borrow_mut();
                service.files += 1;
                let name = format!("trail-notes-{}.txt", service.files);
                drop(service);
                lab.controller.attach(vec![
                    ChatFile::new(name).media_type("text/plain").size(2_048),
                ]);
            }
            if response.new_chat {
                lab.controller.reset_conversation(Vec::new());
            }
            if let Some((id, change)) = &response.reacted {
                let (id, change) = (id.clone(), change.clone());
                lab.controller.update_messages(move |messages| {
                    rusty_components::set_message_reaction(messages, &id, &change);
                });
            }
            ui.add(Switch::new(&mut lab.hold, "Hold the reply"));
            lab.allowed = lab.controller.always_allowed().to_vec();
            let count = lab.controller.messages().len();
            let state = format!(
                "{count} {} · {} · {} queued · {} to recall · always allowed: {}",
                if count == 1 { "message" } else { "messages" },
                if lab.controller.is_pending() {
                    "a reply runs"
                } else {
                    "idle"
                },
                lab.controller.queue().len(),
                lab.controller.history().len(),
                if lab.allowed.is_empty() {
                    "none".to_owned()
                } else {
                    lab.allowed.join(", ")
                },
            );
            caption(ui, &state);
            if let Some(status) = lab.controller.status_text() {
                caption(ui, &format!("Status: {status}"));
            }
        },
    );
}
