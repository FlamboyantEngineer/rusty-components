//! Behaviour of the select field over values of any type, and of pickers that build their options
//! only when needed, driven by role and label as a user would.

use std::{cell::Cell, rc::Rc};

use egui::{Color32, Key, Role};
use egui_kittest::Harness;
use rusty_components::{
    Combobox, LabelLayout, PickerOption, ValueOption, ValueSelect, ValueSelectResponse,
};

use super::drawing::fills_in;
use super::support::{Drive as _, names_of, page_of};

/// A type without a text of its own.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Finish {
    Matte,
    Gloss,
    Brushed(u8),
}

const FINISHES: [(Finish, &str); 3] = [
    (Finish::Matte, "Matte"),
    (Finish::Gloss, "Gloss"),
    (Finish::Brushed(2), "Brushed"),
];

fn page<'a, S: 'a>(
    state: S,
    show: impl Fn(&mut egui::Ui, &mut S) -> ValueSelectResponse + 'a,
) -> Harness<'a, (S, u32)> {
    page_of((state, 0), move |ui, (state, changes)| {
        let select = show(ui, state);
        assert_eq!(select.changed, select.response.changed(), "both tell alike");
        *changes += u32::from(select.changed);
    })
}

fn trigger<S>(harness: &Harness<'_, S>, label: &str) -> String {
    harness.value_of(Role::ComboBox, label).unwrap_or_default()
}

// RC-SELECT-FIELD-11.1: a value of any type is chosen by its label, and one that no option has
// shows the placeholder.
#[test]
fn chooses_a_value_of_any_type() {
    let mut harness = page(Finish::Gloss, |ui, finish| {
        ValueSelect::single("Finish", finish)
            .options(FINISHES)
            .show(ui)
    });
    harness.run();
    assert_eq!(trigger(&harness, "Finish"), "Gloss");
    harness.click(Role::ComboBox, "Finish").run();
    assert_eq!(
        names_of(&harness, Role::ListBoxOption),
        ["Matte", "Gloss", "Brushed"]
    );
    assert_eq!(
        harness.is_selected(Role::ListBoxOption, "Gloss"),
        Some(true)
    );
    harness.click(Role::ListBoxOption, "Brushed").run();
    assert_eq!(*harness.state(), (Finish::Brushed(2), 1));
    assert_eq!(trigger(&harness, "Finish"), "Brushed");
    harness.state_mut().0 = Finish::Brushed(9);
    harness.run();
    assert_eq!(trigger(&harness, "Finish"), "Select an option");
}

// RC-SELECT-FIELD-11.2: an optional value can be cleared, and several are toggled in the order
// picked.
#[test]
fn chooses_none_or_several() {
    let mut harness = page(Some(Finish::Matte), |ui, finish| {
        ValueSelect::optional("Finish", finish)
            .options(FINISHES)
            .empty_label("As delivered")
            .show(ui)
    });
    harness.run();
    harness.click(Role::ComboBox, "Finish").run();
    harness.click(Role::ListBoxOption, "As delivered").run();
    assert_eq!(*harness.state(), (None, 1));

    let mut harness = page(vec![Finish::Gloss], |ui, finishes| {
        ValueSelect::multiple("Finish", finishes)
            .options(FINISHES)
            .show(ui)
    });
    harness.run();
    harness.click(Role::ComboBox, "Finish").run();
    harness.click(Role::ListBoxOption, "Matte").run();
    assert_eq!(harness.state().0, [Finish::Gloss, Finish::Matte]);
    harness.click(Role::ListBoxOption, "Gloss").run();
    assert_eq!(harness.state().0, [Finish::Matte]);
}

// RC-SELECT-FIELD-11.2, RC-COMBOBOX-2.8: a long list starts with a search box, and an option can have a heading and
// a color.
#[test]
fn a_long_list_is_searched() {
    let red = Color32::from_rgb(200, 30, 30);
    let mut harness = page(0_usize, move |ui, part| {
        let options = (0..40).map(|at| {
            let option = ValueOption::new(at, format!("Part {at}")).swatch(red);
            option.section(if at < 20 { "First" } else { "Second" })
        });
        ValueSelect::single("Part", part)
            .options(options)
            .label_layout(LabelLayout::ControlOnly)
            .show(ui)
    });
    harness.run();
    assert_eq!(fills_in(&harness, red).len(), 1, "the color of the choice");
    harness.focus(Role::ComboBox, "Part").run();
    harness.press(Key::ArrowDown).run();
    assert!(harness.shows_label("First"));
    let search = "Filter Part";
    harness.type_in(Role::TextInput, search, "37").run();
    assert_eq!(names_of(&harness, Role::ListBoxOption), ["Part 37"]);
    harness.press(Key::Enter).run();
    assert_eq!(*harness.state(), (37, 1));
}

/// The option of a part of thousands.
fn part(at: u32) -> ValueOption<u32> {
    ValueOption::new(at, format!("Part {at}"))
}

// RC-SELECT-FIELD-11.3: the options of a long list are built only while it is open or is being
// opened, and the chosen one is named without them.
#[test]
fn options_are_built_when_needed() {
    let built = Rc::new(Cell::new(0));
    let count = Rc::clone(&built);
    let mut harness = page(Some(4321_u32), move |ui, chosen| {
        ValueSelect::optional("Part", chosen)
            .options_with(
                |at| part(*at),
                || {
                    count.set(count.get() + 1);
                    (0..5000).map(part).collect()
                },
            )
            .full_width(true)
            .show(ui)
    });
    harness.run();
    let trigger_at = harness.rect_of(Role::ComboBox, "Part").center();
    harness.hover_at(trigger_at);
    harness.run();
    harness.focus(Role::ComboBox, "Part").run();
    assert_eq!(built.get(), 0, "neither the pointer nor the focus builds");
    assert_eq!(trigger(&harness, "Part"), "Part 4321");
    for opens in [Key::ArrowDown, Key::Escape] {
        harness.press(opens).run();
    }
    assert!(built.replace(0) > 0);
    harness.run_steps(3);
    assert_eq!(built.get(), 0, "a closed list builds nothing");
    harness.click(Role::ComboBox, "Part").run();
    let chosen = harness.is_selected(Role::ListBoxOption, "Part 4321");
    assert_eq!(chosen, Some(true));
    harness
        .type_in(Role::TextInput, "Filter Part", "4999")
        .run();
    harness.click(Role::ListBoxOption, "Part 4999").run();
    assert_eq!(*harness.state(), (Some(4999), 1));
    assert_eq!(trigger(&harness, "Part"), "Part 4999");
    // RC-SELECT-FIELD-3.6: a letter opens the list, searched for it, at the first match.
    harness.type_in(Role::ComboBox, "Part", "7").run();
    assert!(harness.shows(Role::ListBoxOption, "Part 7"));
    harness.press(Key::Enter).run();
    assert_eq!(*harness.state(), (Some(7), 2));
    // A chosen value that the options lack keeps its name.
    harness.state_mut().0 = Some(9999);
    harness.click(Role::ComboBox, "Part").run();
    assert_eq!(trigger(&harness, "Part"), "Part 9999");
}

// RC-COMBOBOX-2.9: a combobox builds its options as the reader types or opens the list, and shows
// the known option until then.
#[test]
fn a_combobox_builds_its_options_when_needed() {
    let built = Rc::new(Cell::new(0));
    let count = Rc::clone(&built);
    let option = |at: u32| PickerOption::new(at.to_string(), format!("Part {at}"));
    let mut harness = page_of(Some("4321".to_owned()), move |ui, chosen| {
        let known: Option<PickerOption> = chosen
            .as_ref()
            .and_then(|id: &String| id.parse().ok())
            .map(option);
        Combobox::single("part", chosen)
            .label("Part")
            .known_options(known)
            .default_items_with(|| {
                count.set(count.get() + 1);
                (0..5000).map(|at| option(at).into()).collect()
            })
            .show(ui);
    });
    harness.run();
    harness.focus(Role::EditableComboBox, "Part").run();
    let text =
        |harness: &Harness<'_, Option<String>>| harness.value_of(Role::EditableComboBox, "Part");
    assert_eq!(text(&harness).as_deref(), Some("Part 4321"));
    assert_eq!(built.get(), 0);
    harness.press_with(egui::Modifiers::COMMAND, Key::A).run();
    harness
        .type_in(Role::EditableComboBox, "Part", "Part 4999")
        .run();
    assert_eq!(names_of(&harness, Role::ListBoxOption), ["Part 4999"]);
    harness.press(Key::ArrowDown).run();
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().as_deref(), Some("4999"));
    built.set(0);
    harness.run_steps(3);
    assert_eq!(built.get(), 0);
    harness.click(Role::Button, "Show suggestions").run();
    assert!(harness.shows(Role::ListBoxOption, "Part 4999"));
}

// RC-SELECT-FIELD-11.1: a multiple value that no option has shows as an "Unlisted value" chip,
// never as an internal id, and its Remove button takes it out.
#[test]
fn rc_select_field_11_1_an_unlisted_chip_says_so() {
    let mut harness = page(vec![Finish::Gloss, Finish::Brushed(9)], |ui, finishes| {
        ValueSelect::multiple("Finish", finishes)
            .options([(Finish::Matte, "Matte"), (Finish::Gloss, "Gloss")])
            .show(ui)
    });
    harness.run();
    let buttons = names_of(&harness, Role::Button);
    assert!(buttons.contains(&"Remove Gloss".to_owned()), "{buttons:?}");
    assert!(
        buttons.contains(&"Remove Unlisted value".to_owned()),
        "{buttons:?}"
    );
    assert!(
        buttons.iter().all(|name| !name.contains('\u{2}')),
        "{buttons:?}"
    );
    harness.click(Role::Button, "Remove Unlisted value").run();
    assert_eq!(harness.state().0, [Finish::Gloss]);
}
