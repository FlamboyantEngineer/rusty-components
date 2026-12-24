//! Behaviour of the relative date field, driven through its accessibility tree by role and label,
//! with keys and clicks as a user would.

use egui::{Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Date, DateRange, DateUnit, PresetValue, Relation, RelativeDateField, RelativePreset,
    ValidationStatus, Validity,
};

#[derive(Default)]
struct State {
    value: Option<String>,
    range: Option<DateRange>,
    changes: usize,
    open: bool,
    relation: Option<Relation>,
    status: ValidationStatus,
    message: Option<String>,
    validity: Vec<Validity>,
}

fn record(state: &mut State, response: &rusty_components::RelativeDateFieldResponse) {
    state.changes += usize::from(response.changed);
    state.open = response.open;
    state.relation = response.relation;
    state.status = response.validation.status;
    state.message.clone_from(&response.validation.message);
    state.validity = response
        .validation
        .issues
        .iter()
        .filter_map(|issue| issue.validity)
        .collect();
}

/// 5 March 2026, 9:30 on the wall clock.
fn now() -> f64 {
    let day = Date::new(2026, 3, 5).map_or(0, Date::days);
    (day * 86_400 + 9 * 3_600 + 30 * 60) as f64
}

fn date(
    value: Option<&str>,
    build: impl Fn(RelativeDateField<'_>) -> RelativeDateField<'_> + 'static,
) -> Harness<'static, State> {
    Harness::new_ui_state(
        move |ui, state: &mut State| {
            let response =
                build(RelativeDateField::date("Due", &mut state.value).now(now())).show(ui);
            record(state, &response);
            let _elsewhere = ui.button("Elsewhere");
        },
        State {
            value: value.map(str::to_owned),
            ..State::default()
        },
    )
}

fn trigger_text(harness: &Harness<'_, State>) -> String {
    harness
        .get_by_role_and_label(Role::ComboBox, "Due")
        .accesskit_node()
        .value()
        .unwrap_or_default()
}

fn options(harness: &Harness<'_, State>) -> Vec<(String, bool)> {
    harness
        .query_all_by_role(Role::ListBoxOption)
        .map(|node| {
            let node = node.accesskit_node();
            (node.label().unwrap_or_default(), node.is_disabled())
        })
        .collect()
}

fn open(harness: &mut Harness<'_, State>) {
    harness.get_by_role_and_label(Role::ComboBox, "Due").click();
    harness.run();
}

// RC-RELATIVE-DATE-FIELD-1.2: the trigger reads the value relative to now, the date after it;
// farther than `fallback_after_days` it reads as the date.
#[test]
fn reads_the_value_relative_to_now() {
    let mut harness = date(Some("2026-03-06"), |field| field);
    assert_eq!(trigger_text(&harness), "Tomorrow");
    assert!(harness.query_by_label("Mar 6, 2026").is_some());
    assert_eq!(harness.state().relation, Some(Relation::Future));
    harness.state_mut().value = Some("2026-03-02".to_owned());
    harness.run();
    assert_eq!(trigger_text(&harness), "3 days ago");
    assert_eq!(harness.state().relation, Some(Relation::Past));
    harness.state_mut().value = Some("2026-04-20".to_owned());
    harness.run();
    assert_eq!(trigger_text(&harness), "Apr 20, 2026");
    harness.state_mut().value = None;
    harness.run();
    assert_eq!(trigger_text(&harness), "Select an option");
    assert_eq!(harness.state().relation, None);
}

// RC-RELATIVE-DATE-FIELD-1.3: the default presets; picking one commits its date and closes.
#[test]
fn presets_commit_their_date() {
    let mut harness = date(None, |field| field);
    open(&mut harness);
    assert!(harness.state().open);
    assert_eq!(
        options(&harness),
        ["Today", "Tomorrow", "Yesterday", "Next week", "Last week"]
            .map(|label| (label.to_owned(), false))
    );
    harness
        .get_by_role_and_label(Role::ListBoxOption, "Next week")
        .click();
    harness.run();
    assert_eq!(harness.state().value.as_deref(), Some("2026-03-12"));
    assert_eq!(harness.state().changes, 1);
    assert!(!harness.state().open);
    // Picking the value the field holds reports no change.
    open(&mut harness);
    harness
        .get_by_role_and_label(Role::ListBoxOption, "Next week")
        .click();
    harness.run();
    assert_eq!(harness.state().changes, 1);
}

// RC-RELATIVE-DATE-FIELD-1.3: Arrow Down opens the list, moves through it, and Enter picks.
#[test]
fn keys_open_and_pick() {
    let mut harness = date(None, |field| field);
    harness.get_by_role_and_label(Role::ComboBox, "Due").focus();
    harness.run();
    harness.key_press(Key::ArrowDown);
    harness.run();
    assert!(harness.state().open);
    harness.key_press(Key::ArrowDown);
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().value.as_deref(), Some("2026-03-06"));
    assert!(!harness.state().open);
    harness.key_press(Key::ArrowDown);
    harness.run();
    harness.key_press(Key::Escape);
    harness.run();
    assert!(!harness.state().open);
}

// RC-RELATIVE-DATE-FIELD-1.3: a date and time preset commits the minute.
#[test]
fn date_time_presets_keep_the_time() {
    let mut harness = Harness::new_ui_state(
        |ui, state: &mut State| {
            let response = RelativeDateField::date_time("Due", &mut state.value)
                .now(now())
                .show(ui);
            record(state, &response);
        },
        State::default(),
    );
    open(&mut harness);
    harness
        .get_by_role_and_label(Role::ListBoxOption, "Tomorrow")
        .click();
    harness.run();
    assert_eq!(harness.state().value.as_deref(), Some("2026-03-06T09:30"));
    harness.state_mut().value = Some("2026-03-05T07:10".to_owned());
    harness.run();
    assert_eq!(trigger_text(&harness), "2 hours ago");
}

// RC-RELATIVE-DATE-FIELD-2.2: own labels and computed presets.
#[test]
fn labels_and_computed_presets() {
    let mut harness = date(None, |field| {
        field.presets([
            RelativePreset::new(2, DateUnit::Week).label("In a fortnight"),
            RelativePreset::new(-2, DateUnit::Month),
            RelativePreset::computed("End of the month", |_| {
                Some(PresetValue::Single("2026-03-31".to_owned()))
            }),
        ])
    });
    open(&mut harness);
    assert_eq!(
        options(&harness),
        ["In a fortnight", "2 months ago", "End of the month"]
            .map(|label| (label.to_owned(), false))
    );
    harness
        .get_by_role_and_label(Role::ListBoxOption, "In a fortnight")
        .click();
    harness.run();
    assert_eq!(harness.state().value.as_deref(), Some("2026-03-19"));
    open(&mut harness);
    harness
        .get_by_role_and_label(Role::ListBoxOption, "End of the month")
        .click();
    harness.run();
    assert_eq!(harness.state().value.as_deref(), Some("2026-03-31"));
}

// RC-RELATIVE-DATE-FIELD-2.3: range presets cover their count of units, today included.
#[test]
fn range_presets() {
    let mut harness = Harness::new_ui_state(
        |ui, state: &mut State| {
            let response = RelativeDateField::date_range("Due", &mut state.range)
                .now(now())
                .show(ui);
            record(state, &response);
        },
        State::default(),
    );
    open(&mut harness);
    assert_eq!(
        options(&harness),
        ["Today", "Last 7 days", "Last 30 days", "Next 7 days"]
            .map(|label| (label.to_owned(), false))
    );
    harness
        .get_by_role_and_label(Role::ListBoxOption, "Last 7 days")
        .click();
    harness.run();
    assert_eq!(
        harness.state().range,
        Some(DateRange::new("2026-02-27", "2026-03-05"))
    );
    assert_eq!(trigger_text(&harness), "6 days ago – Today");
    assert_eq!(harness.state().relation, Some(Relation::Present));
}

// RC-RELATIVE-DATE-FIELD-2.4: bounds disable the presets they refuse and make a value outside
// them invalid.
#[test]
fn bounds_disable_presets() {
    let mut harness = date(Some("2026-03-01"), |field| {
        field.min_value("2026-03-02").max_value("2026-03-08")
    });
    assert_eq!(harness.state().validity, [Validity::RangeUnderflow]);
    assert_eq!(
        harness.state().message.as_deref(),
        Some("Choose a value on or after Mar 2, 2026.")
    );
    open(&mut harness);
    assert_eq!(
        options(&harness),
        [
            ("Today", false),
            ("Tomorrow", false),
            ("Yesterday", false),
            ("Next week", true),
            ("Last week", true),
        ]
        .map(|(label, disabled)| (label.to_owned(), disabled))
    );
}

// RC-RELATIVE-DATE-FIELD-2.1: the calendar beside the presets picks a day and closes; a range
// picks its two ends.
#[test]
fn the_calendar_picks() {
    let mut harness = date(None, |field| field.show_calendar(true));
    open(&mut harness);
    assert!(harness.query_by_label("March 2026").is_some());
    harness
        .get_by_role_and_label(Role::Button, "Friday, March 20, 2026")
        .click();
    harness.run();
    assert_eq!(harness.state().value.as_deref(), Some("2026-03-20"));
    assert!(!harness.state().open);

    let mut harness = Harness::new_ui_state(
        |ui, state: &mut State| {
            let response = RelativeDateField::date_range("Due", &mut state.range)
                .now(now())
                .show_calendar(true)
                .show(ui);
            record(state, &response);
        },
        State::default(),
    );
    open(&mut harness);
    harness
        .get_by_role_and_label(Role::Button, "Thursday, March 12, 2026")
        .click();
    harness.run();
    assert!(harness.state().open);
    harness
        .get_by_role_and_label(Role::Button, "Monday, March 9, 2026")
        .click();
    harness.run();
    assert_eq!(
        harness.state().range,
        Some(DateRange::new("2026-03-09", "2026-03-12"))
    );
}

// RC-RELATIVE-DATE-FIELD-1.3: a value the mode cannot read is invalid.
#[test]
fn unreadable_values() {
    let harness = date(Some("2026-02-30"), |field| field);
    assert_eq!(harness.state().validity, [Validity::BadInput]);
    assert_eq!(trigger_text(&harness), "Select an option");
}

// RC-RELATIVE-DATE-FIELD-1.4: read-only and disabled fields never open; both keep the preview.
#[test]
fn locked_fields_stay_closed() {
    let mut harness = date(Some("2026-03-06"), |field| field.read_only(true));
    open(&mut harness);
    assert!(!harness.state().open);
    assert!(harness.query_by_label("Mar 6, 2026").is_some());
    let mut harness = date(Some("2026-03-06"), |field| field.enabled(false));
    open(&mut harness);
    assert!(!harness.state().open);
    assert!(
        harness
            .get_by_role_and_label(Role::ComboBox, "Due")
            .accesskit_node()
            .is_disabled()
    );
}

// RC-RELATIVE-DATE-FIELD-1.3: a preset whose day no value can hold is disabled, whatever its count.
#[test]
fn presets_past_the_calendar_are_disabled() {
    let counts = [
        (i64::MAX, DateUnit::Day),
        (i64::MAX, DateUnit::Week),
        (i64::MIN, DateUnit::Month),
        (i64::MAX, DateUnit::Year),
        (-2_026, DateUnit::Year),
        (8_000, DateUnit::Year),
        (7_973, DateUnit::Year),
    ];
    let mut harness = date(None, move |field| {
        field.presets(counts.map(|(amount, unit)| {
            RelativePreset::new(amount, unit).label(format!("{amount} {unit:?}"))
        }))
    });
    harness.run();
    open(&mut harness);
    let disabled: Vec<bool> = harness
        .query_all_by_role(Role::ListBoxOption)
        .map(|node| node.accesskit_node().is_disabled())
        .collect();
    assert_eq!(disabled, [true, true, true, true, true, true, false]);
}

// RC-RELATIVE-DATE-FIELD-1.3: the words of a preset hold any count.
#[test]
fn any_count_has_words() {
    let mut harness = Harness::new_ui_state(
        |ui, state: &mut State| {
            let presets = [
                RelativePreset::new(i64::MIN, DateUnit::Day),
                RelativePreset::new(i64::MAX, DateUnit::Week),
            ];
            let field = RelativeDateField::date_range("Due", &mut state.range)
                .now(now())
                .presets(presets);
            let response = field.show(ui);
            record(state, &response);
        },
        State::default(),
    );
    open(&mut harness);
    harness.get_by_label("Last 9,223,372,036,854,775,808 days");
    harness.get_by_label("Next 9,223,372,036,854,775,807 weeks");
}

// RC-RELATIVE-DATE-FIELD-1.3: the trigger names the highlighted preset as its active option.
#[test]
fn the_highlighted_preset_is_the_active_one() {
    let mut harness = date(None, |field| field);
    open(&mut harness);
    harness.get_by_role_and_label(Role::ComboBox, "Due").focus();
    harness.run();
    let active = |harness: &Harness<'_, State>, name: &str| {
        harness
            .get_by_role_and_label(Role::ListBoxOption, name)
            .is_focused()
    };
    assert!(active(&harness, "Today"));
    harness.key_press(Key::ArrowDown);
    harness.run();
    assert!(active(&harness, "Tomorrow"));
}

/// The text painted after the trigger, in the muted small type.
fn absolute_after(harness: &Harness<'_, State>) -> Vec<String> {
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let trigger = harness.get_by_role_and_label(Role::ComboBox, "Due").rect();
    crate::drawing::painted_texts(harness)
        .into_iter()
        .filter(|text| {
            text.rect.left() >= trigger.right()
                && text.color == theme.muted()
                && (text.format.font_id.size - theme.tokens.font_size_sm).abs() < 0.01
        })
        .map(|text| text.text)
        .collect()
}

// RC-RELATIVE-DATE-FIELD-1.1: the trigger is a combo box named by the label, its value the words
// it shows, ending in a chevron; then the absolute date in the muted small type, for a date, a
// date and time, or a range's two dates.
#[test]
fn rc_relative_date_field_1_1_the_trigger_and_the_date() {
    let harness = date(Some("2026-03-06"), |field| field);
    assert_eq!(trigger_text(&harness), "Tomorrow");
    assert_eq!(absolute_after(&harness), ["Mar 6, 2026"]);
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let trigger = harness.get_by_role_and_label(Role::ComboBox, "Due").rect();
    let words = crate::drawing::painted_text(&harness, "Tomorrow").rect;
    let chevron = crate::drawing::points_in(&harness.output().shapes, theme.muted())
        .into_iter()
        .any(|point| trigger.contains(point) && point.x > trigger.right() - 30.0);
    assert!(chevron, "a chevron at the trigger's end");
    assert!(trigger.contains_rect(words), "the words inside the trigger");

    let timed = Harness::new_ui_state(
        |ui, state: &mut State| {
            let response = RelativeDateField::date_time("Due", &mut state.value)
                .now(now())
                .show(ui);
            record(state, &response);
        },
        State {
            value: Some("2026-03-05T07:10".to_owned()),
            ..State::default()
        },
    );
    assert_eq!(absolute_after(&timed), ["Mar 5, 2026, 7:10 AM"]);

    let range = Harness::new_ui_state(
        |ui, state: &mut State| {
            let response = RelativeDateField::date_range("Due", &mut state.range)
                .now(now())
                .show(ui);
            record(state, &response);
        },
        State {
            range: Some(DateRange::new("2026-02-27", "2026-03-05")),
            ..State::default()
        },
    );
    assert_eq!(absolute_after(&range), ["Feb 27, 2026 – Mar 5, 2026"]);
}
