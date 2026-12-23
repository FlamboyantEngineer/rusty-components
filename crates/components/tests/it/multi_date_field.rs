//! Behaviour of the multi date field, driven through its accessibility tree by role and label,
//! with keys and clicks as a user would.

use egui::{Key, Role};
use egui_kittest::{
    Harness,
    kittest::{By, NodeT as _, Queryable as _},
};
use rusty_components::{Date, MultiDateField, ValidationStatus, Validity};

#[derive(Default)]
struct State {
    value: Vec<String>,
    changes: usize,
    status: ValidationStatus,
    message: Option<String>,
    validity: Vec<Validity>,
}

/// 5 March 2026, 9:30 on the wall clock.
fn now() -> f64 {
    let day = Date::new(2026, 3, 5).map_or(0, Date::days);
    (day * 86_400 + 9 * 3_600 + 30 * 60) as f64
}

fn field(
    value: &[&str],
    build: impl Fn(MultiDateField<'_>) -> MultiDateField<'_> + 'static,
) -> Harness<'static, State> {
    Harness::new_ui_state(
        move |ui, state: &mut State| {
            let response =
                build(MultiDateField::new("Days off", &mut state.value).now(now())).show(ui);
            state.changes += usize::from(response.changed);
            state.status = response.validation.status;
            state.message.clone_from(&response.validation.message);
            state.validity = response
                .validation
                .issues
                .iter()
                .filter_map(|issue| issue.validity)
                .collect();
        },
        State {
            value: value.iter().map(|text| (*text).to_owned()).collect(),
            ..State::default()
        },
    )
}

/// Whether the day named `name` is announced as chosen.
fn day(harness: &Harness<'_, State>, name: &str) -> bool {
    harness
        .get_by_role_and_label(Role::Button, name)
        .accesskit_node()
        .toggled()
        == Some(egui::accesskit::Toggled::True)
}

fn tags(harness: &Harness<'_, State>) -> Vec<String> {
    harness
        .query_all_by_role(Role::Button)
        .filter_map(|node| node.accesskit_node().label())
        .filter_map(|label| label.strip_prefix("Remove ").map(str::to_owned))
        .collect()
}

// RC-MULTI-DATE-FIELD-1.1: an inline calendar on the earliest chosen date, then the dates as tags.
// RC-MULTI-DATE-FIELD-1.2: each date once, earliest first.
#[test]
fn shows_the_set_in_the_calendar_and_as_tags() {
    let harness = field(&["2026-04-20", "2026-04-08", "2026-04-08"], |field| field);
    assert!(harness.query_by_label("April 2026").is_some());
    assert!(day(&harness, "Wednesday, April 8, 2026"));
    assert!(day(&harness, "Monday, April 20, 2026"));
    assert!(!day(&harness, "Tuesday, April 14, 2026"));
    assert_eq!(tags(&harness), ["Apr 8, 2026", "Apr 20, 2026"]);
    assert!(harness.query_by_label("Days off selected values").is_some());
    // The caller's value stays as passed until the reader changes it.
    assert_eq!(harness.state().value.len(), 3);
}

// RC-MULTI-DATE-FIELD-1.1: an empty field opens on today's month.
#[test]
fn an_empty_field_opens_on_today() {
    let harness = field(&[], |field| field);
    assert!(harness.query_by_label("March 2026").is_some());
    assert_eq!(tags(&harness), Vec::<String>::new());
}

// RC-MULTI-DATE-FIELD-1.3: pressing a day adds it, pressing it again removes it; each change
// commits a normalized set.
#[test]
fn pressing_days_toggles_them() {
    let mut harness = field(&["2026-03-20", "2026-03-20"], |field| field);
    harness
        .get_by_role_and_label(Role::Button, "Tuesday, March 10, 2026")
        .click();
    harness.run();
    assert_eq!(harness.state().value, ["2026-03-10", "2026-03-20"]);
    assert_eq!(harness.state().changes, 1);
    harness
        .get_by_role_and_label(Role::Button, "Friday, March 20, 2026")
        .click();
    harness.run();
    assert_eq!(harness.state().value, ["2026-03-10"]);
    assert_eq!(harness.state().changes, 2);
}

// RC-MULTI-DATE-FIELD-1.3: the arrow keys move the focused day across months; Enter toggles it.
#[test]
fn keys_move_and_pick() {
    let mut harness = field(&["2026-03-31"], |field| field);
    harness
        .get_by_role_and_label(Role::Button, "Tuesday, March 31, 2026")
        .focus();
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    harness.run();
    assert!(harness.query_by_label("April 2026").is_some());
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().value, ["2026-03-31", "2026-04-01"]);
}

// RC-MULTI-DATE-FIELD-1.3: a tag's remove button removes its date.
#[test]
fn removing_a_tag_removes_the_date() {
    let mut harness = field(&["2026-03-09", "2026-03-20"], |field| field);
    harness
        .get_by_role_and_label(Role::Button, "Remove Mar 9, 2026")
        .click();
    harness.run();
    assert_eq!(harness.state().value, ["2026-03-20"]);
    harness.run();
    assert_eq!(tags(&harness), ["Mar 20, 2026"]);
}

// RC-MULTI-DATE-FIELD-1.4: bounds, unavailable days and `max_values` refuse days in the calendar
// and make a set holding them invalid.
#[test]
fn rules_refuse_days() {
    let weekend = |date: Date| date.weekday() == 0 || date.weekday() == 6;
    let mut harness = field(&["2026-03-10", "2026-03-11"], move |field| {
        field
            .min_value("2026-03-02")
            .max_value("2026-04-30")
            .max_values(3)
            .unavailable(weekend)
    });
    assert_eq!(harness.state().status, ValidationStatus::Valid);
    let saturday = "Saturday, March 14, 2026";
    assert!(
        harness
            .get_by_role_and_label(Role::Button, saturday)
            .accesskit_node()
            .is_disabled()
    );
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Sunday, March 1, 2026")
            .accesskit_node()
            .is_disabled()
    );
    harness
        .get_by_role_and_label(Role::Button, "Thursday, March 12, 2026")
        .click();
    harness.run();
    assert_eq!(harness.state().value.len(), 3);
    // Full: every other day is unavailable, a chosen one can still be removed.
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Friday, March 13, 2026")
            .accesskit_node()
            .is_disabled()
    );
    assert!(
        !harness
            .get_by_role_and_label(Role::Button, "Thursday, March 12, 2026")
            .accesskit_node()
            .is_disabled()
    );

    harness.state_mut().value = vec!["2026-02-27".to_owned()];
    harness.run();
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
    assert_eq!(harness.state().validity, [Validity::RangeUnderflow]);
    harness.state_mut().value = vec!["2026-05-04".to_owned()];
    harness.run();
    assert_eq!(harness.state().validity, [Validity::RangeOverflow]);
    harness.state_mut().value = vec!["2026-03-07".to_owned()];
    harness.run();
    assert_eq!(
        harness.state().message.as_deref(),
        Some("Choose an available date.")
    );
    harness.state_mut().value = ["2026-03-02", "2026-03-03", "2026-03-04", "2026-03-05"]
        .map(str::to_owned)
        .to_vec();
    harness.run();
    assert_eq!(
        harness.state().message.as_deref(),
        Some("Choose up to 3 dates.")
    );
    assert_eq!(harness.state().validity, [Validity::CustomError]);
}

// RC-MULTI-DATE-FIELD-1.2: a text that is no date is left out and makes the field invalid; the
// next change drops it.
#[test]
fn unreadable_dates() {
    let mut harness = field(&["2026-03-12", "next week"], |field| field);
    assert_eq!(harness.state().validity, [Validity::BadInput]);
    assert_eq!(tags(&harness), ["Mar 12, 2026"]);
    harness
        .get_by_role_and_label(Role::Button, "Friday, March 13, 2026")
        .click();
    harness.run();
    assert_eq!(harness.state().value, ["2026-03-12", "2026-03-13"]);
    assert_eq!(harness.state().status, ValidationStatus::Valid);
}

// RC-MULTI-DATE-FIELD-1.5: a required field is empty with no date.
#[test]
fn required_and_empty() {
    let harness = field(&[], |field| field.required(true));
    assert_eq!(harness.state().validity, [Validity::ValueMissing]);
}

// RC-MULTI-DATE-FIELD-1.3: a read-only field shows the set and changes nothing; a disabled one
// disables its days and tags.
#[test]
fn locked_fields_change_nothing() {
    let mut harness = field(&["2026-03-09"], |field| field.read_only(true));
    harness
        .get_by_role_and_label(Role::Button, "Tuesday, March 10, 2026")
        .click();
    harness.run();
    assert_eq!(harness.state().value, ["2026-03-09"]);
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Remove Mar 9, 2026")
            .is_none()
    );

    let harness = field(&["2026-03-09"], |field| field.enabled(false));
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Tuesday, March 10, 2026")
            .accesskit_node()
            .is_disabled()
    );
}

// RC-MULTI-DATE-FIELD-1.1: `hide_tags` leaves the tags out.
#[test]
fn hide_tags() {
    let harness = field(&["2026-03-09"], |field| field.hide_tags(true));
    assert_eq!(tags(&harness), Vec::<String>::new());
    assert!(harness.query_by_label("Days off selected values").is_none());
}

// RC-MULTI-DATE-FIELD-1.3, RC-MULTI-DATE-FIELD-1.4: an empty field's tab stop is today, moved into
// the bounds, and an unavailable day can hold it, so the days can be reached by keyboard.
#[test]
fn an_empty_field_is_reached_by_keyboard() {
    for (min, start) in [
        ("2026-03-05", "Thursday, March 5, 2026"),
        ("2026-04-02", "Thursday, April 2, 2026"),
        ("2026-03-02", "Thursday, March 5, 2026"),
    ] {
        let mut harness = field(&[], move |field| {
            field
                .min_value(min)
                .unavailable(|date: Date| date.weekday() == 4)
        });
        for _ in 0..3 {
            harness.key_press(Key::Tab);
            harness.run();
        }
        let focused = harness
            .query_all(By::new())
            .find(egui_kittest::Node::is_focused)
            .and_then(|node| node.accesskit_node().label());
        assert_eq!(focused.as_deref(), Some(start), "from {min}");
        harness.key_press(Key::Enter);
        harness.run();
        assert_eq!(harness.state().value, Vec::<String>::new());
        harness.key_press(Key::ArrowRight);
        harness.run();
        harness.run();
        harness.key_press(Key::Enter);
        harness.run();
        assert_eq!(harness.state().value.len(), 1, "from {min}");
    }
}

// RC-MULTI-DATE-FIELD-1.4: the calendar stays in the years 1 to 9999 a date can be written in.
#[test]
fn the_calendar_stops_at_the_last_year() {
    let harness = field(&["9999-12-31"], |field| field);
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Saturday, January 1, 10000")
            .accesskit_node()
            .is_disabled()
    );
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Next")
            .accesskit_node()
            .is_disabled()
    );
}

// RC-FIELD-1.1, RC-FIELD-3.4: the calendar grid carries what every field puts on its control:
// required, invalid, the description and the message.
#[test]
fn the_grid_tells_what_the_field_asks_and_refuses() {
    let harness = field(&[], |field| {
        field
            .required(true)
            .description("Pick the days you are away.")
    });
    let grid = harness.get_by_role_and_label(Role::Grid, "Days off");
    let node = grid.accesskit_node();
    assert!(node.is_required());
    assert!(node.data().invalid().is_some());
    assert_eq!(
        node.description().as_deref(),
        Some("Pick the days you are away. A value is required.")
    );
}
