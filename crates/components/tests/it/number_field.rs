//! Behaviour of the number field, driven through its accessibility tree as a user would: by role
//! and label, typing, keys, paste and the step buttons.

use egui::{Event, Key, Role, accesskit::Action};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    CommitBehavior, Decimal, NumberField, Rounding, Size, Stepper, ValidationStatus,
};

use super::assistive::{ask, reach};
use super::drawing::{painted_rects, painted_texts};
use super::support::Drive as _;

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
    harness.focus(Role::SpinButton, label).run();
    harness.press_with(egui::Modifiers::COMMAND, Key::A).run();
    harness.type_in(Role::SpinButton, label, text).run();
}

fn shown<S>(harness: &Harness<'_, S>, label: &str) -> String {
    harness
        .value_of(Role::SpinButton, label)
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
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value, Some(d("1500")));
    assert_eq!(harness.state().commits, 1);
    assert_eq!(shown(&harness, "Level"), "1,500");
    assert!(harness.has_focus(Role::SpinButton, "Level"));
    harness.press(Key::Enter).run();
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
    harness.press(Key::Tab).run();
    assert_eq!(harness.state().value, Some(d("2.5")));
    assert_eq!(harness.state().commits, 1);
}

// RC-NUMBER-FIELD-2.1: Control+Enter reads the draft and leaves the key to the submit.
#[test]
fn control_enter_reads_the_draft_for_the_submit() {
    let mut harness = harness(Some(d("1")), |value| NumberField::new("Level", value));
    typed(&mut harness, "Level", "4");
    harness
        .press_with(egui::Modifiers::COMMAND, Key::Enter)
        .run();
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
    harness.press(Key::Enter).run();
    assert_eq!(shown(&harness, "Level"), "-");
    assert_eq!(harness.state().value, Some(d("7")));
    assert_eq!(harness.state().commits, 0);
    harness.type_in(Role::SpinButton, "Level", "3.").run();
    assert_eq!(shown(&harness, "Level"), "-3.");
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value, Some(d("-3")));
}

// RC-NUMBER-FIELD-2.2: digits grouped as no one writes them are refused, not read as another
// number.
#[test]
fn odd_grouping_is_unreadable() {
    let mut harness = harness(Some(d("7")), |value| NumberField::new("Level", value));
    typed(&mut harness, "Level", "1,5");
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value, Some(d("7")));
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
}

// RC-NUMBER-FIELD-2.3: Escape puts the value's text back and keeps focus.
#[test]
fn escape_discards_the_draft() {
    let mut harness = harness(Some(d("42")), |value| NumberField::new("Level", value));
    typed(&mut harness, "Level", "99");
    harness.press(Key::Escape).run();
    assert_eq!(shown(&harness, "Level"), "42");
    assert!(harness.has_focus(Role::SpinButton, "Level"));
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().commits, 0);
}

// RC-NUMBER-FIELD-2.8: a caller sees the number while it is typed, settled by the rules, and the
// value again once the draft is gone.
#[test]
fn a_typed_number_is_known_before_it_is_read() {
    type State = (Option<Decimal>, Option<Option<Decimal>>);
    let mut harness = Harness::new_ui_state(
        |ui, (value, typed): &mut State| {
            let edit = NumberField::new("Level", value).max(100).show(ui);
            *typed = edit.typed.ok();
        },
        (Some(d("42")), None),
    );
    harness.run();
    assert_eq!(harness.state().1, Some(Some(d("42"))));
    typed(&mut harness, "Level", "7");
    assert_eq!(*harness.state(), (Some(d("42")), Some(Some(d("7")))));
    typed(&mut harness, "Level", "700");
    assert_eq!(*harness.state(), (Some(d("42")), Some(Some(d("100")))));
    typed(&mut harness, "Level", "-");
    assert_eq!(*harness.state(), (Some(d("42")), None));
    assert_eq!(shown(&harness, "Level"), "-");
    harness.press(Key::Escape).run();
    assert_eq!(*harness.state(), (Some(d("42")), Some(Some(d("42")))));
}

// RC-NUMBER-FIELD-2.4: a pasted number is read like typed text.
#[test]
fn paste_is_read_like_typing() {
    let mut harness = harness(Some(d("1")), |value| NumberField::new("Level", value));
    harness.focus(Role::SpinButton, "Level").run();
    harness.press_with(egui::Modifiers::COMMAND, Key::A).run();
    harness.event(Event::Paste(" 6,000.25 ".to_owned()));
    harness.run();
    harness.press(Key::Enter).run();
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
    harness.focus(Role::SpinButton, "Level").run();
    for _ in 0..3 {
        harness.press(Key::ArrowUp).run();
    }
    assert_eq!(harness.state().value, Some(d("0.3")));
    assert_eq!(shown(&harness, "Level"), "0.3");
    assert_eq!(harness.state().commits, 3);
    harness.press(Key::ArrowDown).run();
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
    harness.click(Role::Button, "Increase Level").run();
    assert_eq!(harness.state().value, Some(d("5990")));
    harness.click(Role::Button, "Increase Level").run();
    assert_eq!(harness.state().value, Some(d("6000")));
    assert!(harness.is_disabled(Role::Button, "Increase Level"));
    harness.click(Role::Button, "Decrease Level").run();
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
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value, Some(d("6000")));
    typed(&mut harness, "Level", "1234");
    harness.press(Key::Enter).run();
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
    harness.press(Key::Enter).run();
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
    harness.press(Key::Enter).run();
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
    harness.focus(Role::SpinButton, "Level").run();
    harness.event(egui::Event::Text("9".to_owned()));
    harness.run();
    harness.click(Role::Button, "Increase Level").run();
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
    harness.focus(Role::SpinButton, "Level 2").run();
    harness.type_in(Role::SpinButton, "Level 2", "2").run();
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
    harness.press(Key::Enter).run();
    harness.click(Role::Button, "Increase Level").run();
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
    harness.click(Role::Button, "Save").run();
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
        .get_by_role_and_label(Role::SpinButton, "Level")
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
    harness.press(Key::Escape).run();
    assert!(harness.state().0, "the first Escape drops the draft");
    assert_eq!(shown(&harness, "Level"), "5");
    harness.press(Key::Escape).run();
    assert!(!harness.state().0, "the next closes the dialog");
}

// RC-NUMBER-FIELD-2.6: text the field writes itself leaves the caret at its end, so typing goes
// on where the reader sees it.
#[test]
fn the_caret_follows_rewritten_text() {
    let mut harness = harness(None, |value| NumberField::new("Level", value));
    let type_on = |harness: &mut Harness<'_, One>, text: &str| {
        harness.type_in(Role::SpinButton, "Level", text).run();
    };
    typed(&mut harness, "Level", "99");
    harness.press(Key::ArrowUp).run();
    type_on(&mut harness, "5");
    assert_eq!(shown(&harness, "Level"), "1005");
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value, Some(d("1005")));
    assert_eq!(shown(&harness, "Level"), "1,005");
    type_on(&mut harness, ".5");
    assert_eq!(shown(&harness, "Level"), "1,005.5");
    harness.press(Key::Escape).run();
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
        harness.press(Key::Enter).run();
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
    harness.focus(Role::SpinButton, "Level").run();
    for want in ["0.5", "1", "1.5"] {
        harness.press(Key::ArrowUp).run();
        assert_eq!(harness.state().value, Some(d(want)));
        assert_eq!(harness.state().message, None);
    }
}

// RC-NUMBER-FIELD-3.5: fitting the scale may skip more raw steps than an integer can hold.
#[test]
fn arrows_skip_tiny_steps_that_do_not_fit() {
    let mut harness = harness(Some(Decimal::ZERO), |value| {
        NumberField::new("Level", value)
            .step(Decimal::from_scaled(1, 39))
            .scale(0)
    });
    harness.focus(Role::SpinButton, "Level").run();
    for (key, want) in [
        (Key::ArrowUp, "1"),
        (Key::ArrowDown, "0"),
        (Key::ArrowDown, "-1"),
    ] {
        harness.press(key).run();
        assert_eq!(shown(&harness, "Level"), want);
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
    harness.focus(Role::SpinButton, "Level").run();
    harness.press(Key::ArrowUp).run();
    assert_eq!(harness.state().value, Some(d("150")));
    assert_eq!(harness.state().commits, 0);
    harness.press(Key::ArrowDown).run();
    assert_eq!(harness.state().value, Some(d("100")));

    typed(&mut harness, "Level", "abc");
    harness.press(Key::ArrowUp).run();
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
    let disabled = |name: &str| harness.is_disabled(Role::Button, name);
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
        harness.press(Key::Enter).run();
        harness.press(Key::ArrowUp).run();
        assert_eq!(harness.state().value, Some(d("7")));
        assert_eq!(
            harness.state().message.as_deref(),
            Some(rusty_components::strings::DECIMAL_NO_VALUES)
        );
        for name in ["Increase Level", "Decrease Level"] {
            assert!(harness.is_disabled(Role::Button, name));
        }
    }
}

/// The filled rectangles painted in the last frame, inside shape lists too: box and fill.
fn filled_rects(harness: &Harness<'_, One>) -> Vec<(egui::Rect, egui::Color32)> {
    let rects = painted_rects(&harness.output().shapes).into_iter();
    rects.map(|rect| (rect.rect, rect.fill)).collect()
}

// RC-NUMBER-FIELD-1.3: one frame as tall as a control of its size; the input sits 8 px inside;
// with `show_stepper` square buttons (`height - 2px`) inside the frame on the surface fill, with a
// border toward the input, a hover fill, and the minus or plus glyph at the field's icon size.
#[test]
fn the_number_frame_and_its_stepper() {
    for size in [
        rusty_components::Size::Sm,
        rusty_components::Size::Md,
        rusty_components::Size::Lg,
    ] {
        let mut harness = harness(Some(d("12")), move |value| {
            NumberField::new("Amount", value)
                .show_stepper(true)
                .size(size)
        });
        harness.run();
        let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
        let tokens = theme.tokens;
        let height = size.control_height(tokens);
        let decrease = harness.rect_of(Role::Button, "Decrease Amount");
        let increase = harness.rect_of(Role::Button, "Increase Amount");
        for button in [decrease, increase] {
            assert!(
                (button.width() - (height - 2.0)).abs() < 0.01
                    && (button.height() - (height - 2.0)).abs() < 0.01,
                "{size:?}: square buttons: {button:?}"
            );
        }
        let frame = egui::Rect::from_min_max(
            decrease.min - egui::vec2(1.0, 1.0),
            increase.max + egui::vec2(1.0, 1.0),
        );
        assert!(
            (frame.height() - height).abs() < 0.01,
            "{size:?}: one control tall"
        );
        let fills = filled_rects(&harness);
        assert!(
            fills.contains(&(decrease, theme.surface()))
                && fills.contains(&(increase, theme.surface())),
            "{size:?}: the buttons are on the surface fill"
        );
        let borders: Vec<f32> = harness
            .output()
            .shapes
            .iter()
            .filter_map(|clipped| {
                if let egui::Shape::LineSegment { points, stroke } = &clipped.shape
                    && stroke.color == theme.border()
                    && (points[0].x - points[1].x).abs() < 0.01
                {
                    Some(points[0].x)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(
            borders,
            [decrease.right() + 0.5, increase.left() - 0.5],
            "{size:?}: a border toward the input"
        );
        let text = crate::drawing::painted_text(&harness, "12").rect;
        assert!(
            (text.left() - (decrease.right() + 1.0) - 8.0).abs() < 0.5,
            "{size:?}: the input's 8 px padding: {text:?} after {decrease:?}"
        );
        let icon = match size {
            rusty_components::Size::Xs | rusty_components::Size::Sm => tokens.icon_size_sm,
            rusty_components::Size::Md => tokens.icon_size_md,
            rusty_components::Size::Lg => tokens.icon_size_lg,
        };
        for (button, glyph) in [
            (decrease, rusty_components::Glyph::Minus),
            (increase, rusty_components::Glyph::Plus),
        ] {
            let inside: Vec<egui::epaint::ClippedShape> = harness
                .output()
                .shapes
                .iter()
                .filter(|clipped| button.contains_rect(clipped.shape.visual_bounding_rect()))
                .cloned()
                .collect();
            crate::drawing::assert_draws_glyph(
                &crate::drawing::outline(&inside, theme.text()),
                glyph,
                icon,
                theme.text(),
                &format!("{size:?} {glyph:?}"),
            );
        }
        harness
            .get_by_role_and_label(Role::Button, "Increase Amount")
            .hover();
        harness.run();
        assert!(
            filled_rects(&harness).contains(&(increase, theme.hover())),
            "{size:?}: a hover fill"
        );
    }
}

// RC-NUMBER-FIELD-4.1: the field draws the label, required marker, description and message line
// of the shared field, names the input by the label and describes it by the description and the
// message.
#[test]
fn the_number_field_is_a_whole_field() {
    let mut harness = harness(Some(d("5000")), |value| {
        NumberField::new("Amount", value)
            .required(true)
            .description("Whole euros only.")
            .error(Some("Too large."))
    });
    harness.run();
    harness.run();
    for text in ["Amount", "Whole euros only.", "Too large."] {
        crate::drawing::painted_text(&harness, text);
    }
    assert!(
        crate::drawing::painted_texts(&harness)
            .iter()
            .any(|text| text.text.contains('*')),
        "the required marker"
    );
    let input = harness.get_by_role_and_label(Role::SpinButton, "Amount");
    let description = input.accesskit_node().description().unwrap_or_default();
    assert!(
        description.contains("Whole euros only.") && description.contains("Too large."),
        "{description:?}"
    );
}

/// Presses the up arrow `times` in the field named `label` and returns the value.
fn arrowed_up(harness: &mut Harness<'_, One>, label: &str, times: usize) -> Option<Decimal> {
    harness.focus(Role::SpinButton, label).run();
    for _ in 0..times {
        harness.press(Key::ArrowUp).run();
    }
    harness.state().value
}

// RC-NUMBER-FIELD-3.1: the rules take a `Decimal` or an integer; with a step the values lie on a
// grid counted from `min`, or 0; without one the arrows add 1.
#[test]
fn rc_number_field_3_1_the_grid_of_the_step() {
    let mut from_min = harness(Some(d("3")), |value| {
        NumberField::new("Level", value)
            .min(d("3"))
            .max(100)
            .step(5)
    });
    assert_eq!(
        arrowed_up(&mut from_min, "Level", 2),
        Some(d("13")),
        "3, 8, 13"
    );
    let mut from_zero = harness(Some(d("5")), |value| {
        NumberField::new("Level", value).step(d("2.5"))
    });
    assert_eq!(
        arrowed_up(&mut from_zero, "Level", 1),
        Some(d("7.5")),
        "on 2.5's grid from 0"
    );
    let mut no_grid = harness(Some(d("2.25")), |value| NumberField::new("Level", value));
    assert_eq!(
        arrowed_up(&mut no_grid, "Level", 2),
        Some(d("4.25")),
        "adds 1 each time"
    );
    no_grid.press(Key::ArrowDown).run();
    assert_eq!(no_grid.state().value, Some(d("3.25")));
}

/// Clicks the button `label` with Shift held.
fn shift_click(harness: &mut Harness<'_, One>, label: &str) {
    let node = harness.get_by_role_and_label(Role::Button, label);
    node.click_modifiers(egui::Modifiers::SHIFT);
    harness.run();
}

fn length(value: &mut Option<Decimal>) -> NumberField<'_> {
    NumberField::new("Offset", value)
        .increment(1)
        .fine_increment(d("0.1"))
        .end_adornment("mm")
        .show_stepper(true)
}

fn angle(value: &mut Option<Decimal>) -> NumberField<'_> {
    NumberField::new("Angle", value)
        .increment(90)
        .fine_increment(5)
        .end_adornment("°")
        .show_stepper(true)
        .stepper(Stepper::Turn)
}

// RC-NUMBER-FIELD-5.1, RC-NUMBER-FIELD-5.2, RC-NUMBER-FIELD-5.5: a press moves the value from
// where it is, less far with Shift, and each press commits once.
#[test]
fn increments_move_from_the_value_and_finer_with_shift() {
    let mut harness = harness(Some(d("12.75")), length);
    harness.click(Role::Button, "Increase Offset").run();
    assert_eq!(harness.state().value, Some(d("13.75")));
    shift_click(&mut harness, "Increase Offset");
    assert_eq!(harness.state().value, Some(d("13.85")));
    shift_click(&mut harness, "Decrease Offset");
    harness.click(Role::Button, "Decrease Offset").run();
    assert_eq!(harness.state().value, Some(d("12.75")));
    assert_eq!(harness.state().commits, 4);

    harness.focus(Role::SpinButton, "Offset").run();
    harness.press(Key::ArrowUp).run();
    assert_eq!(harness.state().value, Some(d("13.75")));
    harness
        .press_with(egui::Modifiers::SHIFT, Key::ArrowDown)
        .run();
    assert_eq!(harness.state().value, Some(d("13.65")));
}

// RC-NUMBER-FIELD-5.1: a typed value is not rounded to the increment, and an end stops a press.
#[test]
fn increments_leave_typed_values_and_stop_at_the_ends() {
    let mut harness = harness(Some(d("5")), |value| length(value).max(6));
    typed(&mut harness, "Offset", "5.4321");
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value, Some(d("5.4321")));
    harness.click(Role::Button, "Increase Offset").run();
    assert_eq!(harness.state().value, Some(d("6")));
    assert!(harness.is_disabled(Role::Button, "Increase Offset"));
    assert!(!harness.is_disabled(Role::Button, "Decrease Offset"));
}

// RC-NUMBER-FIELD-5.2: without a finer increment Shift changes nothing.
#[test]
fn shift_steps_as_far_without_a_fine_increment() {
    let mut harness = harness(Some(d("5")), |value| {
        NumberField::new("Level", value).show_stepper(true)
    });
    shift_click(&mut harness, "Increase Level");
    assert_eq!(harness.state().value, Some(d("6")));
}

// RC-NUMBER-FIELD-5.4: counterclockwise is at the start and steps up, clockwise at the end and
// steps down.
#[test]
fn the_buttons_of_an_angle_turn_it() {
    let mut harness = harness(Some(d("0")), angle);
    let (left, right) = ("Turn Angle counterclockwise", "Turn Angle clockwise");
    let at = |harness: &Harness<'_, One>, label| {
        harness
            .get_by_role_and_label(Role::Button, label)
            .rect()
            .min
            .x
    };
    assert!(at(&harness, left) < at(&harness, right));
    harness.click(Role::Button, left).run();
    assert_eq!(harness.state().value, Some(d("90")));
    shift_click(&mut harness, left);
    assert_eq!(harness.state().value, Some(d("95")));
    harness.click(Role::Button, right).run();
    shift_click(&mut harness, right);
    assert_eq!(harness.state().value, Some(d("0")));
}

// RC-NUMBER-FIELD-5.3: the tooltip of a button says how far it goes and which way.
#[test]
fn a_step_button_says_how_far_it_goes() {
    assert_says(
        harness(Some(d("0")), length),
        "Decrease Offset",
        "Decrease Offset: \u{2212}1 mm, with Shift \u{2212}0.1 mm",
    );
    assert_says(
        harness(Some(d("0")), angle),
        "Turn Angle counterclockwise",
        "Turn Angle counterclockwise: +90°, with Shift +5°",
    );
}

/// Reads a sum in millimetres of terms such as `2in`.
fn millimetres(text: &str) -> Result<Decimal, String> {
    let mut sum = 0_i128;
    for term in text.split('+') {
        let (number, tenths) = match (term.strip_suffix("in"), term.strip_suffix("mm")) {
            (Some(number), _) => (number, 254),
            (None, Some(number)) => (number, 10),
            (None, None) => (term, 10),
        };
        let number: i128 = number.trim().parse().ok().ok_or("Not a length")?;
        sum += number * tenths;
    }
    Ok(Decimal::from_scaled(sum, 1))
}

// RC-NUMBER-FIELD-6.1: text that spells no decimal is the caller's to read, and its number takes
// the text's place; a plain decimal never reaches the caller.
#[test]
fn an_expression_commits_its_number() {
    let mut harness = harness(Some(d("1")), |value| {
        NumberField::new("Offset", value)
            .max(100)
            .expression(&millimetres)
    });
    typed(&mut harness, "Offset", "2in+3mm");
    assert_eq!(harness.state().value, Some(d("1")), "not before Enter");
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value, Some(d("53.8")));
    assert_eq!(shown(&harness, "Offset"), "53.8");
    assert_eq!(harness.state().commits, 1);
    // The rules hold for it too.
    typed(&mut harness, "Offset", "9in");
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value, Some(d("100")));
    // The caller knows no fractions, and is not asked.
    typed(&mut harness, "Offset", "0.25");
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value, Some(d("0.25")));
}

// RC-NUMBER-FIELD-6.2: what the caller refuses stays in the input with the caller's message.
#[test]
fn a_refused_expression_says_why() {
    let mut harness = harness(Some(d("1")), |value| {
        NumberField::new("Offset", value).expression(&millimetres)
    });
    typed(&mut harness, "Offset", "2 miles");
    assert_eq!(harness.state().message, None, "not while it is typed");
    harness.press(Key::Enter).run();
    let one = harness.state();
    assert_eq!((one.value, one.commits), (Some(d("1")), 0));
    assert_eq!(one.message.as_deref(), Some("Not a length"));
    assert_eq!(shown(&harness, "Offset"), "2 miles");
    // The next edit takes the error away, and leaving the field brings it back.
    typed(&mut harness, "Offset", "2in+");
    assert_eq!(harness.state().message, None);
    harness.press(Key::Tab).run();
    assert_eq!(harness.state().message.as_deref(), Some("Not a length"));
    harness.focus(Role::SpinButton, "Offset").run();
    let message = harness.state().message.as_deref();
    assert_eq!(message, Some("Not a length"), "until it is edited");
    assert_eq!(harness.state().value, Some(d("1")));
}

// RC-NUMBER-FIELD-6.3: the unit of the field makes place for those of the expression.
#[test]
fn the_unit_is_hidden_while_an_expression_is_typed() {
    let mut harness = harness(Some(d("1")), |value| {
        NumberField::new("Offset", value)
            .end_adornment("mm")
            .expression(&millimetres)
    });
    harness.run();
    let has_unit =
        |harness: &Harness<'_, One>| painted_texts(harness).iter().any(|text| text.text == "mm");
    assert!(has_unit(&harness));
    typed(&mut harness, "Offset", "2in");
    assert!(!has_unit(&harness));
    harness.press(Key::Enter).run();
    assert!(has_unit(&harness), "beside the result");
    assert_eq!(shown(&harness, "Offset"), "50.8");
    typed(&mut harness, "Offset", "3in");
    harness.press(Key::Escape).run();
    assert!(has_unit(&harness), "after Escape");
}

/// Rests the pointer on the button `label` and looks for its tooltip.
#[track_caller]
fn assert_says(mut harness: Harness<'_, One>, label: &str, hint: &str) {
    harness.get_by_role_and_label(Role::Button, label).hover();
    harness.run_steps(60);
    assert!(harness.query_by_label(hint).is_some(), "{hint}");
}

// RC-NUMBER-FIELD-4.5: the text input stays inside the frame of a small field, so a dense row
// takes no more height than the field shows.
#[test]
fn a_small_field_is_no_taller_than_its_control() {
    let harness = harness(Some(d("1")), |value| {
        NumberField::new("Offset", value)
            .size(Size::Sm)
            .show_stepper(true)
    });
    let input = harness.get_by_role_and_label(Role::SpinButton, "Offset");
    let button = harness.get_by_role_and_label(Role::Button, "Increase Offset");
    // The button is inside the frame's line of one point.
    assert!(
        input.rect().max.y <= button.rect().max.y + 1.0,
        "{:?} reaches out of {:?}",
        input.rect(),
        button.rect()
    );
}

// RC-NUMBER-FIELD-2.7: assistive technology reads the number and its bounds, steps it and sets it.
#[test]
fn assistive_technology_steps_the_number() {
    let mut harness = harness(Some(Decimal::from(250)), |value| {
        NumberField::new("Level", value).min(10).max(6000).step(10)
    });
    harness.run();
    let level = |harness: &Harness<'_, One>| {
        let shown = reach(harness, Role::SpinButton, "Level");
        (harness.value_of(Role::SpinButton, "Level"), shown)
    };
    let shows = |text: &str, number: f64| {
        let reach = [number, 10.0, 6000.0, 10.0].map(Some);
        (Some(text.to_owned()), reach)
    };
    assert_eq!(level(&harness), shows("250", 250.0));
    ask(
        &mut harness,
        Role::SpinButton,
        "Level",
        Action::Increment,
        None,
    );
    assert_eq!(level(&harness), shows("260", 260.0));
    ask(
        &mut harness,
        Role::SpinButton,
        "Level",
        Action::Decrement,
        None,
    );
    ask(
        &mut harness,
        Role::SpinButton,
        "Level",
        Action::Decrement,
        None,
    );
    assert_eq!(level(&harness), shows("240", 240.0));
    ask(
        &mut harness,
        Role::SpinButton,
        "Level",
        Action::SetValue,
        Some(1503.0),
    );
    assert_eq!(level(&harness), shows("1,500", 1500.0));
    assert_eq!(harness.state().value, Some(Decimal::from(1500)));
    assert_eq!(harness.state().commits, 4);
}
