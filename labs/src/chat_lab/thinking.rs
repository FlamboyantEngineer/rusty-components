//! Thinking (`chat-thinking-cases.tsx`), Streaming caret (`chat-caret-cases.tsx`) and Thinking
//! styles (`chat-thinking-styles.tsx`): what a streaming reply shows while it thinks or acts.

use egui::Ui;
use rusty_components::{
    Button, Chat, ChatMessageData, ChatPart, ChatStatus, ChatTextPart, ChatToolKind, Glyph,
    ScrollMode, StatusLineIcon, TextStatus, ThinkingUntil, ToolCallStatus,
};

use super::{
    ChatLab, LAB_NOW, PLANNER, READER, assistant_people, cells, reasoning_part, text_message,
    tool_part,
};
use crate::section::{Later, caption, cycled, section};

/// The thinking styles' replays: the phase each shows and when it moves on.
#[derive(Debug, Default)]
pub(crate) struct ThinkingState {
    replays: [(usize, Later<()>); 2],
}

const QUESTION: &str = "Which day is best for the castle?";

/// The reader's question and the reply `id`, with `parts`.
fn exchange(
    key: &str,
    status: ChatStatus,
    parts: Vec<ChatPart>,
    status_text: Option<&str>,
) -> Vec<ChatMessageData> {
    let mut reply = ChatMessageData::new(
        format!("{key}-2"),
        Some(PLANNER),
        "2026-04-20T10:00:05Z",
        parts,
    );
    reply.status = status;
    reply.status_text = status_text.map(str::to_owned);
    vec![
        text_message(&format!("{key}-1"), READER, "2026-04-20T10:00:00", QUESTION),
        reply,
    ]
}

fn text(text: &str, streaming: bool) -> ChatPart {
    ChatPart::Text(ChatTextPart {
        text: text.to_owned(),
        status: if streaming {
            TextStatus::Streaming
        } else {
            TextStatus::Complete
        },
        ..ChatTextPart::default()
    })
}

/// A small assistant chat for a matrix cell.
fn cell_chat<'a>(
    id: &'a str,
    messages: &'a [ChatMessageData],
    people: &'a [rusty_components::ChatParticipant],
    height: f32,
) -> Chat<'a> {
    Chat::new(id, messages, people, READER)
        .composer(true)
        .conversation(id)
        .now(LAB_NOW)
        .height(height)
        .label(format!("Conversation ({id})"))
        .placeholder("Ask the trip planner…")
}

/// The Thinking section.
pub(crate) fn thinking(ui: &mut Ui, _lab: &mut ChatLab) {
    section(
        ui,
        "Thinking",
        "While a reply streams and the assistant thinks or acts, the reply ends with a shimmering line: Thinking… by default, the chat's thinking_text, or the reply's status_text when it says what it does; no busy indicator shows unless thinking_icon gives one (the spinner, or a glyph). The line stays through reasoning and tool calls and goes once the text streams in. Who is typing still shows below the transcript.",
        |ui| {
            let people = assistant_people();
            let states = [
                "before any part",
                "custom text",
                "custom icon",
                "status text",
                "reasoning",
                "writing",
            ];
            cells(ui, 320.0, states.map(|s| (s.to_owned(), s)), |ui, state| {
                let parts = match state {
                    "reasoning" => vec![reasoning_part(
                        "why",
                        "The castle opens at nine, so the morning suits it best.",
                        None,
                        None,
                    )],
                    "writing" => vec![text("Saturday morning suits the castle", true)],
                    _ => Vec::new(),
                };
                let key = format!("thinking-{state}");
                let messages = exchange(
                    &key,
                    ChatStatus::Streaming,
                    parts,
                    (state == "status text").then_some("Checking opening hours…"),
                );
                let mut chat =
                    cell_chat(&key, &messages, &people, 320.0).scroll_mode(ScrollMode::Follow);
                if matches!(state, "custom text" | "custom icon") {
                    chat = chat.thinking_text("Pondering…");
                }
                if state == "custom icon" {
                    chat = chat.thinking_icon(StatusLineIcon::Glyph(Glyph::Sparkles));
                }
                let _ = chat.show(ui);
            });
        },
    );
}

/// The Streaming caret section.
pub(crate) fn streaming_caret(ui: &mut Ui, _lab: &mut ChatLab) {
    section(
        ui,
        "Streaming caret",
        "No caret by default: a streaming reply is busy and keeps its thinking line either way. With streaming_caret a caret follows the reply only while its text streams in, not while it thinks or runs a tool, and not once it completes or is cancelled.",
        |ui| {
            let people = assistant_people();
            let replies = ["writing", "thinking", "tool call", "complete", "cancelled"];
            let items = ["default", "streaming_caret"]
                .into_iter()
                .flat_map(|caret| {
                    replies.map(|reply| (format!("{caret}, {reply}"), (caret, reply)))
                });
            cells(ui, 300.0, items, |ui, (caret, reply)| {
                let writing = text("Saturday morning suits the castle", true);
                let tool = tool_part(
                    "hours",
                    "get_opening_hours",
                    Some("Checking opening hours"),
                    None,
                    ChatToolKind::Fetch,
                    ToolCallStatus::Running,
                );
                let (status, parts) = match reply {
                    "writing" => (ChatStatus::Streaming, vec![writing]),
                    "thinking" => (ChatStatus::Streaming, Vec::new()),
                    "tool call" => (ChatStatus::Streaming, vec![writing, tool]),
                    "complete" => (
                        ChatStatus::Complete,
                        vec![text("Saturday morning suits the castle", false)],
                    ),
                    _ => (ChatStatus::Cancelled, vec![writing]),
                };
                let key = format!("caret-{caret}-{reply}");
                let messages = exchange(&key, status, parts, None);
                let _ = cell_chat(&key, &messages, &people, 240.0)
                    .streaming_caret(caret == "streaming_caret")
                    .show(ui);
            });
        },
    );
}

const PHASES: [&str; 5] = ["waiting", "reasoning", "searching", "writing", "done"];
const STYLES: [&str; 2] = ["summary", "icon"];
/// One tick of Play, in seconds.
const TICK: f64 = 1.6;

/// The reply's parts and status at `phase`.
fn style_reply(phase: &str) -> (ChatStatus, Vec<ChatPart>) {
    let reasoning = |streaming: bool| {
        reasoning_part(
            "why",
            "The castle opens at nine and is quietest early, so a morning visit suits.",
            Some("Weighing opening hours"),
            (!streaming).then_some(4000),
        )
    };
    let search = |running: bool| {
        tool_part(
            "hours",
            "opening_hours",
            Some("Check opening hours"),
            None,
            ChatToolKind::Other,
            if running {
                ToolCallStatus::Running
            } else {
                ToolCallStatus::Succeeded
            },
        )
    };
    match phase {
        "waiting" => (ChatStatus::Streaming, Vec::new()),
        "reasoning" => (ChatStatus::Streaming, vec![reasoning(true)]),
        "searching" => (ChatStatus::Streaming, vec![reasoning(false), search(true)]),
        "writing" => (
            ChatStatus::Streaming,
            vec![
                reasoning(false),
                search(false),
                text("Saturday morning suits the", true),
            ],
        ),
        _ => (
            ChatStatus::Complete,
            vec![
                reasoning(false),
                search(false),
                text("Saturday morning suits the castle best.", false),
            ],
        ),
    }
}

/// One style's chat at `phase`.
fn style_chat(ui: &mut Ui, style: &str, phase: &str, key: &str) {
    let people = assistant_people();
    let (status, parts) = style_reply(phase);
    let messages = exchange(key, status, parts, None);
    let mut chat = cell_chat(key, &messages, &people, 340.0)
        .scroll_mode(ScrollMode::Follow)
        .expands_activity(false);
    chat = if style == "summary" {
        chat.thinking_until(ThinkingUntil::Content)
    } else {
        chat.thinking_until(ThinkingUntil::End)
            .thinking_icon(StatusLineIcon::Glyph(Glyph::Sparkles))
    };
    let _ = chat.show(ui);
}

/// The Thinking styles section.
pub(crate) fn thinking_styles(ui: &mut Ui, lab: &mut ChatLab) {
    let replays = &mut lab.thinking.replays;
    for (index, next) in replays.iter_mut() {
        if next.take(ui).is_some() {
            *index += 1;
            if *index < PHASES.len() - 1 {
                *next = Later::due_in(ui, TICK, ());
            }
        }
    }
    section(
        ui,
        "Thinking styles",
        "Two styles from the same options. Summary: thinking_until Content and expands_activity false, so a shimmering Thinking… gives way to the closed reasoning and steps, labelled by the reasoning's title while it streams. Icon: thinking_until End, expands_activity false and a thinking_icon glyph beside the reply until it ends, alone while the text streams. Play runs a reply through each phase.",
        |ui| {
            let items = STYLES
                .into_iter()
                .zip(replays.iter_mut())
                .map(|(style, replay)| (String::new(), (style, replay)));
            cells(ui, 320.0, items, |ui, (style, (index, next))| {
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            !next.is_waiting(),
                            Button::new(format!("Play {style} style")),
                        )
                        .clicked()
                    {
                        *index = 0;
                        *next = Later::due_in(ui, TICK, ());
                    }
                    caption(ui, &format!("Phase: {}", cycled(&PHASES, *index)));
                });
                style_chat(
                    ui,
                    style,
                    cycled::<&str, _>(&PHASES, *index),
                    &format!("replay-{style}"),
                );
            });
            ui.add_space(16.0);
            let items = STYLES.into_iter().flat_map(|style| {
                PHASES.map(|phase| (format!("{style}, {phase}"), (style, phase)))
            });
            cells(ui, 300.0, items, |ui, (style, phase)| {
                style_chat(ui, style, phase, &format!("style-{style}-{phase}"));
            });
        },
    );
}
