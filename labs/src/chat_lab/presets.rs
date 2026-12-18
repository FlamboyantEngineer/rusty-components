//! Presets (`chat-preset-cases.tsx`): a standard chat between people, an assistant chat and the
//! assistant docked beside a page; and the header on its own (`chat.lab.tsx`'s `HeaderMatrix`).

use egui::Ui;
use rusty_components::{
    Avatar, Button, Chat, ChatHeader, ChatMessageData, ChatModelPicker, ChatPreset, ChatResponse,
    ComposerSuggestion, DockPane, DockPanel, Glyph, Size, ToolCallStatus,
};

use super::host::PeopleHost;
use super::{
    ChatLab, LAB_NOW, PLANNER, READER, ana, assistant_people, ben, cells, log_line, mia, planner,
    reader, reasoning_part, text_message, tool_part,
};
use crate::conversation_labs::{
    LAB_EFFORT_INFO, LAB_MORE_MODELS_INFO, chat_lab_models, lab_efforts,
};
use crate::section::section;

const ANA_REPLIES: [&str; 3] = [
    "Great, 2 pm it is.",
    "I will book the tickets.",
    "See you at the pier!",
];
const PLANNER_REPLIES: [&str; 3] = [
    "Here is what I found.",
    "Done. Anything else?",
    "Sure, one moment.",
];

/// The presets' conversations and header logs.
#[derive(Debug, Default)]
pub(crate) struct PresetsState {
    hosts: Option<[PeopleHost; 3]>,
    logs: [Vec<String>; 2],
}

/// A team conversation: bursts from Ana and Ben, and a planner reply with its work trace.
fn standard_messages() -> Vec<ChatMessageData> {
    let mut read = text_message(
        "std-7",
        READER,
        "2026-04-20T09:40:00",
        "The 2 pm one works for me.",
    );
    read.delivery = Some(rusty_components::ChatDelivery::Read);
    vec![
        text_message(
            "std-1",
            "ana",
            "2026-04-20T09:02:00",
            "Morning! Who is in for the boat trip?",
        ),
        text_message(
            "std-2",
            "ana",
            "2026-04-20T09:03:00",
            "It leaves at 11 from the pier.",
        ),
        text_message(
            "std-3",
            "ana",
            "2026-04-20T09:06:00",
            "Tickets are 18 each.",
        ),
        text_message("std-4", "ben", "2026-04-20T09:20:00", "Count me in."),
        text_message(
            "std-5",
            "ben",
            "2026-04-20T09:31:00",
            "Actually, can we take the later one at 2?",
        ),
        ChatMessageData::new(
            "std-6",
            Some(PLANNER),
            "2026-04-20T09:32:00Z",
            vec![
                reasoning_part(
                    "std-thought",
                    "Check the afternoon sailings.",
                    None,
                    Some(3000),
                ),
                tool_part(
                    "std-search",
                    "search_sailings",
                    Some("Searched"),
                    Some("boat trips at 14:00"),
                    rusty_components::ChatToolKind::Other,
                    ToolCallStatus::Succeeded,
                ),
                rusty_components::ChatPart::text(
                    "The 2 pm boat has seats for four, and it is back by 5.",
                ),
            ],
        ),
        read,
    ]
}

/// The planner's commands (`plannerCommands`).
pub(crate) fn planner_commands() -> Vec<ComposerSuggestion> {
    [
        (
            "summarize",
            "Plan the weekend in short, with tools and sources",
        ),
        ("book", "Book dinner once you approve"),
        ("cancel", "Cancel the old hotel, approved on the next turn"),
        ("ask", "Ask the team questions"),
        ("plan", "Work through a plan, then a diff and a terminal"),
        ("ferry", "Ferry times, failing once"),
    ]
    .into_iter()
    .map(|(id, description)| ComposerSuggestion::new(id, id).description(description))
    .collect()
}

/// An assistant chat as the presets set it up: header buttons, commands and the model picker.
pub(crate) fn assistant_chat<'a>(
    chat: Chat<'a>,
    commands: &'a [ComposerSuggestion],
    models: &'a [rusty_components::ChatModelOption],
    efforts: &'a [rusty_components::ChatEffortOption],
    picker: &'static str,
) -> Chat<'a> {
    chat.preset(ChatPreset::Assistant)
        .searchable(true)
        .settings_button(true)
        .history_button(true)
        .new_chat_button(true)
        .commands(commands)
        .placeholder("Ask the planner, or type / for a command")
        .composer_end_controls(move |ui, controls| {
            let _ = controls.model_picker(
                ui,
                ChatModelPicker::new(picker, models)
                    .efforts(efforts)
                    .default_model("balanced")
                    .effort_info(LAB_EFFORT_INFO)
                    .more_models_info(LAB_MORE_MODELS_INFO),
            );
        })
}

/// Notes the header's presses and `/settings` in `log`.
pub(crate) fn record_header(log: &mut Vec<String>, out: &ChatResponse) {
    for (pressed, name) in [
        (out.settings_opened, "AI settings"),
        (out.history_opened, "history"),
        (out.new_chat, "New chat"),
    ] {
        if pressed {
            log.push(name.to_owned());
        }
    }
    if log.len() > 6 {
        log.remove(0);
    }
}

/// The Presets section.
pub(crate) fn presets(ui: &mut Ui, lab: &mut ChatLab) {
    let state = &mut lab.presets;
    let hosts = state.hosts.get_or_insert_with(|| {
        let [question, reply] = super::look::look_reply();
        [
            PeopleHost::new(standard_messages(), Some(("ana", &ANA_REPLIES))),
            PeopleHost::new(
                vec![question.clone(), reply.clone()],
                Some((PLANNER, &PLANNER_REPLIES)),
            ),
            PeopleHost::new(vec![question, reply], Some((PLANNER, &PLANNER_REPLIES))),
        ]
    });
    for host in hosts.iter_mut() {
        host.tick(ui);
    }
    let logs = &mut state.logs;
    section(
        ui,
        "Presets",
        "Two ready styles a host picks with preset. Standard is a chat between people, with or without agents: the default look without agent controls (no reasoning, tool calls, Stop, queue, feedback or approvals). Assistant is a person talking to an agent: the default look without avatars or names, in the transcript or the header, with the model picker and the + menu (commands and sending options). Here its header row reads, from the right, New chat, history, AI settings and search, and typing /settings in the composer runs the same AI settings; each press shows under the chat. In both, a message's time keeps its line below the bubble and shows on hover, only on the last message of a burst (one author's messages within 5 minutes). Below them, the assistant chat docked beside a page.",
        |ui| {
            let commands = planner_commands();
            let models = chat_lab_models();
            let efforts = lab_efforts();
            let [standard, assistant, docked] = hosts;
            let column = ((ui.available_width() - 16.0) / 2.0).max(320.0);
            cells(
                ui,
                column,
                [
                    ("Standard chat".to_owned(), 0),
                    ("Assistant chat".to_owned(), 1),
                ],
                |ui, which| {
                    if which == 0 {
                        let people = [reader(), ana(), ben(), mia(), planner()];
                        let typing = standard.typing.clone();
                        let out =
                            Chat::new("lab-preset-standard", &standard.messages, &people, READER)
                                .composer(true)
                                .conversation("lab-preset-standard")
                                .preset(ChatPreset::Standard)
                                .title("Boat trip")
                                .now(LAB_NOW)
                                .height(560.0)
                                .typing(&typing)
                                .placeholder("Message the group")
                                .replies(true)
                                .reacts(true)
                                .edits(true)
                                .deletes(true)
                                .retries(true)
                                .submission(standard.submission())
                                .show(ui);
                        standard.apply(&out, ui);
                    } else {
                        let people = assistant_people();
                        let typing = assistant.typing.clone();
                        let chat =
                            Chat::new("lab-preset-assistant", &assistant.messages, &people, READER)
                                .composer(true)
                                .conversation("lab-preset-assistant")
                                .label("Conversation with the planner")
                                .now(LAB_NOW)
                                .height(560.0)
                                .typing(&typing)
                                .replies(true);
                        let out = assistant_chat(
                            chat,
                            &commands,
                            &models,
                            &efforts,
                            "lab-preset-assistant-picker",
                        )
                        .show(ui);
                        assistant.apply(&out, ui);
                        record_header(&mut logs[0], &out);
                        log_line(ui, "Header and /settings", &logs[0]);
                    }
                },
            );
            ui.add_space(16.0);
            caption_heading(ui, "Assistant chat, docked");
            crate::layout_labs::app_frame(ui, 480.0, |ui| {
                let response = DockPanel::new("lab-preset-docked", "Assistant")
                    .default_size(380.0)
                    .pane(DockPane::new("assistant", "Assistant").glyph(Glyph::QuestionMarkCircle))
                    .show(ui, |pane| {
                        pane.content(|ui| {
                            let people = assistant_people();
                            let typing = docked.typing.clone();
                            let chat = Chat::new(
                                "lab-preset-docked-chat",
                                &docked.messages,
                                &people,
                                READER,
                            )
                            .composer(true)
                            .conversation("lab-preset-assistant-docked")
                            .label("Conversation with the docked assistant")
                            .now(LAB_NOW)
                            .typing(&typing)
                            .replies(true);
                            let out = assistant_chat(
                                chat,
                                &commands,
                                &models,
                                &efforts,
                                "lab-preset-docked-picker",
                            )
                            .show(ui);
                            docked.apply(&out, ui);
                            record_header(&mut logs[1], &out);
                        });
                    });
                response.main(ui, |ui| {
                    egui::Frame::NONE.inner_margin(16).show(ui, |ui| {
                        caption_heading(ui, "Settings page");
                        crate::section::caption(
                            ui,
                            "The host's page. The assistant sits in the dock beside it.",
                        );
                    });
                });
            });
            log_line(ui, "Header and /settings", &logs[1]);
        },
    );
}

/// A small heading over a demo.
pub(crate) fn caption_heading(ui: &mut Ui, text: &str) {
    let theme = rusty_theme::Theme::of(ui);
    ui.label(
        egui::RichText::new(text)
            .font(theme.font(theme.tokens.font_size_md, rusty_theme::Weight::Strong))
            .color(theme.text()),
    );
}

/// The Header section: `ChatHeader` on its own.
pub(crate) fn header(ui: &mut Ui, _lab: &mut ChatLab) {
    section(
        ui,
        "Header",
        "ChatHeader on its own: one participant with their presence (or a plain avatar without it), a stack of several that lists everyone with their presence when pressed, the title as a heading, a line saying who is typing or what the assistant does, and the host's controls.",
        |ui| {
            let groups: [(&str, Vec<rusty_components::ChatParticipant>); 4] = [
                ("one with presence", vec![ana()]),
                ("one without presence", vec![mia()]),
                ("assistant", vec![planner()]),
                ("several", vec![ana(), ben(), mia()]),
            ];
            let items = groups.iter().flat_map(|(name, people)| {
                ["none", "typing"].map(|line| (format!("{name}, {line}"), (*name, people, line)))
            });
            cells(ui, 320.0, items, |ui, (name, people, line)| {
                let title = if name == "several" {
                    "Weekend team".to_owned()
                } else {
                    people[0].name.clone()
                };
                let avatars = people.iter().map(|p| {
                    let avatar = Avatar::new(p.name.clone()).color_key(p.id.clone());
                    match p.status {
                        Some(status) => avatar.status(status),
                        None => avatar,
                    }
                });
                let _ = ChatHeader::new(("lab-header", name, line))
                    .title(title)
                    .people(avatars)
                    .status((line == "typing").then_some("Ana is typing…"))
                    .actions(move |ui| {
                        let _ = ui.add(
                            Button::icon(
                                Glyph::EllipsisHorizontal,
                                format!("More ({name}, {line})"),
                            )
                            .size(Size::Sm),
                        );
                    })
                    .show(ui);
            });
        },
    );
}
