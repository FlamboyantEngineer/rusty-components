//! What a disabled or read-only text control does with a text or a key it is given: nothing, and
//! it says so.

use egui::{Event, ImeEvent, Key, Role, Ui, accesskit::Action};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    CodeEditor, CodeField, ExpressionField, InlineTextField, Input, InputGroup, MaskedTextField,
    NumberField, SearchField, TextField, Textarea,
};
#[cfg(feature = "conversation")]
use rusty_components::{ComposerMessage, MessageComposer};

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
        ("CodeEditor", |ui, value, off| {
            CodeEditor::new(value)
                .label("F")
                .enabled(!off)
                .show(ui)
                .changed
        }),
        ("CodeEditor on one line", |ui, value, off| {
            CodeEditor::new(value)
                .label("F")
                .multiline(false)
                .enabled(!off)
                .show(ui)
                .changed
        }),
        ("CodeField", |ui, value, off| {
            CodeField::new("F", value).enabled(!off).show(ui).changed
        }),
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
