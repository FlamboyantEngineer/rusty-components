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
