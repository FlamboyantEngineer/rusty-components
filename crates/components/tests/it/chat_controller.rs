//! Behaviour of the chat controller: a scripted host streams replies through the send context,
//! and the reader acts through the controller or through the chat it sets up.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use egui::accesskit::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    ApprovalDecision, AttachmentData, AttachmentStatus, ChatApprovalLevel, ChatCompactionPart,
    ChatContextUsage, ChatController, ChatControllerReaction, ChatFile, ChatMessageData,
    ChatOutgoingMessage, ChatPart, ChatParticipant, ChatPreset, ChatQuestionAnswer,
    ChatQuestionItem, ChatQuestionStatus, ChatQueueOperation, ChatReaderResponse, ChatReplyEnded,
    ChatRequestTarget, ChatResponse, ChatSendContext, ChatSendOptions, ChatStatus, ChatStreamEvent,
    ChatTextPart, ChatUploadContext, ChatUploadResult, CompactionStatus, Glyph, ToolCallEvent,
    ToolCallStatus, is_awaiting_reader,
};

use super::chat::click_composer;
use super::support::{Drive as _, window, window_of};

/// 2026-03-02 10:05 UTC, in milliseconds.
const START: i64 = 1_772_445_900_000;

type Calls = Rc<RefCell<Vec<(Vec<ChatMessageData>, ChatSendContext)>>>;
type Uploads = Rc<RefCell<Vec<(ChatFile, ChatUploadContext)>>>;

struct Fixture {
    controller: ChatController,
    calls: Calls,
    uploads: Uploads,
    clock: Rc<Cell<i64>>,
    ctx: egui::Context,
}

impl Fixture {
    fn new() -> Self {
        let calls = Calls::default();
        let uploads = Uploads::default();
        let clock = Rc::new(Cell::new(START));
        let sends = Rc::clone(&calls);
        let files = Rc::clone(&uploads);
        let now = Rc::clone(&clock);
        let controller = ChatController::new("me", "bot", move |messages, context| {
            sends.borrow_mut().push((messages.to_vec(), context));
        })
        .upload(move |file, context| files.borrow_mut().push((file, context)))
        .clock(move || jiff::Timestamp::from_millisecond(now.get()).expect("a valid time"));
        Self {
            controller,
            calls,
            uploads,
            clock,
            ctx: egui::Context::default(),
        }
    }

    /// The context of the `n`th reply the controller asked for.
    fn stream(&self, n: usize) -> ChatSendContext {
        self.calls.borrow()[n].1.clone()
    }

    /// The conversation the host received for the `n`th reply.
    fn sent(&self, n: usize) -> Vec<ChatMessageData> {
        self.calls.borrow()[n].0.clone()
    }

    fn emit(&mut self, n: usize, events: impl IntoIterator<Item = ChatStreamEvent>) {
        let stream = self.stream(n);
        for event in events {
            stream.emit(event);
        }
        self.controller.poll(&self.ctx);
    }

    fn send(&mut self, text: &str) {
        self.controller
            .send(outgoing(text), ChatSendOptions::default());
    }

    fn send_now(&mut self, text: &str) {
        self.controller
            .send_now(outgoing(text), ChatSendOptions::default());
    }

    fn last(&self) -> &ChatMessageData {
        self.controller.messages().last().expect("a message")
    }
}

fn outgoing(text: &str) -> ChatOutgoingMessage {
    ChatOutgoingMessage {
        text: text.to_owned(),
        ..ChatOutgoingMessage::default()
    }
}

fn text_of(message: &ChatMessageData) -> String {
    message
        .parts
        .iter()
        .filter_map(|part| {
            if let ChatPart::Text(text) = part {
                Some(text.text.as_str())
            } else {
                None
            }
        })
        .collect::<Vec<_>>()
        .join("|")
}

fn delta(text: &str) -> ChatStreamEvent {
    ChatStreamEvent::TextDelta(text.to_owned())
}

fn call(id: &str, name: &str) -> ChatStreamEvent {
    ChatStreamEvent::ToolCall(ToolCallEvent {
        id: id.to_owned(),
        name: name.to_owned(),
        ..ToolCallEvent::default()
    })
}

/// The call `id` ends with `text`.
fn result(id: &str, text: &str) -> ChatStreamEvent {
    ChatStreamEvent::ToolResult {
        id: id.to_owned(),
        result: Some(text.to_owned()),
        error: None,
        duration_ms: None,
    }
}

fn approval(id: &str, awaits: bool) -> ChatStreamEvent {
    ChatStreamEvent::ApprovalRequest {
        id: id.to_owned(),
        scope_label: None,
        awaits,
    }
}

fn question(id: &str, awaits: bool) -> ChatStreamEvent {
    ChatStreamEvent::Question {
        id: id.to_owned(),
        questions: vec![ChatQuestionItem::new(
            "q",
            "Which day?",
            rusty_components::QuestionSelection::None,
        )],
        awaits,
    }
}

/// The reader's answer to [`question`].
fn saturday() -> ChatQuestionAnswer {
    ChatQuestionAnswer {
        question_id: "q".to_owned(),
        option_ids: Vec::new(),
        other_text: Some("Saturday".to_owned()),
    }
}

fn target(message: &ChatMessageData, part: &str) -> ChatRequestTarget {
    ChatRequestTarget {
        message_id: message.id.clone(),
        part_id: part.to_owned(),
    }
}

fn call_status(message: &ChatMessageData, id: &str) -> ToolCallStatus {
    message
        .parts
        .iter()
        .find_map(|part| {
            if let ChatPart::ToolCall(tool) = part
                && tool.call.id == id
            {
                Some(tool.call.status)
            } else {
                None
            }
        })
        .expect("the call")
}

#[test]
fn rc_chat_controller_1_1_send_streams_the_reply_and_finishes() {
    let mut f = Fixture::new();
    f.send("Plan a walk");
    assert!(f.controller.is_pending());
    let messages = f.controller.messages();
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0].author_id.as_deref(), Some("me"));
    assert_eq!(text_of(&messages[0]), "Plan a walk");
    assert_eq!(messages[0].created_at, "2026-03-02T10:05:00Z");
    assert_eq!(messages[1].status, ChatStatus::Streaming);
    assert!(messages[1].parts.is_empty());
    assert!(messages[0].id.starts_with("chat-") && messages[0].id != messages[1].id);
    // The host receives the conversation ending with the reader's message.
    let sent = f.sent(0);
    assert_eq!(sent.len(), 1);
    assert_eq!(text_of(&sent[0]), "Plan a walk");
    f.emit(0, [delta("Start "), delta("early.")]);
    assert_eq!(text_of(f.last()), "Start early.");
    assert!(f.controller.is_pending());
    f.emit(0, [ChatStreamEvent::Finish]);
    assert!(!f.controller.is_pending());
    assert_eq!(f.last().status, ChatStatus::Complete);
    // Later events from that reply change nothing.
    assert!(!f.stream(0).emit(delta(" More.")));
    f.controller.poll(&f.ctx);
    assert_eq!(text_of(f.last()), "Start early.");
}

#[test]
fn rc_chat_controller_1_1_a_dropped_context_ends_the_reply() {
    let mut f = Fixture::new();
    f.send("Hello");
    f.emit(0, [delta("Hi.")]);
    f.calls.borrow_mut().clear();
    f.controller.poll(&f.ctx);
    assert!(!f.controller.is_pending());
    assert_eq!(f.last().status, ChatStatus::Complete);
}

#[test]
fn rc_chat_controller_1_1_blank_messages_send_nothing_unless_allowed() {
    let mut f = Fixture::new();
    f.send("   ");
    assert!(f.controller.messages().is_empty());
    f.controller
        .send(outgoing(""), ChatSendOptions { allows_empty: true });
    assert_eq!(f.controller.messages().len(), 2);
    assert!(f.controller.messages()[0].parts.is_empty());
}

#[test]
fn rc_chat_controller_1_2_status_line_while_it_runs() {
    let mut f = Fixture::new();
    f.send("Find a trail");
    f.emit(0, [ChatStreamEvent::Status("Searching trails…".to_owned())]);
    assert_eq!(f.controller.status_text(), Some("Searching trails…"));
    f.emit(0, [ChatStreamEvent::Finish]);
    assert_eq!(f.controller.status_text(), None);
}

#[test]
fn rc_chat_controller_1_3_stop_keeps_the_text_and_fires_the_signal() {
    let mut f = Fixture::new();
    f.send("Write a list");
    let stopped = Arc::new(AtomicBool::new(false));
    let seen = Arc::clone(&stopped);
    f.stream(0)
        .on_stop(move || seen.store(true, Ordering::SeqCst));
    f.emit(0, [delta("One, "), call("c1", "search")]);
    // An event received before Stop still lands.
    f.stream(0).emit(delta("two"));
    f.controller.stop();
    assert!(stopped.load(Ordering::SeqCst));
    assert!(f.stream(0).is_stopped());
    let reply = f.last();
    assert_eq!(reply.status, ChatStatus::Cancelled);
    assert_eq!(text_of(reply), "One, |two");
    assert_eq!(call_status(reply, "c1"), ToolCallStatus::Cancelled);
    assert!(!f.controller.is_pending());
}

#[test]
fn rc_chat_controller_1_3_stop_cannot_cancel_a_queued_successor() {
    let mut f = Fixture::new();
    f.send("First");
    f.send("Second");
    f.stream(0).emit(ChatStreamEvent::Finish);
    f.controller.stop();
    assert_eq!(f.controller.messages()[1].status, ChatStatus::Complete);
    assert!(!f.stream(1).is_stopped());
    assert!(f.controller.is_pending());
    f.emit(1, [delta("Second answer"), ChatStreamEvent::Finish]);
    assert_eq!(text_of(f.last()), "Second answer");
}

#[test]
fn rc_chat_controller_1_4_errors_and_retry_in_place() {
    let mut f = Fixture::new();
    f.send("Hello");
    f.emit(0, [delta("Partial"), ChatStreamEvent::Error(String::new())]);
    let failed = f.last().clone();
    assert_eq!(failed.status, ChatStatus::Error);
    assert_eq!(
        failed.error.as_deref(),
        Some("The reply could not be finished.")
    );
    assert!(f.controller.can_retry(&failed));
    assert!(!f.controller.can_retry(&f.controller.messages()[0]));
    // Retry names the failed reply only.
    f.controller.retry_message(Some("other"));
    assert_eq!(f.calls.borrow().len(), 1);
    f.controller.retry();
    assert_eq!(f.calls.borrow().len(), 2);
    assert!(f.controller.is_pending());
    let messages = f.controller.messages();
    assert_eq!(messages.len(), 2);
    assert_ne!(messages[1].id, failed.id);
    assert_eq!(messages[1].status, ChatStatus::Streaming);
    // The host gets the conversation before the failed reply.
    assert_eq!(f.sent(1).len(), 1);
    assert!(!f.controller.can_retry(&messages[1]));
}

#[test]
fn rc_chat_controller_1_4_retry_only_replaces_a_restored_assistant_reply() {
    for author in [Some("me"), Some("ana"), None, Some("bot")] {
        let mut h = harness();
        let mut failed = ChatMessageData::new(
            "m1",
            author,
            "2026-03-02T09:55:00Z",
            vec![ChatPart::text("Original text")],
        );
        failed.status = ChatStatus::Error;
        failed.error = Some("Offline".to_owned());
        h.state_mut()
            .fixture
            .controller
            .reset_conversation(vec![failed]);
        h.run_steps(4);
        if author == Some("bot") {
            h.click(Role::Button, "Retry").run_steps(3);
            assert_eq!(h.state().fixture.calls.borrow().len(), 1);
        } else {
            assert!(!h.shows(Role::Button, "Retry"));
            let f = &mut h.state_mut().fixture;
            f.controller.retry();
            assert_eq!(f.calls.borrow().len(), 0);
            assert_eq!(text_of(f.last()), "Original text");
            assert_eq!(f.last().id, "m1");
        }
    }
}

#[test]
fn rc_chat_controller_1_5_queue_goes_out_in_order() {
    let mut f = Fixture::new();
    f.send("First");
    f.send("Second");
    f.send("Third");
    assert_eq!(f.controller.queue().len(), 2);
    assert_eq!(f.controller.messages().len(), 2);
    f.emit(0, [ChatStreamEvent::Finish]);
    assert_eq!(f.controller.queue().len(), 1);
    assert_eq!(text_of(&f.sent(1)[2]), "Second");
    // A stopped reply holds the queue.
    f.controller.stop();
    assert_eq!(f.controller.queue().len(), 1);
    assert_eq!(f.calls.borrow().len(), 2);
    // The next message joins the end and the first queued one goes out.
    f.send("Fourth");
    assert_eq!(text_of(&f.sent(2)[4]), "Third");
    assert_eq!(f.controller.queue()[0].text, "Fourth");
}

#[test]
fn rc_chat_controller_1_9_a_steer_waits_first_in_the_queue_without_a_handler() {
    let mut f = Fixture::new();
    f.send("First");
    f.send("Queued one");
    f.send("Queued two");
    let steered = f.controller.queue()[1].id.clone();
    f.emit(0, [delta("Working")]);
    f.controller.steer(&steered);
    // Nothing stops: the reply streams on, and the steer goes out first once it ends.
    assert!(!f.stream(0).is_stopped());
    assert_eq!(f.controller.messages()[1].status, ChatStatus::Streaming);
    assert_eq!(f.controller.queue()[0].text, "Queued two");
    // It is marked as waiting to steer, so its row shows a spinner (RC-CHAT-4.14).
    assert!(f.controller.queue()[0].steer);
    assert!(!f.controller.queue()[1].steer);
    f.send_now("Right now");
    assert!(!f.stream(0).is_stopped());
    assert_eq!(f.calls.borrow().len(), 1);
    assert_eq!(f.controller.queue()[0].text, "Right now");
    assert!(f.controller.queue()[0].steer);
    f.emit(0, [delta(" on"), ChatStreamEvent::Finish]);
    assert_eq!(text_of(&f.controller.messages()[1]), "Working on");
    assert_eq!(f.controller.messages()[1].status, ChatStatus::Complete);
    assert_eq!(text_of(&f.sent(1)[2]), "Right now");
    // It goes out as the next turn, not as a steer of the finished reply.
    assert!(!f.sent(1)[2].steer);
    f.emit(1, [ChatStreamEvent::Finish]);
    assert_eq!(text_of(&f.sent(2)[4]), "Queued two");
    f.emit(2, [ChatStreamEvent::Finish]);
    assert_eq!(text_of(&f.sent(3)[6]), "Queued one");
    // With no reply running, Send now goes out at once.
    f.emit(3, [ChatStreamEvent::Finish]);
    f.send_now("Idle");
    assert_eq!(text_of(&f.sent(4)[8]), "Idle");
}

/// Collects what the host's steer handler receives, by text.
fn take_steers(context: &ChatSendContext) -> Arc<std::sync::Mutex<Vec<String>>> {
    let steers = Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = Arc::clone(&steers);
    context.on_steer(move |message| {
        if let Ok(mut seen) = seen.lock() {
            seen.push(text_of(message));
        }
    });
    steers
}

fn steers_of(steers: &std::sync::Mutex<Vec<String>>) -> Vec<String> {
    steers.lock().map(|seen| seen.clone()).unwrap_or_default()
}

#[test]
fn rc_chat_controller_1_9_a_steer_goes_into_the_running_reply() {
    let mut f = Fixture::new();
    f.send("First");
    let steers = take_steers(&f.stream(0));
    f.emit(0, [delta("Looking"), call("c1", "search")]);
    f.send("Also check tomorrow");
    let id = f.controller.queue()[0].id.clone();
    f.controller.steer(&id);
    // The running call and the reply go on: nothing stops and no new reply is asked for.
    assert!(!f.stream(0).is_stopped());
    assert_eq!(f.calls.borrow().len(), 1);
    assert!(f.controller.is_pending());
    assert_eq!(f.controller.queue().len(), 0);
    assert_eq!(steers_of(&steers), ["Also check tomorrow"]);
    let messages = f.controller.messages();
    assert_eq!(messages.len(), 4);
    assert_eq!(messages[1].status, ChatStatus::Complete);
    assert_eq!(call_status(&messages[1], "c1"), ToolCallStatus::Running);
    assert_eq!(messages[2].author_id.as_deref(), Some("me"));
    assert_eq!(text_of(&messages[2]), "Also check tomorrow");
    assert_eq!(messages[3].status, ChatStatus::Streaming);
    // The call's result lands in the reply that started it; new text in the new reply.
    f.emit(0, [result("c1", "Sunny"), delta("Tomorrow too")]);
    let messages = f.controller.messages();
    assert_eq!(call_status(&messages[1], "c1"), ToolCallStatus::Succeeded);
    assert_eq!(text_of(&messages[1]), "Looking");
    assert_eq!(text_of(&messages[3]), "Tomorrow too");
    // Send now steers the same way.
    f.send_now("And Sunday");
    assert_eq!(steers_of(&steers), ["Also check tomorrow", "And Sunday"]);
    assert_eq!(f.controller.messages().len(), 6);
    f.emit(0, [delta("Sunday as well"), ChatStreamEvent::Finish]);
    let messages = f.controller.messages();
    assert_eq!(text_of(&messages[5]), "Sunday as well");
    assert!(
        messages
            .iter()
            .all(|message| message.status == ChatStatus::Complete)
    );
    assert!(!f.controller.is_pending());
    // The next reply receives the whole conversation, steers included.
    f.send("Thanks");
    assert_eq!(f.sent(1).len(), 7);
}

#[test]
fn rc_chat_controller_1_10_file_steers_prepare_before_delivery_and_retry_in_place() {
    let mut f = Fixture::new();
    f.send("Start");
    f.emit(0, [call("c1", "search")]);
    let (sent, received) = std::sync::mpsc::channel();
    f.stream(0).on_steer(move |message| {
        sent.send(message.clone()).expect("listening");
    });
    f.send("Later");
    f.controller.attach(vec![
        ChatFile::new("preview.png"),
        ChatFile::new("later.txt"),
    ]);
    f.uploads.borrow()[0].1.complete(ChatUploadResult {
        remote_id: Some("picture".to_owned()),
        ..ChatUploadResult::default()
    });
    f.controller.poll(&f.ctx);
    let files = f.controller.attachments().to_vec();
    let result = f.controller.try_send_now(
        ChatOutgoingMessage {
            attachments: files,
            ..outgoing("")
        },
        ChatSendOptions::default(),
        |row| {
            assert_eq!(row.attachments.len(), 1);
            assert_eq!(row.attachments[0].remote_id.as_deref(), Some("picture"));
            Err("unavailable")
        },
    );
    assert_eq!(result, Err("unavailable"));
    assert_eq!(f.controller.attachments()[0].name, "later.txt");
    let queued = f.controller.queue().to_vec();
    // The refused steer waits first, ahead of the message queued before it.
    assert_eq!(queued[1].text, "Later");
    let id = &queued[0].id;
    assert_eq!(f.controller.try_steer(id, |_| Err("busy")), Err("busy"));
    assert_eq!(f.controller.queue(), queued);
    assert_eq!(f.controller.messages().len(), 2);
    assert_eq!(
        received.try_recv().unwrap_err(),
        std::sync::mpsc::TryRecvError::Empty
    );
    f.controller
        .try_steer(id, |row| {
            assert_eq!(row, &queued[0]);
            Ok::<_, ()>(())
        })
        .expect("ready");
    let delivered = received.try_recv().expect("file-only steer");
    assert_eq!(&delivered.id, id);
    assert!(
        matches!(delivered.parts.as_slice(), [ChatPart::Files(files)] if files.attachments == queued[0].attachments)
    );
    assert_eq!(f.controller.queue(), &queued[1..]);
    f.controller
        .try_send_now(outgoing("Next"), ChatSendOptions::default(), |row| {
            assert_eq!(row.text, "Next");
            Ok::<_, ()>(())
        })
        .expect("ready");
    assert_eq!(text_of(&received.try_recv().expect("next steer")), "Next");
    assert_eq!(
        received.try_recv().unwrap_err(),
        std::sync::mpsc::TryRecvError::Empty
    );
    assert_eq!(
        call_status(&f.controller.messages()[1], "c1"),
        ToolCallStatus::Running
    );
    assert!(!f.stream(0).is_stopped());
    assert_eq!(f.calls.borrow().len(), 1);
}

#[test]
fn rc_chat_controller_1_10_only_prepares_eligible_steers() {
    let mut f = Fixture::new();
    let options = ChatSendOptions::default();
    assert_eq!(
        f.controller
            .try_send_now(outgoing("Start"), options, |_| Err("idle")),
        Ok(())
    );
    // Without a steer handler a steer only waits first in the queue: nothing to prepare.
    assert_eq!(
        f.controller
            .try_send_now(outgoing("Now"), options, |_| Err("no handler")),
        Ok(())
    );
    let now = f.controller.queue()[0].id.clone();
    assert_eq!(f.controller.try_steer(&now, |_| Err("no handler")), Ok(()));
    assert_eq!(f.controller.queue()[0].id, now);
    f.stream(0).on_steer(|_| {});
    assert_eq!(
        f.controller
            .try_send_now(outgoing(""), options, |_| Err("blank")),
        Ok(())
    );
    assert_eq!(f.controller.try_steer("gone", |_| Err("missing")), Ok(()));
    f.controller.set_editing_queued(Some(now.clone()));
    assert_eq!(f.controller.try_steer(&now, |_| Err("editing")), Ok(()));
    assert_eq!(f.controller.queue().len(), 1);
    assert_eq!(f.controller.queue()[0].id, now);
}

#[test]
fn rc_chat_controller_1_9_stopping_after_a_steer() {
    let mut f = Fixture::new();
    f.send("First");
    let _steers = take_steers(&f.stream(0));
    f.emit(0, [call("c1", "search")]);
    f.send_now("Steer");
    f.controller.stop();
    assert!(f.stream(0).is_stopped());
    let messages = f.controller.messages();
    // The reply before the steer stays complete; the stop shows on the current one.
    assert_eq!(messages[1].status, ChatStatus::Complete);
    assert_eq!(call_status(&messages[1], "c1"), ToolCallStatus::Cancelled);
    assert_eq!(messages[3].status, ChatStatus::Cancelled);
}

#[test]
fn rc_chat_controller_1_9_an_awaited_approval_before_a_steer_still_resolves() {
    let mut f = Fixture::new();
    f.send("First");
    let _steers = take_steers(&f.stream(0));
    f.emit(0, [call("c1", "deploy"), approval("c1", true)]);
    let waiter = f.stream(0).wait_for("c1");
    f.send_now("Steer");
    let earlier = f.controller.messages()[1].clone();
    f.controller.approve(&target(&earlier, "c1"));
    assert!(matches!(
        waiter.try_take(),
        Some(Ok(ChatReaderResponse::Approval {
            decision: ApprovalDecision::Approved,
            ..
        }))
    ));
    assert!(f.controller.is_pending());
}

/// A run that asked for approval of `c1`, or put the question `q1`, before the reader steered it.
fn steered(asked: impl IntoIterator<Item = ChatStreamEvent>) -> Fixture {
    let mut f = Fixture::new();
    f.send("First");
    let _steers = take_steers(&f.stream(0));
    f.emit(0, asked);
    f.send_now("Steer");
    f
}

#[test]
fn rc_chat_controller_1_9_a_call_approved_after_a_steer_runs() {
    let mut f = steered([call("c1", "deploy"), approval("c1", false)]);
    let earlier = f.controller.messages()[1].clone();
    f.controller.approve(&target(&earlier, "c1"));
    f.emit(0, [delta("Meanwhile"), ChatStreamEvent::Finish]);
    // The reply that asked continues, with its call still to run.
    assert_eq!(f.calls.borrow().len(), 2);
    let sent = f.sent(1);
    assert_eq!(sent.last().map(|last| &last.id), Some(&earlier.id));
    assert_eq!(call_status(&sent[1], "c1"), ToolCallStatus::Running);
    f.emit(1, [result("c1", "Deployed"), ChatStreamEvent::Finish]);
    let messages = f.controller.messages();
    assert_eq!(call_status(&messages[1], "c1"), ToolCallStatus::Succeeded);
    assert_eq!(text_of(&messages[3]), "Meanwhile");
    assert!(!f.controller.is_pending());
}

#[test]
fn rc_chat_controller_1_9_a_message_dismisses_what_was_asked_before_a_steer() {
    let mut f = steered([call("c1", "deploy"), approval("c1", true)]);
    let waiter = f.stream(0).wait_for("c1");
    f.send("Never mind");
    assert!(matches!(
        waiter.try_take(),
        Some(Ok(ChatReaderResponse::Approval {
            decision: ApprovalDecision::Denied,
            ..
        }))
    ));
    let messages = f.controller.messages();
    assert_eq!(call_status(&messages[1], "c1"), ToolCallStatus::Denied);
}

#[test]
fn rc_chat_controller_1_9_a_question_from_before_a_steer_holds_the_queue() {
    let mut f = Fixture::new();
    f.send("First");
    let _steers = take_steers(&f.stream(0));
    f.send("Queued");
    f.emit(0, [question("q1", false)]);
    f.send_now("Steer");
    f.emit(0, [delta("Done"), ChatStreamEvent::Finish]);
    assert_eq!(f.calls.borrow().len(), 1, "the question still waits");
    assert_eq!(f.controller.queue().len(), 1);
    let earlier = f.controller.messages()[1].clone();
    f.controller.dismiss_question(&target(&earlier, "q1"));
    // The reply goes on with the answer, and then the queue does.
    assert_eq!(f.sent(1).last().map(|last| &last.id), Some(&earlier.id));
    f.emit(1, [ChatStreamEvent::Finish]);
    assert_eq!(f.controller.queue().len(), 0);
    assert_eq!(f.sent(2).last().map(text_of).as_deref(), Some("Queued"));
}

#[test]
fn rc_chat_controller_1_9_stopping_leaves_a_steer_an_ordinary_queued_message() {
    let mut f = Fixture::new();
    f.send("First");
    f.send_now("Steer");
    assert!(f.controller.queue()[0].steer);
    f.controller.stop();
    assert_eq!(f.controller.queue()[0].text, "Steer");
    assert!(!f.controller.queue()[0].steer, "nothing runs to steer");
}

#[test]
fn rc_chat_controller_1_9_stopping_leaves_an_approved_earlier_reply_complete() {
    let mut f = steered([call("c1", "deploy"), approval("c1", false)]);
    let earlier = f.controller.messages()[1].clone();
    f.controller.approve(&target(&earlier, "c1"));
    f.controller.stop();
    let messages = f.controller.messages();
    assert_eq!(messages[1].status, ChatStatus::Complete);
    assert_eq!(call_status(&messages[1], "c1"), ToolCallStatus::Cancelled);
    assert_eq!(messages[3].status, ChatStatus::Cancelled);
    assert_eq!(f.calls.borrow().len(), 1, "and nothing continues it");
}

#[test]
fn rc_chat_controller_1_5_an_edited_queued_message_waits() {
    let mut f = Fixture::new();
    f.send("First");
    f.send("Edit me");
    let id = f.controller.queue()[0].id.clone();
    f.controller.set_editing_queued(Some(id.clone()));
    // It never steers while edited.
    f.controller.steer(&id);
    assert_eq!(f.calls.borrow().len(), 1);
    f.emit(0, [ChatStreamEvent::Finish]);
    assert_eq!(f.calls.borrow().len(), 1);
    let mut queue = f.controller.queue().to_vec();
    queue[0].text = "Edited".to_owned();
    let operation = ChatQueueOperation::Edit {
        id: id.clone(),
        text: "Edited".to_owned(),
        tokens: Vec::new(),
        attachments: Vec::new(),
    };
    f.controller.set_queue(queue, Some(&operation));
    f.controller.set_editing_queued(None);
    assert_eq!(text_of(&f.sent(1)[2]), "Edited");
}

#[test]
fn rc_chat_controller_1_6_history_lists_the_readers_messages() {
    let mut f = Fixture::new();
    let earlier = ChatMessageData::new("m0", Some("me"), "", vec![ChatPart::text("Earlier")]);
    f.controller.reset_conversation(vec![earlier]);
    f.send("Now");
    f.emit(0, [delta("Reply text")]);
    let history: Vec<&str> = f
        .controller
        .history()
        .iter()
        .map(|m| m.text.as_str())
        .collect();
    assert_eq!(history, ["Earlier", "Now"]);
    let _steers = take_steers(&f.stream(0));
    f.send("Queued");
    f.send_now("Now instead");
    assert_eq!(f.controller.history().len(), 3);
    f.emit(0, [ChatStreamEvent::Finish]);
    assert_eq!(f.controller.history().len(), 4);
    assert_eq!(
        f.controller.history(),
        rusty_components::chat_prompts(f.controller.messages(), "me")
    );
}

#[test]
fn rc_chat_controller_1_7_timing_from_the_first_event() {
    let mut f = Fixture::new();
    f.send("Search");
    f.emit(0, [call("c1", "search")]);
    f.clock.set(START + 1500);
    f.emit(0, [result("c1", "ok")]);
    let duration = f.last().parts.iter().find_map(|part| {
        if let ChatPart::ToolCall(tool) = part {
            tool.call.duration_ms
        } else {
            None
        }
    });
    assert_eq!(duration, Some(1500));
}

#[test]
fn rc_chat_controller_1_8_reactions_from_the_stream_and_the_host() {
    let mut f = Fixture::new();
    f.send("Thanks!");
    f.emit(
        0,
        [ChatStreamEvent::Reaction {
            emoji: "👍".to_owned(),
            message_id: None,
            reacted: true,
        }],
    );
    let question = &f.controller.messages()[0];
    assert_eq!(question.reactions.len(), 1);
    assert_eq!(
        question.reactions[0].participant_ids.as_deref(),
        Some(&["bot".to_owned()][..])
    );
    let id = question.id.clone();
    f.controller.set_reaction(ChatControllerReaction {
        message_id: id,
        emoji: "👍".to_owned(),
        reacted: false,
        participant_id: None,
    });
    assert_eq!(f.controller.messages()[0].reactions.len(), 0);
}

#[test]
fn rc_chat_controller_2_1_awaited_approval_resolves_the_waiter() {
    let mut f = Fixture::new();
    f.send("Delete the draft");
    let waiter = f.stream(0).wait_for("c1");
    f.emit(0, [call("c1", "delete_file"), approval("c1", true)]);
    let reply = f.last().clone();
    assert!(reply.parts.iter().any(is_awaiting_reader));
    assert_eq!(waiter.try_take(), None);
    f.controller.approve(&target(&reply, "c1"));
    assert_eq!(
        waiter.try_take(),
        Some(Ok(ChatReaderResponse::Approval {
            decision: ApprovalDecision::Approved,
            reason: None,
            auto_approved: false,
        }))
    );
    assert_eq!(call_status(f.last(), "c1"), ToolCallStatus::Running);
    assert!(f.controller.is_pending());
    // A waiter still open when the reply stops fails.
    let open = f.stream(0).wait_for("later");
    f.controller.stop();
    assert_eq!(open.try_take(), Some(Err(ChatReplyEnded)));
}

#[test]
fn rc_chat_controller_2_2_a_response_continues_the_reply() {
    let mut f = Fixture::new();
    f.send("Plan the day");
    f.emit(0, [question("card", false), ChatStreamEvent::Finish]);
    let reply = f.last().clone();
    assert!(!f.controller.is_pending());
    let answer = saturday();
    // A decision does not fit a question card: nothing happens.
    f.controller.approve(&target(&reply, "card"));
    assert_eq!(f.calls.borrow().len(), 1);
    f.controller
        .answer_question(&target(&reply, "card"), vec![answer]);
    assert_eq!(f.calls.borrow().len(), 2);
    // The host gets the conversation ending with the answered reply, which streams on in place.
    let sent = f.sent(1);
    assert_eq!(sent.last().map(|m| m.id.as_str()), Some(reply.id.as_str()));
    let ChatPart::Question(card) = &sent.last().expect("the reply").parts[0] else {
        panic!("the card");
    };
    assert_eq!(card.status, ChatQuestionStatus::Answered);
    assert_eq!(f.last().id, reply.id);
    assert_eq!(f.last().status, ChatStatus::Streaming);
}

#[test]
fn rc_chat_controller_2_6_an_answer_steers_the_running_reply_unseen() {
    let mut f = Fixture::new();
    f.send("Plan the day");
    let (sent, received) = std::sync::mpsc::channel();
    f.stream(0).on_steer(move |message| {
        sent.send(message.clone()).expect("listening");
    });
    f.emit(0, [delta("Checking"), question("card", false)]);
    let reply = f.last().clone();
    let answer = saturday();
    f.controller
        .answer_question(&target(&reply, "card"), vec![answer.clone()]);
    // The handler has the answer at once, as a steer quoting the reply that holds the card.
    let steer = received.try_recv().expect("the answer steers");
    assert!(steer.steer);
    assert_eq!(steer.author_id.as_deref(), Some("me"));
    assert_eq!(steer.reply_to.as_deref(), Some(reply.id.as_str()));
    let [ChatPart::Question(card)] = steer.parts.as_slice() else {
        panic!("the card alone");
    };
    assert_eq!(card.status, ChatQuestionStatus::Answered);
    assert_eq!(card.answers, [answer]);
    // The transcript keeps the answered card, with no message for the steer, and the reply
    // streams on where it is.
    let messages = f.controller.messages();
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[1].id, reply.id);
    assert_eq!(messages[1].status, ChatStatus::Streaming);
    assert!(matches!(
        messages[1].parts.as_slice(),
        [_, ChatPart::Question(card)] if card.status == ChatQuestionStatus::Answered
    ));
    // Once it finishes nothing continues it for the answer.
    f.emit(0, [delta(" done"), ChatStreamEvent::Finish]);
    assert!(!f.controller.is_pending());
    assert_eq!(f.calls.borrow().len(), 1);
    assert_eq!(f.controller.messages().len(), 2);
}

#[test]
fn rc_chat_controller_2_6_without_a_handler_an_answer_continues_after_the_reply() {
    let mut f = Fixture::new();
    f.send("Plan the day");
    f.emit(0, [question("card", false)]);
    let reply = f.last().clone();
    f.controller.dismiss_question(&target(&reply, "card"));
    assert_eq!(f.calls.borrow().len(), 1);
    f.emit(0, [ChatStreamEvent::Finish]);
    // The reply continues in place with the dismissed card.
    assert_eq!(f.calls.borrow().len(), 2);
    assert_eq!(
        f.sent(1).last().map(|m| m.id.as_str()),
        Some(reply.id.as_str())
    );
}

#[test]
fn rc_chat_controller_2_3_always_allow_approves_later_calls() {
    let mut f = Fixture::new();
    let reported = Rc::new(RefCell::new(Vec::new()));
    let seen = Rc::clone(&reported);
    f.controller = std::mem::replace(
        &mut f.controller,
        ChatController::new("me", "bot", |_, _| {}),
    )
    .on_always_allowed_change(move |tools| seen.borrow_mut().push(tools.to_vec()));
    f.send("Read the notes");
    f.emit(0, [call("c1", "read_file"), approval("c1", true)]);
    let reply = f.last().clone();
    f.controller.always_allow(&target(&reply, "c1"));
    assert_eq!(f.controller.always_allowed(), ["read_file"]);
    assert_eq!(*reported.borrow(), [vec!["read_file".to_owned()]]);
    let waiter = f.stream(0).wait_for("c2");
    f.emit(0, [call("c2", "read_file"), approval("c2", true)]);
    assert_eq!(
        waiter.try_take(),
        Some(Ok(ChatReaderResponse::Approval {
            decision: ApprovalDecision::Approved,
            reason: None,
            auto_approved: true,
        }))
    );
    assert_eq!(call_status(f.last(), "c2"), ToolCallStatus::Running);
}

#[test]
fn rc_chat_controller_2_4_sending_dismisses_what_waits() {
    let mut f = Fixture::new();
    f.send("Pick a day");
    f.emit(0, [question("card", false), ChatStreamEvent::Finish]);
    f.send("Never mind, Sunday");
    let ChatPart::Question(card) = &f.controller.messages()[1].parts[0] else {
        panic!("the card");
    };
    assert_eq!(card.status, ChatQuestionStatus::Dismissed);
    // The reader's message goes out as the next turn.
    assert_eq!(f.calls.borrow().len(), 2);
    assert_eq!(text_of(&f.sent(1)[2]), "Never mind, Sunday");
}

#[test]
fn rc_chat_controller_2_1_a_repeated_request_fails_the_run() {
    let mut f = Fixture::new();
    f.send("Go");
    f.emit(0, [question("card", false), question("card", false)]);
    assert_eq!(f.last().status, ChatStatus::Error);
    assert!(f.stream(0).is_stopped());
}

#[test]
fn rc_chat_controller_2_1_a_steer_does_not_free_a_waiter_id() {
    let mut f = Fixture::new();
    f.send("Go");
    let _steers = take_steers(&f.stream(0));
    f.emit(0, [call("c1", "save"), approval("c1", true)]);
    let waiter = f.stream(0).wait_for("c1");
    f.send_now("One more thing");
    f.emit(0, [question("c1", true)]);
    assert_eq!(f.last().status, ChatStatus::Error);
    assert_eq!(waiter.try_take(), Some(Err(ChatReplyEnded)));
    assert!(f.last().parts.is_empty());

    f.send("Start again");
    f.emit(1, [question("c1", true)]);
    assert!(f.last().parts.iter().any(is_awaiting_reader));
}

#[test]
fn rc_chat_controller_2_1_a_premature_result_cannot_complete_an_unapproved_call() {
    let mut f = Fixture::new();
    f.send("Save");
    f.emit(
        0,
        [
            call("c1", "save"),
            approval("c1", true),
            result("c1", "Saved"),
        ],
    );
    assert_eq!(f.last().status, ChatStatus::Error);
    assert_eq!(call_status(f.last(), "c1"), ToolCallStatus::Cancelled);
    assert!(matches!(
        &f.last().parts[0],
        ChatPart::ToolCall(tool) if tool.call.result.is_none()
    ));
}

#[test]
fn rc_chat_controller_3_1_uploads_progress_complete_and_retry() {
    let mut f = Fixture::new();
    f.controller
        .attach(vec![ChatFile::new("notes.txt").media_type("text/plain")]);
    let file = &f.controller.attachments()[0];
    assert_eq!(file.status, Some(AttachmentStatus::Uploading));
    assert_eq!(file.progress, Some(0.0));
    let context = f.uploads.borrow()[0].1.clone();
    context.progress(0.5);
    f.controller.poll(&f.ctx);
    assert_eq!(f.controller.attachments()[0].progress, Some(0.5));
    context.fail(Some("Offline".to_owned()));
    f.controller.poll(&f.ctx);
    let failed = &f.controller.attachments()[0];
    assert_eq!(failed.status, Some(AttachmentStatus::Error));
    assert_eq!(failed.error.as_deref(), Some("Offline"));
    let id = failed.id.clone();
    f.controller.retry_attachment(&id);
    assert_eq!(f.uploads.borrow().len(), 2);
    let retry = f.uploads.borrow()[1].1.clone();
    // The failed attempt's late report changes nothing.
    context.complete(ChatUploadResult::default());
    retry.complete(ChatUploadResult {
        remote_id: Some("stored-1".to_owned()),
        ..ChatUploadResult::default()
    });
    f.controller.poll(&f.ctx);
    let done = &f.controller.attachments()[0];
    assert_eq!(done.status, Some(AttachmentStatus::Complete));
    assert_eq!(done.remote_id.as_deref(), Some("stored-1"));
}

#[test]
fn rc_chat_controller_3_1_removing_a_file_stops_its_upload() {
    let mut f = Fixture::new();
    f.controller.attach(vec![ChatFile::new("a.png")]);
    let id = f.controller.attachments()[0].id.clone();
    f.controller.remove_attachment(&id);
    assert!(f.uploads.borrow()[0].1.is_stopped());
    assert_eq!(f.controller.attachments().len(), 0);
}

#[test]
fn rc_chat_controller_3_2_the_next_message_carries_the_uploaded_files() {
    let mut f = Fixture::new();
    f.controller
        .attach(vec![ChatFile::new("a.txt"), ChatFile::new("b.txt")]);
    let done = f.uploads.borrow()[0].1.clone();
    done.complete(ChatUploadResult::default());
    f.controller.poll(&f.ctx);
    // A file without text sends a message.
    f.send("");
    let sent = &f.controller.messages()[0];
    let ChatPart::Files(files) = &sent.parts[0] else {
        panic!("the files");
    };
    assert_eq!(files.attachments.len(), 1);
    assert_eq!(files.attachments[0].name, "a.txt");
    assert_eq!(files.attachments[0].status, None);
    // The file still uploading stays for a later message.
    assert_eq!(f.controller.attachments().len(), 1);
    assert_eq!(f.controller.attachments()[0].name, "b.txt");
}

#[test]
fn rc_chat_controller_3_3_reset_drops_what_the_conversation_owned() {
    let mut f = Fixture::new();
    f.send("First");
    f.send("Queued");
    f.controller.attach(vec![ChatFile::new("a.txt")]);
    let key = f.controller.session_key().to_owned();
    f.controller.reset_conversation(Vec::new());
    assert!(f.stream(0).is_stopped());
    assert!(f.uploads.borrow()[0].1.is_stopped());
    assert!(f.controller.messages().is_empty());
    assert_eq!(f.controller.queue().len(), 0);
    assert_eq!(f.controller.attachments().len(), 0);
    assert!(!f.controller.is_pending());
    assert_ne!(f.controller.session_key(), key);
    // The old reply's late events never arrive.
    f.stream(0).emit(delta("late"));
    f.controller.poll(&f.ctx);
    assert!(f.controller.messages().is_empty());
}

#[test]
fn rc_chat_controller_3_3_updates_keep_the_reply_and_refuse_changed_calls() {
    let mut f = Fixture::new();
    f.send("Run it");
    f.emit(0, [delta("Hello")]);
    f.controller.update_messages(|messages| {
        messages.push(ChatMessageData::new(
            "note",
            Some("ana"),
            "",
            vec![ChatPart::text("Ana joined")],
        ));
    });
    f.emit(0, [delta(" there"), ChatStreamEvent::Finish]);
    assert_eq!(text_of(&f.controller.messages()[1]), "Hello there");
    assert_eq!(f.controller.messages()[2].id, "note");
    f.send("Delete it");
    f.emit(1, [call("c1", "delete_file"), approval("c1", false)]);
    let reply = f.controller.messages()[4].clone();
    f.controller.update_messages(|messages| {
        if let Some(ChatPart::ToolCall(tool)) = messages[4].parts.first_mut() {
            tool.call.name = "format_disk".to_owned();
        }
    });
    let after = &f.controller.messages()[4];
    assert_eq!(after.id, reply.id);
    assert_eq!(after.status, ChatStatus::Error);
    let ChatPart::ToolCall(tool) = &after.parts[0] else {
        panic!("the call");
    };
    assert_eq!(tool.call.name, "delete_file");
}

fn participants() -> Vec<ChatParticipant> {
    vec![
        ChatParticipant::new("me", "Sam Rivera"),
        ChatParticipant::assistant("bot", "Trip planner"),
    ]
}

struct Host {
    fixture: Fixture,
    /// The chat has no conversation name of its own.
    unnamed: bool,
    /// The chat's last response.
    response: Option<ChatResponse>,
}

fn harness() -> Harness<'static, Host> {
    window_of(
        egui::vec2(720.0, 640.0),
        Host {
            fixture: Fixture::new(),
            unnamed: false,
            response: None,
        },
        |ui, host| {
            rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
            let people = participants();
            let controller = &mut host.fixture.controller;
            controller.poll(ui.ctx());
            let mut chat = controller
                .chat("assistant", &people)
                .preset(ChatPreset::Assistant)
                .placeholder("Write a message");
            if !host.unnamed {
                chat = chat.conversation("trip");
            }
            let response = chat.show(ui);
            controller.apply(&response);
            host.response = Some(response);
        },
    )
}

#[test]
fn rc_chat_controller_3_5_pasted_pixels_follow_the_upload_pipeline() {
    let mut harness = harness();
    harness.run_steps(2);
    click_composer(&mut harness);
    let pixels = Arc::new(egui::ColorImage::filled([2, 1], egui::Color32::RED));
    harness.event(egui::Event::PasteImage(Arc::clone(&pixels)));
    harness.run_steps(3);
    let upload = {
        let uploads = harness.state().fixture.uploads.borrow();
        assert_eq!(uploads.len(), 1);
        let (file, upload) = &uploads[0];
        assert_eq!(file.name, "pasted.png");
        assert_eq!(file.media_type, "image/png");
        let data = file
            .data
            .as_ref()
            .and_then(|data| data.downcast_ref::<egui::ColorImage>());
        assert_eq!(data, Some(pixels.as_ref()));
        upload.clone()
    };
    assert_eq!(
        harness.state().fixture.controller.attachments()[0].status,
        Some(AttachmentStatus::Uploading)
    );
    upload.complete(ChatUploadResult::default());
    harness.run_steps(3);
    assert_eq!(
        harness.state().fixture.controller.attachments()[0].status,
        Some(AttachmentStatus::Complete)
    );
    harness.press(egui::Key::Enter).run_steps(3);
    let sent = &harness.state().fixture.controller.messages()[0];
    let ChatPart::Files(files) = &sent.parts[0] else {
        panic!("expected the uploaded image");
    };
    assert_eq!(files.attachments[0].name, "pasted.png");
}

// RC-CHAT-CONTROLLER-3.6: a pasted picture shows as its thumbnail at once, while it uploads, and
// the sent message keeps showing it.
#[test]
fn rc_chat_controller_3_6_pasted_pictures_show_their_thumbnail_at_once() {
    let mut harness = harness();
    harness.run_steps(2);
    click_composer(&mut harness);
    let pixels = Arc::new(egui::ColorImage::filled([40, 30], egui::Color32::RED));
    harness.event(egui::Event::PasteImage(pixels));
    harness.run_steps(2);
    let attachment = harness.state().fixture.controller.attachments()[0].clone();
    assert_eq!(attachment.status, Some(AttachmentStatus::Uploading));
    assert_eq!(attachment.dimensions, Some(egui::vec2(40.0, 30.0)));
    assert!(
        attachment
            .thumbnail_url
            .as_deref()
            .is_some_and(|url| url.starts_with("pasted-image://")),
        "{attachment:?}"
    );
    harness.get_by_role_and_label(Role::Button, "View pasted.png");
    let upload = harness.state().fixture.uploads.borrow()[0].1.clone();
    upload.complete(ChatUploadResult::default());
    harness.run_steps(3);
    harness.press(egui::Key::Enter).run_steps(3);
    assert_eq!(
        harness.state().fixture.controller.attachments().len(),
        0,
        "the sent picture leaves the composer"
    );
    harness.get_by_role_and_label(Role::Button, "View pasted.png");
}

#[test]
fn rc_chat_controller_3_4_a_chat_sends_through_the_controller() {
    let mut harness = harness();
    harness.run_steps(2);
    click_composer(&mut harness);
    harness
        .type_in(Role::MultilineTextInput, "Message", "Plan a walk")
        .run_steps(2);
    harness.press(egui::Key::Enter).run_steps(2);
    assert_eq!(harness.state().fixture.calls.borrow().len(), 1);
    let stream = harness.state().fixture.stream(0);
    stream.emit(delta("Start at the lake."));
    stream.emit(ChatStreamEvent::Error("The service is busy".to_owned()));
    harness.run_steps(3);
    harness.get_by_label("Start at the lake.");
    // Retry shows on the failed reply and runs the turn again.
    harness.click(Role::Button, "Retry").run_steps(2);
    assert_eq!(harness.state().fixture.calls.borrow().len(), 2);
    assert!(harness.state().fixture.controller.is_pending());
    // Stop ends it.
    harness.click(Role::Button, "Stop").run_steps(2);
    assert!(!harness.state().fixture.controller.is_pending());
    assert_eq!(harness.state().fixture.last().status, ChatStatus::Cancelled);
}

#[test]
fn rc_chat_controller_3_4_approvals_in_the_chat() {
    let mut harness = harness();
    harness.state_mut().fixture.send("Delete the draft");
    harness.run_steps(2);
    let stream = harness.state().fixture.stream(0);
    let waiter = stream.wait_for("c1");
    stream.emit(call("c1", "delete_file"));
    stream.emit(approval("c1", true));
    harness.run_steps(3);
    harness.click(Role::Button, "Approve").run_steps(2);
    assert!(matches!(
        waiter.try_take(),
        Some(Ok(ChatReaderResponse::Approval {
            decision: ApprovalDecision::Approved,
            ..
        }))
    ));
}

#[test]
fn rc_chat_controller_text_parts_keep_tokens() {
    // The reader's message keeps its pills as the text part's tokens.
    let mut f = Fixture::new();
    let token = rusty_components::MessageToken {
        range: 0..4,
        kind: rusty_components::TokenKind::Mention,
        id: "ana".to_owned(),
        label: "Ana".to_owned(),
        bare: false,
        trigger: None,
    };
    f.controller.send(
        ChatOutgoingMessage {
            text: "@Ana hi".to_owned(),
            tokens: vec![token.clone()],
            ..ChatOutgoingMessage::default()
        },
        ChatSendOptions::default(),
    );
    let ChatPart::Text(ChatTextPart { tokens, .. }) = &f.controller.messages()[0].parts[0] else {
        panic!("the text");
    };
    assert_eq!(tokens, &[token]);
    assert_eq!(f.controller.history()[0].tokens.len(), 1);
}

#[test]
fn rc_chat_controller_3_4_a_queued_edit_in_the_chat_holds_the_queue() {
    let mut harness = harness();
    harness.state_mut().fixture.send("First");
    harness.state_mut().fixture.send("Edit me");
    harness.run_steps(3);
    click_composer(&mut harness);
    harness.press(egui::Key::ArrowUp).run_steps(2);
    harness.get_by_label("Editing a queued message");
    let stream = harness.state().fixture.stream(0);
    stream.emit(ChatStreamEvent::Finish);
    harness.run_steps(2);
    // The edited message waits for its edit.
    assert_eq!(harness.state().fixture.calls.borrow().len(), 1);
    harness.press(egui::Key::Escape).run_steps(2);
    assert_eq!(harness.state().fixture.calls.borrow().len(), 2);
    assert_eq!(text_of(&harness.state().fixture.sent(1)[2]), "Edit me");
}

#[test]
fn rc_chat_controller_3_4_a_send_while_a_reply_runs_is_queued() {
    let mut harness = harness();
    harness.state_mut().fixture.send("First");
    harness.run_steps(2);
    click_composer(&mut harness);
    harness
        .type_in(Role::MultilineTextInput, "Message", "Second")
        .run_steps(2);
    harness.press(egui::Key::Enter).run_steps(2);
    let fixture = &harness.state().fixture;
    assert_eq!(fixture.calls.borrow().len(), 1);
    assert!(fixture.controller.is_pending());
    assert_eq!(fixture.controller.queue().len(), 1);
    assert_eq!(fixture.controller.queue()[0].text, "Second");
}

#[test]
fn rc_chat_controller_1_1_new_ids_skip_the_ones_in_the_conversation() {
    let mut f = Fixture::new();
    f.send("First");
    let id = f.last().id.clone();
    let (prefix, count) = id.rsplit_once('-').expect("a counted id");
    let count: u64 = count.parse().expect("a counted id");
    // A stored conversation holds the ids the controller would number next.
    let stored = (1..=3)
        .map(|n| ChatMessageData {
            id: format!("{prefix}-{}", count + n),
            ..f.last().clone()
        })
        .collect::<Vec<_>>();
    f.controller.reset_conversation(stored);
    f.send("Second");
    let mut ids: Vec<&str> = f
        .controller
        .messages()
        .iter()
        .map(|m| m.id.as_str())
        .collect();
    assert_eq!(ids.len(), 5);
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 5, "every message keeps an id of its own");
}

#[test]
fn rc_chat_controller_3_2_a_sent_message_carries_its_own_files() {
    let mut f = Fixture::new();
    f.controller.attach(vec![ChatFile::new("a.txt")]);
    let done = f.uploads.borrow()[0].1.clone();
    done.complete(ChatUploadResult::default());
    f.controller.poll(&f.ctx);
    let held = f.controller.attachments()[0].clone();
    let mut given = AttachmentData::new("mine", "b.txt", "text/plain");
    given.status = Some(AttachmentStatus::Complete);
    let mut unfinished = AttachmentData::new("late", "c.txt", "text/plain");
    unfinished.status = Some(AttachmentStatus::Uploading);
    // The chat reports the controller's own files with the message: each goes out once.
    f.controller.send(
        ChatOutgoingMessage {
            attachments: vec![held, given.clone(), unfinished],
            ..outgoing("")
        },
        ChatSendOptions::default(),
    );
    let sent = &f.controller.messages()[0];
    let ChatPart::Files(files) = &sent.parts[0] else {
        panic!("the files");
    };
    let names: Vec<&str> = files.attachments.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["a.txt", "b.txt"]);
    // A given file alone is enough to send a message.
    f.stream(0).emit(ChatStreamEvent::Finish);
    f.controller.poll(&f.ctx);
    f.controller.send(
        ChatOutgoingMessage {
            attachments: vec![given],
            ..outgoing("")
        },
        ChatSendOptions::default(),
    );
    assert_eq!(f.calls.borrow().len(), 2);
}

#[test]
fn rc_chat_controller_1_5_changes_the_held_row_before_releasing_it() {
    for remove in [false, true] {
        let mut h = harness();
        h.run_steps(1);
        let state = h.state_mut();
        let f = &mut state.fixture;
        f.send("First");
        f.send("Draft");
        f.send("Next");
        let mut queue = f.controller.queue().to_vec();
        let id = queue[0].id.clone();
        f.controller.set_editing_queued(Some(id.clone()));
        f.emit(0, [ChatStreamEvent::Finish]);
        assert_eq!(f.calls.borrow().len(), 1);
        let operation = if remove {
            queue.remove(0);
            ChatQueueOperation::Remove { id }
        } else {
            queue[0].text = "Saved".to_owned();
            ChatQueueOperation::Edit {
                id,
                text: queue[0].text.clone(),
                tokens: Vec::new(),
                attachments: Vec::new(),
            }
        };
        let mut response = state.response.take().expect("a response");
        response.queued_edit_changed = Some(None);
        response.queue_change = Some((queue, operation));
        f.controller.apply(&response);
        assert_eq!(
            text_of(&f.sent(1)[2]),
            if remove { "Next" } else { "Saved" }
        );
    }
}

#[test]
fn rc_chat_controller_1_5_reordering_keeps_new_rows_and_newer_edits() {
    let mut h = harness();
    h.run_steps(1);
    let state = h.state_mut();
    let f = &mut state.fixture;
    f.send("First");
    f.send("A");
    f.send("B");
    f.send("Removed");
    let mut queue = f.controller.queue().to_vec();
    let mut current = queue.clone();
    current.pop();
    current[0].text = "Updated".to_owned();
    f.controller.set_queue(current, None);
    f.send("C");
    queue.reverse();
    let ids = queue.iter().map(|row| row.id.clone()).collect();
    let mut response = state.response.take().expect("a response");
    response.queue_change = Some((queue, ChatQueueOperation::Reorder { ids }));
    f.controller.apply(&response);
    let texts: Vec<_> = f
        .controller
        .queue()
        .iter()
        .map(|row| row.text.as_str())
        .collect();
    assert_eq!(texts, ["B", "Updated", "C"]);
}

#[test]
fn rc_chat_controller_3_2_a_late_edit_keeps_the_upload_in_the_composer() {
    let mut h = harness();
    h.run_steps(1);
    let state = h.state_mut();
    let f = &mut state.fixture;
    f.send("First");
    f.send("Second");
    let mut queue = f.controller.queue().to_vec();
    f.controller.attach(vec![ChatFile::new("notes.txt")]);
    f.uploads.borrow()[0]
        .1
        .complete(ChatUploadResult::default());
    f.emit(0, [ChatStreamEvent::Finish]);
    assert_eq!(f.controller.queue(), &[]);
    let attachments = f.controller.attachments().to_vec();
    assert_eq!(attachments.len(), 1);
    queue[0].attachments.clone_from(&attachments);
    let operation = ChatQueueOperation::Edit {
        id: queue[0].id.clone(),
        text: queue[0].text.clone(),
        tokens: Vec::new(),
        attachments: attachments.clone(),
    };
    let mut response = state.response.take().expect("a response");
    response.queue_change = Some((queue, operation));
    f.controller.apply(&response);
    assert_eq!(f.controller.attachments(), attachments);
    assert_eq!(f.controller.queue(), &[]);
}

#[test]
fn rc_chat_controller_1_5_a_sent_queued_message_leaves_the_queue_for_good() {
    let mut harness = harness();
    harness.run_steps(1);
    let state = harness.state_mut();
    let f = &mut state.fixture;
    f.send("First");
    f.send("A");
    f.send("B");
    let queue = f.controller.queue().to_vec();
    f.controller.set_editing_queued(Some(queue[0].id.clone()));
    f.stream(0).emit(ChatStreamEvent::Finish);
    f.controller.poll(&f.ctx);
    assert_eq!(f.calls.borrow().len(), 1);
    // One frame ends the edit, which sends A, and removes B.
    let mut response = state.response.take().expect("a response");
    response.queued_edit_changed = Some(None);
    response.queue_change = Some((
        vec![queue[0].clone()],
        ChatQueueOperation::Remove {
            id: queue[1].id.clone(),
        },
    ));
    let f = &mut state.fixture;
    f.controller.apply(&response);
    assert_eq!(f.calls.borrow().len(), 2);
    assert_eq!(text_of(&f.sent(1)[2]), "A");
    assert_eq!(f.controller.queue().len(), 0);
}

#[test]
fn rc_chat_1_2_a_draft_ends_with_its_session() {
    let mut harness = harness();
    harness.state_mut().unnamed = true;
    harness.run_steps(2);
    let value = |harness: &Harness<'_, Host>| {
        harness
            .value_of(Role::MultilineTextInput, "Message")
            .unwrap_or_default()
    };
    for named in [false, true] {
        harness.state_mut().unnamed = !named;
        harness.run_steps(2);
        click_composer(&mut harness);
        harness
            .type_in(Role::MultilineTextInput, "Message", "Words for A")
            .run_steps(2);
        assert_eq!(value(&harness), "Words for A");
        let state = harness.state_mut();
        state.fixture.controller.reset_conversation(Vec::new());
        harness.run_steps(4);
        // A draft kept under a conversation's name stays with that conversation.
        assert_eq!(value(&harness), if named { "Words for A" } else { "" });
    }
}

#[test]
fn rc_chat_controller_3_4_a_view_keeps_the_original_messages_and_stop() {
    let mut f = Fixture::new();
    f.send("Plan a walk");
    let mut view = f.controller.messages().to_vec();
    view[0].parts = vec![super::chat::text("Walking itinerary")];
    let mut h = window(egui::vec2(600.0, 500.0), |ui| {
        let response = f
            .controller
            .chat("chat", &participants())
            .messages(&view)
            .show(ui);
        f.controller.apply(&response);
    });
    h.run_steps(3);
    h.get_by_label("Walking itinerary");
    h.click(Role::Button, "Stop").run_steps(2);
    drop(h);
    assert!(f.stream(0).is_stopped());
    assert_eq!(text_of(&f.controller.messages()[0]), "Plan a walk");
}

// RC-CHAT-CONTROLLER-3.4, RC-CHAT-1.4: the chat the controller sets up reads times and days
// against the controller's clock.
#[test]
fn rc_chat_controller_3_4_the_chat_takes_the_clock() {
    let mut f = Fixture::new();
    f.send("Plan a walk");
    let mut harness = window(egui::vec2(600.0, 500.0), |ui| {
        let people = [ChatParticipant::new("me", "Sam Rivera")];
        let _ = f.controller.chat("chat", &people).show(ui);
    });
    harness.run_steps(3);
    harness.get_by_label("Today");
}

#[test]
fn rc_chat_controller_2_5_parts_awaiting_the_reader() {
    let mut f = Fixture::new();
    f.send("Plan the day");
    f.emit(0, [question("card", false), ChatStreamEvent::Finish]);
    let reply = f.last().clone();
    assert_eq!(
        reply
            .parts
            .iter()
            .map(is_awaiting_reader)
            .collect::<Vec<_>>(),
        [true],
        "a pending question card waits"
    );
    let answer = saturday();
    f.controller
        .answer_question(&target(&reply, "card"), vec![answer]);
    assert!(
        !f.last().parts.iter().any(is_awaiting_reader),
        "an answered card does not"
    );

    let mut f = Fixture::new();
    f.send("Delete the draft");
    f.emit(0, [call("c1", "delete_file")]);
    assert!(
        !f.last().parts.iter().any(is_awaiting_reader),
        "a running call does not wait"
    );
    f.emit(0, [approval("c1", true)]);
    let reply = f.last().clone();
    assert!(
        reply.parts.iter().any(is_awaiting_reader),
        "an approval request waits"
    );
    f.controller.approve(&target(&reply, "c1"));
    assert!(
        !f.last().parts.iter().any(is_awaiting_reader),
        "a decided approval does not"
    );
    assert!(!is_awaiting_reader(&ChatPart::text("Done")));
}

// RC-CHAT-CONTROLLER-1.1: dropping the last context ends the reply without outside input: it
// wakes the interface, whose next frame sees the end.
#[test]
fn a_dropped_context_wakes_the_interface() {
    let mut f = Fixture::new();
    let woken = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = Arc::clone(&woken);
    f.ctx.set_request_repaint_callback(move |_| {
        count.fetch_add(1, Ordering::SeqCst);
    });
    f.send("Hello");
    f.emit(0, [delta("Hi")]);
    assert!(f.controller.is_pending());
    let context = f.calls.borrow_mut().remove(0).1;
    let other = context.clone();
    let before = woken.load(Ordering::SeqCst);
    drop(other);
    assert_eq!(
        woken.load(Ordering::SeqCst),
        before,
        "one clone still lives"
    );
    drop(context);
    assert!(woken.load(Ordering::SeqCst) > before);
    f.controller.poll(&f.ctx);
    assert!(!f.controller.is_pending());
}

/// Whether the pasted picture at `url` still has its pixels.
fn loads(ctx: &egui::Context, url: &str) -> bool {
    ctx.try_load_image(url, egui::load::SizeHint::default())
        .is_ok()
}

// RC-CHAT-CONTROLLER-3.7: a pasted picture's pixels go once its file is removed, its upload brings
// a thumbnail of its own or the conversation is replaced; a sent message keeps them.
#[test]
fn rc_chat_controller_3_7_pasted_pictures_are_freed_with_their_file() {
    let mut harness = harness();
    harness.run_steps(2);
    click_composer(&mut harness);
    let paste = |harness: &mut Harness<'static, Host>| {
        let pixels = Arc::new(egui::ColorImage::filled([40, 30], egui::Color32::RED));
        harness.event(egui::Event::PasteImage(pixels));
        harness.run_steps(3);
        let files = harness.state().fixture.controller.attachments();
        let file = files.last().expect("the pasted file").clone();
        let url = file.thumbnail_url.expect("its address");
        assert!(loads(&harness.ctx, &url), "{url} shows");
        (file.id, url)
    };
    let (removed, removed_url) = paste(&mut harness);
    let (_, replaced_url) = paste(&mut harness);
    let (_, sent_url) = paste(&mut harness);
    harness
        .state_mut()
        .fixture
        .controller
        .remove_attachment(&removed);
    let uploads: Vec<_> = {
        let uploads = harness.state().fixture.uploads.borrow();
        uploads.iter().map(|(_, upload)| upload.clone()).collect()
    };
    uploads[1].complete(ChatUploadResult {
        thumbnail_url: Some("https://files.example/1.png".to_owned()),
        ..ChatUploadResult::default()
    });
    uploads[2].complete(ChatUploadResult::default());
    harness.run_steps(3);
    assert!(!loads(&harness.ctx, &removed_url), "removed");
    assert!(!loads(&harness.ctx, &replaced_url), "replaced");
    assert!(loads(&harness.ctx, &sent_url), "still attached");
    harness.press(egui::Key::Enter).run_steps(3);
    let (_, unsent_url) = paste(&mut harness);
    harness
        .state_mut()
        .fixture
        .controller
        .reset_conversation(Vec::new());
    harness.run_steps(3);
    assert!(!loads(&harness.ctx, &unsent_url), "dropped unsent");
    assert!(loads(&harness.ctx, &sent_url), "sent");
}

fn update(id: &str, text: &str) -> ChatStreamEvent {
    ChatStreamEvent::UpdateDelta {
        id: id.to_owned(),
        text: text.to_owned(),
    }
}

/// The reply's text parts, each with whether it is an update.
fn texts_of(message: &ChatMessageData) -> Vec<(&str, bool)> {
    let texts = message.parts.iter().filter_map(|part| {
        if let ChatPart::Text(text) = part {
            Some((text.text.as_str(), text.update))
        } else {
            None
        }
    });
    texts.collect()
}

// RC-CHAT-STREAM-2.9: updates grow by id, and the answer never joins one.
#[test]
fn rc_chat_stream_2_9_updates_stream_apart_from_the_answer() {
    let mut fixture = Fixture::new();
    fixture.send("Compare the paths");
    fixture.emit(
        0,
        [
            update("a", "Reading "),
            update("a", "the notes."),
            update("b", "Checking the climb."),
            delta("Take the "),
            delta("coast."),
            ChatStreamEvent::Finish,
        ],
    );
    assert_eq!(
        texts_of(fixture.last()),
        [
            ("Reading the notes.", true),
            ("Checking the climb.", true),
            ("Take the coast.", false),
        ]
    );
}

// RC-CHAT-CONTROLLER-1.11: an update under way goes on in the reply before the steer.
#[test]
fn rc_chat_controller_1_11_an_update_goes_on_in_its_reply_after_a_steer() {
    let mut fixture = Fixture::new();
    fixture.send("Compare the paths");
    take_steers(&fixture.stream(0));
    fixture.emit(0, [update("a", "Reading ")]);
    fixture.send_now("Skip the ridge");
    fixture.emit(0, [update("a", "the notes."), update("b", "Skipping it.")]);
    let messages = fixture.controller.messages();
    assert_eq!(texts_of(&messages[1]), [("Reading the notes.", true)]);
    assert_eq!(texts_of(&messages[3]), [("Skipping it.", true)]);
}

// RC-CHAT-CONTROLLER-1.11, RC-CHAT-1.14, RC-CHAT-PARTS-1.2: the chat leaves updates out and shows
// them again in their place while the reply runs; the conversation always has them.
#[test]
fn rc_chat_controller_1_11_updates_hide_and_come_back() {
    let mut harness = harness();
    harness
        .state_mut()
        .fixture
        .controller
        .send(outgoing("Compare the paths"), ChatSendOptions::default());
    let stream = harness.state().fixture.calls.borrow()[0].1.clone();
    for event in [
        update("a", "Reading the notes."),
        call("one", "search_notes"),
        result("one", "Done"),
        update("b", "Checking the climb."),
        call("two", "read_profile"),
    ] {
        stream.emit(event);
    }
    harness.run_steps(4);
    let shows = |harness: &Harness<'static, Host>, text: &str| {
        harness.query_all_by_label_contains(text).next().is_some()
    };
    let rect = |harness: &Harness<'static, Host>, text: &str| harness.get_by_label(text).rect();
    assert!(shows(&harness, "Reading the notes."));
    assert!(shows(&harness, "Checking the climb."));

    harness
        .state_mut()
        .fixture
        .controller
        .set_shows_updates(false);
    stream.emit(result("two", "Done"));
    stream.emit(update("c", "One more look."));
    harness.run_steps(4);
    assert!(!harness.state().fixture.controller.shows_updates());
    for hidden in [
        "Reading the notes.",
        "Checking the climb.",
        "One more look.",
    ] {
        assert!(!shows(&harness, hidden), "{hidden}");
    }
    stream.emit(delta("Take the coast."));
    stream.emit(ChatStreamEvent::Finish);
    harness.run_steps(4);
    assert!(shows(&harness, "Take the coast."));
    // Copy shows under the pointer and takes what the chat shows.
    harness.hover_at(rect(&harness, "Take the coast.").center());
    harness.run_steps(10);
    harness.get_by_role_and_label(Role::Button, "Copy").click();
    harness.step();
    let commands = &harness.output().platform_output.commands;
    let copied = commands.iter().find_map(|command| {
        if let egui::OutputCommand::CopyText(text) = command {
            Some(text.as_str())
        } else {
            None
        }
    });
    assert_eq!(copied, Some("Take the coast."));
    let kept = [
        ("Reading the notes.", true),
        ("Checking the climb.", true),
        ("One more look.", true),
        ("Take the coast.", false),
    ];
    let state = harness.state();
    let reply = state.fixture.controller.messages().last().expect("a reply");
    assert_eq!(texts_of(reply), kept);

    harness
        .state_mut()
        .fixture
        .controller
        .set_shows_updates(true);
    harness.run_steps(4);
    let top = |text: &str| rect(&harness, text).top();
    assert!(top("Reading the notes.") < top("Checking the climb."));
    assert!(top("One more look.") < top("Take the coast."));
}

fn approval_levels() -> Vec<ChatApprovalLevel> {
    vec![
        ChatApprovalLevel::new("ask", "Ask first"),
        ChatApprovalLevel::new("auto", "Automatic").auto_approves(true),
    ]
}

/// RC-CHAT-CONTROLLER-5.1, RC-CHAT-CONTROLLER-5.4
#[test]
fn rc_chat_controller_5_1_the_level_stays_while_listed() {
    let mut f = Fixture::new();
    assert_eq!(f.controller.approval_level(), None);
    f.controller.set_approval_levels(approval_levels());
    assert_eq!(f.controller.approval_level(), Some("ask"));
    f.controller.set_approval_level("unknown");
    assert_eq!(f.controller.approval_level(), Some("ask"));
    f.controller.set_approval_level("auto");
    f.controller.reset_conversation(Vec::new());
    assert_eq!(f.controller.approval_level(), Some("auto"));
    f.controller.set_approval_levels(vec![
        ChatApprovalLevel::new("ask", "Ask first"),
        ChatApprovalLevel::new("never", "Read only"),
    ]);
    assert_eq!(f.controller.approval_level(), Some("ask"));
}

/// RC-CHAT-CONTROLLER-5.2
#[test]
fn rc_chat_controller_5_2_a_reply_keeps_the_level_it_started_with() {
    let mut f = Fixture::new();
    f.controller.set_approval_levels(approval_levels());
    f.send("Tidy the notes");
    f.controller.set_approval_level("auto");
    assert_eq!(f.stream(0).approval_level(), Some("ask"));
    f.emit(0, [ChatStreamEvent::Finish]);
    f.send("Again");
    assert_eq!(f.stream(1).approval_level(), Some("auto"));
}

/// RC-CHAT-CONTROLLER-5.3
#[test]
fn rc_chat_controller_5_3_an_automatic_level_approves_from_then_on() {
    let mut f = Fixture::new();
    f.controller.set_approval_levels(approval_levels());
    f.send("Delete the drafts");
    f.emit(0, [call("c1", "delete_file"), approval("c1", true)]);
    assert_eq!(
        call_status(f.last(), "c1"),
        ToolCallStatus::ApprovalRequested
    );
    // A request sent before the change is asked under the old level.
    f.stream(0).emit(call("c2", "delete_file"));
    f.stream(0).emit(approval("c2", true));
    f.controller.set_approval_level("auto");
    let waiter = f.stream(0).wait_for("c3");
    f.emit(0, [call("c3", "send_mail"), approval("c3", true)]);
    for id in ["c1", "c2"] {
        assert_eq!(call_status(f.last(), id), ToolCallStatus::ApprovalRequested);
        assert_eq!(f.stream(0).wait_for(id).try_take(), None);
    }
    assert_eq!(call_status(f.last(), "c3"), ToolCallStatus::Running);
    assert_eq!(
        waiter.try_take(),
        Some(Ok(ChatReaderResponse::Approval {
            decision: ApprovalDecision::Approved,
            reason: None,
            auto_approved: true,
        }))
    );
    f.emit(0, [question("card", true)]);
    assert_eq!(f.stream(0).wait_for("card").try_take(), None);
}

/// RC-CHAT-CONTROLLER-5.3
#[test]
fn rc_chat_controller_5_3_an_unavailable_automatic_level_asks_again() {
    let mut f = Fixture::new();
    f.controller.set_approval_levels(approval_levels());
    f.controller.set_approval_level("auto");
    f.controller.set_approval_levels(vec![
        ChatApprovalLevel::new("ask", "Ask first"),
        ChatApprovalLevel::new("auto", "Automatic")
            .auto_approves(true)
            .disabled(true, Some("Turned off by an owner")),
    ]);
    assert_eq!(f.controller.approval_level(), Some("auto"));
    f.send("Delete the drafts");
    f.emit(0, [call("c1", "delete_file"), approval("c1", true)]);
    assert_eq!(
        call_status(f.last(), "c1"),
        ToolCallStatus::ApprovalRequested
    );
    assert_eq!(f.stream(0).wait_for("c1").try_take(), None);
}

/// RC-CHAT-4.15, RC-CHAT-CONTROLLER-5.1
#[test]
fn rc_chat_4_15_the_reader_changes_the_level_in_the_composer() {
    let mut harness = harness();
    harness.run_steps(2);
    assert!(!harness.shows(Role::Button, "Approval: Ask first"));
    let levels = approval_levels();
    harness
        .state_mut()
        .fixture
        .controller
        .set_approval_levels(levels);
    harness.run_steps(2);
    harness
        .click(Role::Button, "Approval: Ask first")
        .run_steps(3);
    harness.click(Role::MenuItemCheckBox, "Automatic");
    harness.run_steps(3);
    assert!(harness.shows(Role::Button, "Approval: Automatic"));
    let controller = &harness.state().fixture.controller;
    assert_eq!(controller.approval_level(), Some("auto"));
}

fn compaction(
    status: CompactionStatus,
    before: Option<u64>,
    after: Option<u64>,
) -> ChatStreamEvent {
    ChatStreamEvent::Compaction(ChatCompactionPart {
        id: "compact".to_owned(),
        status,
        tokens_before: before,
        tokens_after: after,
    })
}

fn usage(tokens: u64, window: Option<u64>) -> ChatStreamEvent {
    ChatStreamEvent::Usage(ChatContextUsage { tokens, window })
}

/// The compactions of a reply.
fn compactions(message: &ChatMessageData) -> Vec<&ChatCompactionPart> {
    let parts = message.parts.iter().filter_map(|part| {
        if let ChatPart::Compaction(part) = part {
            Some(part)
        } else {
            None
        }
    });
    parts.collect()
}

// RC-CHAT-CONTROLLER-6.1, RC-CHAT-CONTROLLER-6.2: the controller asks for a compaction once the
// conversation fills its share of the window, and not while a figure is missing.
#[test]
fn rc_chat_controller_6_2_asks_for_a_compaction_at_its_share() {
    let mut f = Fixture::new();
    f.send("Go on");
    assert!(!f.controller.needs_compaction());
    f.emit(0, [usage(900, None)]);
    assert!(!f.controller.needs_compaction(), "no window is known");
    f.emit(0, [usage(799, Some(1_000))]);
    assert!(!f.controller.needs_compaction());
    f.emit(0, [usage(800, Some(1_000))]);
    assert!(f.controller.needs_compaction());
    assert!(f.last().parts.is_empty(), "usage draws nothing");

    let mut early = ChatController::new("me", "bot", |_, _| {}).compacts_at(0.5);
    early.set_context_usage(Some(ChatContextUsage {
        tokens: 500,
        window: Some(1_000),
    }));
    assert!(early.needs_compaction());
    early.reset_conversation(Vec::new());
    assert_eq!(early.context_usage(), None);
    assert!(!early.needs_compaction());
}

// RC-CHAT-CONTROLLER-6.1, RC-CHAT-CONTROLLER-6.3, RC-CHAT-STREAM-2.10: the mark runs, then
// completes in place with the tokens before it kept, and the usage follows.
#[test]
fn rc_chat_controller_6_3_a_compaction_makes_room() {
    let mut f = Fixture::new();
    f.send("Go on");
    f.emit(
        0,
        [
            delta("So far."),
            usage(950, Some(1_000)),
            compaction(CompactionStatus::Running, Some(950), None),
        ],
    );
    assert!(f.controller.is_compacting());
    assert!(!f.controller.needs_compaction(), "it already runs");
    f.emit(
        0,
        [
            compaction(CompactionStatus::Complete, None, Some(200)),
            delta("Next."),
        ],
    );
    assert!(!f.controller.is_compacting());
    let marks = compactions(f.last());
    assert_eq!(marks.len(), 1);
    assert_eq!(marks[0].status, CompactionStatus::Complete);
    assert_eq!(marks[0].tokens_before, Some(950));
    assert_eq!(marks[0].tokens_after, Some(200));
    assert_eq!(text_of(f.last()), "So far.|Next.");
    let now = f.controller.context_usage().expect("a usage");
    assert_eq!((now.tokens, now.window), (200, Some(1_000)));
    // Without a figure for what is left none is known until the next reply measures it.
    f.emit(0, [compaction(CompactionStatus::Complete, None, None)]);
    assert_eq!(f.controller.context_usage(), None);
}

// RC-CHAT-STREAM-2.10: a compaction that still runs ends with its reply.
#[test]
fn rc_chat_stream_2_10_a_running_compaction_ends_with_the_reply() {
    for (stopped, status) in [
        (true, CompactionStatus::Stopped),
        (false, CompactionStatus::Complete),
    ] {
        let mut f = Fixture::new();
        f.send("Go on");
        f.emit(0, [compaction(CompactionStatus::Running, None, None)]);
        if stopped {
            f.controller.stop();
        } else {
            f.emit(0, [ChatStreamEvent::Finish]);
        }
        assert_eq!(compactions(f.last())[0].status, status);
        assert!(!f.controller.is_compacting());
    }
}

// RC-CHAT-ACTIVITY-5.1, RC-CHAT-ACTIVITY-5.2, RC-CHAT-PARTS-3.6, RC-CHAT-3.2: the chat says that it
// compacts, without a second line for thinking, and then what it saved.
#[test]
fn rc_chat_activity_5_1_the_chat_shows_a_compaction() {
    let mut harness = harness();
    harness
        .state_mut()
        .fixture
        .controller
        .send(outgoing("Go on"), ChatSendOptions::default());
    let stream = harness.state().fixture.calls.borrow()[0].1.clone();
    stream.emit(compaction(CompactionStatus::Running, Some(182_400), None));
    harness.run_steps(4);
    let running = harness.get_by_role_and_label(Role::Status, "Compacting the conversation…");
    assert!(running.accesskit_node().is_busy());
    assert!(harness.query_by_label("Thinking…").is_none());
    stream.emit(compaction(CompactionStatus::Complete, None, Some(24_000)));
    harness.run_steps(4);
    let words = "Conversation compacted · 182k to 24k tokens";
    harness.get_by_role_and_label(Role::Status, words);
    assert!(harness.query_all_by_label("Thinking…").next().is_some());
    stream.emit(delta("Take the coast."));
    stream.emit(compaction(CompactionStatus::Failed, None, None));
    stream.emit(ChatStreamEvent::Finish);
    harness.run_steps(4);
    harness.get_by_role_and_label(Role::Status, "The conversation could not be compacted");
}

// RC-CHAT-ACTIVITY-5.1: a completed compaction shows the compaction glyph; a stopped or failed one
// its own icon, and a running one the busy indicator.
#[test]
fn rc_chat_activity_5_1_compaction_icons() {
    assert_eq!(CompactionStatus::Complete.glyph(), Some(Glyph::Compaction));
    assert_eq!(CompactionStatus::Stopped.glyph(), Some(Glyph::Stop));
    assert_eq!(
        CompactionStatus::Failed.glyph(),
        Some(Glyph::WarningTriangle)
    );
    assert_eq!(CompactionStatus::Running.glyph(), None);
}
