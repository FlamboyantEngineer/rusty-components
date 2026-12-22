//! Behaviour of the number field, driven through its accessibility tree as a user would: by role
//! and label, typing, keys, paste and the step buttons.

use egui::{Event, Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{CommitBehavior, Decimal, NumberField, Rounding, ValidationStatus};

/// One field's value and what the field reported.
#[derive(Default)]
struct One {
    value: Option<Decimal>,
    commits: u32,
    changes: u32,
    status: ValidationStatus,
    message: Option<String>,
    dirty: bool,
}

fn d(text: &str) -> Decimal {
    text.parse().unwrap()
}

/// A harness around one field, built by `field` from the value.
fn harness<'a>(
    value: Option<Decimal>,
    field: impl Fn(&mut Option<Decimal>) -> NumberField<'_> + 'a,
) -> Harness<'a, One> {
    Harness::new_ui_state(
        move |ui, one: &mut One| {
            let edit = field(&mut one.value).show(ui);
            one.commits += u32::from(edit.committed);
            one.changes += u32::from(edit.response.changed());
            one.status = edit.validation.status;
            one.message.clone_from(&edit.validation.message);
            one.dirty = edit.dirty;
        },
        One {
            value,
            ..One::default()
        },
    )
}

fn typed<S>(harness: &mut Harness<'_, S>, label: &str, text: &str) {
    harness
        .get_by_role_and_label(Role::TextInput, label)
        .focus();
    harness.run();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, label)
        .type_text(text);
    harness.run();
}

fn shown<S>(harness: &Harness<'_, S>, label: &str) -> String {
    harness
        .get_by_role_and_label(Role::TextInput, label)
        .value()
        .unwrap_or_default()
}

// RC-NUMBER-FIELD-2.1: typing changes the text only; Enter reads it and commits once.
#[test]
fn typing_keeps_a_draft_until_enter() {
    let mut harness = harness(Some(d("250")), |value| NumberField::new("Level", value));
    typed(&mut harness, "Level", "1500");
    assert_eq!(shown(&harness, "Level"), "1500");
    assert_eq!(harness.state().value, Some(d("250")));
    assert_eq!(harness.state().commits, 0);
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().value, Some(d("1500")));
    assert_eq!(harness.state().commits, 1);
    assert_eq!(shown(&harness, "Level"), "1,500");
    assert!(
        harness
            .get_by_role_and_label(Role::TextInput, "Level")
            .is_focused()
    );
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(
        harness.state().commits,
        1,
        "an unchanged value commits nothing"
    );
}

// RC-NUMBER-FIELD-2.1: focus leaving the field reads the draft and commits it.
#[test]
fn leaving_the_field_commits() {
    let mut harness = harness(Some(d("1")), |value| NumberField::new("Level", value));
    typed(&mut harness, "Level", "2.5");
    harness.key_press(Key::Tab);
    harness.run();
    assert_eq!(harness.state().value, Some(d("2.5")));
    assert_eq!(harness.state().commits, 1);
}

// RC-NUMBER-FIELD-2.1: Control+Enter reads the draft and leaves the key to the submit.
#[test]
fn control_enter_reads_the_draft_for_the_submit() {
    let mut harness = harness(Some(d("1")), |value| NumberField::new("Level", value));
    typed(&mut harness, "Level", "4");
    harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::Enter);
    harness.run();
    assert_eq!(harness.state().value, Some(d("4")));
    assert_eq!(harness.state().commits, 1);
}

// RC-NUMBER-FIELD-2.2: partial text stays and reports, and never becomes a value.
#[test]
fn partial_text_stays_and_reports() {
    let mut harness = harness(Some(d("7")), |value| NumberField::new("Level", value));
    typed(&mut harness, "Level", "-");
    assert_eq!(shown(&harness, "Level"), "-");
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
    assert_eq!(
        harness.state().message.as_deref(),
        Some("Enter a decimal number.")
    );
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(shown(&harness, "Level"), "-");
    assert_eq!(harness.state().value, Some(d("7")));
    assert_eq!(harness.state().commits, 0);
    harness
        .get_by_role_and_label(Role::TextInput, "Level")
        .type_text("3.");
    harness.run();
    assert_eq!(shown(&harness, "Level"), "-3.");
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().value, Some(d("-3")));
}

// RC-NUMBER-FIELD-2.2: digits grouped as no one writes them are refused, not read as another
// number.
#[test]
fn odd_grouping_is_unreadable() {
    let mut harness = harness(Some(d("7")), |value| NumberField::new("Level", value));
    typed(&mut harness, "Level", "1,5");
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().value, Some(d("7")));
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
}

// RC-NUMBER-FIELD-2.3: Escape puts the value's text back and keeps focus.
#[test]
fn escape_discards_the_draft() {
    let mut harness = harness(Some(d("42")), |value| NumberField::new("Level", value));
    typed(&mut harness, "Level", "99");
    harness.key_press(Key::Escape);
    harness.run();
    assert_eq!(shown(&harness, "Level"), "42");
    assert!(
        harness
            .get_by_role_and_label(Role::TextInput, "Level")
            .is_focused()
    );
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().commits, 0);
}

// RC-NUMBER-FIELD-2.4: a pasted number is read like typed text.
#[test]
fn paste_is_read_like_typing() {
    let mut harness = harness(Some(d("1")), |value| NumberField::new("Level", value));
    harness
        .get_by_role_and_label(Role::TextInput, "Level")
        .focus();
    harness.run();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
    harness.run();
    harness.event(Event::Paste(" 6,000.25 ".to_owned()));
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().value, Some(d("6000.25")));
}

// RC-NUMBER-FIELD-2.4: a value set from outside replaces the text.
#[test]
fn outside_value_replaces_the_text() {
    let mut harness = harness(Some(d("1")), |value| NumberField::new("Level", value));
    harness.state_mut().value = Some(d("12345"));
    harness.run();
    assert_eq!(shown(&harness, "Level"), "12,345");
}

// RC-NUMBER-FIELD-2.5, RC-NUMBER-FIELD-3.5: the arrows step exactly, from the shown text, and
// commit.
#[test]
fn arrows_step_exactly_and_commit() {
    let mut harness = harness(Some(d("0")), |value| {
        NumberField::new("Level", value).step(d("0.1"))
    });
    harness
        .get_by_role_and_label(Role::TextInput, "Level")
        .focus();
    harness.run();
    for _ in 0..3 {
        harness.key_press(Key::ArrowUp);
        harness.run();
    }
    assert_eq!(harness.state().value, Some(d("0.3")));
    assert_eq!(shown(&harness, "Level"), "0.3");
    assert_eq!(harness.state().commits, 3);
    harness.key_press(Key::ArrowDown);
    harness.run();
    assert_eq!(harness.state().value, Some(d("0.2")));
}

// RC-NUMBER-FIELD-2.5: the step buttons are named from the label, step, commit and stop at the
// ends.
#[test]
fn step_buttons_step_and_stop_at_the_ends() {
    let mut harness = harness(Some(d("5980")), |value| {
        NumberField::new("Level", value)
            .min(10)
            .max(6000)
            .step(10)
            .show_stepper(true)
    });
    harness
        .get_by_role_and_label(Role::Button, "Increase Level")
        .click();
    harness.run();
    assert_eq!(harness.state().value, Some(d("5990")));
    harness
        .get_by_role_and_label(Role::Button, "Increase Level")
        .click();
    harness.run();
    assert_eq!(harness.state().value, Some(d("6000")));
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Increase Level")
            .accesskit_node()
            .is_disabled()
    );
    harness
        .get_by_role_and_label(Role::Button, "Decrease Level")
        .click();
    harness.run();
    assert_eq!(harness.state().value, Some(d("5990")));
    assert_eq!(harness.state().commits, 3);
}

// RC-NUMBER-FIELD-3.2: by default a value outside the rules snaps onto them when read.
#[test]
fn snaps_into_range_and_onto_the_step() {
    let mut harness = harness(Some(d("100")), |value| {
        NumberField::new("Level", value).min(10).max(6000).step(10)
    });
    typed(&mut harness, "Level", "9000");
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().value, Some(d("6000")));
    typed(&mut harness, "Level", "1234");
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().value, Some(d("1230")));
}

// RC-NUMBER-FIELD-3.3, RC-NUMBER-FIELD-3.4: with Validate the value stays as typed (rounded to
// the scale) and reports.
#[test]
fn validate_keeps_and_reports() {
    let mut harness = harness(Some(d("100")), |value| {
        NumberField::new("Level", value)
            .min(10)
            .max(6000)
            .scale(2)
            .rounding(Rounding::Trunc)
            .commit_behavior(CommitBehavior::Validate)
    });
    typed(&mut harness, "Level", "9000.129");
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().value, Some(d("9000.12")));
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
    assert_eq!(
        harness.state().message.as_deref(),
        Some("Enter 6,000 or less.")
    );
}

// RC-NUMBER-FIELD-3.4: a caller's value off the scale reports a step mismatch.
#[test]
fn reports_a_value_off_the_scale() {
    let harness = harness(Some(d("1.234")), |value| {
        NumberField::new("Level", value).scale(2)
    });
    assert_eq!(
        harness.state().message.as_deref(),
        Some("Enter a value in steps of 0.01.")
    );
}

// RC-NUMBER-FIELD-4.2: a caller's error shows and makes the field invalid.
#[test]
fn caller_error_shows() {
    let harness = harness(Some(d("80")), |value| {
        NumberField::new("Port", value).error(Some("This port is taken."))
    });
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
    assert_eq!(
        harness.state().message.as_deref(),
        Some("This port is taken.")
    );
}

// RC-NUMBER-FIELD-4.3: a field the caller gives a committed value stays dirty until the caller
// moves it.
#[test]
fn dirty_against_the_committed_value() {
    let mut harness = harness(Some(d("5")), |value| {
        NumberField::new("Level", value).committed_value(Some(d("5")))
    });
    assert!(!harness.state().dirty);
    typed(&mut harness, "Level", "6");
    harness.key_press(Key::Enter);
    harness.run();
    assert!(harness.state().dirty);
    assert_eq!(harness.state().commits, 1);
}

// RC-NUMBER-FIELD-4.4: a disabled field refuses typing and steps but keeps its text.
#[test]
fn disabled_refuses_edits() {
    let mut harness = harness(Some(d("5")), |value| {
        NumberField::new("Level", value)
            .enabled(false)
            .show_stepper(true)
    });
    harness
        .get_by_role_and_label(Role::TextInput, "Level")
        .type_text("9");
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Increase Level")
        .click();
    harness.run();
    assert_eq!(shown(&harness, "Level"), "5");
    assert_eq!(harness.state().value, Some(d("5")));
    assert_eq!(harness.state().commits, 0);
}

/// Two fields' values and their commit counts.
#[derive(Default)]
struct Two {
    values: [Option<Decimal>; 2],
    commits: u32,
}

// RC-NUMBER-FIELD-1.2: each field keeps its own draft across frames.
#[test]
fn two_fields_keep_their_own_drafts() {
    let mut harness = Harness::new_ui_state(
        |ui, two: &mut Two| {
            for (index, value) in two.values.iter_mut().enumerate() {
                let edit = NumberField::new(format!("Level {}", index + 1), value).show(ui);
                two.commits += u32::from(edit.committed);
            }
        },
        Two {
            values: [Some(d("1")), Some(d("2"))],
            commits: 0,
        },
    );
    typed(&mut harness, "Level 1", "11");
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Level 2")
        .focus();
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Level 2")
        .type_text("2");
    harness.run();
    // Leaving the first field committed it; the second keeps its draft.
    assert_eq!(harness.state().values[0], Some(d("11")));
    assert_eq!(shown(&harness, "Level 2"), "22");
    assert_eq!(harness.state().values[1], Some(d("2")));
    assert_eq!(harness.state().commits, 1);
    for _ in 0..3 {
        harness.run();
    }
    assert_eq!(shown(&harness, "Level 2"), "22");
}

// RC-NUMBER-FIELD-4.4: a read-only field keeps its text and refuses edits and steps.
#[test]
fn read_only_refuses_edits() {
    let mut harness = harness(Some(d("5")), |value| {
        NumberField::new("Level", value)
            .read_only(true)
            .show_stepper(true)
    });
    typed(&mut harness, "Level", "9");
    harness.key_press(Key::Enter);
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Increase Level")
        .click();
    harness.run();
    assert_eq!(shown(&harness, "Level"), "5");
    assert_eq!(harness.state().value, Some(d("5")));
    assert_eq!(harness.state().commits, 0);
}

// RC-NUMBER-FIELD-2.1: a press outside the field reads the draft at once, so a button drawn
// before the field acts on the number typed; leaving then commits nothing more.
#[test]
fn a_button_above_the_field_reads_the_typed_number() {
    let mut harness = Harness::new_ui_state(
        |ui, (value, saved, commits): &mut (Option<Decimal>, Vec<Option<Decimal>>, u32)| {
            if ui.add(rusty_components::Button::new("Save")).clicked() {
                saved.push(*value);
            }
            let edit = NumberField::new("Amount", value)
                .committed_value(Some(Decimal::from(1)))
                .show(ui);
            *commits += u32::from(edit.committed);
        },
        (Some(d("1")), Vec::new(), 0),
    );
    typed(&mut harness, "Amount", "57");
    harness.get_by_role_and_label(Role::Button, "Save").click();
    harness.run();
    assert_eq!(harness.state().1, [Some(d("57"))]);
    assert_eq!(harness.state().0, Some(d("57")));
    assert_eq!(harness.state().2, 1, "one commit for one edit");
}

// RC-NUMBER-FIELD-2.1: a number assistive technology sets without moving focus becomes the value.
#[test]
fn a_number_set_without_focus_commits() {
    let mut harness = harness(Some(d("42")), |value| NumberField::new("Level", value));
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Level")
        .set_text_value_accesskit("7");
    harness.run();
    assert_eq!(harness.state().value, Some(d("7")));
    assert_eq!(harness.state().commits, 1);
}

// RC-NUMBER-FIELD-2.3: Escape puts a typed draft back first; with nothing typed it goes on and
// closes the dialog around the field.
#[test]
fn escape_without_a_draft_closes_the_dialog() {
    let mut harness = Harness::new_ui_state(
        |ui, (open, value): &mut (bool, Option<Decimal>)| {
            let _ = rusty_components::Dialog::new("settings")
                .title("Settings")
                .show(ui.ctx(), open, |ui, _| {
                    let _ = NumberField::new("Level", value).show(ui);
                });
        },
        (true, Some(d("5"))),
    );
    harness.run();
    typed(&mut harness, "Level", "7");
    harness.key_press(Key::Escape);
    harness.run();
    assert!(harness.state().0, "the first Escape drops the draft");
    assert_eq!(shown(&harness, "Level"), "5");
    harness.key_press(Key::Escape);
    harness.run();
    assert!(!harness.state().0, "the next closes the dialog");
}

// RC-NUMBER-FIELD-2.6: text the field writes itself leaves the caret at its end, so typing goes
// on where the reader sees it.
#[test]
fn the_caret_follows_rewritten_text() {
    let mut harness = harness(None, |value| NumberField::new("Level", value));
    let type_on = |harness: &mut Harness<'_, One>, text: &str| {
        harness
            .get_by_role_and_label(Role::TextInput, "Level")
            .type_text(text);
        harness.run();
    };
    typed(&mut harness, "Level", "99");
    harness.key_press(Key::ArrowUp);
    harness.run();
    type_on(&mut harness, "5");
    assert_eq!(shown(&harness, "Level"), "1005");
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().value, Some(d("1005")));
    assert_eq!(shown(&harness, "Level"), "1,005");
    type_on(&mut harness, ".5");
    assert_eq!(shown(&harness, "Level"), "1,005.5");
    harness.key_press(Key::Escape);
    harness.run();
    type_on(&mut harness, ".2");
    assert_eq!(shown(&harness, "Level"), "1,005.2");
    // A value from outside while the field has focus.
    harness.state_mut().value = Some(d("1234567"));
    harness.run();
    type_on(&mut harness, ".1");
    assert_eq!(shown(&harness, "Level"), "1,234,567.1");
}

// RC-NUMBER-FIELD-3.2, 3.3: a read value settles on the nearest value that keeps the bounds, the
// step and the scale together, which the field then accepts.
#[test]
fn settles_only_on_values_that_fit_the_scale() {
    type Build = fn(&mut Option<Decimal>) -> NumberField<'_>;
    let cases: [(Build, &str, &str); 4] = [
        (
            |v| NumberField::new("Level", v).step(d("0.25")).scale(1),
            "0.3",
            "0.5",
        ),
        (
            |v| NumberField::new("Level", v).min(d("0.5")).scale(0),
            "0",
            "1",
        ),
        (
            |v| NumberField::new("Level", v).max(d("9.75")).scale(1),
            "20",
            "9.7",
        ),
        (
            |v| {
                NumberField::new("Level", v)
                    .min(d("0.1"))
                    .step(d("0.3"))
                    .scale(0)
            },
            "2",
            "1",
        ),
    ];
    for (build, text, want) in cases {
        let mut harness = harness(None, build);
        typed(&mut harness, "Level", text);
        harness.key_press(Key::Enter);
        harness.run();
        assert_eq!(harness.state().value, Some(d(want)), "typed {text}");
        assert_eq!(harness.state().message, None, "typed {text}");
    }
}

// RC-NUMBER-FIELD-3.5: the arrows and an empty field's first step land on such values too.
#[test]
fn steps_only_onto_values_that_fit_the_scale() {
    let mut harness = harness(None, |value| {
        NumberField::new("Level", value)
            .min(d("0.25"))
            .step(d("0.25"))
            .scale(1)
    });
    harness
        .get_by_role_and_label(Role::TextInput, "Level")
        .focus();
    harness.run();
    for want in ["0.5", "1", "1.5"] {
        harness.key_press(Key::ArrowUp);
        harness.run();
        assert_eq!(harness.state().value, Some(d(want)));
        assert_eq!(harness.state().message, None);
    }
}

// RC-NUMBER-FIELD-3.5: a step never moves a value the other way: past an end, or at it, nothing
// happens, and text that spells no number stays with its error.
#[test]
fn a_step_that_cannot_move_changes_nothing() {
    let mut harness = harness(Some(d("150")), |value| {
        NumberField::new("Level", value)
            .max(100)
            .commit_behavior(CommitBehavior::Validate)
    });
    harness
        .get_by_role_and_label(Role::TextInput, "Level")
        .focus();
    harness.run();
    harness.key_press(Key::ArrowUp);
    harness.run();
    assert_eq!(harness.state().value, Some(d("150")));
    assert_eq!(harness.state().commits, 0);
    harness.key_press(Key::ArrowDown);
    harness.run();
    assert_eq!(harness.state().value, Some(d("100")));

    typed(&mut harness, "Level", "abc");
    harness.key_press(Key::ArrowUp);
    harness.run();
    assert_eq!(shown(&harness, "Level"), "abc");
    assert_eq!(
        harness.state().message.as_deref(),
        Some("Enter a decimal number.")
    );
}

// RC-NUMBER-FIELD-2.5: a step button is disabled when no step that way is left, the bound lying
// off the grid included.
#[test]
fn a_step_button_is_disabled_at_the_last_step() {
    let mut harness = harness(Some(d("20")), |value| {
        NumberField::new("Level", value)
            .min(0)
            .max(25)
            .step(10)
            .show_stepper(true)
    });
    harness.run();
    let disabled = |name: &str| {
        harness
            .get_by_role_and_label(Role::Button, name)
            .accesskit_node()
            .is_disabled()
    };
    assert!(disabled("Increase Level"));
    assert!(!disabled("Decrease Level"));
}

// RC-NUMBER-FIELD-3.6: rules no number can meet say so, keep what was typed and step nowhere.
#[test]
fn rules_no_value_meets_say_so() {
    type Build = fn(&mut Option<Decimal>) -> NumberField<'_>;
    let builds: [Build; 2] = [
        |value| {
            NumberField::new("Level", value)
                .min(10)
                .max(1)
                .show_stepper(true)
        },
        |value| {
            NumberField::new("Level", value)
                .min(d("-2.5"))
                .step(3)
                .scale(0)
                .show_stepper(true)
        },
    ];
    for build in builds {
        let mut harness = harness(None, build);
        typed(&mut harness, "Level", "7");
        harness.key_press(Key::Enter);
        harness.run();
        harness.key_press(Key::ArrowUp);
        harness.run();
        assert_eq!(harness.state().value, Some(d("7")));
        assert_eq!(
            harness.state().message.as_deref(),
            Some(rusty_components::strings::DECIMAL_NO_VALUES)
        );
        for name in ["Increase Level", "Decrease Level"] {
            assert!(
                harness
                    .get_by_role_and_label(Role::Button, name)
                    .accesskit_node()
                    .is_disabled()
            );
        }
    }
}
