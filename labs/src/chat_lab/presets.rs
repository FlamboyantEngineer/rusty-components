//! Presets (`chat-preset-cases.tsx`): a standard chat between people, an assistant chat and the
//! assistant docked beside a page; and the header on its own (`chat.lab.tsx`'s `HeaderMatrix`).

use egui::Ui;
use rusty_components::{
    Avatar, Button, Chat, ChatConversation, ChatHeader, ChatMessageData, ChatPreset, ChatResponse,
    ComposerSuggestion, DockPane, DockPanel, Glyph, Size, ToolCallStatus,
};

use super::host::PeopleHost;
use super::{
    ChatLab, LAB_NOW, PLANNER, READER, ana, assistant_people, ben, cells, log_line, mia, planner,
    reader, reasoning_part, text_message, tool_part,
};
use crate::conversation_labs::{chat_lab_models, lab_efforts, lab_picker};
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
    standard: Option<PeopleHost>,
    assistants: [History; 2],
    logs: [Vec<String>; 2],
}

/// Each assistant keeps its own conversations, including drafts and replies in progress.
#[derive(Debug, Default)]
struct History {
    conversations: Vec<Conversation>,
    open: usize,
}

#[derive(Debug)]
struct Conversation {
    id: String,
    title: String,
    host: PeopleHost,
}

impl History {
    fn load(&mut self, ctx: &egui::Context, prefix: &str, guide_first: bool) {
        let mut add = |title: &str, messages: Vec<ChatMessageData>| {
            self.conversations.push(Conversation {
                id: format!("{prefix}-{}", self.conversations.len()),
                title: title.to_owned(),
                host: PeopleHost::new(messages, Some((PLANNER, &PLANNER_REPLIES))),
            });
        };
        add("Add a dark mode toggle", super::look::look_reply().into());
        add(super::guide::TITLE, super::guide::messages(ctx));
        if guide_first {
            self.open = 1;
        }
        for (title, time, reply) in [
            (
                "Plan a weekend in Lisbon",
                "2026-04-19T12:30:00",
                "Start at the castle on Saturday morning and take the ferry on Sunday.",
            ),
            (
                "Find a café near the station",
                "2026-04-16T10:00:00",
                "The garden café is a short walk from the main entrance.",
            ),
            (
                "Compare train and ferry schedules for the return journey on Sunday",
                "2026-04-16T09:00:00",
                "The train runs every hour. The last ferry leaves at six.",
            ),
            (
                "Pack for a day on the coast",
                "2026-04-10T09:00:00",
                "Bring a light jacket and walking shoes.",
            ),
            (
                "Estimate the weekend budget",
                "2026-03-23T10:00:00",
                "Allow about €240 per person for two nights.",
            ),
            (
                "Check museum opening hours",
                "2026-03-23T09:00:00",
                "The galleries open at ten and close at six.",
            ),
            (
                "Sketch a walking route",
                "2026-03-19T09:00:00",
                "Follow the river from the pier to the market.",
            ),
            (
                "Choose a picnic spot",
                "2026-03-12T09:00:00",
                "The orchard has shaded tables by the pond.",
            ),
            (
                "Reserve a table for four",
                "2026-02-14T09:00:00",
                "Would you prefer the terrace or a table inside?",
            ),
            (
                "Find a quiet beach",
                "2026-01-12T09:00:00",
                "Try the cove just past the lighthouse.",
            ),
        ] {
            add(
                title,
                vec![
                    text_message("ask", READER, time, title),
                    text_message("answer", PLANNER, time, reply),
                ],
            );
        }
    }

    /// The open conversation's chat, or `None` while no conversation is open.
    /// The docked assistant opens the guide (`guide_first`), to resize Markdown and pictures.
    fn show(
        &mut self,
        ui: &mut Ui,
        picker: &'static str,
        height: f32,
        guide_first: bool,
    ) -> Option<ChatResponse> {
        if self.conversations.is_empty() {
            self.load(ui.ctx(), picker, guide_first);
        }
        for conversation in &mut self.conversations {
            conversation.host.tick(ui);
        }
        let rows = || {
            self.conversations
                .iter()
                .map(|c| {
                    let mut row = ChatConversation::new(&c.id, &c.title);
                    row.time = c
                        .host
                        .messages
                        .last()
                        .map(|message| message.created_at.clone());
                    row
                })
                .collect()
        };
        let people = assistant_people();
        let current = self.conversations.get(self.open)?;
        let chat = Chat::new((picker, "chat"), &current.host.messages, &people, READER)
            .composer(true)
            .conversation(&current.id)
            .title(&current.title)
            .history_menu_with(&rows)
            .now(LAB_NOW)
            .height(height)
            .typing(&current.host.typing)
            .replies(true);
        let out = assistant_chat(
            chat,
            &planner_commands(),
            &chat_lab_models(),
            &lab_efforts(),
            picker,
        )
        .show(ui);
        self.conversations.get_mut(self.open)?.host.apply(&out, ui);
        if let Some(id) = &out.history_selected
            && let Some(index) = self.conversations.iter().position(|c| c.id == *id)
        {
            self.open = index;
        }
        Some(out)
    }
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
        .new_chat_button(true)
        .commands(commands)
        .placeholder("Ask the planner, or type / for a command")
        .composer_end_controls(move |ui, controls| {
            let _ = controls.model_picker(ui, lab_picker(picker, models, efforts));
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
    let standard = state
        .standard
        .get_or_insert_with(|| PeopleHost::new(standard_messages(), Some(("ana", &ANA_REPLIES))));
    standard.tick(ui);
    let logs = &mut state.logs;
    section(
        ui,
        "Presets",
        "Standard shows a group conversation. Assistant includes a model picker, commands and sending options. Open Chat history next to New chat and type “Sunday” to find a long title by its ending. Use the arrow keys and Enter to switch chats. The highlight follows the chat if the list changes. Each chat keeps its draft. The magnifying glass searches the open conversation and picks up new matches as messages arrive. Try the same menu in the docked assistant below, which opens a guide in full Markdown with photos. Drag the dock's edge and the messages rewrap without jumping.",
        |ui| {
            let [assistant, docked] = &mut state.assistants;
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
                                .written_line_breaks(true)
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
                        if let Some(out) =
                            assistant.show(ui, "lab-preset-assistant-picker", 560.0, false)
                        {
                            record_header(&mut logs[0], &out);
                        }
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
                            let height = ui.available_height();
                            if let Some(out) =
                                docked.show(ui, "lab-preset-docked-picker", height, true)
                            {
                                record_header(&mut logs[1], &out);
                            }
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
                    people.first().map(|p| p.name.clone()).unwrap_or_default()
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
