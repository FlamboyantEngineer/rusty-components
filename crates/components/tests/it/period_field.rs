//! Behaviour of the period field, driven through its accessibility tree by role and label, with
//! keys and clicks as a user would.

use egui::{Key, Role};
use egui_kittest::{
    Harness,
    kittest::{By, NodeT as _, Queryable as _},
};
use rusty_components::{Date, PeriodField, ValidationStatus, Validity};

use super::support::Drive as _;

#[derive(Default)]
struct State {
    value: Option<String>,
    changes: usize,
    open: bool,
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
    value: Option<&str>,
    make: fn(&mut Option<String>) -> PeriodField<'_>,
    build: impl Fn(PeriodField<'_>) -> PeriodField<'_> + 'static,
) -> Harness<'static, State> {
    Harness::new_ui_state(
        move |ui, state: &mut State| {
            let response = build(make(&mut state.value).now(now())).show(ui);
            state.changes += usize::from(response.changed);
            state.open = response.open;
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
            value: value.map(str::to_owned),
            ..State::default()
        },
    )
}

fn month(value: &mut Option<String>) -> PeriodField<'_> {
    PeriodField::month("Period", value)
}

fn year(value: &mut Option<String>) -> PeriodField<'_> {
    PeriodField::year("Period", value)
}

fn trigger_text(harness: &Harness<'_, State>) -> String {
    harness.value_of(Role::Button, "Period").unwrap_or_default()
}

fn open(harness: &mut Harness<'_, State>) {
    harness.click(Role::Button, "Period").run();
    harness.run();
}

fn period(harness: &Harness<'_, State>, name: &str) -> (bool, bool) {
    let node = harness.get_by_role_and_label(Role::ListBoxOption, name);
    let node = node.accesskit_node();
    (node.is_selected().unwrap_or(false), node.is_disabled())
}

// RC-PERIOD-FIELD-1.1: the trigger shows the period's full name, or the placeholder.
#[test]
fn shows_the_period() {
    let mut harness = field(Some("2026-03"), month, |field| field);
    assert_eq!(trigger_text(&harness), "March 2026");
    harness.state_mut().value = None;
    harness.run();
    assert_eq!(trigger_text(&harness), "Select an option");
    let harness = field(Some("2026"), year, |field| field);
    assert_eq!(trigger_text(&harness), "2026");
}

// RC-PERIOD-FIELD-1.2: the grid opens on the chosen period's year; a press picks, commits and
// closes.
#[test]
fn picks_a_month() {
    let mut harness = field(Some("2026-03"), month, |field| field);
    open(&mut harness);
    assert!(harness.state().open);
    assert!(harness.shows(Role::Heading, "2026"));
    assert_eq!(period(&harness, "March 2026"), (true, false));
    harness.click(Role::ListBoxOption, "July 2026").run();
    assert_eq!(harness.state().value.as_deref(), Some("2026-07"));
    assert_eq!(harness.state().changes, 1);
    assert!(!harness.state().open);
}

// RC-PERIOD-FIELD-1.2: the page buttons turn pages; a year page holds twelve years from a
// multiple of twelve.
#[test]
fn pages_turn() {
    let mut harness = field(None, year, |field| field);
    open(&mut harness);
    assert!(harness.shows(Role::Heading, "2016 – 2027"));
    harness.click(Role::Button, "Next").run();
    assert!(harness.shows(Role::Heading, "2028 – 2039"));
    harness.click(Role::ListBoxOption, "2031").run();
    assert_eq!(harness.state().value.as_deref(), Some("2031"));
}

// RC-PERIOD-FIELD-1.2: the arrow keys move across and down the grid and across pages; Enter
// picks; Escape closes without a change.
#[test]
fn keys_move_and_pick() {
    let mut harness = field(Some("2026-11"), month, |field| field);
    open(&mut harness);
    harness.press(Key::ArrowDown).run();
    harness.run();
    assert!(harness.shows(Role::Heading, "2027"));
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value.as_deref(), Some("2027-02"));
    open(&mut harness);
    harness.press(Key::ArrowLeft).run();
    harness.press(Key::Escape).run();
    assert!(!harness.state().open);
    assert_eq!(harness.state().value.as_deref(), Some("2027-02"));
}

// RC-PERIOD-FIELD-1.3: bounds disable periods and page buttons and make a value beyond them
// invalid; an empty field opens inside them.
#[test]
fn bounds() {
    let mut harness = field(None, month, |field| {
        field.min_value("2026-04").max_value("2026-06-30")
    });
    open(&mut harness);
    assert_eq!(period(&harness, "March 2026"), (false, true));
    assert_eq!(period(&harness, "April 2026"), (false, false));
    assert_eq!(period(&harness, "July 2026"), (false, true));
    assert!(harness.is_disabled(Role::Button, "Next"));
    harness.press(Key::Escape).run();
    harness.state_mut().value = Some("2026-02".to_owned());
    harness.run();
    assert_eq!(harness.state().validity, [Validity::RangeUnderflow]);
    assert_eq!(
        harness.state().message.as_deref(),
        Some("Choose a value on or after April 2026.")
    );
    harness.state_mut().value = Some("2026-08".to_owned());
    harness.run();
    assert_eq!(harness.state().validity, [Validity::RangeOverflow]);
}

// RC-PERIOD-FIELD-1.1: a value the field cannot read shows as itself and is invalid; Delete
// clears a clearable value.
#[test]
fn unreadable_and_clear() {
    let mut harness = field(Some("2026-14"), month, |field| field.clearable(true));
    assert_eq!(trigger_text(&harness), "2026-14");
    assert_eq!(harness.state().validity, [Validity::BadInput]);
    harness.focus(Role::Button, "Period").run();
    harness.press(Key::Delete).run();
    assert_eq!(harness.state().value, None);
    assert_eq!(harness.state().status, ValidationStatus::Valid);
}

// RC-PERIOD-FIELD-1.2: a read-only field opens the grid but picks nothing;
// a disabled one never opens.
#[test]
fn locked_fields() {
    let mut harness = field(Some("2026-03"), month, |field| field.read_only(true));
    open(&mut harness);
    assert!(harness.state().open);
    harness.click(Role::ListBoxOption, "May 2026").run();
    assert_eq!(harness.state().value.as_deref(), Some("2026-03"));
    let mut harness = field(Some("2026-03"), month, |field| field.enabled(false));
    open(&mut harness);
    assert!(!harness.state().open);
}

// RC-PERIOD-FIELD-1.1: a required field is empty without a period.
#[test]
fn required() {
    let harness = field(None, month, |field| field.required(true));
    assert_eq!(harness.state().validity, [Validity::ValueMissing]);
}

fn focused(harness: &Harness<'_, State>) -> Option<String> {
    harness
        .query_all(By::new())
        .find(egui_kittest::Node::is_focused)
        .and_then(|node| node.accesskit_node().label())
}

// RC-PERIOD-FIELD-1.2, RC-PERIOD-FIELD-1.3: the keys stop at the bounds and keep the focus; a
// chosen period beyond the bounds still has a way back to them.
#[test]
fn keys_stay_within_the_bounds() {
    let mut harness = field(Some("2026-11"), month, |field| {
        field.min_value("2026-02").max_value("2026-11")
    });
    open(&mut harness);
    for key in [Key::ArrowRight, Key::ArrowDown, Key::End] {
        harness.press(key).run();
        harness.run();
        assert_eq!(focused(&harness).as_deref(), Some("November 2026"));
    }
    harness.press(Key::Home).run();
    harness.run();
    assert_eq!(focused(&harness).as_deref(), Some("February 2026"));

    let mut harness = field(Some("2031-05"), month, |field| {
        field.min_value("2026-02").max_value("2026-11")
    });
    open(&mut harness);
    assert_eq!(focused(&harness).as_deref(), Some("May 2031"));
    harness.press(Key::ArrowLeft).run();
    harness.run();
    assert_eq!(focused(&harness).as_deref(), Some("November 2026"));
}

// RC-PERIOD-FIELD-1.3: a year field reads the year of a bound given as a month.
#[test]
fn a_year_is_bounded_by_a_month() {
    let mut harness = field(Some("2020"), year, |field| {
        field.min_value("2026-03").max_value("2027-01")
    });
    harness.run();
    assert_eq!(harness.state().validity, [Validity::RangeUnderflow]);
    open(&mut harness);
    harness.state_mut().value = Some("2028".to_owned());
    harness.run();
    assert_eq!(harness.state().validity, [Validity::RangeOverflow]);
}
