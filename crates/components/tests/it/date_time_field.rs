//! Behaviour of the date time field, driven through its accessibility tree by role and label,
//! with keys and clicks as a user would.

use egui::{Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Date, DatePreset, DateRange, DateTimeField, Granularity, HourCycle, ValidationStatus,
};

#[derive(Default)]
struct State {
    value: Option<String>,
    range: Option<DateRange>,
    changes: usize,
    commits: usize,
    open: bool,
    status: ValidationStatus,
    message: Option<String>,
}

fn record(state: &mut State, response: &rusty_components::DateTimeFieldResponse) {
    state.changes += usize::from(response.changed);
    state.commits += usize::from(response.committed);
    state.open = response.open;
    state.status = response.validation.status;
    state.message.clone_from(&response.validation.message);
}

/// 5 March 2026, 9:30 on the wall clock.
fn now() -> f64 {
    let day = Date::new(2026, 3, 5).map_or(0, Date::days);
    (day * 86_400 + 9 * 3_600 + 30 * 60) as f64
}

fn single(
    make: fn(&mut Option<String>) -> DateTimeField<'_>,
    build: impl Fn(DateTimeField<'_>) -> DateTimeField<'_> + 'static,
) -> Harness<'static, State> {
    Harness::new_ui_state(
        move |ui, state: &mut State| {
            let response = build(make(&mut state.value).now(now())).show(ui);
            record(state, &response);
            // Something else to move focus to.
            let _elsewhere = ui.button("Elsewhere");
        },
        State::default(),
    )
}

fn date(value: &mut Option<String>) -> DateTimeField<'_> {
    DateTimeField::date("Due", value)
}

fn time(value: &mut Option<String>) -> DateTimeField<'_> {
    DateTimeField::time("Due", value)
}

fn date_time(value: &mut Option<String>) -> DateTimeField<'_> {
    DateTimeField::date_time("Due", value)
}

fn segment_text(harness: &Harness<'_, State>, name: &str) -> String {
    harness
        .get_by_role_and_label(Role::SpinButton, name)
        .accesskit_node()
        .value()
        .unwrap_or_default()
}

fn type_in(harness: &mut Harness<'_, State>, segment: &str, text: &str) {
    harness
        .get_by_role_and_label(Role::SpinButton, segment)
        .focus();
    harness.run();
    for character in text.chars() {
        harness
            .get_by_role_and_label(Role::SpinButton, segment)
            .type_text(&character.to_string());
        harness.run();
    }
}

fn leave(harness: &mut Harness<'_, State>) {
    harness
        .get_by_role_and_label(Role::Button, "Elsewhere")
        .focus();
    harness.run();
    harness.run();
}

// RC-DATE-TIME-FIELD-1.1, RC-DATE-TIME-FIELD-1.2: a date shows month, day and year segments
// named by their part and the label, read from the ISO value.
#[test]
fn segments_show_the_value() {
    let mut harness = single(date, |field| field);
    assert_eq!(segment_text(&harness, "Month, Due"), "");
    harness.state_mut().value = Some("2026-03-05".to_owned());
    harness.run();
    assert_eq!(segment_text(&harness, "Month, Due"), "3");
    assert_eq!(segment_text(&harness, "Day, Due"), "5");
    assert_eq!(segment_text(&harness, "Year, Due"), "2026");
}

// RC-DATE-TIME-FIELD-1.3, RC-DATE-TIME-FIELD-5.1: typing fills each segment and moves on; the
// value changes once complete and commits once, when focus leaves the field.
#[test]
fn typing_sets_the_value_and_commits_on_leaving() {
    let mut harness = single(date, |field| field);
    type_in(&mut harness, "Month, Due", "2151999");
    assert_eq!(harness.state().value.as_deref(), Some("1999-02-15"));
    assert_eq!(harness.state().commits, 0);
    leave(&mut harness);
    assert_eq!(harness.state().commits, 1);
}

// RC-DATE-TIME-FIELD-5.3: a date typed in part keeps the value and reports the draft.
#[test]
fn a_partial_date_is_incomplete() {
    let mut harness = single(date, |field| field);
    type_in(&mut harness, "Month, Due", "4");
    assert_eq!(harness.state().value, None);
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
    assert_eq!(
        harness.state().message.as_deref(),
        Some("Finish entering the date.")
    );
}

// RC-DATE-TIME-FIELD-5.2: the arrow keys step a segment, wrapping; Enter commits.
#[test]
fn arrow_keys_step_and_enter_commits() {
    let mut harness = single(time, |field| field);
    harness.state_mut().value = Some("23:59".to_owned());
    harness.run();
    harness
        .get_by_role_and_label(Role::SpinButton, "Minute, Due")
        .focus();
    harness.run();
    harness.key_press(Key::ArrowUp);
    harness.run();
    assert_eq!(harness.state().value.as_deref(), Some("23:00"));
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().commits, 1);
}

// RC-DATE-TIME-FIELD-4.1: the hour cycle and the granularity shape the time segments.
#[test]
fn hour_cycle_and_granularity() {
    let mut harness = single(time, |field| {
        field
            .hour_cycle(HourCycle::H24)
            .granularity(Granularity::Second)
    });
    harness.state_mut().value = Some("07:05:09".to_owned());
    harness.run();
    assert_eq!(segment_text(&harness, "Hour, Due"), "07");
    assert_eq!(segment_text(&harness, "Second, Due"), "09");
    assert!(harness.query_by_label("AM/PM, Due").is_none());
    let mut harness = single(time, |field| field);
    harness.state_mut().value = Some("19:05".to_owned());
    harness.run();
    assert_eq!(segment_text(&harness, "Hour, Due"), "7");
    assert_eq!(segment_text(&harness, "AM/PM, Due"), "PM");
}

// RC-DATE-TIME-FIELD-4.6: the later and earlier buttons step the hour of a time field.
#[test]
fn step_buttons_step_the_time() {
    let mut harness = single(time, |field| field);
    harness.state_mut().value = Some("09:30".to_owned());
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Later").click();
    harness.run();
    assert_eq!(harness.state().value.as_deref(), Some("10:30"));
    assert_eq!(harness.state().commits, 0);
}

// RC-DATE-TIME-FIELD-2.1: the calendar button opens a month grid; picking a day sets the value,
// commits it and closes the calendar.
#[test]
fn the_calendar_picks_a_day() {
    let mut harness = single(date, |field| field);
    harness
        .get_by_role_and_label(Role::Button, "Calendar")
        .click();
    harness.run();
    assert!(harness.state().open);
    assert!(harness.query_by_label("March 2026").is_some());
    harness
        .get_by_role_and_label(Role::Button, "Tuesday, March 17, 2026")
        .click();
    harness.run();
    assert_eq!(harness.state().value.as_deref(), Some("2026-03-17"));
    assert_eq!(harness.state().commits, 1);
    assert!(!harness.state().open);
}

// RC-DATE-TIME-FIELD-2.1: the arrow keys move the focused day; Enter picks it; Escape closes.
#[test]
fn calendar_keys_move_and_pick() {
    let mut harness = single(date, |field| field);
    harness.state_mut().value = Some("2026-03-31".to_owned());
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Calendar")
        .click();
    harness.run();
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    harness.run();
    assert!(harness.query_by_label("April 2026").is_some());
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().value.as_deref(), Some("2026-04-01"));
    harness
        .get_by_role_and_label(Role::Button, "Calendar")
        .click();
    harness.run();
    harness.key_press(Key::Escape);
    harness.run();
    assert!(!harness.state().open);
}

// RC-DATE-TIME-FIELD-2.2: Today picks the clock's day; Clear empties the value.
#[test]
fn quick_actions() {
    let mut harness = single(date, |field| field);
    harness
        .get_by_role_and_label(Role::Button, "Calendar")
        .click();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Today").click();
    harness.run();
    assert_eq!(harness.state().value.as_deref(), Some("2026-03-05"));
    harness
        .get_by_role_and_label(Role::Button, "Calendar")
        .click();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Clear").click();
    harness.run();
    assert_eq!(harness.state().value, None);
    let mut harness = single(date_time, |field| field);
    harness
        .get_by_role_and_label(Role::Button, "Calendar")
        .click();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Now").click();
    harness.run();
    assert_eq!(harness.state().value.as_deref(), Some("2026-03-05T09:30"));
}

// RC-DATE-TIME-FIELD-1.4: a typed value outside the bounds stays, invalid and uncommitted; the
// calendar refuses days outside them.
#[test]
fn bounds_refuse_values() {
    let mut harness = single(date, |field| field.min_value("2026-03-10"));
    type_in(&mut harness, "Month, Due", "3052026");
    assert_eq!(harness.state().value.as_deref(), Some("2026-03-05"));
    assert_eq!(
        harness.state().message.as_deref(),
        Some("Choose a value on or after 3/10/2026.")
    );
    leave(&mut harness);
    assert_eq!(harness.state().commits, 0);
    harness
        .get_by_role_and_label(Role::Button, "Calendar")
        .click();
    harness.run();
    let early = harness.get_by_role_and_label(Role::Button, "Monday, March 9, 2026");
    assert!(early.accesskit_node().is_disabled());
}

// RC-DATE-TIME-FIELD-3.1, RC-DATE-TIME-FIELD-3.2: unavailable days and presets on them are
// refused.
#[test]
fn unavailable_days_and_presets() {
    let mut harness = single(date, |field| {
        field
            .unavailable(|date: Date| date.weekday() == 0 || date.weekday() == 6)
            .presets([
                DatePreset::new("Saturday", "2026-03-07"),
                DatePreset::new("Monday", "2026-03-09"),
            ])
    });
    harness
        .get_by_role_and_label(Role::Button, "Calendar")
        .click();
    harness.run();
    let saturday = harness.get_by_role_and_label(Role::Button, "Saturday");
    assert!(saturday.accesskit_node().is_disabled());
    harness
        .get_by_role_and_label(Role::Button, "Monday")
        .click();
    harness.run();
    assert_eq!(harness.state().value.as_deref(), Some("2026-03-09"));
    assert_eq!(harness.state().commits, 1);
    let mut harness = single(date, |field| {
        field.unavailable(|date: Date| date.weekday() == 0 || date.weekday() == 6)
    });
    harness.state_mut().value = Some("2026-03-08".to_owned());
    harness.run();
    assert_eq!(
        harness.state().message.as_deref(),
        Some("Choose an available date.")
    );
}

// RC-DATE-TIME-FIELD-1.2: a text the mode cannot read shows empty segments and is invalid.
#[test]
fn unreadable_values() {
    let mut harness = single(date, |field| field);
    harness.state_mut().value = Some("2026-02-30".to_owned());
    harness.run();
    assert_eq!(segment_text(&harness, "Month, Due"), "");
    assert_eq!(
        harness.state().message.as_deref(),
        Some("Enter a valid date.")
    );
    assert_eq!(harness.state().value.as_deref(), Some("2026-02-30"));
}

// RC-DATE-TIME-FIELD-4.3: a range picks its first and last day in the calendar.
#[test]
fn a_range_picks_two_days() {
    let mut harness = Harness::new_ui_state(
        |ui, state: &mut State| {
            let response = DateTimeField::date_range("Trip", &mut state.range)
                .now(now())
                .show(ui);
            record(state, &response);
        },
        State::default(),
    );
    assert!(harness.query_by_label("Month, Start date, Trip").is_some());
    harness
        .get_by_role_and_label(Role::Button, "Calendar")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Friday, March 13, 2026")
        .click();
    harness.run();
    assert_eq!(harness.state().range, None);
    harness
        .get_by_role_and_label(Role::Button, "Monday, March 9, 2026")
        .click();
    harness.run();
    assert_eq!(
        harness.state().range,
        Some(DateRange::new("2026-03-09", "2026-03-13"))
    );
    assert_eq!(harness.state().commits, 1);
}

// RC-DATE-TIME-FIELD-1.5: read-only and disabled fields never open the calendar.
#[test]
fn locked_fields_stay_closed() {
    for build in [
        (|field: DateTimeField<'_>| field.read_only(true))
            as fn(DateTimeField<'_>) -> DateTimeField<'_>,
        |field| field.enabled(false),
    ] {
        let mut harness = single(date, build);
        harness
            .get_by_role_and_label(Role::Button, "Calendar")
            .click();
        harness.run();
        assert!(!harness.state().open);
    }
}

// RC-FOCUS-2.1: assistive technology steps a segment as the arrow keys do.
#[test]
fn assistive_technology_steps_a_segment() {
    use egui::accesskit::Action;

    let mut harness = single(time, |field| field);
    harness.state_mut().value = Some("09:30".to_owned());
    harness.run();
    let minute = "Minute, Due";
    super::assistive::ask(
        &mut harness,
        Role::SpinButton,
        minute,
        Action::Increment,
        None,
    );
    assert_eq!(harness.state().value.as_deref(), Some("09:31"));
    for _ in 0..2 {
        super::assistive::ask(
            &mut harness,
            Role::SpinButton,
            minute,
            Action::Decrement,
            None,
        );
    }
    assert_eq!(harness.state().value.as_deref(), Some("09:29"));
}

// RC-DATE-TIME-FIELD-5.4: a focused segment asks for the on-screen keyboard and takes the text and
// deletions it sends as input method events.
#[test]
fn a_focused_segment_takes_an_on_screen_keyboard() {
    let mut harness = single(date, |field| field);
    harness.run();
    assert!(harness.output().platform_output.ime.is_none());
    type_in(&mut harness, "Month, Due", "");
    let segment = harness
        .get_by_role_and_label(Role::SpinButton, "Month, Due")
        .rect();
    let ime = harness.output().platform_output.ime;
    assert_eq!(ime.map(|ime| ime.rect), Some(segment));
    for event in [
        egui::ImeEvent::Commit("3".to_owned()),
        egui::ImeEvent::Commit("15".to_owned()),
        egui::ImeEvent::Commit("2026".to_owned()),
    ] {
        harness.event(egui::Event::Ime(event));
        harness.run();
    }
    assert_eq!(harness.state().value.as_deref(), Some("2026-03-15"));
    harness.event(egui::Event::Ime(egui::ImeEvent::DeleteSurrounding {
        before_chars: 1,
        after_chars: 0,
    }));
    harness.run();
    assert_eq!(segment_text(&harness, "Year, Due"), "202");
}
