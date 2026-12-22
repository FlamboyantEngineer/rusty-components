//! Behaviour of the simple fields (textarea, input group, inline text field, search field,
//! boolean field, choice group, rating field), driven by role and label with keys and clicks as
//! a user would.

use egui::{Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    AddonAlign, BooleanField, BooleanVariant, Choice, ChoiceGroup, InlineTextField, InputGroup,
    InputGroupText, Issue, MultiChoiceGroup, Rating, RatingField, RatingStep, SearchField,
    Textarea, ValidationStatus, rating_pick,
};

fn focus_and_type<S>(harness: &mut Harness<'_, S>, role: Role, label: &str, text: &str) {
    harness.get_by_role_and_label(role, label).focus();
    harness.run();
    harness.get_by_role_and_label(role, label).type_text(text);
    harness.run();
}

// RC-TEXTAREA-1.1: the textarea is named by its label and Enter inserts a line break.
#[test]
fn textarea_takes_line_breaks() {
    let mut harness = Harness::new_ui_state(
        |ui, text: &mut String| {
            ui.add(Textarea::new(text).label("Notes"));
        },
        String::new(),
    );
    focus_and_type(&mut harness, Role::MultilineTextInput, "Notes", "one");
    harness.key_press(Key::Enter);
    harness.run();
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Notes")
        .type_text("two");
    harness.run();
    assert_eq!(harness.state(), "one\ntwo");
}

// RC-INPUT-GROUP-1.1, RC-INPUT-GROUP-1.2: the grouped input is named, and pressing plain addon
// text focuses it.
#[test]
fn input_group_addon_text_focuses_the_input() {
    let mut harness = Harness::new_ui_state(
        |ui, text: &mut String| {
            ui.add(
                InputGroup::input(text)
                    .label("Amount")
                    .addon(AddonAlign::InlineStart, |ui| {
                        ui.add(InputGroupText::new("Price"));
                    }),
            );
        },
        String::new(),
    );
    harness.run();
    harness.get_by_label("Price").click();
    harness.run();
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::TextInput, "Amount")
            .is_focused()
    );
    harness
        .get_by_role_and_label(Role::TextInput, "Amount")
        .type_text("42");
    harness.run();
    assert_eq!(harness.state(), "42");
}

#[derive(Default)]
struct Inline {
    value: String,
    commits: Vec<String>,
    cancels: u32,
    dirty: bool,
}

fn inline_harness(value: &str) -> Harness<'static, Inline> {
    Harness::new_ui_state(
        |ui, state: &mut Inline| {
            let edit = InlineTextField::new("Caption", &state.value).show(ui);
            if let Some(text) = edit.committed {
                // The host stores the text trimmed.
                text.trim().clone_into(&mut state.value);
                state.commits.push(text);
            }
            if edit.cancelled {
                state.cancels += 1;
            }
            state.dirty = edit.dirty;
            ui.add(Textarea::new(&mut String::new()).label("Other"));
        },
        Inline {
            value: value.to_owned(),
            ..Inline::default()
        },
    )
}

// RC-INLINE-TEXT-FIELD-1.2: Enter commits the draft, changed or not; the blur after it commits
// nothing more.
#[test]
fn inline_enter_commits_once() {
    let mut harness = inline_harness("lake");
    harness
        .get_by_role_and_label(Role::TextInput, "Caption")
        .focus();
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().commits, ["lake"]);
    harness
        .get_by_role_and_label(Role::TextInput, "Caption")
        .type_text(" view ");
    harness.run();
    assert!(harness.state().dirty);
    harness.key_press(Key::Enter);
    harness.run();
    harness.key_press(Key::Tab);
    harness.run();
    assert_eq!(harness.state().commits, ["lake", "lake view "]);
    // RC-INLINE-TEXT-FIELD-1.4: the draft takes the value the host stored.
    assert_eq!(harness.state().value, "lake view");
    assert!(!harness.state().dirty);
}

// RC-INLINE-TEXT-FIELD-1.3: Escape puts the value back and the blur after it commits nothing.
#[test]
fn inline_escape_cancels() {
    let mut harness = inline_harness("lake");
    focus_and_type(&mut harness, Role::TextInput, "Caption", "!");
    harness.key_press(Key::Escape);
    harness.run();
    assert_eq!(harness.state().cancels, 1);
    assert!(!harness.state().dirty);
    harness.key_press(Key::Tab);
    harness.run();
    assert_eq!(harness.state().commits.len(), 0, "nothing commits");
}

// RC-INLINE-TEXT-FIELD-1.2: focus leaving a changed draft commits it.
#[test]
fn inline_leaving_commits_a_change() {
    let mut harness = inline_harness("lake");
    focus_and_type(&mut harness, Role::TextInput, "Caption", "s");
    harness.key_press(Key::Tab);
    harness.run();
    assert_eq!(harness.state().commits, ["lakes"]);
}

#[derive(Default)]
struct Search {
    query: String,
    submitted: Vec<String>,
    cleared: u32,
    status: ValidationStatus,
}

fn search_harness(query: &str) -> Harness<'static, Search> {
    Harness::new_ui_state(
        |ui, state: &mut Search| {
            let search = SearchField::new("Search files", &mut state.query)
                .validate(|query| {
                    if query == "?" {
                        vec![Issue::error("Not a query.")]
                    } else {
                        Vec::new()
                    }
                })
                .show(ui);
            if let Some(query) = search.submitted {
                state.submitted.push(query);
            }
            if search.cleared {
                state.cleared += 1;
            }
            state.status = search.validation.status;
        },
        Search {
            query: query.to_owned(),
            ..Search::default()
        },
    )
}

// RC-SEARCH-FIELD-1.4: Enter submits the query; Escape empties it and keeps focus.
#[test]
fn search_enter_submits_and_escape_clears() {
    let mut harness = search_harness("");
    focus_and_type(&mut harness, Role::SearchInput, "Search files", "notes");
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().submitted, ["notes"]);
    harness.key_press(Key::Escape);
    harness.run();
    assert_eq!(harness.state().query, "");
    assert_eq!(harness.state().cleared, 1);
    assert!(
        harness
            .get_by_role_and_label(Role::SearchInput, "Search files")
            .is_focused()
    );
}

// RC-SEARCH-FIELD-1.3: the clear button shows while the box holds text and empties it.
#[test]
fn search_clear_button_empties_the_query() {
    let mut harness = search_harness("report");
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Clear search")
        .click();
    harness.run();
    harness.run();
    assert_eq!(harness.state().query, "");
    assert_eq!(harness.state().cleared, 1);
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Clear search")
            .is_none()
    );
}

// RC-SEARCH-FIELD-2.2: `validate` marks the query invalid.
#[test]
fn search_validates_its_query() {
    let mut harness = search_harness("?");
    harness.run();
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
}

#[derive(Default)]
struct Boolean {
    value: Option<bool>,
    commits: Vec<Option<bool>>,
    status: ValidationStatus,
    dirty: bool,
}

fn boolean_harness(
    value: Option<bool>,
    build: impl Fn(BooleanField<'_>) -> BooleanField<'_> + 'static,
) -> Harness<'static, Boolean> {
    Harness::new_ui_state(
        move |ui, state: &mut Boolean| {
            let edit = build(BooleanField::new("Notify", &mut state.value)).show(ui);
            if let Some(value) = edit.committed {
                state.commits.push(value);
            }
            state.status = edit.validation.status;
            state.dirty = edit.dirty;
        },
        Boolean {
            value,
            ..Boolean::default()
        },
    )
}

// RC-BOOLEAN-FIELD-2.1: pressing the checkbox flips and commits; an unset value becomes true.
#[test]
fn boolean_checkbox_flips_and_commits() {
    let mut harness = boolean_harness(None, |field| field);
    harness
        .get_by_role_and_label(Role::CheckBox, "Notify")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(Role::CheckBox, "Notify")
        .click();
    harness.run();
    assert_eq!(harness.state().commits, [Some(true), Some(false)]);
}

// RC-BOOLEAN-FIELD-2.2: with unset allowed, a switch cycles unset, true, false and unset.
#[test]
fn boolean_unset_cycle() {
    let mut harness = boolean_harness(None, |field| {
        field.variant(BooleanVariant::Switch).allows_unset(true)
    });
    for _ in 0..3 {
        harness
            .get_by_role_and_label(Role::Switch, "Notify")
            .click();
        harness.run();
    }
    assert_eq!(harness.state().commits, [Some(true), Some(false), None]);
}

// RC-BOOLEAN-FIELD-1.1: a required two-state control asks for consent: false is invalid.
#[test]
fn boolean_required_checkbox_needs_true() {
    let mut harness = boolean_harness(Some(false), |field| field.required(true));
    harness.run();
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
    harness
        .get_by_role_and_label(Role::CheckBox, "Notify")
        .click();
    harness.run();
    assert_eq!(harness.state().status, ValidationStatus::Valid);
}

// RC-BOOLEAN-FIELD-1.4, 2.1: the toggle button is named by its caption and the label, and a press
// gives the other value.
#[test]
fn boolean_toggle_button_names_its_value() {
    let mut harness = boolean_harness(Some(false), |field| {
        field
            .variant(BooleanVariant::ToggleButton)
            .true_label("On")
            .false_label("Off")
    });
    harness
        .get_by_role_and_label(Role::Button, "Off Notify")
        .click();
    harness.run();
    assert_eq!(harness.state().commits, [Some(true)]);
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "On Notify")
            .is_some()
    );
}

// RC-BOOLEAN-FIELD-2.3: read only refuses presses; a dirty field restores its committed value.
#[test]
fn boolean_read_only_and_restore() {
    let mut harness = boolean_harness(Some(true), |field| field.read_only(true));
    harness
        .get_by_role_and_label(Role::CheckBox, "Notify")
        .click();
    harness.run();
    assert_eq!(harness.state().commits.len(), 0, "nothing commits");

    let mut harness = boolean_harness(Some(true), |field| {
        field.committed(Some(false)).show_restore_button(true)
    });
    harness.run();
    assert!(harness.state().dirty);
    harness
        .get_by_role_and_label(Role::Button, "Restore Notify")
        .click();
    harness.run();
    harness.run();
    assert_eq!(harness.state().value, Some(false));
    assert!(!harness.state().dirty);
}

#[derive(Default)]
struct Plans {
    value: Option<&'static str>,
    commits: Vec<Option<&'static str>>,
    status: ValidationStatus,
}

fn plans_harness(
    value: Option<&'static str>,
    build: impl for<'a> Fn(ChoiceGroup<'a, &'static str>) -> ChoiceGroup<'a, &'static str> + 'static,
) -> Harness<'static, Plans> {
    Harness::new_ui_state(
        move |ui, state: &mut Plans| {
            let group = build(
                ChoiceGroup::new("Plan", &mut state.value)
                    .choice(Choice::new("basic", "Basic"))
                    .choice(Choice::new("plus", "Plus").disabled(true))
                    .choice(Choice::new("team", "Team").description("Up to 20 people")),
            )
            .show(ui);
            if let Some(value) = group.committed {
                state.commits.push(value);
            }
            state.status = group.validation.status;
        },
        Plans {
            value,
            ..Plans::default()
        },
    )
}

// RC-CHOICE-GROUP-1.1: pressing a radio picks and commits it.
#[test]
fn choice_group_press_picks() {
    let mut harness = plans_harness(None, |group| group);
    harness
        .get_by_role_and_label(Role::RadioButton, "Team")
        .click();
    harness.run();
    assert_eq!(harness.state().commits, [Some("team")]);
    assert_eq!(
        harness
            .get_by_role_and_label(Role::RadioGroup, "Plan")
            .accesskit_node()
            .role(),
        Role::RadioGroup
    );
}

// RC-CHOICE-GROUP-2.2: the arrow keys move to the next enabled radio, skipping a disabled one,
// wrapping, and pick it.
#[test]
fn choice_group_arrows_skip_disabled_and_wrap() {
    let mut harness = plans_harness(Some("basic"), |group| group);
    harness
        .get_by_role_and_label(Role::RadioButton, "Basic")
        .focus();
    harness.run();
    harness.key_press(Key::ArrowDown);
    harness.run();
    harness.run();
    assert_eq!(harness.state().value, Some("team"));
    assert!(
        harness
            .get_by_role_and_label(Role::RadioButton, "Team")
            .is_focused()
    );
    harness.key_press(Key::ArrowDown);
    harness.run();
    harness.run();
    assert_eq!(harness.state().value, Some("basic"));
}

// RC-CHOICE-GROUP-3.1, RC-CHOICE-GROUP-2.3: a required group with none picked is invalid; a
// read-only group refuses picks.
#[test]
fn choice_group_required_and_read_only() {
    let mut harness = plans_harness(None, |group| group.required(true));
    harness.run();
    assert_eq!(harness.state().status, ValidationStatus::Invalid);

    let mut harness = plans_harness(Some("basic"), |group| group.read_only(true));
    harness
        .get_by_role_and_label(Role::RadioButton, "Team")
        .click();
    harness.run();
    assert_eq!(harness.state().value, Some("basic"));
}

// RC-CHOICE-GROUP-4.4: select all ticks every enabled choice, then clears them, keeping a
// disabled one as it is.
#[test]
fn multi_choice_select_all() {
    let mut harness = Harness::new_ui_state(
        |ui, value: &mut Vec<&'static str>| {
            let _ = MultiChoiceGroup::new("Toppings", value)
                .select_all("All toppings")
                .choice(Choice::new("olives", "Olives"))
                .choice(Choice::new("onions", "Onions"))
                .choice(Choice::new("anchovies", "Anchovies").disabled(true))
                .show(ui);
        },
        vec!["anchovies"],
    );
    harness
        .get_by_role_and_label(Role::CheckBox, "All toppings")
        .click();
    harness.run();
    assert_eq!(harness.state(), &vec!["anchovies", "olives", "onions"]);
    harness
        .get_by_role_and_label(Role::CheckBox, "All toppings")
        .click();
    harness.run();
    assert_eq!(harness.state(), &vec!["anchovies"]);
    harness
        .get_by_role_and_label(Role::CheckBox, "Onions")
        .click();
    harness.run();
    assert_eq!(harness.state(), &vec!["anchovies", "onions"]);
}

// RC-RATING-FIELD-1.3: a given value reads as its pick.
#[test]
fn rating_reads_values_as_picks() {
    assert_eq!(rating_pick(Some(2.3), RatingStep::Whole, 5), Some(2.0));
    assert_eq!(rating_pick(Some(9.0), RatingStep::Whole, 5), Some(5.0));
    assert_eq!(rating_pick(Some(0.2), RatingStep::Whole, 5), None);
    assert_eq!(rating_pick(Some(2.3), RatingStep::Half, 5), Some(2.5));
    assert_eq!(rating_pick(Some(f64::NAN), RatingStep::Whole, 5), None);
}

// RC-RATING-FIELD-2.2: each radio is named `n out of max`; a press picks, the arrows step.
#[test]
fn rating_field_picks_by_press_and_arrows() {
    let mut harness = Harness::new_ui_state(
        |ui, value: &mut Option<f64>| {
            let _ = RatingField::new("Stars", value)
                .step(RatingStep::Half)
                .show(ui);
        },
        None,
    );
    harness
        .get_by_role_and_label(Role::RadioButton, "3 out of 5")
        .click();
    harness.run();
    assert_eq!(*harness.state(), Some(3.0));
    harness.key_press(Key::ArrowRight);
    harness.run();
    harness.run();
    assert_eq!(*harness.state(), Some(3.5));
    assert!(
        harness
            .get_by_role_and_label(Role::RadioButton, "3.5 out of 5")
            .is_focused()
    );
}

// RC-RATING-FIELD-4.1: a rating is one image named by its score.
#[test]
fn rating_is_one_image_named_by_its_score() {
    let harness = Harness::new_ui(|ui| {
        ui.add(Rating::new(Some(4.3)));
        ui.add(Rating::new(None));
    });
    assert!(
        harness
            .query_by_role_and_label(Role::Image, "4.3 out of 5")
            .is_some()
    );
    assert!(
        harness
            .query_by_role_and_label(Role::Image, "No rating")
            .is_some()
    );
}

// RC-RATING-FIELD-1.3: drawing a field leaves the caller's stored average as it is; a pick
// replaces it, and restoring puts the committed average back.
#[test]
fn rating_field_keeps_a_stored_average_until_a_pick() {
    let mut harness = Harness::new_ui_state(
        |ui, state: &mut (Option<f64>, Option<f64>, u32)| {
            let first = RatingField::new("Score", &mut state.0)
                .committed(Some(4.3))
                .show_restore_button(true)
                .show(ui);
            let second = RatingField::new("Past score", &mut state.1)
                .read_only(true)
                .show(ui);
            state.2 += u32::from(first.changed || second.changed);
            assert!(!second.dirty);
        },
        (Some(4.3), Some(12.0), 0),
    );
    harness.run();
    assert_eq!(*harness.state(), (Some(4.3), Some(12.0), 0));
    harness
        .get_all_by_role_and_label(Role::RadioButton, "2 out of 5")
        .next()
        .expect("the first field")
        .click();
    harness.run();
    assert_eq!(*harness.state(), (Some(2.0), Some(12.0), 1));
    harness
        .get_by_role_and_label(Role::Button, "Restore Score")
        .click();
    harness.run();
    assert_eq!(*harness.state(), (Some(4.3), Some(12.0), 2));
}

// RC-RATING-FIELD-4.1: a blank value label leaves the score as the name.
#[test]
fn a_blank_value_label_keeps_the_score() {
    for label in ["", "  "] {
        assert_eq!(
            Rating::new(Some(4.0)).value_label(label).name(),
            "4 out of 5"
        );
        assert_eq!(Rating::new(None).value_label(label).name(), "No rating");
    }
}

// RC-INLINE-TEXT-FIELD-1.2: a press outside the field commits the draft at once, so a button
// drawn before the field acts on the text typed; leaving then commits nothing more.
#[test]
fn a_button_above_an_inline_field_reads_the_typed_text() {
    let mut harness = Harness::new_ui_state(
        |ui, (value, saved, commits): &mut (String, Vec<String>, u32)| {
            if ui.add(rusty_components::Button::new("Save")).clicked() {
                saved.push(value.clone());
            }
            if let Some(text) = InlineTextField::new("Caption", value).show(ui).committed {
                *value = text;
                *commits += 1;
            }
        },
        ("lake".to_owned(), Vec::new(), 0),
    );
    focus_and_type(&mut harness, Role::TextInput, "Caption", "s");
    harness.get_by_role_and_label(Role::Button, "Save").click();
    harness.run();
    assert_eq!(harness.state().1, ["lakes"]);
    assert_eq!(harness.state().2, 1, "one commit for one edit");
}

// RC-INLINE-TEXT-FIELD-1.2: a text assistive technology sets without moving focus commits.
#[test]
fn an_inline_text_set_without_focus_commits() {
    let mut harness = inline_harness("lake");
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Caption")
        .set_text_value_accesskit("pond");
    harness.run();
    assert_eq!(harness.state().commits, ["pond"]);
}

// RC-FIELD-2.1: a read-only field never shows dirty and offers no restore, so it keeps its value.
#[test]
fn a_read_only_pick_field_offers_no_restore() {
    let mut harness = boolean_harness(Some(false), |field| {
        field
            .read_only(true)
            .committed(Some(true))
            .show_restore_button(true)
    });
    harness.run();
    assert!(!harness.state().dirty);
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Restore Notify")
            .is_none()
    );
    assert_eq!(harness.state().value, Some(false));
}
