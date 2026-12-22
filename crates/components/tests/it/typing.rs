//! Typing into the text fields as a real host delivers it: input method compositions, several key
//! presses in one frame, right-to-left text and undo (specs/FIELD.md, RC-FIELD-6).

use egui::{Event, ImeEvent, Key};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{InlineTextField, SearchField, TagsInput, TextField};

/// What two fields of one kind hold and reported.
#[derive(Default)]
struct Pair {
    values: [String; 2],
    tags: [Vec<String>; 2],
    reported: Vec<String>,
}

fn preedit(text: &str) -> Event {
    Event::Ime(ImeEvent::Preedit {
        text: text.to_owned(),
        active_range_chars: None,
    })
}

/// Composes in the box named A, presses the box named B before the composition ends, and types
/// there.
fn cut_a_composition_off(harness: &mut Harness<'_, Pair>) {
    harness.run();
    harness
        .get_by(|node| node.is_text_input() && node.label().as_deref() == Some("A"))
        .focus();
    harness.run();
    harness.event(preedit("ka"));
    harness.run();
    harness
        .get_by(|node| node.is_text_input() && node.label().as_deref() == Some("B"))
        .click();
    harness.run();
    harness.event(Event::Text("x".to_owned()));
    harness.run();
}

// RC-FIELD-6.2: a composition that a press on another field cut off holds no key of that field.
#[test]
fn a_composition_cut_off_leaves_the_other_text_field_its_keys() {
    let mut harness = Harness::new_ui_state(
        |ui, pair: &mut Pair| {
            let [a, b] = &mut pair.values;
            for (name, value) in [("A", a), ("B", b)] {
                let edit = TextField::new(name, value).show(ui);
                pair.reported.extend(edit.committed);
            }
        },
        Pair::default(),
    );
    cut_a_composition_off(&mut harness);
    harness.state_mut().reported.clear();
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().reported, ["x"]);
    harness.event(Event::Text("y".to_owned()));
    harness.run();
    harness.key_press(Key::Escape);
    harness.run();
    assert_eq!(harness.state().values[1], "x", "Escape reverts");
    assert_eq!(harness.state().reported, ["x"]);
}

// RC-FIELD-6.2: the same when the reader comes back to the field the composition was in.
#[test]
fn a_composition_cut_off_ends_in_every_field() {
    fn back_and_enter(harness: &mut Harness<'_, Pair>) -> Vec<String> {
        cut_a_composition_off(harness);
        harness
            .get_by(|node| node.is_text_input() && node.label().as_deref() == Some("A"))
            .click();
        harness.run();
        harness.event(Event::Text("one".to_owned()));
        harness.run();
        harness.state_mut().reported.clear();
        harness.key_press(Key::Enter);
        harness.run();
        harness.state().reported.clone()
    }
    let mut search = Harness::new_ui_state(
        |ui, pair: &mut Pair| {
            let [a, b] = &mut pair.values;
            for (name, value) in [("A", a), ("B", b)] {
                let search = SearchField::new(name, value).show(ui);
                pair.reported.extend(search.submitted);
            }
        },
        Pair::default(),
    );
    assert_eq!(back_and_enter(&mut search).len(), 1);
    let mut inline = Harness::new_ui_state(
        |ui, pair: &mut Pair| {
            for name in ["A", "B"] {
                let edit = InlineTextField::new(name, "").show(ui);
                pair.reported.extend(edit.committed);
            }
        },
        Pair::default(),
    );
    assert_eq!(back_and_enter(&mut inline).len(), 1);
    let mut tags = Harness::new_ui_state(
        |ui, pair: &mut Pair| {
            let [a, b] = &mut pair.tags;
            for (name, value) in [("A", a), ("B", b)] {
                TagsInput::new(name, value).show(ui);
            }
        },
        Pair::default(),
    );
    back_and_enter(&mut tags);
    assert_eq!(tags.state().tags[0].len(), 1);
}
