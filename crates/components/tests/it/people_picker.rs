//! Behaviour of the people picker, driven through its accessibility tree by role and label, with
//! keys and clicks as a user would.

use egui::{Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{PeoplePicker, PickerPerson};

fn directory() -> Vec<PickerPerson> {
    vec![
        PickerPerson::new("u1", "Ada Park").description("ada@example.com"),
        PickerPerson::new("u2", "Ben Ortiz").description("Design"),
        PickerPerson::new("u3", "Chloe Ng").description("Research"),
        PickerPerson::new("u5", "Chris Vale")
            .description("Support")
            .disabled(true, Some("Account inactive")),
        PickerPerson::group("g1", "Design team").description("6 members"),
    ]
}

#[derive(Default)]
struct State {
    one: Option<String>,
    many: Vec<String>,
    multiple: bool,
    /// The query the harness searched for, and every query asked.
    asked: Vec<String>,
    results: Vec<PickerPerson>,
}

fn picker(multiple: bool, one: Option<&str>, many: &[&str]) -> Harness<'static, State> {
    Harness::new_ui_state(
        |ui, state: &mut State| {
            let me = directory()[0].clone();
            let recent = [directory()[2].clone(), directory()[4].clone(), me.clone()];
            let picker = if state.multiple {
                PeoplePicker::multiple("People", &mut state.many)
            } else {
                PeoplePicker::single("People", &mut state.one)
            };
            let response = picker
                .current_user(me)
                .recent(recent)
                .results(state.results.clone())
                .show(ui);
            if response.query_changed {
                // The harness searches at once.
                let needle = response.query.to_lowercase();
                state.results = directory()
                    .into_iter()
                    .filter(|person| person.name.to_lowercase().contains(&needle))
                    .collect();
                state.asked.push(response.query);
            }
        },
        State {
            one: one.map(str::to_owned),
            many: many.iter().map(|id| (*id).to_owned()).collect(),
            multiple,
            ..State::default()
        },
    )
}

fn open(harness: &mut Harness<'_, State>) {
    harness
        .get_by_role_and_label(Role::ComboBox, "People")
        .focus();
    harness.run();
    harness.key_press(Key::ArrowDown);
    harness.run();
    harness.run();
}

fn options(harness: &Harness<'_, State>) -> Vec<String> {
    harness
        .query_all_by_role(Role::ListBoxOption)
        .filter_map(|node| node.accesskit_node().label())
        .collect()
}

/// RC-PEOPLE-PICKER-3.2, RC-PEOPLE-PICKER-3.3: before a search the list starts with the current
/// user, marked "(you)", then recent people once each under "Recent".
#[test]
fn lists_you_and_recent_people_before_a_search() {
    let mut harness = picker(false, None, &[]);
    open(&mut harness);
    assert_eq!(
        options(&harness),
        [
            "Ada Park (you) ada@example.com",
            "Chloe Ng Research",
            "Design team 6 members",
        ]
    );
    harness.get_by_role_and_label(Role::Heading, "Recent");
}

/// RC-PEOPLE-PICKER-3.1, RC-PEOPLE-PICKER-2.3: typing searches through the caller; a disabled
/// person shows the reason and cannot be picked.
#[test]
fn searches_as_the_reader_types() {
    let mut harness = picker(false, None, &[]);
    harness
        .get_by_role_and_label(Role::ComboBox, "People")
        .focus();
    harness.run();
    harness
        .get_by_role_and_label(Role::ComboBox, "People")
        .type_text("ch");
    harness.run();
    harness.run();
    assert_eq!(harness.state().asked.last().map(String::as_str), Some("ch"));
    assert_eq!(
        options(&harness),
        ["Chloe Ng Research", "Chris Vale Account inactive"]
    );
    let disabled =
        harness.get_by_role_and_label(Role::ListBoxOption, "Chris Vale Account inactive");
    assert!(disabled.accesskit_node().is_disabled());
    harness
        .get_by_role_and_label(Role::ListBoxOption, "Chloe Ng Research")
        .click();
    harness.run();
    harness.run();
    assert_eq!(harness.state().one.as_deref(), Some("u3"));
    assert_eq!(
        harness
            .get_by_role_and_label(Role::ComboBox, "People")
            .accesskit_node()
            .value()
            .as_deref(),
        Some("Chloe Ng")
    );
}

/// RC-PEOPLE-PICKER-1.2, RC-PEOPLE-PICKER-3.1: a multiple picker shows chips; a person learned
/// from a search keeps their name after later results leave them out.
#[test]
fn multiple_people_as_chips() {
    let mut harness = picker(true, None, &["u2"]);
    // Ben is known from no source yet: the chip shows the id.
    harness.get_by_label("u2");
    let input = |harness: &mut Harness<'_, State>, text: &str| {
        harness
            .get_by_role_and_label(Role::ComboBox, "People")
            .type_text(text);
        harness.run();
        harness.run();
    };
    harness
        .get_by_role_and_label(Role::ComboBox, "People")
        .focus();
    harness.run();
    input(&mut harness, "ada");
    harness
        .get_by_role_and_label(Role::ListBoxOption, "Ada Park (you) ada@example.com")
        .click();
    harness.run();
    harness.run();
    assert_eq!(harness.state().many, ["u2", "u1"]);
    harness.get_by_label("Ada Park");
    // A search that returns Ben teaches his name, which stays once results leave him out.
    input(&mut harness, "ben");
    harness.get_by_label("Ben Ortiz");
    input(&mut harness, "xyz");
    assert_eq!(harness.state().results, Vec::<PickerPerson>::new());
    harness.get_by_label("Ben Ortiz");
}
