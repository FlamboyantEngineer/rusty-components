//! Link references (`MessageReferenceVariant::Link`): ordinary link text whose click, Enter and
//! secondary click open the menu of its links, alone, in Markdown and in Chat, driven by role and
//! label as a user would.

use egui::{OutputCommand, PointerButton, Pos2, accesskit::Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    ChatPart, ChatParts, ChatTextFormat, ChatTextPart, Glyph, Markdown, MessageReference,
    MessageReferenceData, MessageReferenceLink, MessageReferencePresentation,
    MessageReferenceVariant, MessageToken, TokenKind,
};

const EDITOR: Glyph = Glyph::outline("editor", "M4 4h16v16H4z");

fn presentation(name: &str) -> MessageReferencePresentation {
    MessageReferencePresentation {
        name: Some(name.into()),
        icon: Some(EDITOR),
        href: Some("#note-4".into()),
        links: vec![
            MessageReferenceLink::new("Open in diagram editor", EDITOR, "#note-4/diagram"),
            MessageReferenceLink::new("Open in text editor", Glyph::PencilSquare, "#note-4/text")
                .external(true),
        ],
        links_menu: Some("Open in…".into()),
        variant: MessageReferenceVariant::Link,
        ..MessageReferencePresentation::default()
    }
}

#[derive(Default)]
struct State {
    name: String,
    format: Option<ChatTextFormat>,
    opened: Vec<String>,
    clicked: Vec<String>,
    urls: Vec<(String, bool)>,
}

fn opened_urls(ui: &egui::Ui) -> Vec<(String, bool)> {
    ui.ctx().output(|output| {
        output
            .commands
            .iter()
            .filter_map(|command| match command {
                OutputCommand::OpenUrl(open) => Some((open.url.clone(), open.new_tab)),
                OutputCommand::CopyText(_)
                | OutputCommand::TextSelectionSettled(_)
                | OutputCommand::CopyImage(_) => None,
            })
            .collect()
    })
}

fn tokens(text: &str) -> Vec<MessageToken> {
    text.match_indices("NOTE-4")
        .map(|(start, label)| {
            let mut token = MessageToken::new(TokenKind::Reference, "note-4", label);
            token.range = start..start + label.len();
            token
        })
        .collect()
}

const TEXT: &str = "Compare NOTE-4 with the rest before the review.";

/// A reference alone, then in Markdown (or in Chat with `format`), `width` wide.
fn harness(width: f32, name: &str, format: Option<ChatTextFormat>) -> Harness<'static, State> {
    Harness::builder()
        .with_size(egui::vec2(width, 400.0))
        .build_ui_state(
            |ui, state: &mut State| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                let name = state.name.clone();
                let response = MessageReference::new("NOTE-4")
                    .presentation(presentation(&name))
                    .removable(true)
                    .show(ui);
                state.opened.extend(response.opened);
                let resolve = move |_: &MessageReferenceData| Some(presentation(&name));
                if let Some(format) = state.format {
                    let parts = [ChatPart::Text(ChatTextPart {
                        text: TEXT.to_owned(),
                        format: Some(format),
                        tokens: tokens(TEXT),
                        ..ChatTextPart::default()
                    })];
                    let _ = ChatParts::new("m1", &parts).references(&resolve).show(ui);
                } else {
                    let shown = Markdown::new("text", TEXT)
                        .tokens(&tokens(TEXT))
                        .references(&resolve)
                        .show(ui);
                    state.clicked.extend(shown.clicked_link);
                }
                state.urls.extend(opened_urls(ui));
            },
            State {
                name: name.to_owned(),
                format,
                ..State::default()
            },
        )
}

fn press(harness: &mut Harness<'_, State>, button: PointerButton, at: Pos2) {
    harness.hover_at(at);
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(1);
    }
    harness.run_steps(2);
}

fn menu_items(harness: &Harness<'_, State>) -> Vec<String> {
    harness
        .query_all_by_role(Role::MenuItem)
        .filter_map(|item| item.accesskit_node().label())
        .collect()
}

// RC-MESSAGE-REFERENCE-1.8: a link reference reads as a link named by its text, with no icon,
// chevron, icon link or remove button, alone, in Markdown and in Chat in both formats.
#[test]
fn draws_link_text_without_buttons() {
    for format in [
        None,
        Some(ChatTextFormat::Markdown),
        Some(ChatTextFormat::Plain),
    ] {
        let mut harness = harness(640.0, "Packing list", format);
        harness.run_steps(3);
        assert_eq!(
            harness
                .query_all_by_role_and_label(Role::Link, "NOTE-4 Packing list")
                .count(),
            2,
            "{format:?}"
        );
        assert_eq!(
            harness.query_all_by_role(Role::Button).count(),
            0,
            "{format:?}"
        );
        assert!(
            harness
                .query_by_role_and_label(Role::Link, "Open in diagram editor")
                .is_none()
        );
    }
}

// RC-MESSAGE-REFERENCE-1.8: a click, then a secondary click, on the link opens the same menu of
// its links, and the destination chosen is reported; a relative one is not opened.
#[test]
fn opens_the_links_menu_on_either_click() {
    for button in [PointerButton::Primary, PointerButton::Secondary] {
        let mut harness = harness(640.0, "Packing list", None);
        harness.run_steps(2);
        let link = harness
            .query_all_by_role_and_label(Role::Link, "NOTE-4 Packing list")
            .nth(1)
            .expect("the Markdown reference")
            .rect();
        press(&mut harness, button, link.center());
        assert_eq!(
            menu_items(&harness),
            ["Open in diagram editor", "Open in text editor"],
            "{button:?}"
        );
        harness
            .get_by_role_and_label(Role::MenuItem, "Open in text editor")
            .click();
        harness.run_steps(3);
        assert_eq!(harness.state().clicked, ["#note-4/text".to_owned()]);
        assert_eq!(harness.state().urls, Vec::<(String, bool)>::new());
    }
}

// RC-MESSAGE-REFERENCE-1.8: the link takes focus, and Enter opens its menu.
#[test]
fn opens_the_links_menu_with_enter() {
    let mut harness = harness(640.0, "Packing list", None);
    harness.run_steps(2);
    harness
        .query_all_by_role_and_label(Role::Link, "NOTE-4 Packing list")
        .next()
        .expect("the reference alone")
        .focus();
    harness.run_steps(1);
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);
    harness
        .get_by_role_and_label(Role::MenuItem, "Open in diagram editor")
        .click();
    harness.run_steps(3);
    assert_eq!(harness.state().opened, ["#note-4/diagram".to_owned()]);
}

// RC-MESSAGE-REFERENCE-1.8: dragging across the link opens nothing.
#[test]
fn opens_nothing_after_a_drag() {
    let mut harness = harness(640.0, "Packing list", None);
    harness.run_steps(2);
    let link = harness
        .query_all_by_role_and_label(Role::Link, "NOTE-4 Packing list")
        .nth(1)
        .expect("the Markdown reference")
        .rect();
    let (from, to) = (
        link.left_center() + egui::vec2(2.0, 0.0),
        link.right_center(),
    );
    harness.hover_at(from);
    harness.event(egui::Event::PointerButton {
        pos: from,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(1);
    for step in 1..=5 {
        harness.hover_at(from.lerp(to, step as f32 / 5.0));
        harness.run_steps(1);
    }
    harness.event(egui::Event::PointerButton {
        pos: to,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(3);
    assert_eq!(menu_items(&harness), Vec::<String>::new());
}

// RC-MESSAGE-REFERENCE-1.8: a link that wraps across lines opens its menu from its second row too.
#[test]
fn opens_the_menu_from_a_wrapped_row() {
    let name = "Packing list for the long weekend away by the sea";
    let mut harness = harness(220.0, name, None);
    harness.run_steps(2);
    let label = format!("NOTE-4 {name}");
    let first = harness
        .query_all_by_role_and_label(Role::Link, &label)
        .nth(1)
        .expect("the Markdown reference")
        .rect();
    // The wrapped words start the next row, at the text's left edge.
    let below = egui::pos2(12.0, first.bottom() + first.height() / 2.0);
    press(&mut harness, PointerButton::Primary, below);
    assert_eq!(menu_items(&harness).len(), 2);
}
