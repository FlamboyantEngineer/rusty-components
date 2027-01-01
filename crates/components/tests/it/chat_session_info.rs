//! The session's details: what the controller keeps of the models, work time and tokens, and the
//! composer's "+" menu item that shows them.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use egui::accesskit::Role;
use egui_kittest::Harness;

use rusty_components::{
    ApprovalDecision, ChatController, ChatMessageData, ChatOutgoingMessage, ChatParticipant,
    ChatPreset, ChatReaderResponse, ChatRequestTarget, ChatSendContext, ChatSendOptions,
    ChatSessionInfo, ChatSessionModel, ChatSessionTokens, ChatStreamEvent, ToolCallEvent,
};

use super::support::{Drive as _, window_of};

/// 2026-03-02 10:05 UTC, in milliseconds.
const START: i64 = 1_772_445_900_000;

type Calls = Rc<RefCell<Vec<ChatSendContext>>>;

/// A controller whose host keeps each reply's context, on a clock the test moves.
struct Fixture {
    controller: ChatController,
    calls: Calls,
    clock: Rc<Cell<i64>>,
    ctx: egui::Context,
}

impl Fixture {
    fn new() -> Self {
        Self::shown(false)
    }

    /// With `shown`, the chat it sets up offers Session info in its "+" menu.
    fn shown(shown: bool) -> Self {
        let calls = Calls::default();
        let clock = Rc::new(Cell::new(START));
        let (sends, now) = (Rc::clone(&calls), Rc::clone(&clock));
        let controller = ChatController::new("me", "bot", move |_, context| {
            sends.borrow_mut().push(context);
        })
        .clock(move || jiff::Timestamp::from_millisecond(now.get()).expect("a valid time"))
        .show_session_info(shown);
        Self {
            controller,
            calls,
            clock,
            ctx: egui::Context::default(),
        }
    }

    fn send(&mut self, text: &str) {
        let message = ChatOutgoingMessage {
            text: text.to_owned(),
            ..ChatOutgoingMessage::default()
        };
        self.controller.send(message, ChatSendOptions::default());
    }

    /// Streams `events` into the latest reply and lets the controller take them.
    fn emit(&mut self, events: impl IntoIterator<Item = ChatStreamEvent>) {
        let stream = self.calls.borrow().last().cloned().expect("a reply");
        for event in events {
            stream.emit(event);
        }
        self.controller.poll(&self.ctx);
    }

    fn advance(&self, milliseconds: i64) {
        self.clock.set(self.clock.get() + milliseconds);
    }
}

fn model(provider: &str, name: &str) -> ChatStreamEvent {
    ChatStreamEvent::Model {
        model: name.to_owned(),
        provider: Some(provider.to_owned()),
    }
}

fn tokens(input: u64, reasoning: u64, output: u64) -> ChatStreamEvent {
    ChatStreamEvent::Tokens(ChatSessionTokens {
        input,
        reasoning,
        output,
    })
}

fn entry(provider: &str, name: &str) -> ChatSessionModel {
    ChatSessionModel {
        model: name.to_owned(),
        provider: Some(provider.to_owned()),
    }
}

// RC-CHAT-CONTROLLER-9.1: each model once in the order it answered, the tokens summed, the reply
// unchanged.
#[test]
fn rc_chat_controller_9_1_sums_the_tokens_and_lists_each_model_once() {
    let mut f = Fixture::new();
    assert_eq!(f.controller.session_info(), &ChatSessionInfo::default());
    f.send("Plan the trip");
    f.emit([
        model("Northwind", "atlas-large"),
        tokens(1200, 300, 80),
        ChatStreamEvent::TextDelta("Here is a plan.".to_owned()),
        tokens(400, 0, 20),
        ChatStreamEvent::Finish,
    ]);
    f.send("Shorter");
    f.emit([
        model("Northwind", "atlas-large"),
        model("Southwind", "brisk-small"),
        ChatStreamEvent::Model {
            model: String::new(),
            provider: None,
        },
        tokens(100, 0, 0),
        ChatStreamEvent::Finish,
    ]);
    let info = f.controller.session_info();
    assert_eq!(
        info.models,
        [
            entry("Northwind", "atlas-large"),
            entry("Southwind", "brisk-small")
        ]
    );
    assert_eq!(
        info.tokens,
        ChatSessionTokens {
            input: 1700,
            reasoning: 300,
            output: 100
        }
    );
    let reply = &f.controller.messages()[1];
    assert_eq!(reply.parts.len(), 1, "model and tokens draw nothing");
}

// RC-CHAT-CONTROLLER-9.2: the work time runs from a reply's start to its end, without the time an
// awaited approval waits for the reader.
#[test]
fn rc_chat_controller_9_2_times_the_replies_without_the_readers_wait() {
    let mut f = Fixture::new();
    f.send("Deploy it");
    f.advance(2000);
    f.emit([
        ChatStreamEvent::ToolCall(ToolCallEvent {
            id: "c1".to_owned(),
            name: "deploy".to_owned(),
            ..ToolCallEvent::default()
        }),
        ChatStreamEvent::ApprovalRequest {
            id: "c1".to_owned(),
            scope_label: None,
            awaits: true,
        },
    ]);
    let waiter = f.calls.borrow()[0].wait_for("c1");
    assert_eq!(f.controller.session_info().work_ms, 2000);
    assert_eq!(f.controller.session_info().working_since, None);
    f.advance(60_000);
    let reply: &ChatMessageData = &f.controller.messages()[1];
    let target = ChatRequestTarget {
        message_id: reply.id.clone(),
        part_id: "c1".to_owned(),
    };
    f.controller.approve(&target);
    assert!(matches!(
        waiter.try_take(),
        Some(Ok(ChatReaderResponse::Approval {
            decision: ApprovalDecision::Approved,
            ..
        }))
    ));
    f.advance(3000);
    assert_eq!(f.controller.session_info().work_ms_at(f.clock.get()), 5000);
    f.emit([ChatStreamEvent::Finish]);
    assert_eq!(f.controller.session_info().work_ms, 5000);
    assert_eq!(f.controller.session_info().working_since, None);
}

// RC-CHAT-CONTROLLER-9.3: stored details come back and the next reply counts on from them; a reset
// starts them over.
#[test]
fn rc_chat_controller_9_3_puts_stored_details_back_and_resets_them() {
    let mut f = Fixture::new();
    let stored = ChatSessionInfo {
        models: vec![ChatSessionModel {
            model: "atlas-large".to_owned(),
            provider: None,
        }],
        work_ms: 90_000,
        working_since: None,
        tokens: ChatSessionTokens {
            input: 10,
            reasoning: 0,
            output: 5,
        },
    };
    f.controller.set_session_info(Some(stored.clone()));
    assert_eq!(f.controller.session_info(), &stored);
    f.send("Go on");
    f.advance(1000);
    f.emit([tokens(0, 0, 5), ChatStreamEvent::Finish]);
    assert_eq!(f.controller.session_info().work_ms, 91_000);
    assert_eq!(f.controller.session_info().tokens.output, 10);
    f.controller.reset_conversation(Vec::new());
    assert_eq!(f.controller.session_info(), &ChatSessionInfo::default());
}

struct Host {
    fixture: Fixture,
}

fn harness(shown: bool) -> Harness<'static, Host> {
    let fixture = Fixture::shown(shown);
    window_of(egui::vec2(720.0, 640.0), Host { fixture }, |ui, host| {
        rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
        let people = [
            ChatParticipant::new("me", "Sam Rivera"),
            ChatParticipant::assistant("bot", "Trip planner"),
        ];
        let controller = &mut host.fixture.controller;
        controller.poll(ui.ctx());
        let response = controller
            .chat("assistant", &people)
            .preset(ChatPreset::Assistant)
            .placeholder("Write a message")
            .show(ui);
        controller.apply(&response);
    })
}

/// Opens the composer's "+" menu and chooses Session info.
fn open_session_info(harness: &mut Harness<'static, Host>) {
    harness.run_steps(2);
    harness.click(Role::Button, "Add and more").run_steps(2);
    harness.click(Role::MenuItem, "Session info").run_steps(3);
}

// RC-CHAT-4.17, RC-CHAT-CONTROLLER-9.4: with show_session_info, the "+" menu's Session info opens
// the details above the composer.
#[test]
fn rc_chat_4_17_the_menu_item_shows_the_sessions_details() {
    let mut harness = harness(true);
    harness
        .state_mut()
        .fixture
        .controller
        .set_session_info(Some(ChatSessionInfo {
            models: vec![
                entry("Northwind", "atlas-large"),
                entry("Northwind", "brisk-small"),
            ],
            work_ms: 3_725_000,
            working_since: None,
            tokens: ChatSessionTokens {
                input: 12_345,
                reasoning: 678,
                output: 910,
            },
        }));
    open_session_info(&mut harness);
    assert!(harness.shows(Role::Dialog, "Session info"));
    assert!(
        !harness.shows(Role::MenuItem, "Session info"),
        "the menu closed"
    );
    for row in [
        "Provider Northwind",
        "Model atlas-large and brisk-small",
        "Model work time 1 h 2 min 5 s",
        "Input tokens 12,345",
        "Thinking tokens 678",
        "Output tokens 910",
    ] {
        assert!(harness.shows(Role::ListItem, row), "{row}");
    }
}

// RC-CHAT-4.17: what no reply reported reads so, Escape closes the details, and without
// show_session_info the menu has no such item.
#[test]
fn rc_chat_4_17_unreported_details_and_no_item_by_default() {
    let mut shown = harness(true);
    open_session_info(&mut shown);
    assert!(shown.shows(Role::ListItem, "Provider Not reported"));
    assert!(shown.shows(Role::ListItem, "Model work time 0 s"));
    shown.press(egui::Key::Escape).run_steps(3);
    assert!(!shown.shows(Role::Dialog, "Session info"));
    let mut hidden = harness(false);
    hidden.run_steps(2);
    hidden.click(Role::Button, "Add and more").run_steps(2);
    assert!(!hidden.shows(Role::MenuItem, "Session info"));
}
