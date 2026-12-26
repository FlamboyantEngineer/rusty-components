//! The chat reply scroll lab: a message sent to an idle assistant chat glides to the top of the
//! view with blank space below for the reply, as ui-components' chat-reply-scroll lab shows
//! (RC-CHAT-TRANSCRIPT-1.5).

use std::collections::VecDeque;

use egui::Ui;
use rusty_components::{
    Button, ChatMessageData, ChatOutgoingMessage, ChatParticipant, ChatPreset, ChatSendOptions,
    ChatStreamEvent, ScrollMode, Size, Switch, Variant,
};

use crate::chat_lab::agent::{ScriptedAgent, Step, last_words, words};
use crate::section::{caption, section};

/// 2026-03-02 10:05 UTC, in seconds: the lab's wall clock starts here.
const LAB_START: f64 = 1_772_445_900.0;

const SHORT: &str = "Sure: take the morning ferry.";
const MEDIUM: &str = "The coastal path is about twelve kilometres a day, with a café at each end. \
                      Start early to catch the low tide at the second cove, and keep the last \
                      hour for the climb back to the village.";

/// The reply to the conversation, by the words of its last message: “short”, “long” or medium.
fn script(messages: &[ChatMessageData], _turn: usize) -> VecDeque<Step> {
    let asked = last_words(messages);
    let mut steps = VecDeque::new();
    if asked.contains("short") {
        steps.extend(words(SHORT));
    } else if asked.contains("long") {
        for day in 1..=12 {
            steps.extend(words(&format!(
                "Day {day}: walk the next stretch of the coast, stop for lunch in the harbour and \
                 reach the night's inn before the tide turns.\n\n"
            )));
        }
    } else {
        steps.extend(words(MEDIUM));
    }
    steps.push_back(Step::Emit(ChatStreamEvent::Finish));
    steps
}

/// Ten finished turns, so a new message starts at the bottom of a full view.
fn history() -> Vec<ChatMessageData> {
    (0..20)
        .map(|n| {
            let (author, text) = if n % 2 == 0 {
                ("me", format!("Question {} about the walk?", n / 2 + 1))
            } else {
                ("assistant", MEDIUM.to_owned())
            };
            ChatMessageData::new(
                format!("seed-{n}"),
                Some(author),
                format!("2026-03-02T09:{:02}:00Z", n * 2),
                vec![rusty_components::ChatPart::text(text)],
            )
        })
        .collect()
}

/// One chat over its own scripted assistant.
#[derive(Debug)]
struct Demo {
    agent: ScriptedAgent,
}

impl Demo {
    fn new() -> Self {
        Self {
            agent: ScriptedAgent::new("me", "assistant", LAB_START, history(), script),
        }
    }

    fn show(&mut self, ui: &mut Ui, id: &str, mode: ScrollMode) {
        self.agent.tick(ui);
        let people = [
            ChatParticipant::new("me", "Sam Rivera"),
            ChatParticipant::assistant("assistant", "Trip planner"),
        ];
        let now = self.agent.now();
        let controller = &mut self.agent.controller;
        let pending = controller.is_pending();
        ui.horizontal_wrapped(|ui| {
            for (label, text) in [
                ("Send, short reply", "Give me the short answer."),
                ("Send, medium reply", "What should I pack?"),
                ("Send, long reply", "Plan the whole long walk."),
            ] {
                let button = Button::new(label).variant(Variant::Outline).size(Size::Sm);
                if ui.add(button).clicked() {
                    controller.send(outgoing(text), ChatSendOptions::default());
                }
            }
            let steer = Button::new("Steer now")
                .variant(Variant::Outline)
                .size(Size::Sm);
            if ui.add_enabled(pending, steer).clicked() {
                controller.send_now(
                    outgoing("Change of plan: keep it short."),
                    ChatSendOptions::default(),
                );
            }
        });
        let response = controller
            .chat(id, &people)
            .conversation(id)
            .preset(ChatPreset::Assistant)
            .scroll_mode(mode)
            .now(now)
            .height(420.0)
            .placeholder("Ask the planner")
            .label("Conversation with the trip planner")
            .show(ui);
        controller.apply(&response);
        ui.add(Switch::new(&mut self.agent.hold, "Hold the reply"));
        let queued = controller.queue().len();
        let count = controller.messages().len();
        caption(
            ui,
            &format!(
                "{count} messages · {} · {queued} queued",
                if pending { "a reply runs" } else { "idle" }
            ),
        );
    }
}

fn outgoing(text: &str) -> ChatOutgoingMessage {
    ChatOutgoingMessage {
        text: text.to_owned(),
        ..ChatOutgoingMessage::default()
    }
}

/// The reply scroll lab's state.
#[derive(Debug)]
pub struct ReplyScrollLab {
    anchored: Demo,
    following: Demo,
}

/// The chat reply scroll lab.
pub fn chat_reply_scroll(ui: &mut Ui, lab: &mut Option<ReplyScrollLab>) {
    let lab = lab.get_or_insert_with(|| ReplyScrollLab {
        anchored: Demo::new(),
        following: Demo::new(),
    });
    section(
        ui,
        "Reply to an idle chat",
        "The message you send glides to the top of the view, speeding up, holding speed and slowing down, and leaves blank space below for the reply. A reply taller than that space is followed to the end. Scroll up, then back down: scrolling stops at the end of the conversation, as the blank space you scrolled out of is gone. Sending while a reply runs queues the message, which glides too when it is sent automatically; Steer now hands the message to the running reply at once without stopping it, and the view stays where it is. Turn a wheel during the glide to stop it.",
        |ui| {
            lab.anchored
                .show(ui, "reply-scroll-anchored", ScrollMode::Anchor);
        },
    );
    section(
        ui,
        "Following, for comparison",
        "The same chat in follow mode: the view stays at the bottom and grows with the reply.",
        |ui| {
            lab.following
                .show(ui, "reply-scroll-following", ScrollMode::Follow);
        },
    );
}
