//! What a disabled or read-only text control does with a text or a key it is given: nothing, and
//! it says so.

use egui::{Event, ImeEvent, Key, Role, Ui, accesskit::Action};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
#[cfg(feature = "code")]
use rusty_components::{CodeEditor, CodeField, ExpressionField};
#[cfg(feature = "conversation")]
use rusty_components::{ComposerMessage, MessageComposer};
use rusty_components::{
    InlineTextField, Input, InputGroup, MaskedTextField, NumberField, SearchField, TextField,
    Textarea,
};

/// A text control over `value`, disabled when the last argument says so; tells whether it
/// reported a change or a commit.
type Draw = fn(&mut Ui, &mut String, bool) -> bool;

fn over(draw: Draw, own: bool, value: &str) -> Harness<'static, (String, bool)> {
    let mut harness = Harness::new_ui_state(
        move |ui, (value, reported): &mut (String, bool)| {
            ui.scope(|ui| {
                if !own {
                    ui.disable();
                }
                *reported |= draw(ui, value, own);
            });
        },
        (value.to_owned(), false),
    );
    harness.run();
    harness
}

/// Every control that edits a text the host holds.
fn editors() -> Vec<(&'static str, Draw)> {
    vec![
        ("TextField", |ui, value, off| {
            TextField::new("F", value).enabled(!off).show(ui).changed
        }),
        #[cfg(feature = "code")]
        ("CodeEditor", |ui, value, off| {
            CodeEditor::new(value)
                .label("F")
                .enabled(!off)
                .show(ui)
                .changed
        }),
        #[cfg(feature = "code")]
        ("CodeEditor on one line", |ui, value, off| {
            CodeEditor::new(value)
                .label("F")
                .multiline(false)
                .enabled(!off)
                .show(ui)
                .changed
        }),
        #[cfg(feature = "code")]
        ("CodeField", |ui, value, off| {
            CodeField::new("F", value).enabled(!off).show(ui).changed
        }),
        #[cfg(feature = "code")]
        ("ExpressionField", |ui, value, off| {
            ExpressionField::new("F", value)
                .enabled(!off)
                .show(ui)
                .changed
        }),
        #[cfg(feature = "conversation")]
        ("MessageComposer", |ui, value, off| {
            let mut message = ComposerMessage::plain(value.clone());
            let _ = MessageComposer::new("composer")
                .value(&mut message)
                .label("F")
                .enabled(!off)
                .show(ui);
            let changed = message.text != *value;
            *value = message.text;
            changed
        }),
    ]
}

fn text_input<'h>(harness: &'h Harness<'_, (String, bool)>) -> egui_kittest::Node<'h> {
    harness.get_by(|node| {
        node.label().as_deref() == Some("F")
            && matches!(
                node.role(),
                Role::TextInput | Role::MultilineTextInput | Role::SearchInput
            )
    })
}

// RC-CODE-EDITOR-1.6, RC-TEXT-FIELD-1.3, RC-MESSAGE-COMPOSER-1.4, RC-INLINE-TEXT-FIELD-1.6: a
// disabled text control takes no text that assistive technology sets, disabled by itself or by
// what holds it, and does not offer to.
#[test]
fn a_disabled_text_control_takes_no_set_text() {
    let mut cases: Vec<(&str, Draw, bool)> = Vec::new();
    for (name, draw) in editors() {
        cases.push((name, draw, true));
        cases.push((name, draw, false));
    }
    cases.push((
        "InlineTextField",
        |ui, value, _| {
            let shown = InlineTextField::new("F", value).show(ui);
            shown.response.changed() || shown.committed.is_some()
        },
        false,
    ));
    for (name, draw, own) in cases {
        let mut harness = over(draw, own, "5");
        let node = text_input(&harness);
        let data = node.accesskit_node().data().clone();
        for action in [Action::SetValue, Action::ReplaceSelectedText] {
            assert!(!data.supports_action(action), "{name} offers {action:?}");
        }
        text_input(&harness).set_text_value_accesskit("7");
        harness.run();
        assert_eq!(
            *harness.state(),
            ("5".to_owned(), false),
            "{name}, disabled by itself: {own}"
        );
    }
}

// RC-TEXT-FIELD-1.3, RC-SEARCH-FIELD-1.1, RC-CODE-EDITOR-1.6, RC-INPUT-GROUP-1.1,
// RC-TEXTAREA-1.1, RC-EXPRESSION-FIELD-1.3: keys, pastes and an input method's text in a
// read-only control change nothing, and it reports no change.
#[test]
fn a_read_only_text_control_reports_no_change() {
    let controls: Vec<(&str, Draw)> = vec![
        ("TextField", |ui, value, _| {
            let shown = TextField::new("F", value).read_only(true).show(ui);
            shown.changed || shown.response.changed()
        }),
        ("TextField on several lines", |ui, value, _| {
            let shown = TextField::new("F", value)
                .multiline(true)
                .read_only(true)
                .show(ui);
            shown.changed || shown.response.changed()
        }),
        ("Input", |ui, value, _| {
            ui.add(Input::new(value).label("F").read_only(true))
                .changed()
        }),
        ("Textarea", |ui, value, _| {
            ui.add(Textarea::new(value).label("F").read_only(true))
                .changed()
        }),
        ("InputGroup", |ui, value, _| {
            ui.add(InputGroup::input(value).label("F").read_only(true))
                .changed()
        }),
        ("InputGroup on several lines", |ui, value, _| {
            ui.add(InputGroup::textarea(value).label("F").read_only(true))
                .changed()
        }),
        ("SearchField", |ui, value, _| {
            let shown = SearchField::new("F", value).read_only(true).show(ui);
            shown.changed || shown.response.changed()
        }),
        #[cfg(feature = "code")]
        ("CodeEditor", |ui, value, _| {
            let shown = CodeEditor::new(value).label("F").read_only(true).show(ui);
            shown.changed || shown.response.changed()
        }),
        #[cfg(feature = "code")]
        ("ExpressionField", |ui, value, _| {
            let shown = ExpressionField::new("F", value).read_only(true).show(ui);
            shown.changed || shown.response.changed()
        }),
        ("MaskedTextField", |ui, value, _| {
            let shown = MaskedTextField::new("F", value, "99")
                .read_only(true)
                .show(ui);
            shown.changed || shown.text.changed || shown.text.response.changed()
        }),
    ];
    for (name, draw) in controls {
        let mut harness = over(draw, true, "5");
        text_input(&harness).focus();
        harness.run();
        for event in [
            Event::Text("a".to_owned()),
            Event::Paste("b".to_owned()),
            Event::Cut,
            Event::Ime(ImeEvent::Commit("c".to_owned())),
        ] {
            harness.event(event);
            harness.run();
        }
        harness.key_press(Key::Backspace);
        harness.run();
        assert_eq!(*harness.state(), ("5".to_owned(), false), "{name}");
    }
}

// RC-SEARCH-FIELD-1.4: Enter submits no query while the box is read-only.
#[test]
fn a_read_only_search_field_submits_nothing() {
    for (read_only, submitted) in [(false, true), (true, false)] {
        let mut harness = Harness::new_ui_state(
            move |ui, seen: &mut bool| {
                *seen |= SearchField::new("Find", &mut "rye".to_owned())
                    .read_only(read_only)
                    .show(ui)
                    .submitted
                    .is_some();
            },
            false,
        );
        harness
            .get_by_role_and_label(Role::SearchInput, "Find")
            .focus();
        harness.run();
        harness.key_press(Key::Enter);
        harness.run();
        assert_eq!(*harness.state(), submitted, "read-only: {read_only}");
    }
}

// RC-NUMBER-FIELD-4.4: a read-only number field offers assistive technology no edit.
#[test]
fn a_read_only_number_field_offers_no_edit() {
    let mut harness = Harness::new_ui(|ui| {
        let _ = NumberField::new("Amount", &mut Some(5.into()))
            .read_only(true)
            .show(ui);
    });
    harness.run();
    let field = harness.get_by_role_and_label(Role::TextInput, "Amount");
    let data = field.accesskit_node().data().clone();
    assert_eq!(field.value().as_deref(), Some("5"));
    assert!(!data.supports_action(Action::SetValue));
    assert!(!data.supports_action(Action::ReplaceSelectedText));
}
