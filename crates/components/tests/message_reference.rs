//! Behaviour of record references, alone and in a message's text, driven by role and label as a
//! user would.

use egui::{OutputCommand, accesskit::Role};
use egui_kittest::{Harness, kittest::Queryable as _};

use rusty_components::{
    ChatPart, ChatParts, ChatTextFormat, ChatTextPart, Glyph, MessageReference,
    MessageReferenceData, MessageReferenceLink, MessageReferencePresentation, MessageToken,
    TokenKind,
};

const EDITOR: Glyph = Glyph::outline("editor", "M4 4h16v16H4z");

fn presentation(label_link: bool) -> MessageReferencePresentation {
    MessageReferencePresentation {
        name: Some("Packing list".into()),
        href: Some("#note-4".into()),
        label_link,
        links: vec![
            MessageReferenceLink::new("Open in diagram editor", EDITOR, "#note-4/diagram"),
            MessageReferenceLink::new("Open in text editor", Glyph::PencilSquare, "#note-4/text")
                .external(true),
        ],
        description: Some("Shared".into()),
        ..MessageReferencePresentation::default()
    }
}

#[derive(Default)]
struct Alone {
    label_link: bool,
    opened: Vec<String>,
    removed: usize,
    urls: Vec<(String, bool)>,
}

fn alone(label_link: bool) -> Harness<'static, Alone> {
    Harness::builder()
        .with_size(egui::vec2(640.0, 200.0))
        .build_ui_state(
            |ui, state: &mut Alone| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                let response = MessageReference::new("NOTE-4")
                    .presentation(presentation(state.label_link))
                    .removable(true)
                    .show(ui);
                state.opened.extend(response.opened);
                state.removed += usize::from(response.removed);
                state.urls.extend(opened_urls(ui));
            },
            Alone {
                label_link,
                ..Alone::default()
            },
        )
}

fn opened_urls(ui: &egui::Ui) -> Vec<(String, bool)> {
    ui.ctx().output(|output| {
        output
            .commands
            .iter()
            .filter_map(|command| match command {
                OutputCommand::OpenUrl(open) => Some((open.url.clone(), open.new_tab)),
                _ => None,
            })
            .collect()
    })
}

// RC-MESSAGE-REFERENCE-1.1, RC-MESSAGE-REFERENCE-1.2, RC-MESSAGE-REFERENCE-1.3: the label links to
// the record and each icon link opens it in one editor, named by its label, in order.
#[test]
fn follows_the_label_and_each_icon_link() {
    let mut harness = alone(true);
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::Group, "NOTE-4 Packing list Shared");
    harness
        .get_by_role_and_label(Role::Link, "NOTE-4 Packing list")
        .click();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Link, "Open in diagram editor")
        .click();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Link, "Open in text editor")
        .click();
    harness.run_steps(2);
    assert_eq!(
        harness.state().opened,
        ["#note-4", "#note-4/diagram", "#note-4/text"]
    );
    assert_eq!(
        harness.state().urls.last(),
        Some(&("#note-4/text".to_owned(), true))
    );
    harness
        .get_by_role_and_label(Role::Button, "Remove NOTE-4")
        .click();
    harness.run_steps(2);
    assert_eq!(harness.state().removed, 1);
}

// RC-MESSAGE-REFERENCE-1.2: `label_link: false` keeps the label from linking; the icons still do.
#[test]
fn keeps_the_label_from_linking() {
    let mut harness = alone(false);
    harness.run_steps(2);
    assert!(
        harness
            .query_by_role_and_label(Role::Link, "NOTE-4 Packing list")
            .is_none()
    );
    harness.get_by_role_and_label(Role::Link, "Open in diagram editor");
    harness.get_by_role_and_label(Role::Link, "Open in text editor");
}

// RC-MESSAGE-REFERENCE-1.3: Tab reaches the label, then each icon link in turn.
#[test]
fn tabs_through_the_links_in_order() {
    let mut harness = alone(true);
    harness.run_steps(2);
    for name in [
        "NOTE-4 Packing list",
        "Open in diagram editor",
        "Open in text editor",
    ] {
        harness.key_press(egui::Key::Tab);
        harness.run_steps(2);
        assert!(
            harness.get_by_role_and_label(Role::Link, name).is_focused(),
            "{name}"
        );
    }
}

#[derive(Default)]
struct InText {
    format: Option<ChatTextFormat>,
    text: String,
    urls: Vec<(String, bool)>,
}

fn lookup(reference: &MessageReferenceData) -> Option<MessageReferencePresentation> {
    (reference.id == "note-4").then(|| presentation(true))
}

fn in_text(text: &str, format: ChatTextFormat) -> Harness<'static, InText> {
    Harness::builder()
        .with_size(egui::vec2(640.0, 300.0))
        .build_ui_state(
            |ui, state: &mut InText| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                let start = state.text.find("NOTE-4").unwrap_or(0);
                let mut token = MessageToken::new(TokenKind::Reference, "note-4", "NOTE-4");
                token.range = start..start + 6;
                let mut other = MessageToken::new(TokenKind::Reference, "note-9", "NOTE-9");
                if let Some(at) = state.text.find("NOTE-9") {
                    other.range = at..at + 6;
                }
                let parts = [ChatPart::Text(ChatTextPart {
                    text: state.text.clone(),
                    format: state.format,
                    tokens: vec![token, other],
                    ..ChatTextPart::default()
                })];
                let resolve: &dyn Fn(
                    &MessageReferenceData,
                ) -> Option<MessageReferencePresentation> = &lookup;
                let _ = ChatParts::new("m1", &parts).references(resolve).show(ui);
                state.urls.extend(opened_urls(ui));
            },
            InText {
                format: Some(format),
                text: text.to_owned(),
                urls: Vec::new(),
            },
        )
}

// RC-CHAT-PARTS-2.4: a reference token draws as its chip in both formats, with its icon links; a
// reference the host does not know stays a pill of its label.
#[test]
fn draws_reference_chips_in_both_formats() {
    for format in [ChatTextFormat::Markdown, ChatTextFormat::Plain] {
        let mut harness = in_text("See NOTE-4 and NOTE-9 first", format);
        harness.run_steps(3);
        harness
            .get_by_role_and_label(Role::Link, "Open in text editor")
            .click();
        harness.run_steps(2);
        assert_eq!(
            harness.state().urls,
            [("#note-4/text".to_owned(), true)],
            "{format:?}"
        );
        assert!(
            harness
                .query_by_role_and_label(Role::Link, "NOTE-9")
                .is_none()
        );
    }
}

// RC-CHAT-PARTS-2.4: inside a Markdown link the chip keeps no link of its own.
#[test]
fn drops_the_chip_links_inside_a_markdown_link() {
    let mut harness = in_text("[See NOTE-4 here](#outer)", ChatTextFormat::Markdown);
    harness.run_steps(3);
    assert!(
        harness
            .query_by_role_and_label(Role::Link, "Open in diagram editor")
            .is_none()
    );
    harness.get_by_role_and_label(Role::Link, "See NOTE-4 Packing list Shared here");
}
