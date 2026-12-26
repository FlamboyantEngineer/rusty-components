//! References where hosts put them: in Markdown table cells and in comments, and text selected
//! across their chips (RC-MARKDOWN-2.19, RC-MARKDOWN-2.20, RC-COMMENT-THREAD-3.9).

use egui::{Event, OutputCommand, PointerButton, accesskit::Role, pos2};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{
    CommentAuthor, CommentFormat, CommentText, CommentThread, Glyph, Markdown,
    MessageReferenceData, MessageReferenceLink, MessageReferencePresentation, MessageToken,
    ThreadComment, TokenKind,
};

fn lookup(reference: &MessageReferenceData) -> Option<MessageReferencePresentation> {
    (reference.id == "note-4").then(|| MessageReferencePresentation {
        name: Some("Packing list".into()),
        links: vec![MessageReferenceLink::new(
            "Open in text editor",
            Glyph::PencilSquare,
            "#note-4/text",
        )],
        ..MessageReferencePresentation::default()
    })
}

const RESOLVE: &dyn Fn(&MessageReferenceData) -> Option<MessageReferencePresentation> = &lookup;

/// A reference token over the first `NOTE-4` of `text`.
fn note(text: &str) -> Vec<MessageToken> {
    let start = text.find("NOTE-4").unwrap_or(0);
    let mut token = MessageToken::new(TokenKind::Reference, "note-4", "NOTE-4");
    token.range = start..start + 6;
    vec![token]
}

#[derive(Default)]
struct Seen {
    clicked: Vec<String>,
    copied: Vec<String>,
    opened: usize,
}

impl Seen {
    fn record(&mut self, ui: &egui::Ui, clicked: Option<String>) {
        self.clicked.extend(clicked);
        ui.ctx().output(|output| {
            for command in &output.commands {
                match command {
                    OutputCommand::CopyText(text) => self.copied.push(text.clone()),
                    OutputCommand::OpenUrl(_) => self.opened += 1,
                    OutputCommand::TextSelectionSettled(_) | OutputCommand::CopyImage(_) => {}
                }
            }
        });
    }
}

type Draw = fn(&mut egui::Ui) -> Option<String>;

fn page(draw: Draw) -> Harness<'static, Seen> {
    Harness::builder()
        .with_size(egui::vec2(720.0, 400.0))
        .build_ui_state(
            move |ui, seen: &mut Seen| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                let clicked = draw(ui);
                seen.record(ui, clicked);
            },
            Seen::default(),
        )
}

/// Follows the chip's icon link: the widget reports its relative address and opens nothing.
fn expect_chip_link(draw: Draw) {
    let mut harness = page(draw);
    harness.run_steps(3);
    harness
        .get_by_role_and_label(Role::Link, "Open in text editor")
        .click();
    harness.run_steps(2);
    assert_eq!(
        harness.state().clicked,
        ["#note-4/text"],
        "the chip's link is reported"
    );
    assert_eq!(harness.state().opened, 0, "nothing opened");
}

const TABLE: &str = "| Item | Record |\n| --- | --- |\n| *Soft* bolts | NOTE-4 |\n";

// RC-MARKDOWN-2.19: a token in a table cell draws as its chip, whose link is followed and
// reported as one in a paragraph.
#[test]
fn a_table_cell_draws_a_reference_chip() {
    expect_chip_link(|ui| {
        let tokens = note(TABLE);
        Markdown::new("table", TABLE)
            .tokens(&tokens)
            .references(RESOLVE)
            .show(ui)
            .clicked_link
    });
}

// RC-MARKDOWN-2.19: a cell draws its emphasis and is named by its plain text.
#[test]
fn a_table_cell_draws_its_emphasis() {
    let mut harness = page(|ui| Markdown::new("table", TABLE).show(ui).clicked_link);
    harness.run_steps(3);
    harness.get_by_role_and_label(Role::Cell, "Soft bolts");
    let soft = crate::drawing::painted_text(&harness, "Soft bolts");
    assert!(soft.format.italics, "the emphasis is italic");
    let plain = crate::drawing::painted_text(&harness, "NOTE-4");
    assert!(!plain.format.italics);
}

const COMMENT: &str = "Packed per NOTE-4, see you there.";

// RC-COMMENT-THREAD-3.9: comment text draws the host's reference and reports its link.
#[test]
fn comment_text_draws_a_resolved_reference() {
    expect_chip_link(|ui| {
        let tokens = note(COMMENT);
        CommentText::new(COMMENT)
            .format(CommentFormat::Markdown)
            .tokens(&tokens)
            .references(RESOLVE)
            .show(ui)
            .clicked_link
    });
}

// RC-COMMENT-THREAD-3.9: so does a thread's comment, after a mention that moves its text.
#[test]
fn a_thread_draws_a_resolved_reference() {
    expect_chip_link(|ui| {
        let text = format!("@[Ana](ana) {COMMENT}");
        let mut comment = ThreadComment::new("c1", CommentAuthor::new("Ben Okafor"), text.as_str())
            .tokens(note(&text));
        comment.format = CommentFormat::Markdown;
        CommentThread::new("thread", std::slice::from_ref(&comment))
            .references(RESOLVE)
            .show(ui)
            .clicked_link
    });
}

// RC-MARKDOWN-2.20: a selection that starts before a chip and ends after it copies the whole
// text.
#[test]
fn a_selection_across_a_chip_copies_the_whole_text() {
    let mut harness = page(|ui| {
        let tokens = note(COMMENT);
        Markdown::new("comment", COMMENT)
            .tokens(&tokens)
            .references(RESOLVE)
            .show(ui)
            .clicked_link
    });
    harness.run_steps(3);
    let text = crate::drawing::painted_texts(&harness)
        .into_iter()
        .find(|painted| painted.text.starts_with("Packed"))
        .map(|painted| painted.rect);
    let Some(text) = text else {
        panic!("the text is painted");
    };
    let y = text.center().y;
    let press = |pressed, at| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let start = pos2(text.left() + 1.0, y);
    let end = pos2(text.right() - 1.0, y);
    harness.event(Event::PointerMoved(start));
    harness.event(press(true, start));
    harness.run_steps(2);
    harness.event(Event::PointerMoved(end));
    harness.run_steps(2);
    harness.event(press(false, end));
    harness.run_steps(2);
    harness.event(Event::Copy);
    harness.step();
    // The selection copies at the end of the pass, after the widgets drew.
    let copied: Vec<String> = harness
        .output()
        .platform_output
        .commands
        .iter()
        .filter_map(|command| match command {
            OutputCommand::CopyText(text) => Some(text.clone()),
            OutputCommand::OpenUrl(_)
            | OutputCommand::TextSelectionSettled(_)
            | OutputCommand::CopyImage(_) => None,
        })
        .collect();
    assert_eq!(copied.len(), 1, "{copied:?}");
    // The chip copies as it reads, its label and name; its padding is no-break space.
    let copied: String = copied
        .first()
        .map(String::as_str)
        .unwrap_or_default()
        .split(|c: char| c.is_whitespace())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(copied, "Packed per NOTE-4 Packing list , see you there.");
}

#[derive(Default)]
struct Trip {
    messages: Vec<rusty_components::ChatMessageData>,
    sent: Vec<rusty_components::ChatOutgoingMessage>,
}

fn place(reference: &MessageReferenceData) -> Option<MessageReferencePresentation> {
    (reference.id == "bonfim").then(|| MessageReferencePresentation {
        links: vec![MessageReferenceLink::new(
            "Open Bonfim",
            Glyph::Star,
            "#place/bonfim",
        )],
        ..MessageReferencePresentation::default()
    })
}

// RC-MESSAGE-COMPOSER-4.14: a trigger whose entries are records inserts a reference pill with
// the same text, which the transcript resolves once sent.
#[test]
fn a_record_trigger_sends_references_the_transcript_resolves() {
    use rusty_components::{
        Chat, ChatMessageData, ChatPart, ChatParticipant, ChatTextPart, ComposerSuggestion,
        ComposerTrigger, TriggerAnswer,
    };
    const NOW: &str = "2026-03-02T10:00:00Z";
    let mut harness = Harness::builder()
        .with_size(egui::vec2(720.0, 640.0))
        .build_ui_state(
            |ui, trip: &mut Trip| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                let participants = [
                    ChatParticipant::new("me", "Sam Rivera"),
                    ChatParticipant::new("ana", "Ana Lopez"),
                ];
                let places = ComposerTrigger::new("places", '%', |query| {
                    let query = query.to_lowercase();
                    TriggerAnswer::Ready(
                        [("ribeira", "Ribeira"), ("bonfim", "Bonfim")]
                            .into_iter()
                            .filter(|(_, label)| label.to_lowercase().contains(&query))
                            .map(|(id, label)| ComposerSuggestion::new(id, label))
                            .collect(),
                    )
                })
                .label("Neighbourhoods")
                .inserts_references(true);
                let resolve: &dyn Fn(
                    &MessageReferenceData,
                ) -> Option<MessageReferencePresentation> = &place;
                let out = Chat::new("chat", &trip.messages, &participants, "me")
                    .now(1_772_445_600.0)
                    .composer(true)
                    .composer_trigger(places)
                    .references(resolve)
                    .show(ui);
                if let Some(sent) = out.sent {
                    let part = ChatPart::Text(ChatTextPart {
                        text: sent.text.clone(),
                        tokens: sent.tokens.clone(),
                        ..ChatTextPart::default()
                    });
                    let id = format!("m{}", trip.messages.len());
                    trip.messages
                        .push(ChatMessageData::new(id, Some("me"), NOW, vec![part]));
                    trip.sent.push(sent);
                }
            },
            Trip::default(),
        );
    harness.run_steps(3);
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Message")
        .focus();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Message")
        .type_text("Meet in %bon");
    harness.run_steps(3);
    harness.get_by_role_and_label(Role::ListBox, "Neighbourhoods");
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);
    harness.key_press(egui::Key::Enter);
    harness.run_steps(4);
    let sent = harness.state().sent.first().cloned();
    let Some(sent) = sent else {
        panic!("the message is sent");
    };
    let token = sent.tokens.first().cloned();
    let Some(token) = token else {
        panic!("the message holds the pill");
    };
    assert_eq!(token.kind, TokenKind::Reference);
    assert_eq!(token.id, "bonfim");
    assert_eq!(token.label, "%Bonfim");
    assert_eq!(sent.text.get(token.range.clone()), Some("%Bonfim"));
    assert_eq!(
        token.trigger.as_ref().map(|trigger| trigger.id.as_str()),
        Some("places")
    );
    harness.get_by_role_and_label(Role::Link, "Open Bonfim");
}

/// A Markdown table of `rows` rows with a link each, between two buttons, in a small page that
/// scrolls.
fn linked_table(rows: usize) -> Harness<'static> {
    let mut lines = vec!["| Name | Note |".to_owned(), "| --- | --- |".to_owned()];
    lines.extend((0..rows).map(|row| format!("| [row {row}](#r{row}) | plain |")));
    let text = lines.join("\n");
    Harness::builder()
        .with_size(egui::vec2(400.0, 300.0))
        .build_ui(move |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add(rusty_components::Button::new("Start"));
                Markdown::new("table", &text).show(ui);
                ui.add(rusty_components::Button::new("End"));
            });
        })
}

// RC-PROSE-TABLE-1.6: Tab goes through the links of a table's rows out of view, and Shift+Tab
// back, in a table drawn whole and in one long enough to draw only what shows.
#[test]
fn tab_reaches_the_links_of_a_table_out_of_view() {
    use super::support::{Drive as _, focused_label};
    for rows in [14, 600] {
        let mut harness = linked_table(rows);
        harness.run();
        harness.focus(Role::Button, "Start").run();
        for row in 0..14 {
            harness.press(egui::Key::Tab).run_steps(30);
            assert_eq!(
                focused_label(&harness),
                Some(format!("row {row}")),
                "of {rows}"
            );
        }
        for row in (0..13).rev() {
            harness
                .press_with(egui::Modifiers::SHIFT, egui::Key::Tab)
                .run_steps(30);
            assert_eq!(
                focused_label(&harness),
                Some(format!("row {row}")),
                "of {rows}"
            );
        }
    }
}

// RC-MARKDOWN-2.19: a table makes room for a chip that gets its name after the table was measured.
#[test]
fn a_chip_named_later_stays_in_its_cell() {
    let text = "| Item | Record |\n| --- | --- |\n| Soft bolts | NOTE-4 |\n| Nuts | none |\n";
    let mut harness = Harness::builder()
        .with_size(egui::vec2(260.0, 300.0))
        .build_ui_state(
            move |ui, loaded: &mut bool| {
                let resolve = |_: &MessageReferenceData| {
                    loaded.then(|| MessageReferencePresentation {
                        name: Some("for the spring trip to the coast".into()),
                        ..MessageReferencePresentation::default()
                    })
                };
                Markdown::new("doc", text)
                    .tokens(&note(text))
                    .references(&resolve)
                    .show(ui);
            },
            false,
        );
    harness.run_steps(3);
    *harness.state_mut() = true;
    harness.run_steps(5);
    let cell = harness.get_by_role_and_label(Role::Cell, "NOTE-4").rect();
    let chip = harness.output().shapes.iter().find_map(|clipped| {
        if let egui::Shape::Text(shape) = &clipped.shape {
            shape
                .galley
                .text()
                .contains("spring trip")
                .then(|| shape.galley.rect.translate(shape.pos.to_vec2()))
        } else {
            None
        }
    });
    let chip = chip.unwrap_or_else(|| panic!("the chip has no name"));
    assert!(cell.contains_rect(chip), "{chip:?} leaves {cell:?}");
}

/// What a comment `text` with `tokens` paints, its spaces and the chips' padding as one space.
fn painted_comment(text: &'static str, tokens: Vec<MessageToken>, images: bool) -> String {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(720.0, 400.0))
        .build_ui(move |ui| {
            rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
            let resolve = |_: &str| None;
            let mut comment = CommentText::new(text)
                .format(CommentFormat::Markdown)
                .tokens(&tokens)
                .references(RESOLVE);
            if images {
                comment = comment.images(&resolve);
            }
            comment.show(ui);
        });
    harness.run_steps(3);
    let painted: Vec<String> = crate::drawing::painted_texts(&harness)
        .into_iter()
        .map(|painted| painted.text)
        .collect();
    let words = painted.join(" | ");
    let words: Vec<&str> = words
        .split(char::is_whitespace)
        .filter(|word| !word.is_empty())
        .collect();
    words.join(" ")
}

// RC-COMMENT-THREAD-3.9: the ranges count in the text as written, on either side of a line of
// pictures.
#[test]
fn a_reference_keeps_its_place_around_pictures() {
    let after = "See:\n![Pier](p.png)\nPacked per NOTE-4; do not sign before Friday.";
    let painted = painted_comment(after, note(after), true);
    assert!(
        painted.contains("Packed per NOTE-4 Packing list ; do not sign before Friday."),
        "{painted}"
    );
    let before =
        "NOTE-4 is late.\n![Pier](p.png)\nPlease do not sign the delivery until Ana confirms.";
    let painted = painted_comment(before, note(before), true);
    assert!(
        painted.contains("NOTE-4 Packing list is late."),
        "{painted}"
    );
    assert!(
        painted.contains("Please do not sign the delivery until Ana confirms."),
        "{painted}"
    );
}

// RC-COMMENT-THREAD-3.9: a mention is a person's even where a record has the same id.
#[test]
fn a_mention_is_not_the_record_with_its_id() {
    let text = "Ask @[Ana](note-4) about NOTE-4";
    let painted = painted_comment(text, note(text), false);
    assert_eq!(painted, "Ask Ana about NOTE-4 Packing list");
}
