//! The live sections (`chat-assistant-cases.tsx`, `chat-everything-cases.tsx`): an agent app with
//! its conversations in a list beside the open one, short chats to keep typing in while a reply
//! streams, and one chat where a team and the trip planner talk.

use egui::Ui;
use rusty_components::{
    ChatConversation, ChatFile, ChatList, ChatMessageData, ChatModelPicker, ChatOutgoingMessage,
    ChatPart, ChatResponse, ChatTextPart, Glyph, ScrollMode, TokenKind,
};

use super::agent::{ScriptedAgent, answer_script};
use super::people::team_messages;
use super::planner::planner_script;
use super::presets::{assistant_chat, planner_commands, record_header};
use super::{
    ChatLab, LAB_NOW, PLANNER, READER, ana, assistant_people, ben, cells, log_line, mia, planner,
    reader, text_message,
};
use crate::conversation_labs::{
    LAB_EFFORT_INFO, LAB_MORE_MODELS_INFO, chat_lab_models, lab_efforts,
};
use crate::section::{caption, section};

/// A conversation of the agent app.
#[derive(Debug)]
struct AgentConversation {
    id: String,
    title: String,
    agent: ScriptedAgent,
}

#[derive(Debug, Default)]
pub(crate) struct LiveState {
    conversations: Vec<AgentConversation>,
    open: usize,
    started: usize,
    files: usize,
    log: Vec<String>,
    typing: Vec<ScriptedAgent>,
    everything: Option<Everything>,
}

/// The team's conversation with the planner in it.
#[derive(Debug)]
struct Everything {
    agent: ScriptedAgent,
    typing: Vec<String>,
    answers: Vec<f64>,
    sent: usize,
    last_read: Option<String>,
    log: Vec<String>,
}

fn conversation(id: &str, title: &str, messages: Vec<ChatMessageData>) -> AgentConversation {
    AgentConversation {
        id: id.to_owned(),
        title: title.to_owned(),
        agent: ScriptedAgent::new(READER, PLANNER, LAB_NOW, messages, planner_script(READER)),
    }
}

/// The agent app's earlier conversations (`agentConversations`).
fn agent_conversations() -> Vec<AgentConversation> {
    let pair = |id: &str, time: &str, asked: &str, answer: &str| {
        vec![
            text_message(&format!("{id}-ask"), READER, time, asked),
            text_message(&format!("{id}-answer"), PLANNER, time, answer),
        ]
    };
    vec![
        conversation(
            "agent-lisbon",
            "Two days in Lisbon",
            pair(
                "lisbon",
                "2026-04-20T09:58:00",
                "Which day is best for the castle?",
                "Go on **Saturday morning**: it opens at nine and the queue is short before ten.",
            ),
        ),
        conversation(
            "agent-packing",
            "Packing list",
            pair(
                "packing",
                "2026-04-19T18:10:00",
                "What should I pack for May?",
                "Pack **layers**:\n- a light jacket\n- walking shoes\n- sunscreen",
            ),
        ),
        conversation(
            "agent-budget",
            "Weekend budget",
            pair(
                "budget",
                "2026-04-18T12:00:00",
                "How much for two days?",
                "About **€240** each: €120 for the room, €70 for food and €50 for tickets.",
            ),
        ),
        conversation(
            "agent-museums",
            "Museums on Monday",
            pair(
                "museums",
                "2026-04-16T16:30:00",
                "Which museums open on Monday?",
                "Most close on Monday; the Gulbenkian's garden and the MAAT stay open.",
            ),
        ),
    ]
}

/// The text of a message's text parts.
fn message_text(message: &ChatMessageData) -> Option<String> {
    let text: String = message
        .parts
        .iter()
        .filter_map(|part| match part {
            ChatPart::Text(text) => Some(text.text.as_str()),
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
        .collect();
    (!text.is_empty()).then_some(text)
}

fn list_row(conversation: &AgentConversation) -> ChatConversation {
    let controller = &conversation.agent.controller;
    let last = controller.messages().last();
    ChatConversation {
        last_message: last
            .and_then(message_text)
            .map(|text| text.replace(['*', '`'], "").replace('\n', " ")),
        time: last.map(|message| message.created_at.clone()),
        glyph: Some(Glyph::Sparkles),
        activity: controller.is_pending().then(|| "Working".to_owned()),
        ..ChatConversation::new(conversation.id.clone(), conversation.title.clone())
    }
}

/// Starts an empty conversation and opens it.
fn start_new(state: &mut LiveState) {
    state.started += 1;
    let id = format!("agent-new-{}", state.started);
    state
        .conversations
        .insert(0, conversation(&id, "New chat", Vec::new()));
    state.open = 0;
}

/// The Assistant, live section.
pub(crate) fn assistant_live(ui: &mut Ui, lab: &mut ChatLab) {
    let state = &mut lab.live;
    if state.conversations.is_empty() {
        state.conversations = agent_conversations();
    }
    for conversation in &mut state.conversations {
        conversation.agent.tick(ui);
        // The first message names a new conversation.
        if conversation.title == "New chat"
            && let Some(first) = conversation.agent.controller.messages().first()
            && let Some(text) = message_text(first)
        {
            conversation.title = text.chars().take(32).collect();
        }
    }
    section(
        ui,
        "Assistant, live",
        "A full agent chat: earlier conversations with a fake trip planner in a list beside the open one. The planner reacts to the reader's messages: 👀 while it works on a message, then 👍 (❤️ for a thank-you) once it has answered. Send a message for the full answer streamed through the controller: tool calls with a live status line, Markdown with a table, code and sources. Type / for the other behaviours: book (an approval awaited in the stream: Approve, Deny with a reason, Always allow), cancel (an approval answered by a new turn), ask (questions), plan (a plan, a diff and a terminal block) or ferry (fails once: Retry). A reply goes on streaming while another conversation is open, and its row says it is working. The header's icon buttons read, from the right, New chat, history, AI settings and search: New chat (here or in the list) opens an empty conversation, its first message naming it, and Chat history searches the same conversations as the list. AI settings reports to the host below. Stop ends a reply and keeps its text; messages sent while it runs wait in the queue above the composer. Attach files with the paperclip, press Up in the empty composer to recall earlier prompts, and copy or rate a reply. The model picker beside the send button chooses the model and effort of your next message.",
        |ui| {
            let rows: Vec<ChatConversation> = state.conversations.iter().map(list_row).collect();
            let commands = planner_commands();
            let models = chat_lab_models();
            let efforts = lab_efforts();
            let people = assistant_people();
            let mut new_chat = false;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                cells(ui, 260.0, [(String::new(), ())], |ui, ()| {
                    let Some(open) = state.conversations.get(state.open).map(|c| c.id.clone())
                    else {
                        return;
                    };
                    let out = ChatList::new("lab-live-list", &rows)
                        .label("Conversations")
                        .heading("Recents")
                        .selected(Some(&open))
                        .new_chat(true)
                        .show_search(true)
                        .now(LAB_NOW)
                        .height(680.0)
                        .show(ui);
                    if let Some(id) = out.selected
                        && let Some(at) = state.conversations.iter().position(|c| c.id == id)
                    {
                        state.open = at;
                    }
                    new_chat |= out.new_chat;
                });
                let width = ui.available_width();
                ui.vertical(|ui| {
                    ui.set_width(width);
                    let Some(open) = state.conversations.get_mut(state.open) else {
                        return;
                    };
                    let now = open.agent.now();
                    let controller = &mut open.agent.controller;
                    let chat = controller
                        .chat(("lab-live", open.id.as_str()), &people)
                        .conversation(&open.id)
                        .title(open.title.clone())
                        .now(now)
                        .height(680.0)
                        .copies(true)
                        .feedback(["Too long", "Not accurate", "Missed my question"])
                        .composer_start_controls(|ui, controls| {
                            controls.attach(ui);
                        });
                    let out = assistant_chat(chat, &commands, &models, &efforts, "lab-live-picker")
                        .history_menu(&rows)
                        .show(ui);
                    controller.apply(&out);
                    react(controller, &out);
                    if out.attach {
                        state.files += 1;
                        controller.attach(vec![
                            ChatFile::new(format!("photo-{}.jpg", state.files))
                                .media_type("image/jpeg")
                                .size(240_000),
                        ]);
                    }
                    if let Some(id) = &out.copied {
                        state.log.push(format!("copied {id}"));
                    }
                    if let Some((id, _)) = &out.feedback {
                        state.log.push(format!("rated {id}"));
                    }
                    record_header(&mut state.log, &out);
                    if let Some(id) = &out.history_selected
                        && let Some(at) = rows.iter().position(|row| row.id == *id)
                    {
                        state.open = at;
                    }
                    new_chat |= out.new_chat;
                });
            });
            if new_chat {
                start_new(state);
            }
            let allowed = state
                .conversations
                .get(state.open)
                .map(|open| open.agent.controller.always_allowed())
                .unwrap_or_default();
            caption(
                ui,
                &format!(
                    "Always allowed: {}",
                    if allowed.is_empty() {
                        "nothing".to_owned()
                    } else {
                        allowed.join(", ")
                    }
                ),
            );
            log_line(ui, "Host callbacks", &state.log);
        },
    );
}

/// Applies the reader's reaction to the controller's conversation.
fn react(controller: &mut rusty_components::ChatController, out: &ChatResponse) {
    if let Some((id, change)) = &out.reacted {
        let (id, change) = (id.clone(), change.clone());
        controller.update_messages(move |messages| {
            rusty_components::set_message_reaction(messages, &id, &change);
        });
    }
}

/// The Typing while a reply streams section.
pub(crate) fn typing_while_streaming(ui: &mut Ui, lab: &mut ChatLab) {
    let agents = &mut lab.live.typing;
    if agents.is_empty() {
        for _ in 0..4 {
            let messages = vec![
                text_message(
                    "typing-hello",
                    READER,
                    "2026-04-20T09:58:00",
                    "Which day is best for the castle?",
                ),
                text_message(
                    "typing-hello-reply",
                    PLANNER,
                    "2026-04-20T09:58:10",
                    "Go on **Saturday morning**: it opens at nine and the queue is short before ten.",
                ),
            ];
            agents.push(ScriptedAgent::new(
                READER,
                PLANNER,
                LAB_NOW,
                messages,
                answer_script,
            ));
        }
    }
    for agent in agents.iter_mut() {
        agent.tick(ui);
    }
    section(
        ui,
        "Typing while a reply streams",
        "Short chats that follow the latest message. Send a question (an anchoring chat keeps it at the top: scroll to the bottom or press Jump to latest to follow the reply), then type your next message while the answer streams, adding lines with Shift+Enter so the composer grows: the transcript keeps following, and your draft and focus stay put. Scroll up first and typing keeps your place instead.",
        |ui| {
            let people = assistant_people();
            let modes = [
                (ScrollMode::Anchor, false, "anchor, plain"),
                (ScrollMode::Anchor, true, "anchor, virtualized"),
                (ScrollMode::Follow, false, "follow, plain"),
                (ScrollMode::Follow, true, "follow, virtualized"),
            ];
            let items = modes.into_iter().zip(agents.iter_mut()).map(
                |((mode, virtualized, label), agent)| {
                    (label.to_owned(), (mode, virtualized, label, agent))
                },
            );
            cells(ui, 400.0, items, |ui, (mode, virtualized, label, agent)| {
                let now = agent.now();
                let controller = &mut agent.controller;
                let out = controller
                    .chat(("lab-typing", label), &people)
                    .title("Trip planner")
                    .label(format!("Trip planner, {label}"))
                    .now(now)
                    .height(420.0)
                    .scroll_mode(mode)
                    .virtualized(virtualized)
                    .placeholder("Ask, then keep typing…")
                    .show(ui);
                controller.apply(&out);
            });
        },
    );
}

/// Whether the message goes to the planner: a `/` command or an @Trip planner mention.
fn for_planner(message: &ChatOutgoingMessage) -> bool {
    message
        .tokens
        .iter()
        .any(|token| token.kind == TokenKind::Command || token.id == PLANNER)
}

impl Everything {
    fn new() -> Self {
        Self {
            agent: ScriptedAgent::new(
                READER,
                PLANNER,
                LAB_NOW,
                team_messages(),
                planner_script(READER),
            ),
            typing: Vec::new(),
            answers: Vec::new(),
            sent: 0,
            last_read: None,
            log: Vec::new(),
        }
    }

    /// Sends a message to the team, and Ana answers.
    fn send_to_team(&mut self, message: ChatOutgoingMessage, time: f64) {
        self.sent += 1;
        let mut parts = Vec::new();
        if !message.attachments.is_empty() {
            parts.push(ChatPart::Files(rusty_components::ChatFilesPart {
                id: None,
                attachments: message.attachments,
            }));
        }
        parts.push(ChatPart::Text(ChatTextPart {
            text: message.text,
            tokens: message.tokens,
            ..ChatTextPart::default()
        }));
        let mut sent = ChatMessageData::new(
            format!("everything-sent-{}", self.sent),
            Some(READER),
            super::LAB_NOW_TEXT,
            parts,
        );
        sent.reply_to = message.reply_to;
        sent.delivery = Some(rusty_components::ChatDelivery::Delivered);
        self.agent
            .controller
            .update_messages(move |messages| messages.push(sent));
        self.answers.push(time + 2.8);
        self.typing = vec!["ana".to_owned()];
    }

    fn tick(&mut self, ui: &Ui) {
        self.agent.tick(ui);
        let time = ui.input(|input| input.time);
        let due = self.answers.iter().filter(|at| **at <= time).count();
        self.answers.retain(|at| *at > time);
        for _ in 0..due {
            self.sent += 1;
            let answer = text_message(
                &format!("everything-ana-{}", self.sent),
                "ana",
                "2026-04-20T10:30:00",
                "Sounds good to me!",
            );
            self.agent
                .controller
                .update_messages(move |messages| messages.push(answer));
        }
        if self.answers.is_empty() {
            self.typing.clear();
        } else {
            ui.ctx().request_repaint();
        }
    }
}

/// The Everything in one chat section.
pub(crate) fn everything(ui: &mut Ui, lab: &mut ChatLab) {
    let demo = lab.live.everything.get_or_insert_with(Everything::new);
    demo.tick(ui);
    section(
        ui,
        "Everything in one chat",
        "A team plans a weekend with a trip planner in the conversation. A message with a / command or an @Trip planner mention goes to the planner, streaming through the controller; any other message goes to the team, and Ana answers. History: scroll to the top for older pages. Unread and receipts: the New messages divider, the unread bar with Jump, and the avatars of who read up to a message. Messages: reactions, quotes that jump to the message they answer, edits, mention pills. The planner: type / and pick summarize, book, cancel, ask, plan or ferry. Stop and queue: Stop ends a reply and keeps its text; messages sent while it replies wait above the composer. Composer: @ mentions and / commands become pills; Up in the empty composer recalls what you sent. Model picker beside Send. Hover a message to copy it, rate a planner reply, and search the conversation from the header.",
        |ui| {
            let people = vec![reader(), ana(), ben(), mia(), planner()];
            let read = [("ana", "team-14"), ("ben", "team-12"), ("mia", "team-14")]
                .map(|(who, at)| (who.to_owned(), at.to_owned()));
            let commands = planner_commands();
            let models = chat_lab_models();
            let efforts = lab_efforts();
            let now = demo.agent.now();
            let typing = demo.typing.clone();
            let controller = &mut demo.agent.controller;
            let chat = controller
                .chat("lab-everything", &people)
                .conversation("lab-everything")
                .now(now)
                .height(680.0)
                .typing(&typing)
                .read_positions(&read)
                .first_unread(Some("team-9"))
                .copies(true)
                .feedback(["Too long", "Not accurate", "Missed my question"])
                .replies(true)
                .reacts(true);
            let mut out = chat
                .title("Lisbon weekend")
                .searchable(true)
                .commands(&commands)
                .placeholder("Message the team, or type / for the trip planner")
                .composer_end_controls(|ui, controls| {
                    let _ = controls.model_picker(
                        ui,
                        ChatModelPicker::new("lab-everything-picker", &models)
                            .efforts(&efforts)
                            .default_model("balanced")
                            .effort_info(LAB_EFFORT_INFO)
                            .more_models_info(LAB_MORE_MODELS_INFO),
                    );
                })
                .show(ui);
            let time = ui.input(|input| input.time);
            let team_message = out.sent.take_if(|message| !for_planner(message));
            controller.apply(&out);
            react(controller, &out);
            if let Some(message) = team_message {
                demo.send_to_team(message, time);
            }
            if let Some(id) = &out.read {
                demo.last_read = Some(id.clone());
            }
            if let Some(id) = &out.copied {
                demo.log.push(format!("copied {id}"));
            }
            record_header(&mut demo.log, &out);
            caption(
                ui,
                &format!("Read up to {}", demo.last_read.as_deref().unwrap_or("none")),
            );
            log_line(ui, "Host callbacks", &demo.log);
        },
    );
}
