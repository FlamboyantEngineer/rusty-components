//! One press for one key (specs/FOCUS.md).

use egui::{Event, Key, Modifiers};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{Button, Checkbox, Choice, MultiChoiceGroup, Switch};

/// Presses `key` and holds it for five frames: one press, four repeats, no release.
fn hold<S>(harness: &mut Harness<'_, S>, key: Key) {
    for step in 0..5 {
        harness.input_mut().events.push(Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: step > 0,
            modifiers: Modifiers::NONE,
        });
        harness.step();
    }
}

fn release<S>(harness: &mut Harness<'_, S>, key: Key) {
    harness.input_mut().events.push(Event::Key {
        key,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    harness.step();
}

// RC-FOCUS-1.4: a held Enter or Space presses a button once; the next press counts again.
#[test]
fn a_held_key_presses_a_button_once() {
    for key in [Key::Enter, Key::Space] {
        let mut harness = Harness::new_ui_state(
            |ui, clicks: &mut usize| {
                *clicks += usize::from(ui.add(Button::new("Save")).clicked());
            },
            0,
        );
        harness.get_by_label("Save").focus();
        harness.run();
        hold(&mut harness, key);
        assert_eq!(*harness.state(), 1, "{key:?} held");
        release(&mut harness, key);
        hold(&mut harness, key);
        assert_eq!(*harness.state(), 2, "{key:?} pressed again");
    }
}

#[derive(Default)]
struct Marks {
    check: bool,
    switch: bool,
    group: Vec<&'static str>,
}

// RC-FOCUS-1.4: a held Space turns a checkbox, a switch and a choice of a group once.
#[test]
fn a_held_space_turns_a_mark_once() {
    let mut harness = Harness::new_ui_state(
        |ui, marks: &mut Marks| {
            ui.add(Checkbox::new(&mut marks.check, "Active"));
            ui.add(Switch::new(&mut marks.switch, "Sounds"));
            MultiChoiceGroup::new("Days", &mut marks.group)
                .choice(Choice::new("mon", "Monday"))
                .show(ui);
        },
        Marks::default(),
    );
    for label in ["Active", "Sounds", "Monday"] {
        harness.get_by_label(label).focus();
        harness.run();
        // An even number of toggles would leave the mark off, an odd one on: check every frame.
        for step in 0..4 {
            harness.input_mut().events.push(Event::Key {
                key: Key::Space,
                physical_key: None,
                pressed: true,
                repeat: step > 0,
                modifiers: Modifiers::NONE,
            });
            harness.step();
            let marks = harness.state();
            let on = match label {
                "Active" => marks.check,
                "Sounds" => marks.switch,
                _ => marks.group == ["mon"],
            };
            assert!(on, "{label} after press {step}");
        }
        release(&mut harness, Key::Space);
    }
}
