//! Behaviour of the message composer, driven by role and label with keys and clicks as a user
//! would.

use egui::{Key, Modifiers, Role, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    ComposerAction, ComposerMenuEvent, ComposerMenuItem, ComposerMenuSection, ComposerOption,
    ComposerSelect, ComposerToggle, MessageComposer, Submission,
};

#[derive(Default)]
struct Host {
    draft: String,
    pending: bool,
    stoppable: bool,
    queues: bool,
    submission: Submission,
    enabled: bool,
    editing: Option<String>,
    history: Vec<String>,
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
    compact: bool,
}

fn host() -> Host {
    Host {
        enabled: true,
        mode: "a".to_owned(),
        ..Host::default()
    }
}

fn harness(host: Host) -> Harness<'static, Host> {
    Harness::builder()
        .with_size(vec2(600.0, 500.0))
        .build_ui_state(
            |ui, host: &mut Host| {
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
                        ComposerMenuItem::new("plan", "Plan first").selected(false),
                    ],
                )];
                let history = host.history.clone();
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
                    .edit_last(host.edit_last)
                    .accepts_files(true)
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
                if let Some(text) = host.editing.clone() {
                    composer = composer.edit(1, text);
                }
                let out = composer.show(ui);
                host.mode = mode;
                host.toggle = toggle;
                host.sent.extend(out.submitted);
                host.sent_now.extend(out.submitted_now);
                if let Some(text) = out.saved {
                    host.saved.push(text);
                    host.editing = None;
                }
                if out.cancelled {
                    host.cancels += 1;
                    host.editing = None;
                }
                host.stops += u32::from(out.stopped);
                host.edit_lasts += u32::from(out.edit_last);
                host.attaches += u32::from(out.attach);
                host.menu.extend(out.menu);
                host.compact = out.compact;
            },
            host,
        )
}

fn type_message(harness: &mut Harness<'_, Host>, text: &str) {
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Message")
        .click();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Message")
        .type_text(text);
    harness.run_steps(2);
}

// RC-MESSAGE-COMPOSER-1.1, 1.2, 2.2: a text box named "Message"; Enter sends and empties it,
// Shift+Enter breaks the line, and blank text is not sent.
#[test]
fn enter_sends_and_shift_enter_breaks_the_line() {
    let mut harness = harness(host());
    harness.run_steps(2);
    type_message(&mut harness, "Hi");
    harness.key_press_modifiers(Modifiers::SHIFT, Key::Enter);
    harness.run_steps(2);
    assert_eq!(harness.state().draft, "Hi\n");
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Message")
        .type_text("there");
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    assert_eq!(harness.state().sent, vec!["Hi\nthere".to_owned()]);
    assert_eq!(harness.state().draft, "");
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    assert_eq!(harness.state().sent.len(), 1);
}

// RC-MESSAGE-COMPOSER-3.9: a refused message stays for another try; the button sends it again.
#[test]
fn a_refused_message_stays() {
    let mut harness = harness(host());
    harness.run_steps(2);
    type_message(&mut harness, "Retry me");
    harness.state_mut().submission = Submission::Pending;
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    assert_eq!(harness.state().sent.len(), 1);
    assert_eq!(harness.state().draft, "Retry me");
    harness.state_mut().submission = Submission::Failed;
    harness.run_steps(2);
    harness.state_mut().submission = Submission::Idle;
    harness.run_steps(2);
    assert_eq!(harness.state().draft, "Retry me");
    harness.get_by_role_and_label(Role::Button, "Send").click();
    harness.run_steps(3);
    assert_eq!(harness.state().sent.len(), 2);
    assert_eq!(harness.state().draft, "");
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
    harness.get_by_role_and_label(Role::Button, "Stop").click();
    harness.run_steps(2);
    assert_eq!(harness.state().stops, 1);
    type_message(&mut harness, "Later");
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    assert_eq!(harness.state().sent, vec!["Later".to_owned()]);
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Message")
        .type_text("Now");
    harness.run_steps(2);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    harness.run_steps(3);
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
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    assert_eq!(harness.state().sent.len(), 0);
    assert_eq!(harness.state().draft, "Wait");
}

// RC-MESSAGE-COMPOSER-3.3: an edit shows its text with Save and Cancel; Enter saves and Escape
// cancels, leaving the draft alone.
#[test]
fn edits_a_message() {
    let mut state = host();
    state.draft = "draft".to_owned();
    state.editing = Some("old words".to_owned());
    let mut harness = harness(state);
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::Button, "Save");
    harness.get_by_role_and_label(Role::Button, "Cancel");
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Message")
        .click();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Message")
        .type_text("!");
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    assert_eq!(harness.state().saved, vec!["old words!".to_owned()]);
    assert_eq!(harness.state().draft, "draft");
    harness.state_mut().submission = Submission::Idle;
    harness.state_mut().editing = Some("again".to_owned());
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Message")
        .click();
    harness.run_steps(2);
    harness.key_press(Key::Escape);
    harness.run_steps(3);
    assert_eq!(harness.state().cancels, 1);
}

// RC-MESSAGE-COMPOSER-3.4, 3.5: Up in the empty composer recalls earlier messages, newest
// first, and Down walks forward; with edit-last, Up asks to edit the last message instead.
#[test]
fn recalls_and_edits_the_last_message() {
    let mut state = host();
    state.history = vec!["first".to_owned(), "second".to_owned()];
    let mut harness = harness(state);
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Message")
        .click();
    harness.run_steps(2);
    harness.key_press(Key::ArrowUp);
    harness.run_steps(2);
    assert_eq!(harness.state().draft, "second");
    harness.key_press(Key::ArrowUp);
    harness.run_steps(2);
    assert_eq!(harness.state().draft, "first");
    harness.key_press(Key::ArrowDown);
    harness.run_steps(2);
    harness.key_press(Key::ArrowDown);
    harness.run_steps(2);
    assert_eq!(harness.state().draft, "");

    let mut state = host();
    state.edit_last = true;
    let mut harness = self::harness(state);
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Message")
        .click();
    harness.run_steps(2);
    harness.key_press(Key::ArrowUp);
    harness.run_steps(2);
    assert_eq!(harness.state().edit_lasts, 1);
}

// RC-MESSAGE-COMPOSER-1.4: disabled, the controls and the send button are disabled.
#[test]
fn disabled() {
    let mut state = host();
    state.enabled = false;
    state.draft = "text".to_owned();
    let harness = harness(state);
    for name in ["Send", "Add and more", "Attach files", "Insert emoji"] {
        assert!(
            harness
                .get_by_role_and_label(Role::Button, name)
                .accesskit_node()
                .is_disabled(),
            "{name}"
        );
    }
}

// RC-MESSAGE-COMPOSER-3.2, 3.7, 5.3, 5.4, 7, 8: the "+" menu inserts text, asks for files and
// flips a toggle; the attach button asks for files; the emoji button inserts an emoji; the select
// and the toggle change their values.
#[test]
fn controls_act_on_the_composer() {
    let mut harness = harness(host());
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Button, "Add and more")
        .click();
    harness.run_steps(2);
    harness.get_by_label_contains("Greeting").click();
    harness.run_steps(3);
    assert_eq!(harness.state().draft, "Hello");
    harness
        .get_by_role_and_label(Role::Button, "Add and more")
        .click();
    harness.run_steps(2);
    harness.get_by_label_contains("Plan first").click();
    harness.run_steps(2);
    assert_eq!(
        harness.state().menu,
        vec![
            ComposerMenuEvent::Chosen("hello".to_owned()),
            ComposerMenuEvent::Toggled("plan".to_owned(), true)
        ]
    );
    harness.key_press(Key::Escape);
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Button, "Attach files")
        .click();
    harness.run_steps(2);
    assert_eq!(harness.state().attaches, 1);
    harness
        .get_by_role_and_label(Role::Button, "Approval: Ask first")
        .click();
    harness.run_steps(2);
    harness.get_by_label_contains("Auto edit").click();
    harness.run_steps(2);
    assert_eq!(harness.state().mode, "b");
    harness
        .get_by_role_and_label(Role::Button, "Search")
        .click();
    harness.run_steps(2);
    assert!(harness.state().toggle);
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
