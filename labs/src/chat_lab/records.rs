//! The record sections (`chat-reference-cases.tsx`, `chat-sidebar-cases.tsx`): reference chips
//! the "+" menu inserts and the host's lookup draws, and a sidebar whose buttons insert records
//! into the shown conversation's draft.

use egui::Ui;
use rusty_components::{
    Button, Chat, ChatCodePart, ChatMessageData, ChatOutgoingMessage, ChatPart, ChatSource,
    ChatSourcesPart, ChatTextPart, Checkbox, Choice, ChoiceGroup, ChoiceOrientation,
    ComposerAction, ComposerInsertions, ComposerMenuItem, ComposerMenuSection, Glyph,
    InsertOutcome, MessageReferenceData, MessageReferenceLink, MessageReferencePresentation,
    MessageToken, Size, Submission, TokenKind,
};

use super::host::lab_time;
use super::{ChatLab, PLANNER, READER, assistant_people, narrow, text_message};
use crate::section::{caption, either, either_mut, section};

/// A sample record: its id, label, and what the host shows for it.
struct Record {
    id: &'static str,
    label: &'static str,
    name: Option<&'static str>,
    kind: &'static str,
    glyph: Glyph,
    /// `Some("missing")` or `Some("restricted")`.
    unavailable: Option<&'static str>,
}

const RECORDS: [Record; 5] = [
    Record {
        id: "7c2e4f10-9b1a-4d3e-8f6a-2b5c1d0e9a47",
        label: "TRIP-4",
        name: Some("Lisbon weekend"),
        kind: "Itinerary",
        glyph: Glyph::Calendar,
        unavailable: None,
    },
    Record {
        id: "19af6c3d-2e8b-4a7f-b1d0-5c9e3f2a6b81",
        label: "NOTE-12",
        name: Some("Packing list"),
        kind: "Note",
        glyph: Glyph::Document,
        unavailable: None,
    },
    Record {
        id: "0d41b7e2-6c5f-4e9a-a3b8-7f1d2c4e5a90",
        label: "NOTE-9",
        name: None,
        kind: "Note",
        glyph: Glyph::Document,
        unavailable: Some("missing"),
    },
    Record {
        id: "55b0e9c1-3a7d-4f2b-9e6c-8d4a1b7f3c25",
        label: "TRIP-2",
        name: None,
        kind: "Itinerary",
        glyph: Glyph::Calendar,
        unavailable: Some("restricted"),
    },
    Record {
        id: "a3f8c2d1-7e4b-4c9a-b6d2-1e5f9a8c7b30",
        label: "PLAN-7",
        name: Some("Day plan"),
        kind: "Plan",
        glyph: Glyph::TableCells,
        unavailable: None,
    },
];

/// The host's lookup: a record's current presentation by its id, never from the token's label.
fn lookup(reference: &MessageReferenceData) -> MessageReferencePresentation {
    let Some(record) = RECORDS.iter().find(|r| r.id == reference.id) else {
        return unavailable("Missing item", None);
    };
    match record.unavailable {
        Some("missing") => unavailable("Missing item", None),
        Some(_) => unavailable(
            "Restricted item",
            Some("You do not have access to this item."),
        ),
        None => {
            let anchor = format!("#{}", record.label.to_lowercase());
            let plan = record.label == "PLAN-7";
            MessageReferencePresentation {
                name: record.name.map(Into::into),
                icon: Some(record.glyph),
                href: Some(anchor.clone()),
                // The plan opens in two editors from its icons; its label links nowhere.
                label_link: !plan,
                links: if plan {
                    vec![
                        MessageReferenceLink::new(
                            "Open in diagram editor",
                            Glyph::Schematic,
                            format!("{anchor}/diagram"),
                        ),
                        MessageReferenceLink::new(
                            "Open in text editor",
                            Glyph::PencilSquare,
                            format!("{anchor}/text"),
                        ),
                    ]
                } else {
                    Vec::new()
                },
                description: Some(record.kind.into()),
                ..MessageReferencePresentation::default()
            }
        }
    }
}

fn unavailable(label: &str, description: Option<&str>) -> MessageReferencePresentation {
    MessageReferencePresentation {
        label: Some(label.into()),
        description: description.map(Into::into),
        ..MessageReferencePresentation::default()
    }
}

fn token(record: &Record) -> MessageToken {
    MessageToken::new(TokenKind::Reference, record.id, record.label)
}

/// A message whose text holds `records` as reference tokens over their labels.
fn with_references(
    id: &str,
    author: &str,
    time: &str,
    text: &str,
    records: &[&Record],
) -> ChatMessageData {
    let mut message = text_message(id, author, time, text);
    if let Some(ChatPart::Text(part)) = message.parts.first_mut() {
        part.tokens = records
            .iter()
            .filter_map(|record| {
                let start = text.find(record.label)?;
                let mut token = token(record);
                token.range = start..start + record.label.len();
                Some(token)
            })
            .collect();
    }
    message
}

/// The reader's accepted message and the planner's answer.
fn accepted(messages: &mut Vec<ChatMessageData>, sent: ChatOutgoingMessage, now: f64) {
    let n = messages.len();
    messages.push(ChatMessageData::new(
        format!("records-sent-{n}"),
        Some(READER),
        lab_time(now),
        vec![ChatPart::Text(ChatTextPart {
            text: sent.text,
            tokens: sent.tokens,
            ..ChatTextPart::default()
        })],
    ));
    messages.push(text_message(
        &format!("records-reply-{n}"),
        PLANNER,
        &lab_time(now + 1.0),
        "Looking at those now.",
    ));
}

/// The ids of the references a message carried, for the log.
fn reference_ids(sent: &ChatOutgoingMessage) -> String {
    let ids: Vec<&str> = sent
        .tokens
        .iter()
        .filter(|t| t.kind == TokenKind::Reference)
        .map(|t| t.id.as_str())
        .collect();
    if ids.is_empty() {
        "no references".to_owned()
    } else {
        ids.join(", ")
    }
}

/// A host that accepts each sent message after a moment, or refuses it.
#[derive(Debug, Default)]
struct Accepting {
    refuses: bool,
    waiting: Option<(usize, ChatOutgoingMessage, f64)>,
    failed: bool,
    log: String,
}

impl Accepting {
    /// The submission for this frame; an accepted message lands in its conversation.
    fn submission(
        &mut self,
        ui: &Ui,
        messages: &mut [Vec<ChatMessageData>; 2],
        scopes: [&str; 2],
    ) -> Submission {
        if std::mem::take(&mut self.failed) {
            return Submission::Failed;
        }
        let now = ui.input(|i| i.time);
        let Some((index, sent, due)) = self.waiting.take() else {
            return Submission::Idle;
        };
        if now < due {
            self.waiting = Some((index, sent, due));
            ui.ctx().request_repaint();
            return Submission::Pending;
        }
        if self.refuses {
            "Not sent: the draft and its references are kept.".clone_into(&mut self.log);
            self.failed = true;
            return Submission::Pending;
        }
        let second = index == 1;
        self.log = format!("{}: {}", either(&scopes, second), reference_ids(&sent));
        accepted(either_mut(messages, second), sent, lab_time_now());
        Submission::Idle
    }
}

/// The lab's clock for new messages.
fn lab_time_now() -> f64 {
    super::LAB_NOW
}

/// Record references.
#[derive(Debug)]
struct References {
    lisbon: Option<bool>,
    messages: [Vec<ChatMessageData>; 2],
    host: Accepting,
}

/// Records from a sidebar.
#[derive(Debug)]
struct Sidebar {
    existing: Option<bool>,
    messages: [Vec<ChatMessageData>; 2],
    drafts: [Vec<String>; 2],
    inserts: ComposerInsertions,
    host: Accepting,
    outcome: String,
}

#[derive(Debug, Default)]
pub(crate) struct RecordsState {
    references: Option<References>,
    sidebar: Option<Sidebar>,
}

/// The "+" menu's References section: one item per record.
fn reference_menu() -> Vec<ComposerMenuSection> {
    vec![ComposerMenuSection::new(
        "references",
        "References",
        RECORDS
            .iter()
            .map(|record| {
                ComposerMenuItem::new(
                    format!("reference-{}", record.label),
                    format!("Reference {}", record.label),
                )
                .glyph(Glyph::Link)
                .description(record.name.or(record.unavailable).unwrap_or_default())
                .action(ComposerAction::InsertPill(token(record)))
            })
            .collect(),
    )]
}

/// The Record references section.
pub(crate) fn record_references(ui: &mut Ui, lab: &mut ChatLab) {
    let state = lab.records.references.get_or_insert_with(|| References {
        lisbon: Some(true),
        messages: [
            vec![
                with_references(
                    "reference-question",
                    READER,
                    "2026-04-20T10:02:00",
                    "Please review TRIP-4 and NOTE-12 first",
                    &[&RECORDS[0], &RECORDS[1]],
                ),
                text_message(
                    "reference-answer",
                    PLANNER,
                    "2026-04-20T10:02:20",
                    "Both look good; the packing list misses a rain jacket.",
                ),
            ],
            Vec::new(),
        ],
        host: Accepting::default(),
    });
    section(
        ui,
        "Record references",
        "The + menu inserts references to records as chips (a missing and a restricted record among them), alone or among words; the host's references lookup draws each chip's name, icon, links and description from its id in the transcript, while the composer's pills show their labels. The host receives the references' ids with the message, shown below. Each conversation keeps its own draft with its chips; with Refuse messages on, a sent message stays in the composer with its chips.",
        |ui| {
            let scopes = ["lisbon", "porto"];
            let _ = ChoiceGroup::new("Conversation", &mut state.lisbon)
                .orientation(ChoiceOrientation::Horizontal)
                .choices([
                    Choice::new(true, "Lisbon trip"),
                    Choice::new(false, "Porto trip"),
                ])
                .show(ui);
            ui.add(Checkbox::new(&mut state.host.refuses, "Refuse messages"));
            let second = state.lisbon == Some(false);
            let index = usize::from(second);
            let submission = state.host.submission(ui, &mut state.messages, scopes);
            let people = assistant_people();
            let sections = reference_menu();
            let found = |reference: &MessageReferenceData| Some(lookup(reference));
            let resolve: rusty_components::MessageReferenceResolver<'_> = &found;
            let out = narrow(ui, 560.0, |ui| {
                Chat::new(
                    "lab-references",
                    either(&state.messages, second).as_slice(),
                    &people,
                    READER,
                )
                .conversation(&format!("lab-references-{}", either(&scopes, second)))
                .title("Trip planner")
                .composer(true)
                .height(420.0)
                .references(resolve)
                .placeholder("Add references from the + menu")
                .replies(true)
                .submission(submission)
                .composer_start_controls(|ui, controls| {
                    controls.menu(ui, &sections);
                })
                .show(ui)
            });
            if let Some(sent) = out.sent {
                let now = ui.input(|i| i.time);
                state.host.waiting = Some((index, sent, now + 0.7));
            }
            caption(
                ui,
                if state.host.log.is_empty() {
                    "Nothing sent yet"
                } else {
                    &state.host.log
                },
            );
        },
    );
}

/// The Records from a sidebar section.
pub(crate) fn records_from_sidebar(ui: &mut Ui, lab: &mut ChatLab) {
    let state = lab.records.sidebar.get_or_insert_with(|| Sidebar {
        existing: Some(false),
        messages: [
            Vec::new(),
            vec![
                text_message(
                    "records-question",
                    READER,
                    "2026-04-20T10:00:00",
                    "Can you plan a day in Lisbon?",
                ),
                text_message(
                    "records-answer",
                    PLANNER,
                    "2026-04-20T10:00:10",
                    "Gladly: send me the trip and anything you have noted for it.",
                ),
            ],
        ],
        drafts: [Vec::new(), Vec::new()],
        inserts: ComposerInsertions::new(),
        host: Accepting::default(),
        outcome: "nothing yet".to_owned(),
    });
    section(
        ui,
        "Records from a sidebar",
        "A host's sidebar beside the full Chat. Each + inserts its record as a reference chip into the shown conversation's draft through insertions, at the caret the composer had before focus left (else at the end), keeping the typed text, and focuses the composer. The host follows the draft through draft_changed and skips a record the draft already holds; removing the pill lets + add it again. Each conversation keeps its own draft. While a sent message waits for the host, + reports Submitting and changes nothing; a refused message keeps its text and records.",
        |ui| {
            let scopes = ["lab-records-new", "lab-records-existing"];
            let _ = ChoiceGroup::new("Conversation", &mut state.existing)
                .orientation(ChoiceOrientation::Horizontal)
                .choices([
                    Choice::new(false, "New chat"),
                    Choice::new(true, "Existing conversation"),
                ])
                .show(ui);
            ui.add(Checkbox::new(&mut state.host.refuses, "Refuse messages"));
            let second = state.existing == Some(true);
            let index = usize::from(second);
            let submission = state.host.submission(ui, &mut state.messages, scopes);
            let people = assistant_people();
            let found = |reference: &MessageReferenceData| Some(lookup(reference));
            let resolve: rusty_components::MessageReferenceResolver<'_> = &found;
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(200.0);
                    caption(ui, "Records");
                    for record in &RECORDS[..3] {
                        ui.horizontal(|ui| {
                            let held = either(&state.drafts, second)
                                .iter()
                                .any(|id| id == record.id);
                            let name = format!("Add {} to the message", record.label);
                            let button = Button::icon(Glyph::Plus, name).size(Size::Sm);
                            if ui.add(button).clicked() {
                                if held {
                                    state.outcome =
                                        format!("{} is already in the draft", record.label);
                                } else {
                                    state
                                        .inserts
                                        .push(Some(*either(&scopes, second)), [token(record)]);
                                }
                            }
                            ui.label(format!(
                                "{} · {}",
                                record.label,
                                record.name.or(record.unavailable).unwrap_or_default()
                            ));
                        });
                    }
                });
                let out = narrow(ui, 520.0, |ui| {
                    Chat::new(
                        "lab-records",
                        either(&state.messages, second).as_slice(),
                        &people,
                        READER,
                    )
                    .conversation(either::<&str>(&scopes, second))
                    .title("Trip planner")
                    .composer(true)
                    .height(420.0)
                    .references(resolve)
                    .insertions(&mut state.inserts)
                    .submission(submission)
                    .show(ui)
                });
                if let Some(sent) = out.sent {
                    let now = ui.input(|i| i.time);
                    state.host.waiting = Some((index, sent, now + 0.7));
                }
                if let Some(draft) = out.draft_changed {
                    *either_mut(&mut state.drafts, second) = draft
                        .tokens
                        .iter()
                        .filter(|t| t.kind == TokenKind::Reference)
                        .map(|t| t.id.clone())
                        .collect();
                }
                for (_, outcome) in out.insertions {
                    match outcome {
                        InsertOutcome::Inserted => "inserted",
                        InsertOutcome::Submitting => "submitting: nothing changed",
                        InsertOutcome::OtherConversation => "another conversation",
                        InsertOutcome::Disabled => "disabled",
                        InsertOutcome::Editing => "editing",
                        InsertOutcome::Unavailable => "unavailable",
                    }
                    .clone_into(&mut state.outcome);
                }
            });
            caption(ui, &format!("Last +: {}", state.outcome));
            caption(
                ui,
                if state.host.log.is_empty() {
                    "Nothing sent yet"
                } else {
                    &state.host.log
                },
            );
        },
    );
}

/// A token of `kind` over `label` where it first occurs in `text`.
fn token_over(text: &str, kind: TokenKind, id: &str, label: &str) -> MessageToken {
    let mut token = MessageToken::new(kind, id, label.trim_start_matches('@'));
    let start = text.find(label).unwrap_or_default();
    token.range = start..start + label.len();
    token
}

/// The Search marks section (`chat-search-cases.tsx`): the words the search finds stand in every
/// kind of text a message draws.
pub(crate) fn search_marks(ui: &mut Ui, _lab: &mut ChatLab) {
    let question = "@Ana Lopez, is TRIP-4 still right for Lisbon?";
    let reply = [
        "## Lisbon by the water",
        "",
        "The [Lisbon ferry times](https://example.com/lisbon-ferries) change in spring [1]. Show `lisbon-pass` at the gate.",
        "",
        "| Day | Lisbon plan |",
        "| --- | --- |",
        "| Saturday | The castle above **Lisbon** |",
        "| Sunday | The tram from [Lisbon centre](https://example.com/centre) |",
        "",
        "- A Lisbon card covers the tram",
        "",
        "> Lisbon is hilly: bring good shoes.",
        "",
        "```text",
        "lisbon-pass: two days",
        "```",
    ]
    .join("\n");
    let mut asked = text_message("search-question", READER, "2026-04-20T10:02:00", "");
    asked.parts = vec![ChatPart::Text(ChatTextPart {
        text: question.to_owned(),
        tokens: vec![
            token_over(question, TokenKind::Mention, "ana", "@Ana Lopez"),
            token_over(
                question,
                TokenKind::Reference,
                RECORDS[0].id,
                RECORDS[0].label,
            ),
        ],
        ..ChatTextPart::default()
    })];
    let mut answered = text_message("search-reply", PLANNER, "2026-04-20T10:02:20", &reply);
    answered.parts.push(ChatPart::Sources(ChatSourcesPart {
        id: None,
        sources: vec![
            ChatSource::new("Lisbon ferry timetable").url("https://example.com/lisbon-ferries"),
        ],
    }));
    answered.parts.push(ChatPart::Code(ChatCodePart {
        code: "route = \"Lisbon to Sintra\"".to_owned(),
        language: Some("python".to_owned()),
        ..ChatCodePart::default()
    }));
    let messages = [
        asked,
        answered,
        text_message(
            "search-other",
            READER,
            "2026-04-20T10:03:00",
            "Porto can wait for the next trip.",
        ),
    ];
    let mut people = assistant_people();
    people.push(super::ana());
    section(
        ui,
        "Search marks",
        "Search for Lisbon: the words are marked where they stand, in the heading, the prose, the links, the table, the list, the quote, the inline and fenced code, the code part and the reference chip's name. Search for Ana to mark the mention. The current match's message is tinted; Enter steps to the next.",
        |ui| {
            let found = |reference: &MessageReferenceData| Some(lookup(reference));
            let resolve: rusty_components::MessageReferenceResolver<'_> = &found;
            let _ = narrow(ui, 640.0, |ui| {
                Chat::new("lab-search", &messages, &people, READER)
                    .conversation("lab-search")
                    .title("Trip planner")
                    .height(620.0)
                    .references(resolve)
                    .searchable(true)
                    .show(ui)
            });
        },
    );
}
