//! Web addresses written as plain text become links where the host asks for it: in Markdown,
//! comments and chat messages, and as pills in the composer.

use super::support::{Drive as _, names_of, opened_so_far, window_of};
use egui::{Event, Key, accesskit::Role};
use egui_kittest::Harness;
use rusty_components::{
    Chat, ChatMessageData, ChatPart, ChatParticipant, ChatTextFormat, ChatTextPart, CommentFormat,
    CommentText, ComposerMessage, Markdown, MessageComposer, TokenKind,
};

#[derive(Default)]
struct Seen {
    draft: ComposerMessage,
    sent: Vec<ComposerMessage>,
    clicked: Vec<String>,
    opened: Vec<String>,
    limit: Option<usize>,
    off: bool,
}

fn page(mut draw: impl FnMut(&mut egui::Ui, &mut Seen) + 'static) -> Harness<'static, Seen> {
    let mut harness = window_of(
        egui::vec2(720.0, 520.0),
        Seen::default(),
        move |ui, seen| {
            rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
            draw(ui, seen);
            let opened = opened_so_far(ui).into_iter().map(|(url, _)| url);
            seen.opened.extend(opened);
        },
    );
    harness.run_steps(3);
    harness
}

const SOURCE: &str = "Read www.example.com/guide, then `https://example.com/code` and \
    [the plan](https://example.com/plan).";

// RC-MARKDOWN-2.22, RC-COMMENT-THREAD-3.10: a bare address is a link to it with https before it,
// without the comma after it; code and authored links stay as written.
#[test]
fn markdown_links_bare_addresses() {
    let mut harness = page(|ui, seen| {
        let out = Markdown::new("doc", SOURCE).web_links(true).show(ui);
        seen.clicked.extend(out.clicked_link);
    });
    assert_eq!(
        names_of(&harness, Role::Link),
        ["www.example.com/guide", "the plan"]
    );
    harness
        .click(Role::Link, "www.example.com/guide")
        .run_steps(3);
    assert_eq!(harness.state().opened, ["https://www.example.com/guide"]);
    assert_eq!(harness.state().clicked, ["https://www.example.com/guide"]);
    let harness = page(|ui, _| {
        let text = CommentText::new(SOURCE).format(CommentFormat::Markdown);
        let _ = text.web_links(true).show(ui);
    });
    assert_eq!(
        names_of(&harness, Role::Link),
        ["www.example.com/guide", "the plan"]
    );
}

// RC-MARKDOWN-2.22: an address in emphasis is a link, with `_` as with `*`; a `_` inside a word
// still starts none.
#[test]
fn markdown_links_addresses_in_emphasis() {
    let harness = page(|ui, _| {
        let source = "See _https://example.org/a_, *https://example.org/b*, \
            __www.example.org/c__ and x_https://example.org/d.";
        let _ = Markdown::new("doc", source).web_links(true).show(ui);
    });
    assert_eq!(
        names_of(&harness, Role::Link),
        [
            "https://example.org/a",
            "https://example.org/b",
            "www.example.org/c"
        ]
    );
}

// RC-MARKDOWN-2.22: off by default.
#[test]
fn markdown_leaves_bare_addresses_by_default() {
    let harness = page(|ui, _| {
        let _ = Markdown::new("doc", SOURCE).show(ui);
    });
    assert_eq!(names_of(&harness, Role::Link), ["the plan"]);
}

fn chat(ui: &mut egui::Ui, seen: &mut Seen, format: ChatTextFormat) {
    let part = ChatPart::Text(ChatTextPart {
        text: "Read https://example.com/guide.".to_owned(),
        format: Some(format),
        ..ChatTextPart::default()
    });
    let messages = [ChatMessageData::new(
        "m1",
        Some("ana"),
        "2026-03-02T09:40:00Z",
        vec![part],
    )];
    let participants = [
        ChatParticipant::new("me", "Sam Rivera"),
        ChatParticipant::new("ana", "Ana Lopez"),
    ];
    let out = Chat::new("chat", &messages, &participants, "me")
        .now(1_772_445_600.0)
        .composer(true)
        .web_links(!seen.off)
        .show(ui);
    seen.clicked.extend(out.clicked_link);
}

// RC-CHAT-1.16, RC-CHAT-PARTS-2.9: addresses in messages are links, in Markdown and in plain text.
#[test]
fn chat_messages_link_bare_addresses() {
    for format in [ChatTextFormat::Markdown, ChatTextFormat::Plain] {
        let mut harness = page(move |ui, seen| chat(ui, seen, format));
        harness
            .click(Role::Link, "https://example.com/guide")
            .run_steps(3);
        assert_eq!(harness.state().opened, ["https://example.com/guide"]);
        assert_eq!(harness.state().clicked, ["https://example.com/guide"]);
        harness.state_mut().off = true;
        harness.run_steps(3);
        assert_eq!(names_of(&harness, Role::Link), Vec::<String>::new());
    }
}

const MESSAGE: (Role, &str) = (Role::MultilineTextInput, "Message");

fn composer() -> Harness<'static, Seen> {
    let mut harness = page(|ui, seen| {
        ui.add_space(260.0);
        let mut composer = MessageComposer::new("composer")
            .value(&mut seen.draft)
            .web_links(!seen.off);
        if let Some(limit) = seen.limit {
            composer = composer.max_length(limit);
        }
        let out = composer.show(ui);
        seen.sent.extend(out.submitted);
        seen.clicked.extend(out.opened_link);
    });
    harness.click(MESSAGE.0, MESSAGE.1).run_steps(3);
    harness
}

fn paste(harness: &mut Harness<'_, Seen>, text: &str) {
    harness.event(Event::Paste(text.to_owned()));
    harness.run_steps(3);
}

fn pills(message: &ComposerMessage) -> Vec<&str> {
    let references = message.tokens.iter();
    references
        .filter(|token| token.kind == TokenKind::Reference)
        .map(|token| token.id.as_str())
        .collect()
}

// RC-MESSAGE-COMPOSER-4.15: a pasted address is a pill over the text as pasted.
#[test]
fn a_pasted_address_is_a_pill() {
    let mut harness = composer();
    paste(&mut harness, "see www.example.com/a, please");
    let draft = &harness.state().draft;
    assert_eq!(draft.text, "see www.example.com/a, please");
    assert_eq!(pills(draft), ["www.example.com/a"]);
    assert_eq!(harness.state().opened, Vec::<String>::new());
}

// RC-MESSAGE-COMPOSER-4.15: without the option, or past the longest message, a paste is text.
#[test]
fn a_paste_is_text_when_off_or_too_long() {
    let mut harness = composer();
    harness.state_mut().off = true;
    harness.run_steps(2);
    paste(&mut harness, "https://example.com/a");
    assert_eq!(pills(&harness.state().draft), Vec::<&str>::new());
    assert!(!harness.shows(Role::Button, "Open link in draft"));
    let mut harness = composer();
    harness.state_mut().limit = Some(12);
    harness.run_steps(2);
    paste(&mut harness, "https://example.com/a");
    assert_eq!(harness.state().draft.text, "https://exam");
    assert_eq!(pills(&harness.state().draft), Vec::<&str>::new());
}

// RC-MESSAGE-COMPOSER-4.15: a typed address stays text and is a pill of the sent message.
#[test]
fn a_typed_address_is_a_pill_once_sent() {
    let mut harness = composer();
    harness
        .type_in(MESSAGE.0, MESSAGE.1, "at https://example.com/b")
        .run_steps(3);
    assert_eq!(pills(&harness.state().draft), Vec::<&str>::new());
    harness.press(Key::Enter).run_steps(3);
    let sent = harness.state().sent.first().expect("a sent message");
    assert_eq!(sent.text, "at https://example.com/b");
    assert_eq!(pills(sent), ["https://example.com/b"]);
}

// RC-MESSAGE-COMPOSER-4.16: one address opens from the button, several from its menu, and none
// shows no button.
#[test]
fn a_button_opens_the_drafts_links() {
    let mut harness = composer();
    assert!(!harness.shows(Role::Button, "Open link in draft"));
    harness
        .type_in(MESSAGE.0, MESSAGE.1, "www.example.com/b ")
        .run_steps(3);
    harness
        .click(Role::Button, "Open link in draft")
        .run_steps(3);
    assert_eq!(harness.state().opened, ["https://www.example.com/b"]);
    assert_eq!(harness.state().clicked, ["https://www.example.com/b"]);
    harness.click(MESSAGE.0, MESSAGE.1).run_steps(3);
    paste(&mut harness, " https://example.com/c");
    harness
        .click(Role::Button, "Open a link in draft")
        .run_steps(4);
    harness
        .click(Role::MenuItem, "https://example.com/c")
        .run_steps(4);
    assert_eq!(
        harness.state().clicked.last().map(String::as_str),
        Some("https://example.com/c")
    );
}
