//! Behaviour of the people picker, driven through its accessibility tree by role and label, with
//! keys and clicks as a user would.

use egui::{Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{PeoplePicker, PickerPerson};

use super::support::{Drive as _, names_of};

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
    harness.focus(Role::EditableComboBox, "People").run();
    harness.press(Key::ArrowDown).run();
    harness.run();
}

/// RC-PEOPLE-PICKER-3.2, RC-PEOPLE-PICKER-3.3: before a search the list starts with the current
/// user, marked "(you)", then recent people once each under "Recent".
#[test]
fn lists_you_and_recent_people_before_a_search() {
    let mut harness = picker(false, None, &[]);
    open(&mut harness);
    assert_eq!(
        names_of(&harness, Role::ListBoxOption),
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
    harness.focus(Role::EditableComboBox, "People").run();
    harness
        .type_in(Role::EditableComboBox, "People", "ch")
        .run();
    harness.run();
    assert_eq!(harness.state().asked.last().map(String::as_str), Some("ch"));
    assert_eq!(
        names_of(&harness, Role::ListBoxOption),
        ["Chloe Ng Research", "Chris Vale Account inactive"]
    );
    let disabled =
        harness.get_by_role_and_label(Role::ListBoxOption, "Chris Vale Account inactive");
    assert!(disabled.accesskit_node().is_disabled());
    harness
        .click(Role::ListBoxOption, "Chloe Ng Research")
        .run();
    harness.run();
    assert_eq!(harness.state().one.as_deref(), Some("u3"));
    assert_eq!(
        harness
            .value_of(Role::EditableComboBox, "People")
            .as_deref(),
        Some("Chloe Ng")
    );
}

/// RC-PEOPLE-PICKER-3.1: a person an earlier search returned keeps their name when the caller
/// chooses them later, up to the last 1,000 people; a chosen one is never forgotten.
#[test]
fn people_of_earlier_searches_keep_their_names() {
    let mut harness = picker(true, None, &[]);
    let people = |range: std::ops::Range<u32>| -> Vec<PickerPerson> {
        range
            .map(|at| PickerPerson::new(format!("p{at}"), format!("Person {at}")))
            .collect()
    };
    let set = |harness: &mut Harness<'_, State>, results: Vec<PickerPerson>, chosen: &str| {
        harness.state_mut().results = results;
        harness.state_mut().many = vec![chosen.to_owned()];
        harness.run_steps(2);
    };
    set(&mut harness, people(0..1), "p0");
    set(&mut harness, people(1..2), "p0");
    set(&mut harness, people(2..3), "p1");
    harness.get_by_label("Person 1");
    set(&mut harness, people(3..1000), "p0");
    harness.get_by_label("Person 0");
    // Two more push out the two returned longest ago that are not chosen.
    set(&mut harness, people(1000..1002), "p0");
    harness.get_by_label("Person 0");
    set(&mut harness, Vec::new(), "p3");
    harness.get_by_label("Person 3");
    set(&mut harness, Vec::new(), "p1");
    harness.get_by_label("p1");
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
            .type_in(Role::EditableComboBox, "People", text)
            .run();
        harness.run();
    };
    harness.focus(Role::EditableComboBox, "People").run();
    input(&mut harness, "ada");
    harness
        .click(Role::ListBoxOption, "Ada Park (you) ada@example.com")
        .run();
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

/// The side of the filled square painted under the text `initials`.
fn avatar_under(harness: &Harness<'_, State>, initials: &str) -> f32 {
    let at = crate::drawing::painted_text(harness, initials)
        .rect
        .center();
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Rect(rect) = &clipped.shape
                && rect.rect.contains(at)
                && (rect.rect.width() - rect.rect.height()).abs() < 0.01
            {
                Some(rect.rect.width())
            } else {
                None
            }
        })
        .fold(f32::INFINITY, f32::min)
}

/// RC-PEOPLE-PICKER-2.1: each option shows the person's avatar (`xs`, `sm` or `md` for a `sm`, `md`
/// or `lg` picker), their name and description, and is named by them.
#[test]
fn options_show_avatar_name_and_description() {
    for (size, side) in [
        (rusty_components::Size::Sm, 20.0),
        (rusty_components::Size::Md, 24.0),
        (rusty_components::Size::Lg, 32.0),
    ] {
        let mut harness = Harness::new_ui_state(
            move |ui, state: &mut State| {
                let _shown = PeoplePicker::single("People", &mut state.one)
                    .size(size)
                    .recent(directory())
                    .show(ui);
            },
            State::default(),
        );
        open(&mut harness);
        harness.get_by_role_and_label(Role::ListBoxOption, "Ben Ortiz Design");
        crate::drawing::painted_text(&harness, "Ben Ortiz");
        crate::drawing::painted_text(&harness, "Design");
        let drawn = avatar_under(&harness, "BO");
        assert!((drawn - side).abs() < 0.01, "{size:?}: a {drawn} px avatar");
    }
}

/// RC-PEOPLE-PICKER-2.2: a group is drawn with the group glyph and its name in italics, on the row
/// and on the chip.
#[test]
fn groups_draw_their_glyph_and_italic_name() {
    let mut harness = picker(true, None, &["g1"]);
    harness.run();
    harness.run();
    let chip = harness.rect_of(Role::Label, "Design team");
    let painted = crate::drawing::painted_texts(&harness);
    let on_chip = painted
        .iter()
        .find(|text| text.text == "Design team" && chip.contains_rect(text.rect));
    assert!(
        on_chip.is_some_and(|text| text.format.italics),
        "the chip's name is italic"
    );
    let assert_group_glyph =
        |harness: &Harness<'_, State>, within: egui::Rect, glyph_side: f32, what: &str| {
            let inside: Vec<egui::epaint::ClippedShape> = harness
                .output()
                .shapes
                .iter()
                .filter(|clipped| {
                    !matches!(clipped.shape, egui::Shape::Text(_) | egui::Shape::Rect(_))
                        && within.contains_rect(clipped.shape.visual_bounding_rect())
                })
                .cloned()
                .collect();
            let color = inside.iter().find_map(|clipped| {
                if let egui::Shape::Path(path) = &clipped.shape
                    && let egui::epaint::ColorMode::Solid(color) = path.stroke.color
                {
                    Some(color)
                } else {
                    None
                }
            });
            let Some(color) = color else {
                panic!("{what}: a glyph is drawn in {within:?}");
            };
            crate::drawing::assert_draws_glyph(
                &crate::drawing::outline(&inside, color),
                rusty_components::Glyph::Users,
                glyph_side,
                color,
                what,
            );
        };
    // The glyph takes 60% of the avatar: 16 px on a chip, 24 px on a row of a medium picker.
    assert_group_glyph(&harness, chip, 16.0 * 0.6, "the chip");
    open(&mut harness);
    let row = harness.rect_of(Role::ListBoxOption, "Design team 6 members");
    let in_row = crate::drawing::painted_texts(&harness)
        .into_iter()
        .find(|text| text.text == "Design team" && row.contains_rect(text.rect));
    assert!(
        in_row.is_some_and(|text| text.format.italics),
        "the row's name is italic"
    );
    assert_group_glyph(&harness, row, 24.0 * 0.6, "the row");
}

// RC-PEOPLE-PICKER-3.6: the copy of a person a search returned names them everywhere.
#[test]
fn a_searched_person_shows_the_newest_name() {
    let mut harness = Harness::new_ui_state(
        |ui, (chosen, results): &mut (Vec<String>, Vec<PickerPerson>)| {
            let _ = PeoplePicker::multiple("People", chosen)
                .known_people([PickerPerson::new("u3", "Old name")])
                .results(results.clone())
                .show(ui);
        },
        (vec!["u3".to_owned()], Vec::new()),
    );
    harness.run();
    assert!(harness.query_all_by_label_contains("Old name").count() > 0);
    harness.state_mut().1 = vec![PickerPerson::new("u3", "New name")];
    harness.run();
    harness.focus(Role::EditableComboBox, "People").run();
    harness.press(Key::ArrowDown).run();
    assert!(harness.query_all_by_label_contains("New name").count() > 1);
    assert_eq!(harness.query_all_by_label_contains("Old name").count(), 0);
}

// RC-PEOPLE-PICKER-2.1, RC-PEOPLE-PICKER-2.3: a person without a description, or with a blank
// one, is one line tall; a blank reason leaves a disabled person their description.
#[test]
fn a_person_without_a_description_is_one_line_tall() {
    let mut harness = Harness::new_ui_state(
        |ui, chosen: &mut Option<String>| {
            PeoplePicker::single("Owner", chosen)
                .recent([
                    PickerPerson::new("u1", "Ada Park").description("Design"),
                    PickerPerson::new("u2", "Ben Ortiz"),
                    PickerPerson::new("u3", "Chloe Ng").description(" "),
                    PickerPerson::new("u4", "Dev Raman")
                        .description("Support")
                        .disabled(true, Some("")),
                ])
                .show(ui);
        },
        None,
    );
    harness.run();
    harness.click(Role::Button, "Show suggestions").run();
    harness.run();
    let height = |name: &str| harness.rect_of(Role::ListBoxOption, name).height();
    let line = height("Ben Ortiz");
    assert_eq!(height("Chloe Ng"), line);
    assert!(height("Ada Park Design") > line);
    assert_eq!(height("Dev Raman Support"), height("Ada Park Design"));
}
