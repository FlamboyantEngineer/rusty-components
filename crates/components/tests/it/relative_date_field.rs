//! Behaviour of the relative date field, driven through its accessibility tree by role and label,
//! with keys and clicks as a user would.

use egui::{Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Date, DateRange, DateUnit, PresetValue, Relation, RelativeDateField, RelativePreset, Validity,
};

use super::support::{Drive as _, Seen, now, page_of};

#[derive(Default)]
struct State {
    value: Option<String>,
    range: Option<DateRange>,
    minimum: Option<&'static str>,
    relation: Option<Relation>,
    seen: Seen,
}

fn record(state: &mut State, response: &rusty_components::RelativeDateFieldResponse) {
    state.seen.changes += usize::from(response.changed);
    state.seen.open = response.open;
    state.relation = response.relation;
    state.seen.validation(&response.validation);
}

/// The field `make` gives, with the clock at [`now`].
fn field(
    state: State,
    make: impl Fn(&mut State) -> RelativeDateField<'_> + 'static,
) -> Harness<'static, State> {
    page_of(state, move |ui, state| {
        let response = make(state).now(now()).show(ui);
        record(state, &response);
    })
}

fn date(
    value: Option<&str>,
    build: impl Fn(RelativeDateField<'_>) -> RelativeDateField<'_> + 'static,
) -> Harness<'static, State> {
    let state = State {
        value: value.map(str::to_owned),
        ..State::default()
    };
    field(state, move |state| {
        build(RelativeDateField::date("Due", &mut state.value))
    })
}

fn date_time(value: Option<&str>) -> Harness<'static, State> {
    let state = State {
        value: value.map(str::to_owned),
        ..State::default()
    };
    field(state, |state| {
        RelativeDateField::date_time("Due", &mut state.value)
    })
}

fn date_range(
    range: Option<DateRange>,
    build: impl Fn(RelativeDateField<'_>) -> RelativeDateField<'_> + 'static,
) -> Harness<'static, State> {
    let state = State {
        range,
        ..State::default()
    };
    field(state, move |state| {
        build(RelativeDateField::date_range("Due", &mut state.range))
    })
}

fn trigger_text(harness: &Harness<'_, State>) -> String {
    harness.value_of(Role::ComboBox, "Due").unwrap_or_default()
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
    harness.click(Role::ComboBox, "Due").run();
}

// RC-RELATIVE-DATE-FIELD-1.2: the trigger reads the value relative to now, the date after it;
// farther than `fallback_after_days` it reads as the date.
#[test]
fn reads_the_value_relative_to_now() {
    let mut harness = date(Some("2026-03-06"), |field| field);
    assert_eq!(trigger_text(&harness), "Tomorrow");
    assert!(harness.shows_label("Mar 6, 2026"));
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

// RC-RELATIVE-DATE-FIELD-1.1, RC-RELATIVE-DATE-FIELD-1.2. Without a clock the
// trigger and preview share the absolute date and time. No preset has a value.
#[test]
fn without_a_clock_the_time_is_absolute() {
    let state = State {
        value: Some("2026-03-05T07:10".to_owned()),
        ..State::default()
    };
    let mut harness = page_of(state, |ui, state| {
        let response = RelativeDateField::date_time("Due", &mut state.value).show(ui);
        record(state, &response);
    });
    assert_eq!(trigger_text(&harness), "Mar 5, 2026, 7:10 AM");
    assert_eq!(absolute_after(&harness), ["Mar 5, 2026, 7:10 AM"]);
    assert_eq!(harness.state().relation, None);
    open(&mut harness);
    assert_eq!(
        options(&harness),
        ["Today", "Tomorrow", "Yesterday", "Next week", "Last week"]
            .map(|label| (label.to_owned(), true))
    );
}

// RC-RELATIVE-DATE-FIELD-1.3: the default presets; picking one commits its date and closes.
#[test]
fn presets_commit_their_date() {
    let mut harness = date(None, |field| field);
    open(&mut harness);
    assert!(harness.state().seen.open);
    assert_eq!(
        options(&harness),
        ["Today", "Tomorrow", "Yesterday", "Next week", "Last week"]
            .map(|label| (label.to_owned(), false))
    );
    harness.click(Role::ListBoxOption, "Next week").run();
    assert_eq!(harness.state().value.as_deref(), Some("2026-03-12"));
    assert_eq!(harness.state().seen.changes, 1);
    assert!(!harness.state().seen.open);
    // Picking the value the field holds reports no change.
    open(&mut harness);
    harness.click(Role::ListBoxOption, "Next week").run();
    assert_eq!(harness.state().seen.changes, 1);
}

// RC-RELATIVE-DATE-FIELD-1.3: Arrow Down opens the list, moves through it, and Enter picks.
#[test]
fn keys_open_and_pick() {
    let mut harness = date(None, |field| field);
    harness.focus(Role::ComboBox, "Due").run();
    harness.press(Key::ArrowDown).run();
    assert!(harness.state().seen.open);
    harness.press(Key::ArrowDown).run();
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value.as_deref(), Some("2026-03-06"));
    assert!(!harness.state().seen.open);
    harness.press(Key::ArrowDown).run();
    harness.press(Key::Escape).run();
    assert!(!harness.state().seen.open);
}

// RC-RELATIVE-DATE-FIELD-1.3: a date and time preset commits the minute.
#[test]
fn date_time_presets_keep_the_time() {
    let mut harness = date_time(None);
    open(&mut harness);
    harness.click(Role::ListBoxOption, "Tomorrow").run();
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
    harness.click(Role::ListBoxOption, "In a fortnight").run();
    assert_eq!(harness.state().value.as_deref(), Some("2026-03-19"));
    open(&mut harness);
    harness.click(Role::ListBoxOption, "End of the month").run();
    assert_eq!(harness.state().value.as_deref(), Some("2026-03-31"));
}

// RC-RELATIVE-DATE-FIELD-1.3, 2.2: a computed value must fit the same calendar as an offset.
#[test]
fn computed_presets_cannot_commit_year_zero() {
    let mut single = date(None, |field| {
        field.presets([
            RelativePreset::computed("Before the calendar", |_| {
                Some(PresetValue::Single("0000-12-31".to_owned()))
            }),
            RelativePreset::computed("First day", |_| {
                Some(PresetValue::Single("0001-01-01".to_owned()))
            }),
        ])
    });
    open(&mut single);
    assert!(single.is_disabled(Role::ListBoxOption, "Before the calendar"));
    single.press(Key::Enter).run();
    assert_eq!(single.state().value.as_deref(), Some("0001-01-01"));

    let mut range = date_range(None, |field| {
        field.presets([RelativePreset::computed("Spans the boundary", |_| {
            Some(PresetValue::Range(DateRange::new(
                "0000-12-31",
                "0001-01-01",
            )))
        })])
    });
    open(&mut range);
    assert!(range.is_disabled(Role::ListBoxOption, "Spans the boundary"));
    range.click(Role::ListBoxOption, "Spans the boundary").run();
    assert_eq!(range.state().range, None);
    assert_eq!(range.state().seen.changes, 0);
}

// RC-RELATIVE-DATE-FIELD-2.3: range presets cover their count of units, today included.
#[test]
fn range_presets() {
    let mut harness = date_range(None, |field| field);
    open(&mut harness);
    assert_eq!(
        options(&harness),
        ["Today", "Last 7 days", "Last 30 days", "Next 7 days"]
            .map(|label| (label.to_owned(), false))
    );
    harness.click(Role::ListBoxOption, "Last 7 days").run();
    assert_eq!(
        harness.state().range,
        Some(DateRange::new("2026-02-27", "2026-03-05"))
    );
    assert_eq!(trigger_text(&harness), "6 days ago – Today");
    assert_eq!(harness.state().relation, Some(Relation::Present));
}

// RC-RELATIVE-DATE-FIELD-2.3. Only the included days have to be writable.
#[test]
fn ranges_can_reach_both_ends_of_the_calendar() {
    for (day, direction) in [("0001-01-01", -1), ("9999-12-31", 1)] {
        let seconds = Date::parse(day).expect("calendar boundary").days() * 86_400;
        let mut harness = page_of(State::default(), move |ui, state| {
            let response = RelativeDateField::date_range("Due", &mut state.range)
                .now(seconds as f64)
                .presets([
                    RelativePreset::new(direction, DateUnit::Day).label("One day"),
                    RelativePreset::new(2 * direction, DateUnit::Day).label("Two days"),
                    RelativePreset::new(0, DateUnit::Week),
                ])
                .show(ui);
            record(state, &response);
        });
        open(&mut harness);
        assert_eq!(
            options(&harness),
            [("One day", false), ("Two days", true), ("Today", false)]
                .map(|(label, disabled)| (label.to_owned(), disabled))
        );
        harness.click(Role::ListBoxOption, "One day").run();
        assert_eq!(harness.state().range, Some(DateRange::new(day, day)));
        assert_eq!(harness.state().seen.changes, 1);
    }
}

// RC-RELATIVE-DATE-FIELD-2.1, RC-RELATIVE-DATE-FIELD-2.4. If bounds exclude
// the first pick, the next day starts a fresh range.
#[test]
fn range_drops_a_first_pick_outside_new_bounds() {
    let mut harness = field(State::default(), |state| {
        let field = RelativeDateField::date_range("Due", &mut state.range).show_calendar(true);
        match state.minimum {
            Some(minimum) => field.min_value(minimum),
            None => field,
        }
    });
    open(&mut harness);
    harness.click(Role::Button, "Monday, March 9, 2026").run();
    harness.state_mut().minimum = Some("2026-03-10");
    harness.run();
    harness
        .click(Role::Button, "Thursday, March 12, 2026")
        .run();
    assert!(harness.state().seen.open);
    assert_eq!(harness.state().range, None);
    assert_eq!(harness.state().seen.changes, 0);
    harness.click(Role::Button, "Friday, March 20, 2026").run();
    assert_eq!(
        harness.state().range,
        Some(DateRange::new("2026-03-12", "2026-03-20"))
    );
    assert_eq!(harness.state().seen.changes, 1);
}

// RC-RELATIVE-DATE-FIELD-2.4: bounds disable the presets they refuse and make a value outside
// them invalid.
#[test]
fn bounds_disable_presets() {
    let mut harness = date(Some("2026-03-01"), |field| {
        field.min_value("2026-03-02").max_value("2026-03-08")
    });
    assert_eq!(harness.state().seen.validity, [Validity::RangeUnderflow]);
    assert_eq!(
        harness.state().seen.message.as_deref(),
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
    assert!(harness.shows_label("March 2026"));
    harness.click(Role::Button, "Friday, March 20, 2026").run();
    assert_eq!(harness.state().value.as_deref(), Some("2026-03-20"));
    assert!(!harness.state().seen.open);

    let mut harness = date_range(None, |field| field.show_calendar(true));
    open(&mut harness);
    harness
        .click(Role::Button, "Thursday, March 12, 2026")
        .run();
    assert!(harness.state().seen.open);
    harness.click(Role::Button, "Monday, March 9, 2026").run();
    assert_eq!(
        harness.state().range,
        Some(DateRange::new("2026-03-09", "2026-03-12"))
    );
}

// RC-RELATIVE-DATE-FIELD-1.3: a value the mode cannot read is invalid.
#[test]
fn unreadable_values() {
    let harness = date(Some("2026-02-30"), |field| field);
    assert_eq!(harness.state().seen.validity, [Validity::BadInput]);
    assert_eq!(trigger_text(&harness), "Select an option");
    let timed = date_time(Some("0000-12-31T23:59"));
    assert_eq!(timed.state().seen.validity, [Validity::BadInput]);
    assert_eq!(trigger_text(&timed), "Select an option");
}

// RC-RELATIVE-DATE-FIELD-1.4: read-only and disabled fields never open; both keep the preview.
#[test]
fn locked_fields_stay_closed() {
    let mut harness = date(Some("2026-03-06"), |field| field.read_only(true));
    open(&mut harness);
    assert!(!harness.state().seen.open);
    assert!(harness.shows_label("Mar 6, 2026"));
    let mut harness = date(Some("2026-03-06"), |field| field.enabled(false));
    open(&mut harness);
    assert!(!harness.state().seen.open);
    assert!(harness.is_disabled(Role::ComboBox, "Due"));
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
    open(&mut harness);
    let disabled: Vec<bool> = options(&harness)
        .into_iter()
        .map(|(_, disabled)| disabled)
        .collect();
    assert_eq!(disabled, [true, true, true, true, true, true, false]);
}

// RC-RELATIVE-DATE-FIELD-1.3: the words of a preset hold any count.
#[test]
fn any_count_has_words() {
    let mut harness = date_range(None, |field| {
        field.presets([
            RelativePreset::new(i64::MIN, DateUnit::Day),
            RelativePreset::new(i64::MAX, DateUnit::Week),
        ])
    });
    open(&mut harness);
    harness.get_by_label("Last 9,223,372,036,854,775,808 days");
    harness.get_by_label("Next 9,223,372,036,854,775,807 weeks");
}

// RC-RELATIVE-DATE-FIELD-1.3: the trigger names the highlighted preset as its active option.
#[test]
fn the_highlighted_preset_is_the_active_one() {
    let mut harness = date(None, |field| field);
    open(&mut harness);
    harness.focus(Role::ComboBox, "Due").run();
    let active =
        |harness: &Harness<'_, State>, name: &str| harness.has_focus(Role::ListBoxOption, name);
    assert!(active(&harness, "Today"));
    harness.press(Key::ArrowDown).run();
    assert!(active(&harness, "Tomorrow"));
}

/// The text painted after the trigger, in the muted small type.
fn absolute_after(harness: &Harness<'_, State>) -> Vec<String> {
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let trigger = harness.rect_of(Role::ComboBox, "Due");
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
    let trigger = harness.rect_of(Role::ComboBox, "Due");
    let words = crate::drawing::painted_text(&harness, "Tomorrow").rect;
    let chevron = crate::drawing::points_in(&harness.output().shapes, theme.muted())
        .into_iter()
        .any(|point| trigger.contains(point) && point.x > trigger.right() - 30.0);
    assert!(chevron, "a chevron at the trigger's end");
    assert!(trigger.contains_rect(words), "the words inside the trigger");

    let timed = date_time(Some("2026-03-05T07:10"));
    assert_eq!(absolute_after(&timed), ["Mar 5, 2026, 7:10 AM"]);

    let range = date_range(Some(DateRange::new("2026-02-27", "2026-03-05")), |field| {
        field
    });
    assert_eq!(absolute_after(&range), ["Feb 27, 2026 – Mar 5, 2026"]);
}
