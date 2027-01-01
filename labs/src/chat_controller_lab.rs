//! The chat controller lab: an assistant chat whose conversation, replies, queue, approvals,
//! questions, recall history and uploads a `ChatController` keeps, over a scripted service that
//! streams one event every 60 ms from the lab's frame loop.

use std::collections::VecDeque;

use egui::Ui;
use rusty_components::{
    ChatCompactionPart, ChatContextUsage, ChatFile, ChatMessageData, ChatPart, ChatParticipant,
    ChatPreset, ChatQuestionItem, ChatQuestionOption, ChatSessionTokens, ChatStreamEvent,
    ChatToolKind, CompactionStatus, QuestionSelection, Switch,
};

use crate::chat_lab::agent::{ScriptedAgent, Step, last_words, pause, result, tool, words};
use crate::section::{caption, listed, section};

/// 2026-03-02 10:05 UTC, in seconds: the lab's wall clock starts here.
pub(crate) const LAB_START: f64 = 1_772_445_900.0;

/// The controller lab's state.
#[derive(Debug)]
pub struct ControllerLab {
    agent: ScriptedAgent,
    files: usize,
    paste_samples: bool,
    allowed: Vec<String>,
    updates: bool,
    session_info: bool,
}

/// The service's script for a reply to the conversation, by the words of its last message. Each
/// reply first names its model and reports the tokens of its request to the model, which the
/// composer's Session info adds up.
pub(crate) fn script(messages: &[ChatMessageData], turn: usize) -> VecDeque<Step> {
    let mut steps = reply(messages, turn);
    let read: usize = messages.iter().map(|message| text_of(message).len()).sum();
    let written: usize = steps.iter().map(written).sum();
    // About four characters to a token, and the service's instructions before the conversation.
    let tokens = ChatSessionTokens {
        input: u64::try_from(read / 4 + 1800).unwrap_or(u64::MAX),
        reasoning: 240,
        output: u64::try_from(written / 4).unwrap_or(u64::MAX),
    };
    steps.push_front(Step::Emit(ChatStreamEvent::Tokens(tokens)));
    steps.push_front(Step::Emit(ChatStreamEvent::Model {
        model: if turn.is_multiple_of(2) {
            "Balanced"
        } else {
            "Swift"
        }
        .to_owned(),
        provider: Some("Sample Cloud".to_owned()),
    }));
    steps
}

/// The characters a step writes into the answer.
fn written(step: &Step) -> usize {
    if let Step::Emit(ChatStreamEvent::TextDelta(text)) = step {
        text.len()
    } else {
        0
    }
}

/// The text of a message's text parts.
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
        .collect()
}

/// The reply itself.
fn reply(messages: &[ChatMessageData], turn: usize) -> VecDeque<Step> {
    let last = messages.last();
    let asked = last_words(messages);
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
    steps.extend(pause("Thinking…", 8));
    steps.push_back(Step::Emit(ChatStreamEvent::ReasoningEnd {
        id: thinking,
        duration_ms: None,
    }));
    steps.push_back(Step::Emit(ChatStreamEvent::Status(String::new())));
    if asked.contains("delete") || asked.contains("remove") {
        let id = format!("delete-{turn}");
        steps.push_back(tool(
            &id,
            "delete_file",
            "old-route.txt",
            ChatToolKind::Edit,
        ));
        steps.push_back(Step::Emit(ChatStreamEvent::ApprovalRequest {
            id: id.clone(),
            scope_label: Some("Deleting files".to_owned()),
            awaits: true,
        }));
        let mut approved = vec![result(&id, "Deleted")];
        approved.extend(words("Done: the old route is gone from the notes."));
        approved.push(Step::Emit(ChatStreamEvent::Finish));
        let mut denied: Vec<Step> = words("All right, I left the old route.").collect();
        denied.push(Step::Emit(ChatStreamEvent::Finish));
        steps.push_back(Step::AwaitApproval {
            id,
            approved,
            denied,
        });
        return steps;
    } else if asked.contains("compare") {
        // Updates between the steps: Show updates leaves them out and brings them back.
        for (step, (update, name, target, found)) in [
            (
                "I'll read the notes on both paths first.",
                "search_notes",
                "coast and ridge",
                "5 notes",
            ),
            (
                "The ridge is shorter but steeper, so I'm checking its climb.",
                "read_profile",
                "ridge path",
                "640 m of climb",
            ),
            (
                "That leaves the weather on the coast.",
                "check_forecast",
                "Saturday",
                "Dry, light wind",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let note = format!("update-{turn}-{step}");
            steps.extend(update.split_inclusive(' ').map(|word| {
                Step::Emit(ChatStreamEvent::UpdateDelta {
                    id: note.clone(),
                    text: word.to_owned(),
                })
            }));
            let id = format!("compare-{turn}-{step}");
            steps.push_back(tool(&id, name, target, ChatToolKind::Search));
            steps.extend(pause("Comparing the paths…", 12));
            steps.push_back(result(&id, found));
        }
        steps.push_back(Step::Emit(ChatStreamEvent::Status(String::new())));
        steps.extend(words(
            "Take the coastal path: it is longer but nearly flat, and Saturday stays dry.",
        ));
    } else if asked.contains("long") {
        // A conversation that fills the model's window: the service condenses it and goes on.
        let mark = |status, tokens_after| {
            Step::Emit(ChatStreamEvent::Compaction(ChatCompactionPart {
                id: format!("compact-{turn}"),
                status,
                tokens_before: Some(182_000),
                tokens_after,
            }))
        };
        steps.push_back(Step::Emit(ChatStreamEvent::Usage(ChatContextUsage {
            tokens: 182_000,
            window: Some(200_000),
        })));
        steps.push_back(mark(CompactionStatus::Running, None));
        steps.extend(pause("", 50));
        steps.push_back(mark(CompactionStatus::Complete, Some(24_000)));
        steps.extend(pause("Thinking…", 16));
        steps.push_back(Step::Emit(ChatStreamEvent::Status(String::new())));
        steps.extend(words(
            "So far: the coastal path on Saturday, leaving by eight for the low tide.",
        ));
    } else if asked.contains("test") || asked.contains("build") {
        // A long command, to steer while it runs: it goes on and finishes in its own reply.
        let id = format!("command-{turn}");
        steps.extend(words("Running the route checks now. "));
        steps.push_back(tool(
            &id,
            "run_command",
            "check-routes",
            ChatToolKind::Command,
        ));
        steps.extend(pause("Running the route checks…", 70));
        steps.push_back(result(&id, "12 routes checked, all passing"));
        steps.push_back(Step::Emit(ChatStreamEvent::Status(String::new())));
        steps.extend(words("All twelve routes pass their checks."));
    } else if asked.contains("pack") {
        // A card that does not hold the reply: the answer steers it while the check runs on.
        let card = format!("card-{turn}");
        let id = format!("tides-{turn}");
        steps.extend(words("I'll check the tides while you choose. "));
        steps.push_back(Step::Emit(ChatStreamEvent::Question {
            id: card,
            questions: vec![ChatQuestionItem {
                options: vec![
                    ChatQuestionOption::new("rain", "Rain"),
                    ChatQuestionOption::new("sun", "Sun"),
                ],
                ..ChatQuestionItem::new(
                    "weather",
                    "Pack for which weather?",
                    QuestionSelection::Single,
                )
            }],
            awaits: false,
        }));
        steps.push_back(tool(
            &id,
            "check_tides",
            "second cove",
            ChatToolKind::Search,
        ));
        steps.extend(pause("Checking the tides…", 70));
        steps.push_back(result(&id, "Low tide at 09:40"));
        steps.push_back(Step::Emit(ChatStreamEvent::Status(String::new())));
        steps.extend(words(
            "Low tide at the second cove is at 09:40, so leave by eight.",
        ));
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
        steps.push_back(tool(
            &id,
            "search_notes",
            "coastal path",
            ChatToolKind::Search,
        ));
        steps.extend(pause("Searching the notes…", 16));
        steps.push_back(result(&id, "3 notes"));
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
        let welcome = ChatMessageData::new(
            "welcome",
            Some("assistant"),
            "2026-03-02T10:00:00Z",
            vec![ChatPart::text(
                "Hello! Ask me about the coastal walk. Try “delete the old route” for an approval, \
                 “which day?” for a question, “fail” to retry a failed assistant reply, and attach a file.",
            )],
        );
        let mut agent = ScriptedAgent::new("me", "assistant", LAB_START, vec![welcome], script);
        agent.controller.set_shows_session_info(true);
        Self {
            agent,
            files: 0,
            paste_samples: false,
            allowed: Vec::new(),
            updates: true,
            session_info: true,
        }
    }
}

/// The chat controller lab.
pub fn chat_controller(ui: &mut Ui, lab: &mut Option<ControllerLab>) {
    let lab = lab.get_or_insert_with(ControllerLab::new);
    lab.agent.tick(ui);
    section(
        ui,
        "Assistant chat over a controller",
        "useChatController's port: the controller keeps the conversation, folds each reply the host streams through its send context, queues messages sent while a reply runs (steer, edit, move or remove them), dismisses a waiting question when the reader sends instead, and lists the reader's messages for Up-arrow recall. Ask anything for a search and an answer; “run the tests” runs a long command: queue a message meanwhile and press its Steer, and the command goes on while the assistant takes your note. To try a queued edit, edit a follow-up while the command runs, wait for it to finish and save. The saved wording goes out once. Stop targets the reply you were watching, even if it finishes just as you click. “delete the old route” asks to approve a call (Always allow skips the next ask); “which day?” asks a question card; “what to pack” asks one while a check runs, and your answer steers the reply without a message of its own; “fail” fails the reply for Retry; “thanks” earns a reaction; “compare the paths” says what it does between its steps, which Show updates leaves out or brings back, also while the reply runs. “a long talk” fills the model's window, so the service condenses the conversation, marked where it happens, and goes on. Use the paperclip, paste a screenshot (its thumbnail shows at once, while it uploads) or turn on sample files and paste text into the composer. Each file uploads for a second and a half. Remove any file or send the completed ones with the next message. New chat resets the conversation. Session info in the + menu opens the session's details: the provider, the models that answered, the model's work time (paused while an approval waits for you) and the tokens it took.",
        |ui| {
            let people = [
                ChatParticipant::new("me", "Sam Rivera"),
                ChatParticipant::assistant("assistant", "Trip planner"),
            ];
            let now = lab.agent.now();
            let clipboard = crate::conversation_labs::sample_clipboard(ui, &mut lab.paste_samples);
            let controller = &mut lab.agent.controller;
            let response = controller
                .chat("lab-chat-controller", &people)
                .conversation("walk")
                .preset(ChatPreset::Assistant)
                .now(now)
                .height(560.0)
                .placeholder("Ask the planner")
                .clipboard_files(clipboard)
                .replies(true)
                .new_chat_button(true)
                .label("Conversation with the trip planner")
                .composer_start_controls(|ui, controls| {
                    controls.attach(ui);
                })
                .show(ui);
            controller.apply(&response);
            if response.attach {
                lab.files += 1;
                let name = format!("trail-notes-{}.txt", lab.files);
                controller.attach(vec![
                    ChatFile::new(name).media_type("text/plain").size(2_048),
                ]);
            }
            if response.new_chat {
                controller.reset_conversation(Vec::new());
            }
            if let Some((id, change)) = &response.reacted {
                let (id, change) = (id.clone(), change.clone());
                controller.update_messages(move |messages| {
                    rusty_components::set_message_reaction(messages, &id, &change);
                });
            }
            ui.add(Switch::new(&mut lab.agent.hold, "Hold the reply"));
            if ui
                .add(Switch::new(&mut lab.updates, "Show updates"))
                .changed()
            {
                controller.set_shows_updates(lab.updates);
            }
            if ui
                .add(Switch::new(
                    &mut lab.session_info,
                    "Session info in the + menu",
                ))
                .changed()
            {
                controller.set_shows_session_info(lab.session_info);
            }
            lab.allowed = controller.always_allowed().to_vec();
            let count = controller.messages().len();
            let state = format!(
                "{count} {} · {} · {} queued · {} to recall · always allowed: {}",
                if count == 1 { "message" } else { "messages" },
                if controller.is_pending() {
                    "a reply runs"
                } else {
                    "idle"
                },
                controller.queue().len(),
                controller.history().len(),
                listed(&lab.allowed, "none"),
            );
            caption(ui, &state);
            if let Some(usage) = controller.context_usage() {
                let window = usage.window.unwrap_or_default();
                let state = if controller.is_compacting() {
                    "compacting"
                } else if controller.needs_compaction() {
                    "needs compaction"
                } else {
                    "has room"
                };
                caption(
                    ui,
                    &format!("Context: {} of {window} tokens · {state}", usage.tokens),
                );
            }
            if let Some(status) = controller.status_text() {
                caption(ui, &format!("Status: {status}"));
            }
        },
    );
}
