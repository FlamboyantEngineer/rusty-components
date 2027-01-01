//! Pills inserted into the message composer from controls outside it
//! (RC-MESSAGE-COMPOSER-4.10), driven by role and label as a user would.

use egui::{Key, Role, vec2};
use egui_kittest::{Harness, kittest::Queryable as _};

use rusty_components::{
    Button, ComposerInsertions, ComposerMessage, InsertOutcome, MessageComposer, MessageToken,
    Submission, TokenKind,
};

use super::support::{Drive as _, window_of};

struct Host {
    conversation: String,
    enabled: bool,
    editing: Option<ComposerMessage>,
    submission: Submission,
    inserts: ComposerInsertions,
    outcomes: Vec<(u64, InsertOutcome)>,
    draft: ComposerMessage,
    sent: Vec<ComposerMessage>,
    max_length: Option<usize>,
}

fn host() -> Host {
    Host {
        conversation: "a".to_owned(),
        enabled: true,
        editing: None,
        submission: Submission::Idle,
        inserts: ComposerInsertions::new(),
        outcomes: Vec::new(),
        draft: ComposerMessage::default(),
        sent: Vec::new(),
        max_length: None,
    }
}

fn people() -> [MessageToken; 2] {
    [
        MessageToken::new(TokenKind::Mention, "u-ada", "Ada Lee"),
        MessageToken::new(TokenKind::Mention, "u-sam", "Sam Rivera"),
    ]
}

/// A directory's "Mention" button above the composer, outside it, and the composer showing the
/// host's conversation with its own draft per conversation.
fn harness(host: Host) -> Harness<'static, Host> {
    window_of(vec2(600.0, 400.0), host, |ui, host: &mut Host| {
        rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
        if ui.add(Button::new("Mention selected")).clicked() {
            let conversation = host.conversation.clone();
            host.inserts.push(Some(&conversation), people());
        }
        ui.add_space(120.0);
        let mut composer = MessageComposer::new("composer")
            .persist_key(host.conversation.clone())
            .enabled(host.enabled)
            .submission(host.submission)
            .insertions(&mut host.inserts);
        if let Some(text) = host.editing.clone() {
            composer = composer.edit(1, text);
        }
        if let Some(limit) = host.max_length {
            composer = composer.max_length(limit);
        }
        let out = composer.show(ui);
        host.outcomes.extend(out.insertions);
        host.sent.extend(out.submitted);
        host.draft = out.draft;
    })
}

fn text_box<'h>(harness: &'h Harness<'_, Host>) -> egui_kittest::Node<'h> {
    harness.get_by_role_and_label(Role::MultilineTextInput, "Message")
}

fn type_text(harness: &mut Harness<'_, Host>, text: &str) {
    text_box(harness).click();
    harness.run_steps(2);
    text_box(harness).type_text(text);
    harness.run_steps(2);
}

/// Each token's range holds its pill text.
fn expect_ranges_hold_pills(message: &ComposerMessage) {
    for token in &message.tokens {
        assert_eq!(
            message.text.get(token.range.clone()),
            Some(token.text().as_str()),
            "{token:?} in {:?}",
            message.text
        );
    }
}

// RC-MESSAGE-COMPOSER-4.10, 1.1: a request whose pills do not all fit under `max_length` changes
// nothing and says so; one that fits goes in.
#[test]
fn a_request_that_does_not_fit_is_refused() {
    for (limit, outcome, text) in [
        (20, InsertOutcome::NoRoom, "Hi"),
        (24, InsertOutcome::Inserted, "Hi @Ada Lee @Sam Rivera "),
    ] {
        let mut harness = harness(Host {
            max_length: Some(limit),
            ..host()
        });
        harness.run_steps(2);
        type_text(&mut harness, "Hi");
        harness
            .click(Role::Button, "Mention selected")
            .run_steps(10);
        assert_eq!(harness.state().outcomes, [(0, outcome)], "{limit}");
        assert_eq!(harness.state().draft.text, text, "{limit}");
    }
}

// RC-MESSAGE-COMPOSER-4.10: two mentions from a control outside go in as two pills at the caret,
// in order, once however many frames follow, and the text box has focus again.
#[test]
fn inserts_several_mentions_once_and_refocuses() {
    let mut harness = harness(host());
    harness.run_steps(2);
    type_text(&mut harness, "Hi");
    harness
        .click(Role::Button, "Mention selected")
        .run_steps(10);
    let draft = &harness.state().draft;
    assert_eq!(draft.text, "Hi @Ada Lee @Sam Rivera ");
    assert_eq!(
        draft
            .tokens
            .iter()
            .map(|t| t.id.as_str())
            .collect::<Vec<_>>(),
        ["u-ada", "u-sam"]
    );
    assert_eq!(draft.tokens[0].range, 3..11);
    assert_eq!(draft.tokens[1].range, 12..23);
    expect_ranges_hold_pills(draft);
    assert_eq!(harness.state().outcomes, [(0, InsertOutcome::Inserted)]);
    assert!(text_box(&harness).is_focused());
    // Typing goes on after the pills.
    text_box(&harness).type_text("hello");
    harness.run_steps(2);
    assert_eq!(harness.state().draft.text, "Hi @Ada Lee @Sam Rivera hello");
}

// RC-MESSAGE-COMPOSER-4.10: requests queued in one frame go in in the order they were made.
#[test]
fn keeps_the_order_of_requests() {
    let mut harness = harness(host());
    harness.run_steps(2);
    let [ada, sam] = people();
    let state = harness.state_mut();
    state.inserts.push(None, [sam]);
    state.inserts.push(None, [ada]);
    harness.run_steps(3);
    assert_eq!(harness.state().draft.text, "@Sam Rivera @Ada Lee ");
    assert_eq!(
        harness.state().outcomes,
        [(0, InsertOutcome::Inserted), (1, InsertOutcome::Inserted)]
    );
}

// RC-MESSAGE-COMPOSER-4.10: the pills go at the caret, keeping the text around them, a space
// apart from the word before.
#[test]
fn inserts_at_the_caret_keeping_the_text() {
    let mut harness = harness(host());
    harness.run_steps(2);
    type_text(&mut harness, "Hello world");
    harness.key_press(Key::Home);
    for _ in 0.."Hello".len() {
        harness.key_press(Key::ArrowRight);
    }
    harness.run_steps(2);
    harness.click(Role::Button, "Mention selected").run_steps(4);
    assert_eq!(
        harness.state().draft.text,
        "Hello @Ada Lee @Sam Rivera world"
    );
    text_box(&harness).type_text("and ");
    harness.run_steps(2);
    let draft = &harness.state().draft;
    assert_eq!(draft.text, "Hello @Ada Lee @Sam Rivera and world");
    expect_ranges_hold_pills(draft);
}

// RC-MESSAGE-COMPOSER-4.2, 4.10: Unicode labels and text, and a mention without its `@`, keep
// UTF-8 byte ranges through sending.
#[test]
fn sends_unicode_and_bare_mentions_with_byte_ranges() {
    let mut harness = harness(host());
    harness.run_steps(2);
    type_text(&mut harness, "Café ☕");
    harness.state_mut().inserts.push(
        Some("a"),
        [
            MessageToken::new(TokenKind::Mention, "u-zoe", "Zoë Ångström"),
            MessageToken::new(TokenKind::Mention, "sheet-c4-pin2", "sheet:C4:pin2")
                .without_trigger(),
        ],
    );
    harness.run_steps(3);
    harness.press(Key::Enter).run_steps(2);
    let sent = &harness.state().sent;
    assert_eq!(sent.len(), 1);
    let message = &sent[0];
    assert_eq!(message.text, "Café ☕ @Zoë Ångström sheet:C4:pin2 ");
    // "Café ☕ " is 5 + 1 + 3 + 1 bytes, "@Zoë Ångström" 16 and "sheet:C4:pin2" 13.
    assert_eq!(message.tokens[0].range, 10..26);
    assert_eq!(message.tokens[1].range, 27..40);
    assert!(message.tokens[1].bare);
    assert_eq!(message.tokens[1].kind, TokenKind::Mention);
    expect_ranges_hold_pills(message);
}

// RC-MESSAGE-COMPOSER-4.3, 4.10: Backspace takes an inserted mention whole, one at a time.
#[test]
fn backspace_removes_each_mention_whole() {
    let mut harness = harness(host());
    harness.run_steps(2);
    harness.click(Role::Button, "Mention selected").run_steps(4);
    // The space after the second pill, then the pill.
    harness.press(Key::Backspace).run_steps(2);
    harness.press(Key::Backspace).run_steps(3);
    let draft = &harness.state().draft;
    assert_eq!(draft.text, "@Ada Lee ");
    assert_eq!(draft.tokens.len(), 1);
    harness.get_by_label_contains("Sam Rivera removed");
    harness.press(Key::Backspace).run_steps(2);
    harness.press(Key::Backspace).run_steps(3);
    assert_eq!(harness.state().draft, ComposerMessage::default());
}

// RC-MESSAGE-COMPOSER-4.10: a disabled, editing or sending composer refuses, changes nothing and
// does not apply the request later.
#[test]
fn refuses_while_disabled_editing_or_sending() {
    let mut state = host();
    state.enabled = false;
    let mut harness = harness(state);
    harness.run_steps(2);
    harness.state_mut().inserts.push(None, people());
    harness.run_steps(2);
    assert_eq!(harness.state().outcomes, [(0, InsertOutcome::Disabled)]);
    harness.state_mut().enabled = true;
    harness.run_steps(3);
    assert_eq!(harness.state().draft, ComposerMessage::default());

    harness.state_mut().editing = Some("Earlier".into());
    harness.run_steps(2);
    harness.state_mut().inserts.push(None, people());
    harness.run_steps(2);
    assert_eq!(harness.state().outcomes[1], (1, InsertOutcome::Editing));
    harness.state_mut().editing = None;

    type_text(&mut harness, "Go");
    harness.state_mut().submission = Submission::Pending;
    harness.press(Key::Enter).run_steps(2);
    harness.state_mut().inserts.push(None, people());
    harness.run_steps(2);
    assert_eq!(harness.state().outcomes[2], (2, InsertOutcome::Submitting));
    assert_eq!(harness.state().draft.text, "Go");
}

// RC-MESSAGE-COMPOSER-3.6, 4.10: a request for another conversation changes neither draft, even
// after switching to it; each conversation keeps its own draft and pills.
#[test]
fn never_inserts_into_another_conversation() {
    let mut harness = harness(host());
    harness.run_steps(2);
    type_text(&mut harness, "For a");
    harness.state_mut().inserts.push(Some("b"), people());
    harness.run_steps(3);
    assert_eq!(
        harness.state().outcomes,
        [(0, InsertOutcome::OtherConversation)]
    );
    assert_eq!(harness.state().draft.text, "For a");

    harness.state_mut().conversation = "b".to_owned();
    harness.run_steps(3);
    assert_eq!(harness.state().draft, ComposerMessage::default());
    harness.click(Role::Button, "Mention selected").run_steps(4);
    assert_eq!(harness.state().draft.text, "@Ada Lee @Sam Rivera ");

    harness.state_mut().conversation = "a".to_owned();
    harness.run_steps(3);
    assert_eq!(harness.state().draft.text, "For a");
    harness.state_mut().conversation = "b".to_owned();
    harness.run_steps(3);
    let draft = &harness.state().draft;
    assert_eq!(draft.tokens.len(), 2);
    expect_ranges_hold_pills(draft);
}
