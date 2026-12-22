//! The host's hooks into the message composer: its text box id, the selection it reports, the
//! pastes it sees first and its own trigger vocabularies, driven by role and label as a user would.

use egui::{Event, Id, Key, Role, vec2};
use egui_kittest::{Harness, kittest::Queryable as _};

use rusty_components::{
    ComposerMessage, ComposerPaste, ComposerSuggestion, ComposerTrigger, MessageComposer,
    MessageToken, PasteAnswer, TokenKind, TriggerAnswer,
};

const INPUT: &str = "lab-composer";

#[derive(Default)]
struct Host {
    draft: ComposerMessage,
    pastes: Vec<ComposerPaste>,
    selection: Option<std::ops::Range<usize>>,
    loading: bool,
    focus_from_outside: bool,
}

const PLACES: [(&str, &str); 3] = [("ribeira", "Ribeira"), ("bonfim", "Bonfim"), ("foz", "Foz")];

/// Refuses a card number, turns a trip link into a reference, pastes anything else.
fn answer(paste: &ComposerPaste) -> PasteAnswer {
    if paste.text.chars().filter(char::is_ascii_digit).count() >= 16 {
        return PasteAnswer::Refuse;
    }
    match paste.text.strip_prefix("https://example.test/trip/") {
        Some(trip) => {
            let label = format!("Trip: {trip}");
            PasteAnswer::Replace(ComposerMessage {
                tokens: vec![MessageToken {
                    range: 0..label.len(),
                    ..MessageToken::new(TokenKind::Reference, trip, &label)
                }],
                text: label,
            })
        }
        None => PasteAnswer::Plain,
    }
}

fn harness() -> Harness<'static, Host> {
    Harness::builder()
        .with_size(vec2(600.0, 500.0))
        .build_ui_state(
            |ui, host: &mut Host| {
                ui.add_space(260.0);
                if std::mem::take(&mut host.focus_from_outside) {
                    ui.memory_mut(|m| m.request_focus(Id::NULL.with(INPUT)));
                }
                let loading = host.loading;
                let mut pastes = Vec::new();
                let out = MessageComposer::new("composer")
                    .value(&mut host.draft)
                    .input_id(Id::NULL.with(INPUT))
                    .on_paste(|paste| {
                        pastes.push(paste.clone());
                        answer(paste)
                    })
                    .trigger(
                        ComposerTrigger::new("places", '%', |query| {
                            if loading {
                                return TriggerAnswer::Loading;
                            }
                            let query = query.to_lowercase();
                            TriggerAnswer::Ready(
                                PLACES
                                    .iter()
                                    .filter(|(_, label)| label.to_lowercase().contains(&query))
                                    .map(|(id, label)| ComposerSuggestion::new(*id, *label))
                                    .collect(),
                            )
                        })
                        .label("Neighbourhoods"),
                    )
                    .show(ui);
                host.pastes.extend(pastes);
                if let Some(range) = out.selection_changed {
                    host.selection = Some(range);
                }
            },
            Host::default(),
        )
}

fn focus(harness: &mut Harness<'_, Host>) {
    harness.state_mut().focus_from_outside = true;
    harness.run_steps(3);
}

// RC-MESSAGE-COMPOSER-4.11: the text box takes the host's id, which focuses it from outside, and
// the selection is reported in bytes as it moves.
#[test]
fn rc_message_composer_4_11_input_id_and_selection() {
    let mut harness = harness();
    harness.run_steps(2);
    focus(&mut harness);
    assert!(
        harness
            .get_by_role_and_label(Role::MultilineTextInput, "Message")
            .is_focused()
    );
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Message")
        .type_text("Porto");
    harness.run_steps(2);
    assert_eq!(harness.state().selection, Some(5..5));
    harness.key_press(Key::ArrowLeft);
    harness.run_steps(2);
    assert_eq!(harness.state().selection, Some(4..4));
}

// RC-MESSAGE-COMPOSER-4.12: the host sees each paste first and refuses it, replaces it with a
// fragment or lets it in as plain text.
#[test]
fn rc_message_composer_4_12_paste_hook() {
    let mut harness = harness();
    harness.run_steps(2);
    focus(&mut harness);
    harness.event(Event::Paste("1234 5678 9012 3456".to_owned()));
    harness.run_steps(2);
    assert_eq!(harness.state().draft.text, "");
    assert_eq!(harness.state().pastes[0].range, 0..0);
    harness.event(Event::Paste("https://example.test/trip/porto".to_owned()));
    harness.run_steps(2);
    assert_eq!(harness.state().draft.text, "Trip: porto");
    assert_eq!(harness.state().draft.tokens.len(), 1);
    assert_eq!(harness.state().draft.tokens[0].range, 0..11);
    harness.event(Event::Paste(" by train".to_owned()));
    harness.run_steps(2);
    assert_eq!(harness.state().draft.text, "Trip: porto by train");
    assert_eq!(harness.state().pastes[2].range, 11..11);
}

// RC-MESSAGE-COMPOSER-4.13: a host trigger opens its own list, named by its label, and inserts
// its entry as a pill carrying the trigger; a source on its way shows "Loading".
#[test]
fn rc_message_composer_4_13_host_triggers() {
    let mut harness = harness();
    harness.run_steps(2);
    focus(&mut harness);
    harness.state_mut().loading = true;
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Message")
        .type_text("Near %bo");
    harness.run_steps(2);
    harness.get_by_label_contains("Loading");
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    assert_eq!(harness.state().draft.text, "Near %bo");
    harness.state_mut().loading = false;
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::ListBox, "Neighbourhoods");
    harness.get_by_label("Bonfim");
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    let draft = &harness.state().draft;
    assert_eq!(draft.text, "Near %Bonfim ");
    assert_eq!(draft.tokens[0].kind, TokenKind::Trigger);
    assert_eq!(draft.tokens[0].id, "bonfim");
    assert_eq!(
        draft.tokens[0].trigger.as_ref().map(|t| t.id.as_str()),
        Some("places")
    );
    assert_eq!(&draft.text[draft.tokens[0].range.clone()], "%Bonfim");
}
