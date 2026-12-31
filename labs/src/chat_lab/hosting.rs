//! The host sections (`chat-host-cases.tsx`, `chat-composer-options-cases.tsx`): a host's own
//! controls around the chat and a host that must accept each message, files kept per
//! conversation's draft, and editing and replying while the host changes what it allows.

use egui::Ui;
use rusty_components::{
    AnsweredMark, AttachmentData, Button, Chat, ChatMessageData, ChatMessageMenuAction,
    ChatOutgoingMessage, ChatPart, ChatPreset, ChatQuestionData, ChatQuestionItem,
    ChatQuestionOption, Checkbox, ComposerAction, ComposerMenuEvent, ComposerMenuItem,
    ComposerMenuSection, ComposerMessage, ComposerPaste, ComposerSelect, ComposerShortcuts,
    ComposerSuggestion, ComposerToggle, ComposerTrigger, Glyph, MessageToken, PasteAnswer,
    QuestionSelection, Size, Submission, TokenKind, TriggerAnswer,
};

use super::{
    ChatLab, LAB_NOW, PLANNER, READER, ana, assistant_people, cells, narrow, reader, text_message,
};
use crate::conversation_labs::{
    approval_options, chat_lab_models, lab_efforts, lab_picker, sample_clipboard,
};
use crate::section::{Later, caption, either, either_mut, section};

/// The Host controls demo's host.
#[derive(Debug)]
struct HostDemo {
    messages: Vec<ChatMessageData>,
    refuse_next: bool,
    error: String,
    planning: bool,
    approval: String,
    selection: bool,
    files: Vec<AttachmentData>,
    attached: usize,
    waiting: Later<ChatOutgoingMessage>,
    refused: bool,
    sent: usize,
}

impl HostDemo {
    fn new() -> Self {
        Self {
            messages: vec![
                text_message(
                    "host-question",
                    READER,
                    "2026-04-20T09:40:00",
                    "Which trains reach the coast before noon on Saturday?",
                ),
                text_message(
                    "host-answer",
                    PLANNER,
                    "2026-04-20T09:40:20",
                    "Two do: the **8:05**, direct, arriving at 10:12, and the **9:30**, changing once, arriving at 11:48.",
                ),
            ],
            refuse_next: true,
            error: String::new(),
            planning: false,
            approval: "ask".to_owned(),
            selection: false,
            files: Vec::new(),
            attached: 0,
            waiting: Later::default(),
            refused: false,
            sent: 0,
        }
    }

    /// Accepts or refuses the message once the request is done.
    fn settle(&mut self, ui: &Ui) -> Submission {
        if std::mem::take(&mut self.refused) {
            return Submission::Idle;
        }
        let Some(message) = self.waiting.take(ui) else {
            return self.waiting.submission();
        };
        if self.refuse_next {
            self.refuse_next = false;
            self.refused = true;
            "Not sent: Service unavailable. Your message is kept; send it again."
                .clone_into(&mut self.error);
            return Submission::Failed;
        }
        self.sent += 1;
        let text = if message.text.is_empty() {
            "(no text)".to_owned()
        } else {
            message.text.clone()
        };
        let mut sent = text_message(
            &format!("host-sent-{}", self.sent),
            READER,
            "2026-04-20T10:30:00",
            &text,
        );
        sent.reply_to = message.reply_to;
        let answer = if message.text.trim().is_empty() {
            "Using the selected rows as the question."
        } else if self.planning {
            "Noted. First the steps, then the details."
        } else {
            "Noted."
        };
        let reply = text_message(
            &format!("host-reply-{}", self.sent),
            PLANNER,
            "2026-04-20T10:30:00",
            answer,
        );
        self.messages.push(sent);
        self.messages.push(reply);
        self.files.clear();
        Submission::Idle
    }
}

/// The "+" menu of the host's composer (`createLabComposerMenu`).
fn host_menu(planning: bool) -> Vec<ComposerMenuSection> {
    vec![
        ComposerMenuSection::new(
            "add",
            "Add",
            vec![
                ComposerMenuItem::new("files", "Files")
                    .glyph(Glyph::PaperClip)
                    .description("From this device")
                    .action(ComposerAction::AttachFiles),
                ComposerMenuItem::new("goal", "Goal prompt")
                    .glyph(Glyph::Document)
                    .action(ComposerAction::InsertText(
                        "Goal: reach the coast before noon with one change at most.".to_owned(),
                    )),
                ComposerMenuItem::new("rail", "Rail timetable command")
                    .glyph(Glyph::Clock)
                    .action(ComposerAction::InsertPill(MessageToken::new(
                        TokenKind::Command,
                        "timetable",
                        "/timetable",
                    ))),
            ],
        ),
        ComposerMenuSection::new(
            "modes",
            "Modes",
            vec![
                ComposerMenuItem::new("plan", "Plan mode")
                    .glyph(Glyph::ListBullet)
                    .description("Outline the steps first")
                    .selected(planning),
            ],
        ),
    ]
}

/// Draft files across conversations.
#[derive(Debug)]
struct DraftFiles {
    tower: bool,
    paste_samples: bool,
    switch: Later<()>,
    drafts: [Vec<AttachmentData>; 2],
    attached: usize,
}

/// Editing and replying.
#[derive(Debug)]
struct EditReply {
    enabled: bool,
    can_save: bool,
    removed: bool,
    text: String,
    waiting: Later<ChatOutgoingMessage>,
    sent: String,
}

#[derive(Debug, Default)]
pub(crate) struct HostingState {
    host: Option<HostDemo>,
    drafts: Option<DraftFiles>,
    edit: Option<EditReply>,
    copied: Option<String>,
    hooks: Option<Hooks>,
}

/// The Composer hooks demo: the messages sent, and what the hooks last reported.
#[derive(Debug)]
struct Hooks {
    messages: Vec<ChatMessageData>,
    pasted: String,
    selection: Option<std::ops::Range<usize>>,
    draft: String,
    /// The last pass that asks for focus after Write a message.
    focus_until: Option<u64>,
}

/// `%` opens the host's neighbourhoods.
const PLACES: [(&str, &str); 3] = [("ribeira", "Ribeira"), ("bonfim", "Bonfim"), ("foz", "Foz")];

/// A neighbourhood reference, as the transcript shows it once sent.
fn place_presentation(
    reference: &rusty_components::MessageReferenceData,
) -> Option<rusty_components::MessageReferencePresentation> {
    let (id, label) = PLACES.iter().find(|(id, _)| *id == reference.id)?;
    Some(rusty_components::MessageReferencePresentation {
        name: Some(format!("{label}, Porto")),
        links: vec![rusty_components::MessageReferenceLink::new(
            format!("Open {label} on the map"),
            Glyph::MapPin,
            format!("#map/{id}"),
        )],
        ..rusty_components::MessageReferencePresentation::default()
    })
}

/// The Composer hooks section's text box id.
fn composer_id() -> egui::Id {
    egui::Id::NULL.with("lab-chat-composer")
}

/// Refuses pasted text holding a card number, turns a trip link into a reference and leaves any
/// other paste to the composer; says what it did.
fn check_paste(paste: &ComposerPaste, pasted: &mut String) -> PasteAnswer {
    let digits: String = paste.text.chars().filter(|c| !c.is_whitespace()).collect();
    if digits.len() >= 16 && digits.chars().all(|c| c.is_ascii_digit()) {
        "refused a card number".clone_into(pasted);
        return PasteAnswer::Refuse;
    }
    let Some(trip) = paste
        .text
        .trim()
        .strip_prefix("https://example.test/trip/")
        .filter(|trip| {
            !trip.is_empty() && trip.chars().all(|c| c.is_ascii_lowercase() || c == '-')
        })
    else {
        "plain text".clone_into(pasted);
        return PasteAnswer::Plain;
    };
    let label = format!("Trip: {trip}");
    *pasted = format!("replaced a link with {label}");
    PasteAnswer::Replace(ComposerMessage {
        tokens: vec![MessageToken {
            range: 0..label.len(),
            ..MessageToken::new(TokenKind::Reference, trip, &label)
        }],
        text: label,
    })
}

/// The Composer hooks section.
pub(crate) fn composer_hooks(ui: &mut Ui, lab: &mut ChatLab) {
    let hooks = lab.hosting.hooks.get_or_insert_with(|| Hooks {
        messages: stay().to_vec(),
        pasted: "nothing".to_owned(),
        selection: None,
        draft: String::new(),
        focus_until: None,
    });
    section(
        ui,
        "Composer hooks",
        "composer_input_id gives the composer's text box an id, which Write a message, outside the chat, focuses. on_composer_paste sees each paste first: it refuses a card number (1234 5678 9012 3456), turns a link such as https://example.test/trip/porto into a reference, and leaves other text alone. composer_selection reports the selection, draft_changed the draft, and composer_trigger adds the host's % vocabulary of neighbourhoods, whose entries go in as references: once sent, the transcript resolves them to a chip with a map link. web_links makes a pasted web address such as www.example.com/plan a pill, opens it from the button beside the paperclip, and links addresses in messages; pastes_original_files reports pasted files as a browser gave them.",
        |ui| {
            let pass = ui.ctx().cumulative_pass_nr();
            if ui
                .add(Button::new("Write a message").size(Size::Sm))
                .clicked()
            {
                // The button takes focus back as its click ends: ask for two more passes.
                hooks.focus_until = Some(pass + 2);
            }
            if hooks.focus_until.is_some_and(|until| pass <= until) {
                ui.memory_mut(|m| m.request_focus(composer_id()));
            }
            let people = assistant_people();
            let pasted = &mut hooks.pasted;
            let places = ComposerTrigger::new("places", '%', |query| {
                let query = query.to_lowercase();
                TriggerAnswer::Ready(
                    PLACES
                        .iter()
                        .filter(|(_, label)| label.to_lowercase().contains(&query))
                        .map(|(id, label)| ComposerSuggestion::new(*id, *label))
                        .collect(),
                )
            })
            .label("Neighbourhoods")
            .inserts_references(true);
            let out = narrow(ui, 560.0, |ui| {
                Chat::new("lab-composer-hooks", &hooks.messages, &people, READER)
                    .label("Planning the stay")
                    .conversation("stay")
                    .now(LAB_NOW)
                    .composer(true)
                    .height(320.0)
                    .composer_input_id(composer_id())
                    .on_composer_paste(|paste| check_paste(paste, pasted))
                    .composer_trigger(places)
                    .references(&place_presentation)
                    .accepts_files(true)
                    .web_links(true)
                    .pastes_original_files(true)
                    .show(ui)
            });
            if !out.pasted_files.is_empty() {
                let names = out.pasted_files.iter().map(|file| {
                    let kind = file.media_type.as_str();
                    format!("{} ({kind})", file.name)
                });
                hooks.pasted = names.collect::<Vec<_>>().join(", ");
            }
            if let Some(sent) = out.sent {
                let mut message = text_message(
                    &format!("hooks-sent-{}", hooks.messages.len()),
                    READER,
                    "2026-04-20T10:01:00",
                    &sent.text,
                );
                if let Some(ChatPart::Text(part)) = message.parts.first_mut() {
                    part.tokens = sent.tokens;
                }
                hooks.messages.push(message);
            }
            if let Some(range) = out.composer_selection {
                hooks.selection = Some(range);
            }
            if let Some(draft) = out.draft_changed {
                hooks.draft = draft.text;
            }
            let selection = hooks.selection.as_ref().map_or("none".to_owned(), |r| {
                format!("{}\u{2013}{}", r.start, r.end)
            });
            caption(ui, &format!("Pasted: {}", hooks.pasted));
            caption(ui, &format!("Selection: {selection}"));
            caption(
                ui,
                &format!(
                    "Draft: {}",
                    if hooks.draft.is_empty() {
                        "empty"
                    } else {
                        &hooks.draft
                    }
                ),
            );
        },
    );
}

/// The Host controls section.
pub(crate) fn host_controls(ui: &mut Ui, lab: &mut ChatLab) {
    let host = lab.hosting.host.get_or_insert_with(HostDemo::new);
    let submission = host.settle(ui);
    section(
        ui,
        "Host controls",
        "A host's own controls around the full Chat. Copy and Reply to any finished message; Escape or Cancel reply drops the quote, and the quote jumps to its message. The composer's row starts with the + menu (attach files, insert a goal prompt, insert the timetable command as a pill, turn on Plan mode, after which the reply outlines the steps first), an approval select and a Plan toggle that shares the menu's state; it ends with a toggle for the selection, the model picker and Send. In a narrow composer the controls show their icons alone. Enter breaks the line and Ctrl+Enter sends; with Ask about the selection, a blank message sends too. The host accepts each message after a moment: while it waits the composer holds the message and sends it only once, and when it refuses (the first message, or whenever Refuse the next message is on) the text, its pills and the quote stay, the host shows its error, and sending again works.",
        |ui| {
            ui.add(Checkbox::new(
                &mut host.refuse_next,
                "Refuse the next message",
            ));
            let people = assistant_people();
            let models = chat_lab_models();
            let efforts = lab_efforts();
            let options = approval_options();
            let sections = host_menu(host.planning);
            let mut planning = host.planning;
            let mut approval = host.approval.clone();
            let mut selection = host.selection;
            let out = narrow(ui, 560.0, |ui| {
                Chat::new("lab-host", &host.messages, &people, READER)
                    .composer(true)
                    .conversation("lab-host")
                    .preset(ChatPreset::Assistant)
                    .title("Trip planner")
                    .label("Trip planner")
                    .height(460.0)
                    .copies(true)
                    .replies(true)
                    .placeholder("Ask about the trains… (Ctrl+Enter sends)")
                    .shortcuts(ComposerShortcuts {
                        send: vec![egui::KeyboardShortcut::new(
                            egui::Modifiers::COMMAND,
                            egui::Key::Enter,
                        )],
                        ..ComposerShortcuts::default()
                    })
                    .rows(2, 6)
                    .allows_empty_submit(selection)
                    .accepts_files(true)
                    .attachments(&host.files)
                    .submission(submission)
                    .composer_start_controls(|ui, controls| {
                        controls.menu(ui, &sections);
                        controls
                            .select(ui, ComposerSelect::new("Approval", &options, &mut approval));
                        controls.toggle(
                            ui,
                            ComposerToggle::new("Plan", &mut planning).glyph(Glyph::ListBullet),
                        );
                    })
                    .composer_end_controls(|ui, controls| {
                        controls.toggle(
                            ui,
                            ComposerToggle::new("Ask about the selection", &mut selection)
                                .glyph(Glyph::ChatBubbleLeft),
                        );
                        let _ = controls
                            .model_picker(ui, lab_picker("lab-host-picker", &models, &efforts));
                    })
                    .show(ui)
            });
            host.planning = planning;
            host.approval = approval;
            host.selection = selection;
            if let Some(ComposerMenuEvent::Toggled(id, on)) = &out.menu
                && id == "plan"
            {
                host.planning = *on;
            }
            if out.attach {
                host.attached += 1;
                host.files.push(AttachmentData::new(
                    format!("host-file-{}", host.attached),
                    format!("Timetable {}.pdf", host.attached),
                    "application/pdf",
                ));
            }
            if let Some(id) = &out.attachment_removed {
                host.files.retain(|file| &file.id != id);
            }
            if let Some(message) = out.sent {
                host.error.clear();
                host.waiting = Later::due_in(ui, 0.7, message);
            }
            caption(ui, &host.error);
        },
    );
}

/// The Draft files across conversations section.
pub(crate) fn draft_files(ui: &mut Ui, lab: &mut ChatLab) {
    let drafts = lab.hosting.drafts.get_or_insert_with(|| DraftFiles {
        tower: false,
        paste_samples: false,
        switch: Later::default(),
        drafts: [
            vec![AttachmentData::new(
                "harbour-photo",
                "Harbour.jpg",
                "image/jpeg",
            )],
            vec![AttachmentData::new(
                "tower-photo",
                "Tower.jpg",
                "image/jpeg",
            )],
        ],
        attached: 0,
    });
    if drafts.switch.take(ui).is_some() {
        drafts.tower = !drafts.tower;
    }
    section(
        ui,
        "Draft files across conversations",
        "Schedule a switch, then open the file picker. The next conversation starts with its own files. Choosing a file after the switch leaves both drafts unchanged. Turn on sample files and paste text into a draft. Switch conversations to check which draft keeps the files.",
        |ui| {
            let clipboard = sample_clipboard(ui, &mut drafts.paste_samples);
            let label = if drafts.switch.is_waiting() {
                "Switching…"
            } else {
                "Switch in two seconds"
            };
            if ui
                .add_enabled(
                    !drafts.switch.is_waiting(),
                    Button::new(label).size(Size::Sm),
                )
                .clicked()
            {
                drafts.switch = Later::due_in(ui, 2.0, ());
            }
            let (title, conversation) = if drafts.tower {
                ("Tower", "draft-tower")
            } else {
                ("Harbour", "draft-harbour")
            };
            let people = assistant_people();
            let out = narrow(ui, 560.0, |ui| {
                Chat::new("lab-draft-files", &[], &people, READER)
                    .composer(true)
                    .conversation(conversation)
                    .title(title)
                    .label(title)
                    .height(360.0)
                    .accepts_files(true)
                    .clipboard_files(clipboard)
                    .attachments(either(&drafts.drafts, drafts.tower).as_slice())
                    .composer_start_controls(|ui, controls| {
                        controls.attach(ui);
                    })
                    .show(ui)
            });
            if out.attach {
                drafts.attached += 1;
                either_mut(&mut drafts.drafts, drafts.tower).push(AttachmentData::new(
                    format!("draft-file-{}", drafts.attached),
                    format!("Notes {}.pdf", drafts.attached),
                    "application/pdf",
                ));
            }
            for file in out.pasted_files {
                drafts.attached += 1;
                either_mut(&mut drafts.drafts, drafts.tower)
                    .push(file.attachment(format!("draft-file-{}", drafts.attached)));
            }
            if let Some(id) = &out.attachment_removed {
                either_mut(&mut drafts.drafts, drafts.tower).retain(|file| &file.id != id);
            }
            if out.sent.is_some() {
                either_mut(&mut drafts.drafts, drafts.tower).clear();
            }
        },
    );
}

/// The Editing and replying section.
pub(crate) fn edit_and_reply(ui: &mut Ui, lab: &mut ChatLab) {
    let edit = lab.hosting.edit.get_or_insert_with(|| EditReply {
        enabled: true,
        can_save: true,
        removed: false,
        text: "Shall we meet by the river?".to_owned(),
        waiting: Later::default(),
        sent: String::new(),
    });
    if let Some(message) = edit.waiting.take(ui) {
        edit.sent = if message.reply_to.is_some() {
            format!("Quoted reply · {}", message.text)
        } else {
            message.text
        };
    }
    let submission = edit.waiting.submission();
    section(
        ui,
        "Editing and replying",
        "Start an edit, then pause saving or mark the message deleted. The PDF belongs to the draft and returns when editing ends. Reply and retype the same words during the two-second acceptance delay to keep the quote. Hiding the composer ends either session.",
        |ui| {
            ui.horizontal(|ui| {
                for (on, shown, hidden) in [
                    (&mut edit.enabled, "Hide composer", "Show composer"),
                    (&mut edit.can_save, "Pause editing", "Resume editing"),
                ] {
                    let label = if *on { shown } else { hidden };
                    if ui.add(Button::new(label).size(Size::Sm)).clicked() {
                        *on = !*on;
                    }
                }
                let label = if edit.removed {
                    "Restore message"
                } else {
                    "Mark message deleted"
                };
                if ui.add(Button::new(label).size(Size::Sm)).clicked() {
                    edit.removed = !edit.removed;
                }
            });
            let mut message = text_message("meeting", READER, "2026-04-20T10:00:00", &edit.text);
            message.deleted = edit.removed;
            let messages = [message];
            let people = [reader(), ana()];
            let files = [AttachmentData::new("map", "Map.pdf", "application/pdf")];
            let out = narrow(ui, 560.0, |ui| {
                Chat::new("lab-edit-reply", &messages, &people, READER)
                    .composer(edit.enabled)
                    .conversation("meeting-point")
                    .label("Meeting point")
                    .height(340.0)
                    .replies(true)
                    .edits(edit.can_save)
                    .attachments(&files)
                    .submission(submission)
                    .show(ui)
            });
            if let Some((_, message)) = out.edited {
                edit.text = message.text;
            }
            if let Some(message) = out.sent {
                edit.waiting = Later::due_in(ui, 2.0, message);
            }
            caption(
                ui,
                &format!(
                    "Sent: {}",
                    if edit.sent.is_empty() {
                        "nothing"
                    } else {
                        &edit.sent
                    }
                ),
            );
        },
    );
}

/// The Porto stay conversation of the composer options (`conversation`).
fn stay() -> [ChatMessageData; 2] {
    [
        text_message(
            "options-question",
            READER,
            "2026-04-20T10:00:00",
            "Where should we stay in Porto?",
        ),
        text_message(
            "options-answer",
            PLANNER,
            "2026-04-20T10:00:06",
            "Ribeira is close to the river; Bonfim is quieter and cheaper.",
        ),
    ]
}

/// Copy draws no icon in the message menu and Good response a star; Bad response keeps its own.
const MENU_ICONS: [(ChatMessageMenuAction, Option<Glyph>); 2] = [
    (ChatMessageMenuAction::Copy, None),
    (ChatMessageMenuAction::Up, Some(Glyph::Star)),
];

/// The Message menu icons section.
pub(crate) fn menu_icons(ui: &mut Ui, lab: &mut ChatLab) {
    let copied = &mut lab.hosting.copied;
    section(
        ui,
        "Message menu icons",
        "message_menu_icons replaces the message menu's icons: open a reply's menu with a secondary click or Shift+F10 to see Copy without an icon, Good response with a star and Bad response with its own.",
        |ui| {
            let messages = stay();
            let people = assistant_people();
            let out = narrow(ui, 560.0, |ui| {
                Chat::new("lab-menu-icons", &messages, &people, READER)
                    .label("Stay advice with menu icons")
                    .now(LAB_NOW)
                    .height(260.0)
                    .message_menu_icons(&MENU_ICONS)
                    .feedback(["Not accurate", "Too long"])
                    .show(ui)
            });
            if let Some(id) = out.copied {
                *copied = Some(id);
            }
            caption(
                ui,
                &format!("Copied: {}", copied.as_deref().unwrap_or("nothing")),
            );
        },
    );
}

/// A reply asking two questions.
fn stay_questions(mark: &str) -> Vec<ChatMessageData> {
    let item =
        |id: &str, question: &str, header: &str, options: [(&str, &str); 2]| ChatQuestionItem {
            header: Some(header.to_owned()),
            options: options
                .into_iter()
                .map(|(id, label)| ChatQuestionOption::new(id, label))
                .collect(),
            ..ChatQuestionItem::new(id, question, QuestionSelection::Single)
        };
    vec![ChatMessageData::new(
        format!("mark-{mark}-ask"),
        Some(PLANNER),
        "2026-04-20T10:00:06Z",
        vec![ChatPart::Question(ChatQuestionData {
            id: format!("stay-questions-{mark}"),
            questions: vec![
                item(
                    "area",
                    "Which area suits you?",
                    "Area",
                    [("ribeira", "Ribeira"), ("bonfim", "Bonfim")],
                ),
                item(
                    "nights",
                    "How many nights?",
                    "Nights",
                    [("two", "Two"), ("three", "Three")],
                ),
            ],
            ..ChatQuestionData::default()
        })],
    )]
}

/// The Answered question tabs section.
pub(crate) fn answered_tabs(ui: &mut Ui, _lab: &mut ChatLab) {
    section(
        ui,
        "Answered question tabs",
        "question_answered_mark sets how a question card in the chat marks an answered tab: a check (Icon, the default) or the style alone (Style). Answer the first question to see its tab marked.",
        |ui| {
            let people = assistant_people();
            let marks = [("icon", AnsweredMark::Icon), ("style", AnsweredMark::Style)];
            let items = marks.map(|(name, mark)| (format!("mark: {name}"), (name, mark)));
            cells(ui, 420.0, items, |ui, (name, mark)| {
                let messages = stay_questions(name);
                let _ = Chat::new(("lab-answered", name), &messages, &people, READER)
                    .label(format!("Stay questions ({name})"))
                    .now(LAB_NOW)
                    .height(480.0)
                    .questions(true, false)
                    .question_answered_mark(mark)
                    .show(ui);
            });
        },
    );
}
