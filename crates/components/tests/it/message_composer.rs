//! Behaviour of the message composer, driven by role and label with keys and clicks as a user
//! would.

use egui::{Key, Modifiers, Role, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    ComposerAction, ComposerMenuEvent, ComposerMenuItem, ComposerMenuSection, ComposerMessage,
    ComposerOption, ComposerSelect, ComposerSuggestion, ComposerToggle, Glyph, MessageComposer,
    MessageToken, Submission, TokenKind,
};

use rusty_theme::Theme;

use super::drawing::{painted_texts, rects, texts};
use super::support::{
    Drive as _, assert_no_focus_frame, assert_shift_tab_leaves_mentions, choose_then_type,
    key_held, key_up, page_of, type_letters, window_of,
};

#[derive(Default)]
struct Host {
    draft: ComposerMessage,
    pending: bool,
    stoppable: bool,
    queues: bool,
    submission: Submission,
    enabled: bool,
    editing: Option<ComposerMessage>,
    rich: bool,
    history: Vec<ComposerMessage>,
    edit_last: bool,
    mode: String,
    toggle: bool,
    width: Option<f32>,
    sent: Vec<String>,
    sent_now: Vec<String>,
    saved: Vec<String>,
    cancels: u32,
    stops: u32,
    edit_lasts: u32,
    menu: Vec<ComposerMenuEvent>,
    attaches: u32,
    refuses_files: bool,
    clipboard: Vec<rusty_components::ChatFile>,
    pasted: Vec<rusty_components::ChatFile>,
    compact: bool,
    tokens: Vec<MessageToken>,
    ran: Vec<String>,
    max_length: Option<usize>,
}

fn host() -> Host {
    Host {
        enabled: true,
        mode: "a".to_owned(),
        ..Host::default()
    }
}

fn harness(host: Host) -> Harness<'static, Host> {
    window_of(vec2(600.0, 500.0), host, |ui, host: &mut Host| {
        ui.add_space(260.0);
        let options = [
            ComposerOption::new("a", "Ask first"),
            ComposerOption::new("b", "Auto edit"),
        ];
        let sections = [ComposerMenuSection::new(
            "s",
            "Add",
            vec![
                ComposerMenuItem::new("hello", "Greeting")
                    .action(ComposerAction::InsertText("Hello".to_owned())),
                ComposerMenuItem::new("files", "Files").action(ComposerAction::AttachFiles),
                ComposerMenuItem::new("note", "Reference NOTE-9").action(
                    ComposerAction::InsertPill(MessageToken::new(
                        TokenKind::Reference,
                        "note-9",
                        "NOTE-9",
                    )),
                ),
                ComposerMenuItem::new("plan", "Plan first").selected(false),
            ],
        )];
        let history = host.history.clone();
        let people = [
            ComposerSuggestion::new("u1", "Ana Lopez"),
            ComposerSuggestion::new("u2", "Ben Okafor"),
        ];
        let commands = [
            ComposerSuggestion::new("c1", "summarize"),
            ComposerSuggestion::new("c2", "settings").runs(true),
        ];
        let (people, commands): (&[ComposerSuggestion], &[ComposerSuggestion]) = if host.rich {
            (&people, &commands)
        } else {
            (&[], &[])
        };
        let mut mode = host.mode.clone();
        let mut toggle = host.toggle;
        let mut composer = MessageComposer::new("composer")
            .value(&mut host.draft)
            .pending(host.pending)
            .stoppable(host.stoppable)
            .allows_pending_submit(host.queues)
            .submit_now(host.queues)
            .submission(host.submission)
            .enabled(host.enabled)
            .history(&history)
            .mentions(people)
            .commands(commands)
            .edit_last(host.edit_last)
            .accepts_files(!host.refuses_files)
            .clipboard_files(|| std::mem::take(&mut host.clipboard))
            .start_controls(|ui, controls| {
                controls.menu(ui, &sections);
                controls.attach(ui);
                controls.emoji(ui);
            })
            .end_controls(|ui, controls| {
                controls.select(ui, ComposerSelect::new("Approval", &options, &mut mode));
                controls.toggle(
                    ui,
                    ComposerToggle::new("Search", &mut toggle)
                        .glyph(rusty_components::Glyph::GlobeAlt),
                );
            });
        if let Some(width) = host.width {
            composer = composer.width(width);
        }
        if let Some(limit) = host.max_length {
            composer = composer.max_length(limit);
        }
        if let Some(text) = host.editing.clone() {
            composer = composer.edit(1, text);
        }
        let out = composer.show(ui);
        host.mode = mode;
        host.toggle = toggle;
        host.tokens
            .extend(out.submitted.iter().flat_map(|m| m.tokens.clone()));
        host.sent.extend(out.submitted.map(|m| m.text));
        host.ran.extend(out.ran);
        host.sent_now.extend(out.submitted_now.map(|m| m.text));
        if let Some(message) = out.saved {
            host.saved.push(message.text);
            host.editing = None;
        }
        if out.cancelled {
            host.cancels += 1;
            host.editing = None;
        }
        host.stops += u32::from(out.stopped);
        host.edit_lasts += u32::from(out.edit_last);
        host.attaches += u32::from(out.attach);
        host.pasted.extend(out.pasted_files);
        host.menu.extend(out.menu);
        host.compact = out.compact;
    })
}

/// A composer that completes people and commands.
fn rich() -> Harness<'static, Host> {
    let mut harness = harness(Host {
        rich: true,
        ..host()
    });
    harness.run_steps(2);
    harness
}

fn type_message(harness: &mut Harness<'_, Host>, text: &str) {
    harness
        .click(Role::MultilineTextInput, "Message")
        .run_steps(2);
    harness
        .type_in(Role::MultilineTextInput, "Message", text)
        .run_steps(2);
}

// RC-MESSAGE-COMPOSER-1.1, 1.2: a text box named "Message"; Enter sends and empties it,
// Shift+Enter breaks the line, and blank text is not sent.
#[test]
fn enter_sends_and_shift_enter_breaks_the_line() {
    let mut harness = harness(host());
    harness.run_steps(2);
    type_message(&mut harness, "Hi");
    harness
        .press_with(Modifiers::SHIFT, Key::Enter)
        .run_steps(2);
    assert_eq!(harness.state().draft.text, "Hi\n");
    harness
        .type_in(Role::MultilineTextInput, "Message", "there")
        .run_steps(2);
    harness.press(Key::Enter).run_steps(3);
    assert_eq!(harness.state().sent, vec!["Hi\nthere".to_owned()]);
    assert_eq!(harness.state().draft.text, "");
    harness.press(Key::Enter).run_steps(3);
    assert_eq!(harness.state().sent.len(), 1);
}

// RC-MESSAGE-COMPOSER-3.9: a refused message stays for another try; the button sends it again.
#[test]
fn a_refused_message_stays() {
    let mut harness = harness(host());
    harness.run_steps(2);
    type_message(&mut harness, "Retry me");
    harness.state_mut().submission = Submission::Pending;
    harness.press(Key::Enter).run_steps(3);
    assert_eq!(harness.state().sent.len(), 1);
    assert_eq!(harness.state().draft.text, "Retry me");
    harness.state_mut().submission = Submission::Failed;
    harness.run_steps(2);
    harness.state_mut().submission = Submission::Idle;
    harness.run_steps(2);
    assert_eq!(harness.state().draft.text, "Retry me");
    harness.click(Role::Button, "Send").run_steps(3);
    assert_eq!(harness.state().sent.len(), 2);
    assert_eq!(harness.state().draft.text, "");
}

// RC-MESSAGE-COMPOSER-1.3, 3.8, 3.10: while a reply runs the button is Stop; Enter queues and
// Ctrl+Enter sends at once.
#[test]
fn stop_queue_and_send_now() {
    let mut state = host();
    state.pending = true;
    state.stoppable = true;
    state.queues = true;
    let mut harness = harness(state);
    harness.run_steps(2);
    harness.click(Role::Button, "Stop").run_steps(2);
    assert_eq!(harness.state().stops, 1);
    type_message(&mut harness, "Later");
    harness.press(Key::Enter).run_steps(3);
    assert_eq!(harness.state().sent, vec!["Later".to_owned()]);
    harness
        .type_in(Role::MultilineTextInput, "Message", "Now")
        .run_steps(2);
    harness
        .press_with(Modifiers::COMMAND, Key::Enter)
        .run_steps(3);
    assert_eq!(harness.state().sent_now, vec!["Now".to_owned()]);
}

// RC-MESSAGE-COMPOSER-1.3: without queueing, a pending composer sends nothing.
#[test]
fn pending_sends_nothing() {
    let mut state = host();
    state.pending = true;
    let mut harness = harness(state);
    harness.run_steps(2);
    type_message(&mut harness, "Wait");
    harness.press(Key::Enter).run_steps(3);
    assert_eq!(harness.state().sent.len(), 0);
    assert_eq!(harness.state().draft.text, "Wait");
}

fn bitmap() -> egui::Event {
    egui::Event::PasteImage(std::sync::Arc::new(egui::ColorImage::filled(
        [2, 1],
        egui::Color32::BLUE,
    )))
}

// RC-MESSAGE-COMPOSER-3.11: bitmaps go only to an enabled, focused, attachable draft.
#[test]
fn bitmap_paste_protects_the_draft_and_edit_sessions() {
    let mut harness = harness(host());
    harness.run_steps(2);
    harness.event(bitmap());
    harness.run_steps(2);
    assert!(harness.state().pasted.is_empty());
    type_message(&mut harness, "Trip notes");
    harness.state_mut().refuses_files = true;
    harness.event(bitmap());
    harness.run_steps(2);
    assert!(harness.state().pasted.is_empty());
    harness.state_mut().refuses_files = false;
    harness
        .state_mut()
        .clipboard
        .push(rusty_components::ChatFile::new("other.pdf"));
    harness.event(bitmap());
    harness.run_steps(2);
    let host = harness.state();
    assert_eq!(host.draft.text, "Trip notes");
    assert_eq!(host.pasted.len(), 1);
    assert_eq!(host.pasted[0].name, "pasted.png");
    assert_eq!(host.pasted[0].dimensions, Some(egui::vec2(2.0, 1.0)));
    assert!(
        host.pasted[0]
            .thumbnail_url
            .as_deref()
            .is_some_and(|url| url.starts_with("pasted-image://")),
        "RC-MESSAGE-COMPOSER-3.12: {:?}",
        host.pasted[0]
    );
    assert_eq!(host.clipboard.len(), 1);
    harness.state_mut().editing = Some("Previous message".into());
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::Button, "Save");
    harness.event(bitmap());
    harness.run_steps(2);
    assert_eq!(harness.state().pasted.len(), 1);
    harness.state_mut().editing = None;
    harness.state_mut().enabled = false;
    harness.event(bitmap());
    harness.run_steps(2);
    assert_eq!(harness.state().pasted.len(), 1);
}

#[test]
fn rc_message_composer_3_11_awaiting_submission_refuses_attachments() {
    let mut harness = harness(host());
    harness.run_steps(2);
    type_message(&mut harness, "Sending");
    harness.state_mut().submission = Submission::Pending;
    harness.press(Key::Enter).run_steps(3);
    harness.event(bitmap());
    harness.run_steps(2);
    assert!(harness.state().pasted.is_empty());
    assert_eq!(harness.state().sent, ["Sending"]);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn rc_message_composer_3_11_file_only_shortcuts_look_for_an_unmatched_release() {
    let mut harness = harness(host());
    harness.run_steps(2);
    type_message(&mut harness, "Notes");
    let v = |pressed, modifiers| egui::Event::Key {
        key: Key::V,
        physical_key: Some(Key::V),
        pressed,
        repeat: false,
        modifiers,
    };
    harness
        .state_mut()
        .clipboard
        .push(rusty_components::ChatFile::new("walk.pdf"));
    harness.event(v(true, Modifiers::NONE));
    harness.event(egui::Event::ModifiersChanged(Modifiers::COMMAND));
    harness.event(v(false, Modifiers::COMMAND));
    harness.run_steps(2);
    assert!(harness.state().pasted.is_empty());
    // A file-only clipboard leaves no paste event between Cmd/Ctrl down and V up.
    for modifiers in [Modifiers::NONE, Modifiers::COMMAND, Modifiers::NONE] {
        harness.event(egui::Event::ModifiersChanged(modifiers));
        harness.run_steps(2);
    }
    harness.event(v(false, Modifiers::NONE));
    harness.run_steps(2);
    assert_eq!(harness.state().pasted.len(), 1);
    assert_eq!(harness.state().pasted[0].name, "walk.pdf");
    assert_eq!(harness.state().draft.text, "Notes");
    harness.event(bitmap());
    harness.run_steps(2);
    harness
        .state_mut()
        .clipboard
        .push(rusty_components::ChatFile::new("late.pdf"));
    harness.event(v(false, Modifiers::COMMAND));
    harness.run_steps(2);
    assert_eq!(harness.state().pasted.len(), 2);
    assert_eq!(harness.state().clipboard.len(), 1);
}

// RC-MESSAGE-COMPOSER-3.3: an edit shows its text with Save and Cancel; Enter saves and Escape
// cancels, leaving the draft alone.
#[test]
fn edits_a_message() {
    let mut state = host();
    state.draft = "draft".into();
    state.editing = Some("old words".into());
    let mut harness = harness(state);
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::Button, "Save");
    harness.get_by_role_and_label(Role::Button, "Cancel");
    harness
        .click(Role::MultilineTextInput, "Message")
        .run_steps(2);
    harness
        .type_in(Role::MultilineTextInput, "Message", "!")
        .run_steps(2);
    harness.press(Key::Enter).run_steps(3);
    assert_eq!(harness.state().saved, vec!["old words!".to_owned()]);
    assert_eq!(harness.state().draft.text, "draft");
    harness.state_mut().submission = Submission::Idle;
    harness.state_mut().editing = Some("again".into());
    harness.run_steps(2);
    harness
        .click(Role::MultilineTextInput, "Message")
        .run_steps(2);
    harness.press(Key::Escape).run_steps(3);
    assert_eq!(harness.state().cancels, 1);
}

// RC-MESSAGE-COMPOSER-3.4, 3.5: Up in the empty composer recalls earlier messages, newest
// first, and Down walks forward; with edit-last, Up asks to edit the last message instead.
#[test]
fn recalls_and_edits_the_last_message() {
    let mut state = host();
    state.history = vec!["first".into(), "second".into()];
    let mut harness = harness(state);
    harness.run_steps(2);
    harness
        .click(Role::MultilineTextInput, "Message")
        .run_steps(2);
    harness.press(Key::ArrowUp).run_steps(2);
    assert_eq!(harness.state().draft.text, "second");
    harness.press(Key::ArrowUp).run_steps(2);
    assert_eq!(harness.state().draft.text, "first");
    harness.press(Key::ArrowDown).run_steps(2);
    harness.press(Key::ArrowDown).run_steps(2);
    assert_eq!(harness.state().draft.text, "");

    let mut state = host();
    state.edit_last = true;
    let mut harness = self::harness(state);
    harness.run_steps(2);
    harness
        .click(Role::MultilineTextInput, "Message")
        .run_steps(2);
    harness.press(Key::ArrowUp).run_steps(2);
    assert_eq!(harness.state().edit_lasts, 1);
}

// RC-MESSAGE-COMPOSER-1.4: disabled, the controls and the send button are disabled.
#[test]
fn disabled() {
    let mut state = host();
    state.enabled = false;
    state.draft = "text".into();
    let harness = harness(state);
    for name in ["Send", "Add and more", "Attach files", "Insert emoji"] {
        assert!(harness.is_disabled(Role::Button, name), "{name}");
    }
}

// RC-MESSAGE-COMPOSER-3.2, 3.7, 5.3, 5.4, 7, 8: the "+" menu inserts text, asks for files and
// flips a toggle; the attach button asks for files; the emoji button inserts an emoji; the select
// and the toggle change their values.
#[test]
fn controls_act_on_the_composer() {
    let mut harness = harness(host());
    harness.run_steps(2);
    harness.click(Role::Button, "Add and more").run_steps(2);
    harness.get_by_label_contains("Greeting").click();
    harness.run_steps(3);
    assert_eq!(harness.state().draft.text, "Hello");
    harness.click(Role::Button, "Add and more").run_steps(2);
    harness.get_by_label_contains("Plan first").click();
    harness.run_steps(2);
    assert_eq!(
        harness.state().menu,
        vec![
            ComposerMenuEvent::Chosen("hello".to_owned()),
            ComposerMenuEvent::Toggled("plan".to_owned(), true)
        ]
    );
    harness.press(Key::Escape).run_steps(2);
    harness.click(Role::Button, "Attach files").run_steps(2);
    assert_eq!(harness.state().attaches, 1);
    harness
        .click(Role::Button, "Approval: Ask first")
        .run_steps(2);
    harness.get_by_label_contains("Auto edit").click();
    harness.run_steps(2);
    assert_eq!(harness.state().mode, "b");
    harness.click(Role::Button, "Search").run_steps(2);
    assert!(harness.state().toggle);
}

// RC-MESSAGE-COMPOSER-5.3: a menu item's pill goes in and the text box keeps focus as the menu
// closes, so typing follows the pill.
#[test]
fn a_menu_pill_keeps_focus() {
    let mut harness = rich();
    harness.click(Role::Button, "Add and more").run_steps(2);
    harness.get_by_label_contains("Reference NOTE-9").click();
    harness.run_steps(4);
    harness.event(egui::Event::Text("first".to_owned()));
    harness.run_steps(2);
    assert_eq!(harness.state().draft.text, "NOTE-9 first");
    assert_eq!(harness.state().draft.tokens.len(), 1);
}

// RC-MESSAGE-COMPOSER-1.1, 5.3: under `max_length` a menu's pill goes in only whole with its
// space, and is left out when it does not fit; a chosen suggestion likewise leaves the query.
#[test]
fn a_pill_that_does_not_fit_is_left_out() {
    for (limit, text, pills) in [(7, "NOTE-9 ", 1), (6, "", 0)] {
        let mut harness = harness(Host {
            rich: true,
            max_length: Some(limit),
            ..host()
        });
        harness.run_steps(2);
        harness.click(Role::Button, "Add and more").run_steps(2);
        harness.get_by_label_contains("Reference NOTE-9").click();
        harness.run_steps(4);
        assert_eq!(harness.state().draft.text, text, "{limit}");
        assert_eq!(harness.state().draft.tokens.len(), pills, "{limit}");
    }
    let mut harness = harness(Host {
        rich: true,
        max_length: Some(12),
        ..host()
    });
    harness.run_steps(2);
    type_message(&mut harness, "Ask @be");
    harness.run_steps(2);
    harness.press(Key::Enter).run_steps(3);
    assert_eq!(harness.state().draft.text, "Ask @be");
    assert_eq!(harness.state().draft.tokens.len(), 0);
}

// RC-MESSAGE-COMPOSER-3.7: the emoji button opens the emoji picker; the chosen emoji goes in at the
// caret and focus returns to the input.
#[test]
fn emoji_button_opens_the_picker() {
    let mut harness = harness(host());
    harness.run_steps(2);
    harness.click(Role::Button, "Insert emoji").run_steps(2);
    harness.get_by_role_and_label(Role::Dialog, "Emoji picker");
    harness.click(Role::Row, "grinning face").run_steps(4);
    assert_eq!(harness.state().draft.text, "\u{1F600}");
    assert!(!harness.shows(Role::Dialog, "Emoji picker"));
    assert!(
        harness
            .query_by(|node| node.is_focused() && node.role() == Role::MultilineTextInput)
            .is_some(),
        "focus is back in the input"
    );
}

// RC-MESSAGE-COMPOSER-6.4: a row too narrow for its controls turns compact, and back once wide.
#[test]
fn compact_row() {
    let mut state = host();
    state.width = Some(240.0);
    let mut harness = harness(state);
    harness.run_steps(4);
    assert!(harness.state().compact);
    harness.state_mut().width = Some(580.0);
    harness.run_steps(4);
    assert!(!harness.state().compact);
}

// RC-MESSAGE-COMPOSER-4.3, 4.4, 4.8: `@` completes a person into a pill sent as a token;
// Backspace after it removes it whole; `/` completes a command.
#[test]
fn mention_and_command_pills() {
    let mut harness = rich();
    type_message(&mut harness, "Ask @be");
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::ListBox, "Suggestions");
    harness.press(Key::Enter).run_steps(3);
    assert_eq!(harness.state().draft.text, "Ask @Ben Okafor ");
    assert_eq!(harness.state().draft.tokens.len(), 1);
    harness.press(Key::Backspace).run_steps(2);
    harness.press(Key::Backspace).run_steps(3);
    assert_eq!(harness.state().draft.text, "Ask ");
    assert_eq!(harness.state().draft.tokens.len(), 0);
    harness.get_by_label_contains("Ben Okafor removed");
    harness
        .type_in(Role::MultilineTextInput, "Message", "/su")
        .run_steps(2);
    harness.press(Key::Tab).run_steps(3);
    harness.press(Key::Enter).run_steps(3);
    assert_eq!(harness.state().sent, vec!["Ask /summarize ".to_owned()]);
    assert_eq!(harness.state().tokens[0].kind, TokenKind::Command);
    assert_eq!(harness.state().tokens[0].id, "c1");
}

// RC-MESSAGE-COMPOSER-4.4: Enter on a suggestion and what is typed before the next frame land
// in order: the pill, then the text.
#[test]
fn typing_after_a_choice_follows_the_pill() {
    for one_frame in [false, true] {
        let mut harness = rich();
        type_message(&mut harness, "Ask @be");
        harness.run_steps(2);
        choose_then_type(&mut harness, "now", one_frame);
        harness.run_steps(3);
        assert_eq!(harness.state().draft.text, "Ask @Ben Okafor now");
        assert_eq!(harness.state().draft.tokens.len(), 1);
    }
}

// RC-MESSAGE-COMPOSER-4.6: Ctrl+B wraps the selection in `**`, keeping it selected.
#[test]
fn markdown_keys_wrap_the_selection() {
    let mut harness = rich();
    type_message(&mut harness, "bold");
    harness.press_with(Modifiers::COMMAND, Key::A).run_steps(2);
    harness.press_with(Modifiers::COMMAND, Key::B).run_steps(3);
    assert_eq!(harness.state().draft.text, "**bold**");
}

// RC-MESSAGE-COMPOSER-4.4: a command that runs is reported and leaves nothing in the draft.
#[test]
fn a_running_command_inserts_nothing() {
    let mut harness = rich();
    type_message(&mut harness, "Hi /sett");
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::ListBox, "Suggestions");
    harness.press(Key::Enter).run_steps(3);
    assert_eq!(harness.state().ran, ["c2"]);
    assert_eq!(harness.state().draft.text, "Hi ");
    assert_eq!(harness.state().draft.tokens, Vec::new());
    assert!(harness.has_focus(Role::MultilineTextInput, "Message"));
}

// RC-LAYOUT-4.1
#[test]
fn stands_in_its_place_from_the_first_frame() {
    super::first_frame::assert_stands_from_its_first_frame("MessageComposer", &mut harness(host()));
}

/// A composer whose draft is `text` with a mention of `name` at `range`, the caret at its start.
fn mentioned(text: &str, name: &str, range: std::ops::Range<usize>) -> Harness<'static, Host> {
    let mut token = MessageToken::new(TokenKind::Mention, "1", name);
    token.range = range;
    let mut harness = harness(Host {
        draft: ComposerMessage {
            text: text.to_owned(),
            tokens: vec![token],
        },
        rich: true,
        ..host()
    });
    harness.run();
    harness.focus(Role::MultilineTextInput, "Message").run();
    harness.press_with(Modifiers::COMMAND, Key::Home).run();
    harness
}

// RC-MESSAGE-COMPOSER-4.3: text typed before a pill moves it, whatever letters its name holds.
#[test]
fn typing_before_an_accented_pill_moves_it() {
    let mut harness = mentioned("@José hi", "José", 0..6);
    harness.event(egui::Event::Text("x".to_owned()));
    harness.run();
    let draft = &harness.state().draft;
    assert_eq!(draft.text, "x@José hi");
    assert_eq!(draft.tokens[0].range, 1..7);
}

// RC-MESSAGE-COMPOSER-4.3: typing a pill's own first character right before it keeps the pill.
#[test]
fn typing_a_pills_first_character_before_it_keeps_it() {
    let mut harness = mentioned("@Ana hi", "Ana", 0..4);
    harness.event(egui::Event::Text("@".to_owned()));
    harness.run();
    let draft = &harness.state().draft;
    assert_eq!(draft.text, "@@Ana hi");
    assert_eq!(draft.tokens.len(), 1);
    assert_eq!(draft.tokens[0].range, 1..5);
}

// RC-MESSAGE-COMPOSER-4.3: text in a script of several bytes a letter may replace a whole draft
// that holds a pill.
#[test]
fn a_paste_over_a_draft_with_a_pill_replaces_it() {
    let mut harness = mentioned("Hi @Ana", "Ana", 3..7);
    harness.press_with(Modifiers::COMMAND, Key::A).run();
    harness.event(egui::Event::Paste("Καλημέρα".to_owned()));
    harness.run();
    let draft = &harness.state().draft;
    assert_eq!(draft.text, "Καλημέρα");
    assert_eq!(draft.tokens.len(), 0);
}

// RC-MESSAGE-COMPOSER-4.8: a composition cut short by focus leaving holds no key back afterwards.
#[test]
fn a_composition_ends_when_focus_leaves() {
    let mut harness = harness(host());
    harness.run_steps(2);
    type_message(&mut harness, "x");
    for text in ["k", ""] {
        harness.event(egui::Event::Ime(egui::ImeEvent::Preedit {
            text: text.into(),
            active_range_chars: None,
        }));
        harness.run_steps(2);
        // The closing event comes while the text box is not focused.
        harness.focus(Role::Button, "Search").run_steps(2);
    }
    harness
        .focus(Role::MultilineTextInput, "Message")
        .run_steps(2);
    harness.press(Key::Enter).run_steps(2);
    assert_eq!(harness.state().sent.len(), 1);
}

// RC-MESSAGE-COMPOSER-4.3: undo brings a deleted pill back as the pill it was, whether it went
// with a selection or on its own, and the message is sent with it.
#[test]
fn undo_restores_a_deleted_pill() {
    for select_all in [true, false] {
        let mut harness = rich();
        type_message(&mut harness, "hi @an");
        harness.run_steps(2);
        harness.press(Key::Enter).run_steps(8);
        assert_eq!(harness.state().draft.text, "hi @Ana Lopez ");
        if select_all {
            harness.press_with(Modifiers::COMMAND, Key::A).run_steps(2);
            harness.key_press(Key::Backspace);
        } else {
            harness.press(Key::Backspace).run_steps(8);
            harness.key_press(Key::Backspace);
        }
        harness.run_steps(8);
        assert!(!harness.state().draft.text.contains("Ana"));
        assert_eq!(harness.state().draft.tokens.len(), 0);
        harness.press_with(Modifiers::COMMAND, Key::Z).run_steps(3);
        assert!(
            harness.state().draft.text.starts_with("hi @Ana Lopez"),
            "{:?}",
            harness.state().draft
        );
        assert_eq!(harness.state().draft.tokens.len(), 1);
        harness.press(Key::Enter).run_steps(3);
        assert_eq!(harness.state().tokens.len(), 1);
        assert_eq!(harness.state().tokens[0].id, "u1");
    }
}

/// A composer whose end controls are a select over `options` and a toggle, its value and the
/// toggle held by the state.
fn controlled(
    options: Vec<ComposerOption>,
    mode: &str,
    enabled: bool,
) -> Harness<'static, (String, bool)> {
    window_of(
        vec2(600.0, 500.0),
        (mode.to_owned(), false),
        move |ui, (mode, on): &mut (String, bool)| {
            ui.add_space(260.0);
            let mut draft = ComposerMessage::default();
            let _ = MessageComposer::new("controlled")
                .value(&mut draft)
                .enabled(enabled)
                .end_controls(|ui, controls| {
                    controls.select(ui, ComposerSelect::new("Approval", &options, mode));
                    controls.toggle(ui, ComposerToggle::new("Search", on));
                })
                .show(ui);
        },
    )
}

fn approval_options() -> Vec<ComposerOption> {
    vec![
        ComposerOption::new("ask", "Ask first").disabled(true, Some("Not for this chat")),
        ComposerOption::new("auto", "Auto edit"),
        ComposerOption::new("plan", "Plan only").disabled(false, Some("Not for this chat")),
    ]
}

// RC-MESSAGE-COMPOSER-7.1, RC-MESSAGE-COMPOSER-7.2, RC-MESSAGE-COMPOSER-7.3: the select is named by
// its label and current option, which is the option its value names, else the first enabled; its
// menu shows a disabled option's reason and refuses it; choosing closes the menu.
#[test]
fn the_select_names_its_option_and_refuses_a_disabled_one() {
    let mut harness = controlled(approval_options(), "gone", true);
    harness.run_steps(2);
    harness
        .click(Role::Button, "Approval: Auto edit")
        .run_steps(2);
    let refused = harness.get_by_label_contains("Ask first");
    assert_eq!(
        refused.accesskit_node().description().as_deref(),
        Some("Not for this chat")
    );
    assert!(refused.accesskit_node().is_disabled());
    refused.click();
    harness.run_steps(2);
    assert_eq!(harness.state().0, "gone");
    harness.get_by_label_contains("Plan only").click();
    harness.run_steps(2);
    assert_eq!(harness.state().0, "plan");
    assert!(
        harness.query_by_label_contains("Ask first").is_none(),
        "the menu closed"
    );
    harness.get_by_role_and_label(Role::Button, "Approval: Plan only");
    let empty = controlled(Vec::new(), "", true);
    assert!(empty.query_by_label_contains("Approval").is_none());
}

// RC-MESSAGE-COMPOSER-8.1: the toggle is a toggle button, pressed while on, flipping on press,
// and disabled with the composer, as is the select.
#[test]
fn the_toggle_flips_and_follows_the_composer() {
    let mut harness = controlled(approval_options(), "auto", true);
    harness.run_steps(2);
    let toggled = |harness: &Harness<'_, (String, bool)>| harness.toggled(Role::Button, "Search");
    assert_eq!(toggled(&harness), Some(egui::accesskit::Toggled::False));
    harness.click(Role::Button, "Search").run_steps(2);
    assert!(harness.state().1);
    assert_eq!(toggled(&harness), Some(egui::accesskit::Toggled::True));
    let mut off = controlled(approval_options(), "auto", false);
    off.run_steps(2);
    for name in ["Search", "Approval: Auto edit"] {
        let button = off.get_by_role_and_label(Role::Button, name);
        assert!(button.accesskit_node().is_disabled(), "{name}");
        button.click();
        off.run_steps(2);
    }
    assert!(!off.state().1);
}

/// What a host's own control read from the composer's controls.
#[derive(Default)]
struct Read {
    enabled: bool,
    width: Option<f32>,
    compact: Option<bool>,
    controls_enabled: Option<bool>,
}

fn menu_sections() -> Vec<ComposerMenuSection> {
    let many = (1..=12)
        .map(|index| ComposerMenuItem::new(format!("t{index}"), format!("Tool {index}")))
        .collect();
    vec![
        ComposerMenuSection::new(
            "add",
            "Add",
            vec![
                ComposerMenuItem::new("photo", "Photo")
                    .glyph(rusty_components::Glyph::Photo)
                    .description("From the library")
                    .disabled(false, Some("No library found"))
                    .shortcut("Ctrl+P"),
                ComposerMenuItem::new("scan", "Scan")
                    .description("With the camera")
                    .disabled(true, Some("No camera found")),
                ComposerMenuItem::new("more", "More sources").items(vec![
                    ComposerMenuItem::new("drive", "Shared drive"),
                    ComposerMenuItem::new("link", "From a link"),
                ]),
            ],
        ),
        ComposerMenuSection::new("tools", "Tools", many),
    ]
}

fn menu_harness(read: Read) -> Harness<'static, Read> {
    let mut harness = window_of(vec2(600.0, 700.0), read, |ui, read: &mut Read| {
        ui.add_space(500.0);
        let sections = menu_sections();
        let mut draft = ComposerMessage::default();
        let mut seen = (None, None);
        let mut composer = MessageComposer::new("menu-composer")
            .value(&mut draft)
            .enabled(read.enabled)
            .start_controls(|ui, controls| {
                seen = (Some(controls.compact()), Some(controls.enabled()));
                controls.menu(ui, &sections);
                // A host's own control, too wide for a narrow row.
                ui.add(rusty_components::Button::new(
                    "A host control with a long label",
                ));
            });
        if let Some(width) = read.width {
            composer = composer.width(width);
        }
        let _ = composer.show(ui);
        (read.compact, read.controls_enabled) = seen;
    });
    harness.run_steps(4);
    harness
}

/// Whether `text` is painted in the last pass, nested shapes included.
fn painted(harness: &Harness<'_, Read>, text: &str) -> bool {
    texts(&harness.output().shapes).any(|shape| shape.galley.text().contains(text))
}

fn open_menu(harness: &mut Harness<'_, Read>) {
    harness.click(Role::Button, "Add and more").run_steps(3);
}

// RC-MESSAGE-COMPOSER-5.1: the "+" button named "Add and more" opens a menu above the composer,
// at its start, each section under its title, scrolling past 320 points.
#[test]
fn the_plus_menu_opens_above_in_sections() {
    let mut harness = menu_harness(Read {
        enabled: true,
        ..Read::default()
    });
    let input = harness.rect_of(Role::MultilineTextInput, "Message");
    open_menu(&mut harness);
    for title in ["Add", "Tools"] {
        assert!(harness.shows_label(title), "no {title} heading");
    }
    let photo = harness.get_by_label_contains("Photo").rect();
    assert!(
        photo.bottom() < input.top(),
        "the menu is not above: {photo:?}"
    );
    let button = harness.rect_of(Role::Button, "Add and more");
    assert!(
        photo.left() < button.right(),
        "the menu does not start at the composer's start: {photo:?}"
    );
    // Twelve tools and three items do not fit 320 points: the last tool waits below the scroll.
    let last = harness.query_by_label_contains("Tool 12");
    let shown = last.is_some_and(|node| {
        node.accesskit_node()
            .bounding_box()
            .is_some_and(|rect| rect.y0 < f64::from(input.top()))
    });
    assert!(!shown, "the menu grew past 320 points instead of scrolling");
}

// RC-MESSAGE-COMPOSER-5.2: an item shows its label, description and shortcut; a disabled item
// stays listed with its reason in place of its description; an item with items opens a submenu.
#[test]
fn plus_menu_items_and_submenus() {
    let mut harness = menu_harness(Read {
        enabled: true,
        ..Read::default()
    });
    open_menu(&mut harness);
    for text in ["From the library", "Ctrl+P", "No camera found"] {
        assert!(painted(&harness, text), "{text} is not shown");
    }
    assert!(!painted(&harness, "With the camera"));
    let scan = harness.get_by_label_contains("Scan");
    assert!(scan.accesskit_node().is_disabled());
    harness.get_by_label_contains("Scan").click();
    harness.run_steps(2);
    assert!(
        harness.query_by_label_contains("Photo").is_some(),
        "a disabled item closed the menu"
    );
    harness.get_by_label_contains("More sources").hover();
    harness.run_steps(3);
    harness.get_by_label_contains("More sources").click();
    harness.run_steps(3);
    assert!(painted(&harness, "Shared drive"));
}

// RC-MESSAGE-COMPOSER-6.5: a host's own control reads whether the row is compact and whether the
// composer is enabled.
#[test]
fn host_controls_read_compact_and_enabled() {
    let wide = menu_harness(Read {
        enabled: true,
        ..Read::default()
    });
    assert_eq!(wide.state().compact, Some(false));
    assert_eq!(wide.state().controls_enabled, Some(true));
    let narrow = menu_harness(Read {
        enabled: false,
        width: Some(240.0),
        ..Read::default()
    });
    assert_eq!(narrow.state().compact, Some(true));
    assert_eq!(narrow.state().controls_enabled, Some(false));
}

/// Holds Enter for `repeats` more key events, a frame each, after a first press.
fn hold_enter(harness: &mut Harness<'_, Host>, modifiers: Modifiers, repeats: usize) {
    for step in 0..=repeats {
        harness.event(key_held(Key::Enter, modifiers, step));
        harness.run_steps(2);
    }
}

// RC-MESSAGE-COMPOSER-1.2: the Enter that picked a completion, held a moment too long, does not
// send the message, and a held chord sends once.
#[test]
fn a_held_enter_never_sends_after_a_completion() {
    let mut harness = rich();
    type_message(&mut harness, "Hi @An");
    harness.run_steps(2);
    hold_enter(&mut harness, Modifiers::NONE, 4);
    assert_eq!(harness.state().draft.text, "Hi @Ana Lopez ");
    assert_eq!(harness.state().sent, Vec::<String>::new());
    harness.event(key_up(Key::Enter, Modifiers::NONE));
    hold_enter(&mut harness, Modifiers::NONE, 0);
    assert_eq!(harness.state().sent, ["Hi @Ana Lopez "]);
}

// RC-MESSAGE-COMPOSER-1.2, 3.10: a held chord queues or sends now once, and its repeats never
// send what is typed meanwhile; a held Shift+Enter keeps breaking lines.
#[test]
fn a_held_chord_sends_once() {
    for modifiers in [Modifiers::NONE, Modifiers::COMMAND] {
        let mut state = host();
        state.pending = true;
        state.queues = true;
        let mut harness = harness(state);
        harness.run_steps(2);
        type_message(&mut harness, "one");
        hold_enter(&mut harness, modifiers, 1);
        harness
            .type_in(Role::MultilineTextInput, "Message", "two")
            .run_steps(2);
        harness.event(key_held(Key::Enter, modifiers, 1));
        harness.run_steps(2);
        let host = harness.state();
        assert_eq!(host.sent.len() + host.sent_now.len(), 1, "{modifiers:?}");
        assert_eq!(host.draft.text, "two", "{modifiers:?}");
    }
    let mut harness = harness(host());
    harness.run_steps(2);
    type_message(&mut harness, "a");
    hold_enter(&mut harness, Modifiers::SHIFT, 2);
    assert_eq!(harness.state().draft.text, "a\n\n\n");
}

// RC-MESSAGE-COMPOSER-3.5: when the earlier messages get fewer while one is recalled, Down ends
// the recall with an empty composer and Up starts again at the newest.
#[test]
fn recall_survives_a_shorter_history() {
    let mut state = host();
    state.history = ["one", "two", "three", "four", "five", "six"]
        .into_iter()
        .map(ComposerMessage::from)
        .collect();
    let mut harness = harness(state);
    harness.run_steps(2);
    type_message(&mut harness, "");
    for _ in 0..6 {
        harness.press(Key::ArrowUp).run_steps(2);
    }
    assert_eq!(harness.state().draft.text, "one");
    harness.state_mut().history = ["alpha", "beta", "gamma"]
        .into_iter()
        .map(ComposerMessage::from)
        .collect();
    harness.run_steps(2);
    harness.press(Key::ArrowDown).run_steps(2);
    assert_eq!(harness.state().draft.text, "");
    harness.press(Key::ArrowUp).run_steps(2);
    assert_eq!(harness.state().draft.text, "gamma");
}

/// What a composed composer reported.
#[derive(Default)]
struct Composed {
    draft: ComposerMessage,
    pressed: Vec<String>,
}

type Compose = for<'a> fn(MessageComposer<'a>) -> MessageComposer<'a>;

/// A composer near the bottom of the window, set up by `setup`.
fn composed(setup: Compose) -> Harness<'static, Composed> {
    let mut harness = window_of(
        vec2(600.0, 600.0),
        Composed::default(),
        move |ui, composed| {
            ui.add_space(400.0);
            let _ = setup(MessageComposer::new("composed").value(&mut composed.draft)).show(ui);
            // The host's own buttons say when they are pressed by their painted label.
            let pressed: Vec<String> = ui.data(|data| {
                data.get_temp::<Vec<String>>(egui::Id::unique("composed-pressed"))
                    .unwrap_or_default()
            });
            composed.pressed = pressed;
        },
    );
    harness.run_steps(3);
    harness
}

fn host_button(ui: &mut egui::Ui, label: &str) {
    if ui.add(rusty_components::Button::new(label)).clicked() {
        let label = label.to_owned();
        ui.data_mut(|data| {
            data.get_temp_mut_or_default::<Vec<String>>(egui::Id::unique("composed-pressed"))
                .push(label);
        });
    }
}

// RC-MESSAGE-COMPOSER-1.5, 6.2: attachments draw above the text box; under it the start controls
// sit at the start, the end controls at the end, then the send button; the closures place the
// built-in controls and the host's own in any order.
#[test]
fn rc_message_composer_1_5_6_2_attachments_and_controls() {
    let mut harness = composed(|composer| {
        composer
            .attachments(|ui| {
                ui.label("report.pdf attached");
            })
            .start_controls(|ui, controls| {
                host_button(ui, "Host first");
                controls.emoji(ui);
            })
            .end_controls(|ui, controls| {
                controls.emoji(ui);
                host_button(ui, "Host last");
            })
    });
    let input = harness.rect_of(Role::MultilineTextInput, "Message");
    let attached = harness.rect_of_label("report.pdf attached");
    assert!(
        attached.bottom() <= input.top() + 0.5,
        "attachments above the text box"
    );
    let first = harness.rect_of(Role::Button, "Host first");
    let last = harness.rect_of(Role::Button, "Host last");
    let send = harness.rect_of(Role::Button, "Send");
    assert!(
        first.top() >= input.bottom() - 0.5,
        "the controls under the text box"
    );
    let emoji: Vec<egui::Rect> = harness
        .query_all_by_role_and_label(Role::Button, "Insert emoji")
        .map(|node| node.rect())
        .collect();
    assert_eq!(
        emoji.len(),
        2,
        "the built-in emoji button where each closure put it"
    );
    assert!(
        emoji.iter().any(|rect| rect.left() > first.right()),
        "after the host's first"
    );
    assert!(
        emoji.iter().any(|rect| rect.right() < last.left()),
        "before the host's last"
    );
    assert!(
        first.left() < input.center().x && last.left() > input.center().x,
        "start and end"
    );
    assert!(send.left() >= last.right(), "the send button ends the row");
    harness.click(Role::Button, "Host last").run_steps(2);
    assert_eq!(harness.state().pressed, ["Host last"]);
}

// RC-MESSAGE-COMPOSER-3.1: the banner draws first, tinted with the accent, in small muted type.
#[test]
fn rc_message_composer_3_1_the_banner() {
    let harness = composed(|composer| {
        composer.banner(|ui| {
            ui.label("Replying to Ana");
        })
    });
    let theme = Theme::of_ctx(&harness.ctx);
    let banner = crate::drawing::painted_text(&harness, "Replying to Ana");
    let input = harness.rect_of(Role::MultilineTextInput, "Message");
    assert!(
        banner.rect.bottom() <= input.top(),
        "first, above the text box"
    );
    assert_eq!(banner.color, theme.muted());
    assert!((banner.format.font_id.size - theme.tokens.font_size_sm).abs() < 0.01);
    let tint = Theme::mix(theme.surface(), theme.accent(), theme.tokens.tint_subtle);
    let tinted =
        rects(&harness.output().shapes).find_map(|rect| (rect.fill == tint).then_some(rect.rect));
    let tinted = tinted.expect("the banner is tinted with the accent on the surface");
    assert!(tinted.contains_rect(banner.rect));
    assert!(
        (tinted.height() - banner.rect.height() - 8.0).abs() < 0.5,
        "one line and 4 px above and below: {tinted:?}"
    );
}

fn composer_sections() -> Vec<ComposerMenuSection> {
    vec![ComposerMenuSection::new(
        "own",
        "Composer tools",
        vec![ComposerMenuItem::new("sum", "Summarize")],
    )]
}

// RC-MESSAGE-COMPOSER-5.6: the composer's own sections join every "+" menu; with no "+" placed it
// adds its own first in the start group.
#[test]
fn rc_message_composer_5_6_the_composers_own_sections() {
    let mut own = composed(|composer| {
        composer
            .accepts_files(true)
            .menu_sections(composer_sections())
            .start_controls(|ui, controls| {
                controls.attach(ui);
            })
    });
    let plus = own.rect_of(Role::Button, "Add and more");
    let attach = own.rect_of(Role::Button, "Attach files");
    assert!(
        plus.right() <= attach.left() + 0.5,
        "the composer's \"+\" comes first"
    );
    own.click(Role::Button, "Add and more").run_steps(3);
    assert!(own.shows_label("Composer tools"));
    assert!(own.query_by_label_contains("Summarize").is_some());

    let mut placed = composed(|composer| {
        composer
            .menu_sections(composer_sections())
            .start_controls(|ui, controls| {
                controls.menu(
                    ui,
                    &[ComposerMenuSection::new(
                        "host",
                        "Host tools",
                        vec![ComposerMenuItem::new("draw", "Sketch")],
                    )],
                );
            })
    });
    assert_eq!(
        placed
            .query_all_by_role_and_label(Role::Button, "Add and more")
            .count(),
        1,
        "no second \"+\""
    );
    placed.click(Role::Button, "Add and more").run_steps(3);
    let host = placed.rect_of_label("Host tools");
    let own = placed.rect_of_label("Composer tools");
    assert!(
        host.top() < own.top(),
        "the closure's sections, then the composer's"
    );
}

// RC-MESSAGE-COMPOSER-6.3: the row ends with the send button, Cancel before it while editing,
// unless a closure places it.
#[test]
fn rc_message_composer_6_3_the_send_button() {
    let editing = composed(|composer| composer.edit(1, "Draft text"));
    let cancel = editing.rect_of(Role::Button, "Cancel");
    let save = editing.rect_of(Role::Button, "Save");
    assert!(cancel.right() <= save.left() + 0.5, "Cancel before it");
    let input = editing.rect_of(Role::MultilineTextInput, "Message");
    assert!(save.right() > input.center().x, "at the row's end");

    let placed = composed(|composer| {
        composer.start_controls(|ui, controls| {
            controls.send(ui);
            host_button(ui, "After send");
        })
    });
    let sends: Vec<egui::Rect> = placed
        .query_all_by_role_and_label(Role::Button, "Send")
        .map(|node| node.rect())
        .collect();
    assert_eq!(sends.len(), 1, "drawn once, where placed");
    let after = placed.rect_of(Role::Button, "After send");
    assert!(
        sends.iter().all(|send| send.right() <= after.left() + 0.5),
        "{sends:?} {after:?}"
    );
}

/// A composer whose end group holds a select: its caption long or short, at a fixed width.
struct Caption {
    long: bool,
    value: String,
    /// Whether the row was compact, pass by pass.
    passes: Vec<bool>,
}

fn caption_harness() -> Harness<'static, Caption> {
    window_of(
        vec2(380.0, 300.0),
        Caption {
            long: true,
            value: "m".to_owned(),
            passes: Vec::new(),
        },
        |ui, state| {
            let label = if state.long {
                "Detailed reasoning with every source checked twice"
            } else {
                "Quick"
            };
            let options = [ComposerOption::new("m", label).glyph(Glyph::Sparkles)];
            let value = &mut state.value;
            let out = MessageComposer::new("composer")
                .label("Message")
                .end_controls(|ui, controls| {
                    let _ = controls.select(ui, ComposerSelect::new("Model", &options, value));
                })
                .show(ui);
            state.passes.push(out.compact);
        },
    )
}

/// Runs a few passes, then answers whether the row stayed in one mode over the last six.
fn settled(harness: &mut Harness<'_, Caption>) -> Option<bool> {
    harness.run_steps(4);
    harness.state_mut().passes.clear();
    harness.run_steps(6);
    let passes = &harness.state().passes;
    let first = passes.first().copied()?;
    passes
        .iter()
        .all(|&compact| compact == first)
        .then_some(first)
}

// RC-MESSAGE-COMPOSER-6.4: at a fixed width the row follows its controls: a long caption makes
// it compact, a short one brings it back, and it stays in either mode over the next passes.
#[test]
fn compact_row_follows_the_controls() {
    let mut harness = caption_harness();
    assert_eq!(
        settled(&mut harness),
        Some(true),
        "a long caption overflows"
    );
    harness.state_mut().long = false;
    assert_eq!(settled(&mut harness), Some(false), "a short caption fits");
    harness.state_mut().long = true;
    assert_eq!(settled(&mut harness), Some(true), "the long caption again");
}

// RC-MESSAGE-COMPOSER-1.1: the text stands 6 px from the sides of its box and 4 px from the top.
#[test]
fn the_text_box_keeps_its_padding() {
    let mut harness = harness(Host {
        draft: "Hello".into(),
        ..host()
    });
    harness.run();
    let field = harness
        .get_by_role_and_label(Role::MultilineTextInput, "Message")
        .rect();
    let text = crate::drawing::painted_text(&harness, "Hello").rect;
    assert_eq!((text.min - field.min).round(), vec2(6.0, 4.0));
}

// RC-MESSAGE-COMPOSER-3.12: another run of the application never gives a pasted picture the
// address of one pasted in this run, which a saved message may still name.
#[test]
fn a_pasted_picture_has_an_address_of_its_run() {
    let pasted = || {
        let mut harness = harness(host());
        harness.run();
        harness
            .get_by_role_and_label(Role::MultilineTextInput, "Message")
            .focus();
        harness.run();
        harness.event(bitmap());
        harness.run_steps(2);
        let file = harness.state().pasted.first();
        file.and_then(|file| file.thumbnail_url.clone())
    };
    let first = pasted();
    assert!(first.is_some());
    assert_ne!(pasted(), first);
}

// RC-MESSAGE-COMPOSER-1.8: a message is typed in the size it is read in, and Send is a medium
// button among the small ones of its row.
#[test]
fn a_message_is_typed_in_the_size_it_is_read_in() {
    use rusty_components::Size;
    let mut text = ComposerMessage::from("Oak");
    let mut harness = Harness::new_ui(move |ui| {
        let _ = MessageComposer::new("sizes")
            .value(&mut text)
            .accepts_files(true)
            .start_controls(|ui, controls| {
                controls.attach(ui);
            })
            .show(ui);
    });
    harness.run();
    let tokens = Theme::of_ctx(&harness.ctx).tokens;
    let typed = crate::drawing::painted_text(&harness, "Oak");
    assert_eq!(typed.format.font_id.size, tokens.font_size);
    let send = harness.rect_of(Role::Button, "Send");
    assert_eq!(
        send.size(),
        egui::Vec2::splat(Size::Md.control_height(tokens))
    );
    let add = harness.rect_of(Role::Button, "Attach files");
    assert_eq!(add.height(), Size::Sm.control_height(tokens));
    assert!(
        (add.center().y - send.center().y).abs() < 0.6,
        "{add} beside {send}"
    );
}

// RC-MESSAGE-COMPOSER-4.4: Shift+Tab leaves an open list for the control before the text box, and
// picks nothing.
#[test]
fn shift_tab_goes_back_from_open_suggestions() {
    let mut harness = page_of(ComposerMessage::default(), |ui, draft| {
        ui.add(rusty_components::Button::new("Before"));
        let people = [ComposerSuggestion::new("u1", "Ana Lopez")];
        let _ = MessageComposer::new("composer")
            .value(draft)
            .mentions(&people)
            .show(ui);
    });
    assert_shift_tab_leaves_mentions(&mut harness, "Message", |h| {
        h.shows(Role::ListBox, "Suggestions")
    });
    assert_eq!(harness.state().text, "@");
}

// RC-MESSAGE-COMPOSER-6.4: the host's controls run once a pass, so a panel the host holds open
// shows once, a shortcut read among the controls arrives, and a fixed id stands in one place.
#[test]
fn the_hosts_controls_run_once_a_pass() {
    let mut harness = window_of(
        vec2(500.0, 300.0),
        (Vec::new(), 0),
        |ui, (runs, hits): &mut (Vec<usize>, u32)| {
            let mut ran = 0;
            let _ = MessageComposer::new("once")
                .end_controls(|ui, _| {
                    ran += 1;
                    let shortcut = |input: &mut egui::InputState| {
                        input.consume_key(Modifiers::COMMAND, Key::M)
                    };
                    *hits += u32::from(ui.input_mut(shortcut));
                    let budget = ui.button("Budget");
                    egui::Popup::from_response(&budget)
                        .open(true)
                        .show(|ui| ui.button("Apply"));
                })
                .show(ui);
            runs.push(ran);
        },
    );
    harness.run_steps(4);
    assert_eq!(harness.query_all_by_label("Apply").count(), 1);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::M);
    harness.run_steps(2);
    assert_eq!(harness.state().1, 1);
    assert!(harness.state().0.iter().all(|&runs| runs == 1));
}

/// A composer `width` wide whose one end control is the host's own, 220 points wide at full size
/// and 60 while compact, telling so when it `reports`; answers whether the row is compact.
struct Shortening {
    width: f32,
    reports: bool,
    passes: Vec<bool>,
}

// RC-MESSAGE-COMPOSER-6.4, 6.5: a host's control that shortens itself lets the row return to full
// size once it fits, whether it tells what it left out or not, and the mode never alternates.
#[test]
fn a_hosts_shortening_control_returns_to_full_size() {
    for reports in [true, false] {
        let mut harness = window_of(
            vec2(700.0, 300.0),
            Shortening {
                width: 200.0,
                reports,
                passes: Vec::new(),
            },
            |ui, state| {
                let reports = state.reports;
                let out = MessageComposer::new("own")
                    .width(state.width)
                    .end_controls(move |ui, controls| {
                        let width = if controls.compact() { 60.0 } else { 220.0 };
                        ui.allocate_space(vec2(width, 20.0));
                        if controls.compact() && reports {
                            controls.left_out(160.0);
                        }
                    })
                    .show(ui);
                state.passes.push(out.compact);
            },
        );
        for (width, compact) in [(200.0, true), (400.0, false), (150.0, true), (400.0, false)] {
            harness.state_mut().width = width;
            harness.run_steps(4);
            harness.state_mut().passes.clear();
            harness.run_steps(6);
            let passes = &harness.state().passes;
            assert!(
                passes.iter().all(|&pass| pass == compact),
                "{width} wide, reports {reports}: {passes:?}"
            );
        }
    }
}

// RC-MESSAGE-COMPOSER-6.4: the row is in its mode, its send button at the end, from the first
// frame it shows.
#[test]
fn a_narrow_row_is_compact_from_the_first_frame() {
    let mut harness = caption_harness();
    harness.step();
    let first = harness.rect_of(Role::Button, "Send");
    assert_eq!(harness.state().passes.last(), Some(&true));
    harness.run_steps(3);
    assert_eq!(harness.rect_of(Role::Button, "Send"), first);
}

// RC-MESSAGE-COMPOSER-1.1: the composer keeps its border while its text box has focus, without
// the focus color or ring.
#[test]
fn rc_message_composer_1_1_no_focus_frame() {
    let mut harness = harness(host());
    type_message(&mut harness, "Hello");
    assert_no_focus_frame(&harness, "Message");
}

/// A composer whose text box stands under the state's name, with a draft kept under `keep`.
fn renamed(keep: bool) -> Harness<'static, (&'static str, &'static str)> {
    window_of(
        vec2(600.0, 500.0),
        ("new", "first"),
        move |ui, (box_name, composer): &mut (&'static str, &'static str)| {
            ui.add_space(260.0);
            let mut shown = MessageComposer::new(*composer)
                .input_id(egui::Id::unique("text box").with(*box_name));
            if keep {
                shown = shown.persist_key("walk");
            }
            let _ = shown.show(ui);
        },
    )
}

// RC-MESSAGE-COMPOSER-1.9: a text box that gets another id while it has the focus keeps it.
#[test]
fn focus_follows_the_text_box_to_its_new_id() {
    let mut harness = renamed(false);
    harness.run_steps(2);
    harness
        .click(Role::MultilineTextInput, "Message")
        .run_steps(2);
    harness.state_mut().0 = "saved";
    harness.run_steps(3);
    assert!(harness.has_focus(Role::MultilineTextInput, "Message"));
    type_letters(&mut harness, "More");
    let (role, name) = (Role::MultilineTextInput, "Message");
    assert_eq!(harness.value_of(role, name).as_deref(), Some("More"));
}

// RC-MESSAGE-COMPOSER-1.1: a kept draft belongs to its key alone, whichever composer shows it.
#[test]
fn a_kept_draft_belongs_to_its_key() {
    let mut harness = renamed(true);
    harness.run_steps(2);
    let (role, name) = (Role::MultilineTextInput, "Message");
    harness.click(role, name).run_steps(2);
    harness.type_in(role, name, "Bring the map").run_steps(3);
    harness.state_mut().1 = "second";
    harness.run_steps(3);
    assert_eq!(
        harness.value_of(role, name).as_deref(),
        Some("Bring the map")
    );
}

// RC-MESSAGE-COMPOSER-3.6: the end of a long pasted text, where the caret is, comes into view.
#[test]
fn a_long_paste_shows_its_end() {
    let mut harness = rich();
    harness
        .click(Role::MultilineTextInput, "Message")
        .run_steps(2);
    let lines: Vec<String> = (0..60).map(|line| format!("row {line}")).collect();
    harness.event(egui::Event::Paste(lines.join("\n")));
    harness.run_steps(6);
    let drawn = painted_texts(&harness)
        .into_iter()
        .find(|run| run.text.contains("row 59"))
        .expect("the pasted text is drawn");
    let box_bottom = 500.0;
    assert!(drawn.rect.bottom() <= box_bottom, "{:?}", drawn.rect);
}

// RC-MESSAGE-COMPOSER-1.2, 3.6: a sent message does not come back as the kept draft.
#[test]
fn a_sent_message_leaves_no_kept_draft() {
    let mut harness = window_of(
        vec2(600.0, 500.0),
        ("first", Submission::Idle),
        |ui, (composer, submission): &mut (&'static str, Submission)| {
            ui.add_space(260.0);
            let output = MessageComposer::new(*composer)
                .persist_key("walk")
                .submission(*submission)
                .show(ui);
            if output.submitted.is_some() {
                *submission = Submission::Pending;
            }
        },
    );
    harness.run_steps(2);
    let (role, name) = (Role::MultilineTextInput, "Message");
    harness.click(role, name).run_steps(2);
    harness.type_in(role, name, "Bring the map").run_steps(3);
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    harness.state_mut().1 = Submission::Idle;
    harness.run_steps(3);
    harness.state_mut().0 = "second";
    harness.run_steps(3);
    assert_eq!(harness.value_of(role, name).as_deref(), Some(""));
}
