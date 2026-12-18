//! Starting a conversation and States (`chat-state-cases.tsx`): the empty conversation's welcome,
//! plain text against the Markdown default, and a disabled chat.

use egui::Ui;
use rusty_components::{
    Button, ChatMessageData, ChatModelPicker, ChatOutgoingMessage, ChatSendOptions, ChatTextFormat,
    EmptyState, Glyph, Size,
};

use super::agent::{ScriptedAgent, answer_script};
use super::{ChatLab, LAB_NOW, PLANNER, READER, assistant_people, cells, text_message};
use crate::conversation_labs::{chat_lab_models, lab_efforts};
use crate::section::section;

/// The host's line under the composer (`labDisclaimer`).
pub(crate) const DISCLAIMER: &str = "AI can make mistakes. Check important information.";

const STARTERS: [&str; 3] = [
    "Plan a weekend in Lisbon",
    "Which day is best for the castle?",
    "What should I pack for May?",
];

/// The empty conversations' agents.
#[derive(Debug, Default)]
pub(crate) struct StatesState {
    empty: Vec<ScriptedAgent>,
}

/// The Starting a conversation section.
pub(crate) fn starting(ui: &mut Ui, lab: &mut ChatLab) {
    let agents = &mut lab.states.empty;
    if agents.is_empty() {
        for _ in 0..2 {
            agents.push(ScriptedAgent::new(
                READER,
                PLANNER,
                LAB_NOW,
                Vec::new(),
                answer_script,
            ));
        }
    }
    for agent in agents.iter_mut() {
        agent.tick(ui);
    }
    section(
        ui,
        "Starting a conversation",
        "With no messages, the transcript shows the host's empty state, built from stock parts: an EmptyState welcome that says what the assistant is for, with suggested first questions as its actions that send themselves (or none: the welcome stands alone). The first message replaces it, and New conversation brings it back; it is never a message in the history. The host's disclaimer stays under the composer before and after the first message.",
        |ui| {
            let people = assistant_people();
            let items = ["several", "none"]
                .into_iter()
                .zip(agents.iter_mut())
                .map(|(name, agent)| (format!("suggestions: {name}"), (name, agent)));
            cells(ui, 420.0, items, |ui, (name, agent)| {
                if ui
                    .add(Button::new("New conversation").size(Size::Sm))
                    .clicked()
                {
                    agent.controller.reset_conversation(Vec::new());
                }
                let now = agent.now();
                let mut picked = None;
                let out = agent
                    .controller
                    .chat(("lab-empty", name), &people)
                    .label("New conversation with the trip planner")
                    .now(now)
                    .height(460.0)
                    .disclaimer(DISCLAIMER)
                    .placeholder("Ask the trip planner…")
                    .empty_state(|ui| {
                        let _ = EmptyState::new("Plan your next trip")
                            .glyph(Glyph::Sparkles)
                            .description("Ask about places to see, the best days to go and what to pack. Pick a question to start, or write your own.")
                            .show(ui, |ui| {
                                if name == "several" {
                                    ui.horizontal_wrapped(|ui| {
                                        for text in STARTERS {
                                            if ui.add(Button::new(text).size(Size::Sm)).clicked() {
                                                picked = Some(text);
                                            }
                                        }
                                    });
                                }
                            });
                    })
                    .show(ui);
                agent.controller.apply(&out);
                if let Some(text) = picked {
                    agent.controller.send(
                        ChatOutgoingMessage {
                            text: text.to_owned(),
                            ..ChatOutgoingMessage::default()
                        },
                        ChatSendOptions::default(),
                    );
                }
            });
        },
    );
}

/// The same short conversation in each state.
fn state_messages(key: &str) -> Vec<ChatMessageData> {
    vec![
        text_message(
            &format!("{key}-1"),
            READER,
            "2026-04-20T10:00:00",
            "What should I pack?",
        ),
        text_message(
            &format!("{key}-2"),
            PLANNER,
            "2026-04-20T10:01:00",
            "Pack **layers** and `walking shoes`:\n- a light jacket\n- sunscreen",
        ),
    ]
}

/// The States section.
pub(crate) fn states(ui: &mut Ui, _lab: &mut ChatLab) {
    section(
        ui,
        "States",
        "Text renders as Markdown by default; text_format Plain shows it as written, line breaks kept. A disabled chat refuses new messages, and the model picker with them, while the conversation stays readable.",
        |ui| {
            let people = assistant_people();
            let models = chat_lab_models();
            let efforts = lab_efforts();
            cells(
                ui,
                340.0,
                ["markdown", "plain text", "disabled"].map(|s| (s.to_owned(), s)),
                |ui, state| {
                    let key = format!("state-{state}");
                    let messages = state_messages(&key);
                    let mut chat = rusty_components::Chat::new(&key, &messages, &people, READER)
                        .conversation(&key)
                        .label(format!("Conversation ({state})"))
                        .now(LAB_NOW)
                        .height(320.0)
                        .composer(true)
                        .enabled(state != "disabled")
                        .placeholder("Ask the trip planner…")
                        .composer_end_controls(|ui, controls| {
                            let _ = controls.model_picker(
                                ui,
                                ChatModelPicker::new(("lab-state-picker", state), &models)
                                    .efforts(&efforts)
                                    .default_model("balanced"),
                            );
                        });
                    if state == "plain text" {
                        chat = chat.text_format(ChatTextFormat::Plain);
                    }
                    let _ = chat.show(ui);
                },
            );
        },
    );
}
