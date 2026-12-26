//! Behaviour of the date time field, driven through its accessibility tree by role and label,
//! with keys and clicks as a user would.

use egui::{Event, Key, Role, accesskit::Action};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Date, DatePreset, DateRange, DateTimeField, Granularity, HourCycle, ValidationStatus, Validity,
};

use super::assistive::{ask, reach};
use super::drawing::painted_texts;
use super::support::{Drive as _, Seen, calendar_button, focused_label, now};

#[derive(Default)]
struct State {
    value: Option<String>,
    range: Option<DateRange>,
    seen: Seen,
}

fn record(state: &mut State, response: &rusty_components::DateTimeFieldResponse) {
    state.seen.changes += usize::from(response.changed);
    state.seen.commits += usize::from(response.committed);
    state.seen.open = response.open;
    state.seen.validation(&response.validation);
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
    harness.value_of(Role::SpinButton, name).unwrap_or_default()
}

fn type_in(harness: &mut Harness<'_, State>, segment: &str, text: &str) {
    harness.focus(Role::SpinButton, segment).run();
    for character in text.chars() {
        // A full segment hands the focus to the next one.
        harness.event(egui::Event::Text(character.to_string()));
        harness.run();
    }
}

fn leave(harness: &mut Harness<'_, State>) {
    harness.focus(Role::Button, "Elsewhere").run();
    harness.run();
}

// RC-DATE-TIME-FIELD-1.1, RC-DATE-TIME-FIELD-1.2: a date shows month, day and year segments
// named by their part and the label, read from the ISO value.
#[test]
fn segments_show_the_value() {
    let mut harness = single(date, |field| field);
    assert_eq!(segment_text(&harness, "Month, Due"), "Empty");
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
    assert_eq!(harness.state().seen.commits, 0);
    leave(&mut harness);
    assert_eq!(harness.state().seen.commits, 1);
}

// RC-DATE-TIME-FIELD-5.3: a date typed in part keeps the value and reports the draft.
#[test]
fn a_partial_date_is_incomplete() {
    let mut harness = single(date, |field| field);
    type_in(&mut harness, "Month, Due", "4");
    assert_eq!(harness.state().value, None);
    assert_eq!(harness.state().seen.status, ValidationStatus::Invalid);
    assert_eq!(
        harness.state().seen.message.as_deref(),
        Some("Finish entering the date.")
    );
}

// RC-DATE-TIME-FIELD-5.2: the arrow keys step a segment, wrapping; Enter commits.
#[test]
fn arrow_keys_step_and_enter_commits() {
    let mut harness = single(time, |field| field);
    harness.state_mut().value = Some("23:59".to_owned());
    harness.run();
    harness.focus(Role::SpinButton, "Minute, Due").run();
    harness.press(Key::ArrowUp).run();
    assert_eq!(harness.state().value.as_deref(), Some("23:00"));
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().seen.commits, 1);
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
    assert!(!harness.shows_label("AM/PM, Due"));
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
    harness.click(Role::Button, "Later").run();
    assert_eq!(harness.state().value.as_deref(), Some("10:30"));
    assert_eq!(harness.state().seen.commits, 1);
}

// RC-DATE-TIME-FIELD-2.1: the calendar button opens a month grid; picking a day sets the value,
// commits it and closes the calendar.
#[test]
fn the_calendar_picks_a_day() {
    let mut harness = single(date, |field| field);
    calendar_button(&harness).click();
    harness.run();
    assert!(harness.state().seen.open);
    assert!(harness.shows_label("March 2026"));
    harness.click(Role::Button, "Tuesday, March 17, 2026").run();
    assert_eq!(harness.state().value.as_deref(), Some("2026-03-17"));
    assert_eq!(harness.state().seen.commits, 1);
    assert!(!harness.state().seen.open);
}

// RC-DATE-TIME-FIELD-2.1: the arrow keys move the focused day; Enter picks it; Escape closes.
#[test]
fn calendar_keys_move_and_pick() {
    let mut harness = single(date, |field| field);
    harness.state_mut().value = Some("2026-03-31".to_owned());
    harness.run();
    calendar_button(&harness).click();
    harness.run();
    harness.run();
    harness.press(Key::ArrowRight).run();
    harness.run();
    assert!(harness.shows_label("April 2026"));
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value.as_deref(), Some("2026-04-01"));
    calendar_button(&harness).click();
    harness.run();
    harness.press(Key::Escape).run();
    assert!(!harness.state().seen.open);
}

// RC-DATE-TIME-FIELD-2.2: Today picks the clock's day; Clear empties the value.
#[test]
fn quick_actions() {
    let mut harness = single(date, |field| field);
    calendar_button(&harness).click();
    harness.run();
    harness.click(Role::Button, "Today").run();
    assert_eq!(harness.state().value.as_deref(), Some("2026-03-05"));
    calendar_button(&harness).click();
    harness.run();
    harness.click(Role::Button, "Clear").run();
    assert_eq!(harness.state().value, None);
    let mut harness = single(date_time, |field| field);
    calendar_button(&harness).click();
    harness.run();
    harness.click(Role::Button, "Now").run();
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
        harness.state().seen.message.as_deref(),
        Some("Choose a value on or after 3/10/2026.")
    );
    leave(&mut harness);
    assert_eq!(harness.state().seen.commits, 0);
    calendar_button(&harness).click();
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
    calendar_button(&harness).click();
    harness.run();
    let saturday = harness.get_by_role_and_label(Role::Button, "Saturday");
    assert!(saturday.accesskit_node().is_disabled());
    harness.click(Role::Button, "Monday").run();
    assert_eq!(harness.state().value.as_deref(), Some("2026-03-09"));
    assert_eq!(harness.state().seen.commits, 1);
    let mut harness = single(date, |field| {
        field.unavailable(|date: Date| date.weekday() == 0 || date.weekday() == 6)
    });
    harness.state_mut().value = Some("2026-03-08".to_owned());
    harness.run();
    assert_eq!(
        harness.state().seen.message.as_deref(),
        Some("Choose an available date.")
    );
}

// RC-DATE-TIME-FIELD-1.2: a text the mode cannot read shows empty segments and is invalid.
#[test]
fn unreadable_values() {
    let mut harness = single(date, |field| field);
    harness.state_mut().value = Some("2026-02-30".to_owned());
    harness.run();
    assert_eq!(segment_text(&harness, "Month, Due"), "Empty");
    assert_eq!(
        harness.state().seen.message.as_deref(),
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
    assert!(harness.shows_label("Month, Start date, Trip"));
    calendar_button(&harness).click();
    harness.run();
    harness.click(Role::Button, "Friday, March 13, 2026").run();
    assert_eq!(harness.state().range, None);
    harness.click(Role::Button, "Monday, March 9, 2026").run();
    assert_eq!(
        harness.state().range,
        Some(DateRange::new("2026-03-09", "2026-03-13"))
    );
    assert_eq!(harness.state().seen.commits, 1);
}

// RC-DATE-TIME-FIELD-1.5: read-only and disabled fields never open the calendar.
#[test]
fn locked_fields_stay_closed() {
    let builds: [fn(DateTimeField<'_>) -> DateTimeField<'_>; 2] =
        [|field| field.read_only(true), |field| field.enabled(false)];
    for build in builds {
        let mut harness = single(date, build);
        calendar_button(&harness).click();
        harness.run();
        assert!(!harness.state().seen.open);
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
    let segment = harness.rect_of(Role::SpinButton, "Month, Due");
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

/// Opens the calendar with the keyboard focus on its day.
fn open_calendar(harness: &mut Harness<'_, State>) {
    calendar_button(harness).click();
    harness.run();
    harness.run();
}

/// Presses `key` and lets the focus move.
fn press(harness: &mut Harness<'_, State>, key: Key) {
    harness.press(key).run();
    harness.run();
}

fn weekend(date: Date) -> bool {
    date.weekday() == 0 || date.weekday() == 6
}

// RC-DATE-TIME-FIELD-2.1: the arrow keys walk over unavailable days, which hold focus and refuse
// the pick.
#[test]
fn arrow_keys_walk_over_unavailable_days() {
    let mut harness = single(date, |field| field.unavailable(weekend));
    harness.state_mut().value = Some("2026-03-06".to_owned());
    harness.run();
    open_calendar(&mut harness);
    press(&mut harness, Key::ArrowRight);
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Saturday, March 7, 2026")
    );
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().value.as_deref(), Some("2026-03-06"));
    assert!(harness.state().seen.open);
    press(&mut harness, Key::ArrowRight);
    press(&mut harness, Key::ArrowRight);
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().value.as_deref(), Some("2026-03-09"));
}

// RC-DATE-TIME-FIELD-2.1: the calendar opens on a day within the bounds, the keys stop at them,
// and no page beyond them is offered.
#[test]
fn calendar_keys_stay_within_the_bounds() {
    let mut harness = single(date, |field| {
        field.min_value("2026-01-10").max_value("2026-02-20")
    });
    open_calendar(&mut harness);
    // Today, 5 March, is past the maximum.
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Friday, February 20, 2026")
    );
    press(&mut harness, Key::ArrowDown);
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Friday, February 20, 2026")
    );
    assert!(harness.is_disabled(Role::Button, "Next"));
    press(&mut harness, Key::PageUp);
    press(&mut harness, Key::PageUp);
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Saturday, January 10, 2026")
    );
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().value.as_deref(), Some("2026-01-10"));
}

/// Focuses `segment` and sends `text`, `keys` characters a frame.
fn type_fast(harness: &mut Harness<'_, State>, segment: &str, text: &str, keys: usize) {
    harness.focus(Role::SpinButton, segment).run();
    let characters: Vec<char> = text.chars().collect();
    for chunk in characters.chunks(keys) {
        for character in chunk {
            harness.event(Event::Text(character.to_string()));
        }
        harness.step();
    }
    leave(harness);
}

// RC-DATE-TIME-FIELD-5.1: typing moves through the segments however many keys one frame brings.
#[test]
fn fast_typing_reaches_every_segment() {
    for keys in [1, 2, 3, 8] {
        let mut harness = single(date, |field| field);
        type_fast(&mut harness, "Month, Due", "12252026", keys);
        assert_eq!(
            harness.state().value.as_deref(),
            Some("2026-12-25"),
            "{keys} keys a frame"
        );
        let mut harness = single(time, |field| field);
        type_fast(&mut harness, "Hour, Due", "1030p", keys);
        assert_eq!(
            harness.state().value.as_deref(),
            Some("22:30"),
            "{keys} keys a frame"
        );
    }
}

// RC-DATE-TIME-FIELD-5.3: a day past its month's end shows as the month's last day once the
// reader leaves the field or presses Enter.
#[test]
fn a_day_past_the_month_end_is_corrected_on_leaving() {
    let mut harness = single(date, |field| field);
    type_in(&mut harness, "Month, Due", "02312026");
    leave(&mut harness);
    assert_eq!(harness.state().value.as_deref(), Some("2026-02-28"));
    assert_eq!(segment_text(&harness, "Day, Due"), "28");

    let mut harness = single(date, |field| field);
    harness.state_mut().value = Some("2026-01-31".to_owned());
    harness.run();
    harness.focus(Role::SpinButton, "Month, Due").run();
    press(&mut harness, Key::ArrowUp);
    assert_eq!(segment_text(&harness, "Day, Due"), "31");
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().value.as_deref(), Some("2026-02-28"));
    assert_eq!(segment_text(&harness, "Day, Due"), "28");
}

// RC-DATE-TIME-FIELD-2.1: a day picked over a value shows in the segments.
#[test]
fn a_picked_day_replaces_the_shown_one() {
    let mut harness = single(date, |field| field);
    type_in(&mut harness, "Month, Due", "03312026");
    open_calendar(&mut harness);
    harness.click(Role::Button, "Tuesday, March 17, 2026").run();
    harness.run();
    assert_eq!(harness.state().value.as_deref(), Some("2026-03-17"));
    assert_eq!(segment_text(&harness, "Day, Due"), "17");
}

fn trip(
    value: Option<DateRange>,
    build: impl Fn(DateTimeField<'_>) -> DateTimeField<'_> + 'static,
) -> Harness<'static, State> {
    Harness::new_ui_state(
        move |ui, state: &mut State| {
            let field = DateTimeField::date_range("Trip", &mut state.range).now(now());
            let response = build(field).show(ui);
            record(state, &response);
        },
        State {
            range: value,
            ..State::default()
        },
    )
}

// RC-DATE-TIME-FIELD-4.3: a range reaches as far as the reader pages; only an unavailable day
// stops it.
#[test]
fn a_range_may_span_more_than_ten_years() {
    for (year, months, refuses) in [(2010, 11 * 12, false), (2021, 0, true)] {
        let mut harness = trip(
            Some(DateRange::new(
                format!("{year}-03-01"),
                format!("{year}-03-02"),
            )),
            move |field| {
                if refuses {
                    field.unavailable(|date: Date| date.to_string() == "2021-03-20")
                } else {
                    field
                }
            },
        );
        open_calendar(&mut harness);
        harness
            .click(Role::Button, &format!("Monday, March 1, {year}"))
            .run();
        for _ in 0..months {
            harness.click(Role::Button, "Next").run();
        }
        let past = harness.get_by_role_and_label(Role::Button, "Monday, March 22, 2021");
        assert_eq!(past.accesskit_node().is_disabled(), refuses);
        harness.click(Role::Button, "Monday, March 15, 2021").run();
        assert_eq!(
            harness.state().range,
            Some(DateRange::new(format!("{year}-03-01"), "2021-03-15"))
        );
    }
}

// RC-DATE-TIME-FIELD-1.4: the calendar stays in the years 1 to 9999 a value can be written in.
#[test]
fn the_calendar_stops_at_the_years_a_value_can_hold() {
    for (value, key, page) in [
        ("9999-12-31", Key::ArrowRight, "Next"),
        ("0001-01-01", Key::ArrowLeft, "Previous"),
    ] {
        let mut harness = single(date, |field| field);
        harness.state_mut().value = Some(value.to_owned());
        harness.run();
        open_calendar(&mut harness);
        assert!(harness.is_disabled(Role::Button, page));
        press(&mut harness, key);
        press(&mut harness, Key::Enter);
        assert_eq!(harness.state().value.as_deref(), Some(value));
        assert!(!harness.state().seen.open);
    }
}

// RC-DATE-TIME-FIELD-2.2, RC-DATE-TIME-FIELD-3.2: Now and the presets are judged by the value they
// would write, cut to the granularity.
#[test]
fn quick_actions_are_judged_at_the_granularity() {
    // The clock reads 9:30.
    let mut harness = single(date_time, |field| {
        field
            .granularity(Granularity::Hour)
            .min_value("2026-03-05T09:15")
            .presets([DatePreset::new("Half past", "2026-03-05T09:30")])
    });
    open_calendar(&mut harness);
    for name in ["Now", "Half past"] {
        assert!(harness.is_disabled(Role::Button, name), "{name}");
    }
    let mut harness = single(date_time, |field| {
        field
            .granularity(Granularity::Hour)
            .max_value("2026-03-05T09:15")
    });
    open_calendar(&mut harness);
    harness.click(Role::Button, "Now").run();
    assert_eq!(harness.state().value.as_deref(), Some("2026-03-05T09:00"));
    assert_eq!(harness.state().seen.commits, 1);
}

// RC-DATE-TIME-FIELD-5.1: a digit typed before leaving a segment does not join the ones typed on
// the way back.
#[test]
fn returning_to_a_segment_starts_it_afresh() {
    let mut harness = single(date, |field| field);
    harness.state_mut().value = Some("2026-05-05".to_owned());
    harness.run();
    type_in(&mut harness, "Month, Due", "1");
    leave(&mut harness);
    type_in(&mut harness, "Month, Due", "2");
    assert_eq!(harness.state().value.as_deref(), Some("2026-02-05"));
}

// RC-DATE-TIME-FIELD-5.1: digits of other scripts type as the digits they stand for.
#[test]
fn digits_of_other_scripts_type() {
    for text in ["١٢٢٥٢٠٢٦", "１２２５２０２６"] {
        let mut harness = single(date, |field| field);
        type_in(&mut harness, "Month, Due", text);
        assert_eq!(harness.state().value.as_deref(), Some("2026-12-25"));
    }
}

// RC-DATE-TIME-FIELD-5.2: Backspace on an empty segment moves to the one before it.
#[test]
fn backspace_on_an_empty_segment_moves_back() {
    let mut harness = single(date, |field| field);
    type_in(&mut harness, "Month, Due", "3");
    assert_eq!(focused_label(&harness).as_deref(), Some("Day, Due"));
    press(&mut harness, Key::Backspace);
    assert_eq!(focused_label(&harness).as_deref(), Some("Month, Due"));
    assert_eq!(segment_text(&harness, "Month, Due"), "3");
    press(&mut harness, Key::Backspace);
    assert_eq!(segment_text(&harness, "Month, Due"), "Empty");
    press(&mut harness, Key::Backspace);
    assert_eq!(focused_label(&harness).as_deref(), Some("Month, Due"));
}

// RC-DATE-TIME-FIELD-1.4: the message names the first value the field accepts at its granularity.
#[test]
fn a_minimum_is_named_at_the_granularity() {
    for (value, granularity, min, named) in [
        ("09:00", Granularity::Hour, "09:30", "10 AM"),
        ("10:30", Granularity::Minute, "10:30:30", "10:31 AM"),
        ("09:00", Granularity::Hour, "10:00", "10 AM"),
        // No whole hour is left in the day: the bound as it was written.
        ("09:00", Granularity::Hour, "23:30", "23:30"),
    ] {
        let mut harness = single(time, move |field| {
            field.granularity(granularity).min_value(min)
        });
        harness.state_mut().value = Some(value.to_owned());
        harness.run();
        let message = harness.state().seen.message.clone().unwrap_or_default();
        assert_eq!(message, format!("Choose a value on or after {named}."));
    }
    let mut harness = single(date_time, |field| {
        field
            .granularity(Granularity::Hour)
            .min_value("2026-03-05T23:30")
    });
    harness.state_mut().value = Some("2026-03-05T23:00".to_owned());
    harness.run();
    assert_eq!(
        harness.state().seen.message.as_deref(),
        Some("Choose a value on or after 3/6/2026, 12 AM.")
    );
}

// RC-DATE-TIME-FIELD-3.1: a long range is refused for an unavailable end, and for an unavailable
// day within it.
#[test]
fn a_long_range_checks_its_ends_and_its_days() {
    for (start, end) in [
        ("2015-01-01", "2026-12-25"),
        ("2015-01-01", "2026-12-31"),
        ("1826-01-01", "2026-12-25"),
        ("2026-12-25", "2226-01-01"),
    ] {
        let harness = trip(Some(DateRange::new(start, end)), |field| {
            field.unavailable(|date: Date| date.to_string() == "2026-12-25")
        });
        assert_eq!(
            harness.state().seen.message.as_deref(),
            Some("Choose an available date."),
            "{start} to {end}"
        );
    }
}

// RC-DATE-TIME-FIELD-4.6, RC-DATE-TIME-FIELD-5.1: a step button and the wheel drop the digits
// typed before them: the segment shows the stepped hour, and the next digit starts afresh.
#[test]
fn a_step_drops_the_digits_typed_before_it() {
    for wheel in [false, true] {
        let mut harness = single(time, |field| field);
        harness.state_mut().value = Some("05:30".to_owned());
        harness.run();
        type_in(&mut harness, "Hour, Due", "1");
        assert_eq!(harness.state().value.as_deref(), Some("01:30"));
        if wheel {
            harness
                .get_by_role_and_label(Role::SpinButton, "Hour, Due")
                .hover();
            harness.run();
            harness.event(Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, 1.0),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
                source: egui::MouseWheelSource::Wheel,
            });
        } else {
            harness.click(Role::Button, "Later");
        }
        harness.run();
        assert_eq!(harness.state().value.as_deref(), Some("02:30"));
        assert_eq!(segment_text(&harness, "Hour, Due"), "2", "wheel: {wheel}");
        harness.type_in(Role::SpinButton, "Hour, Due", "2").run();
        assert_eq!(harness.state().value.as_deref(), Some("02:30"));
        assert_eq!(segment_text(&harness, "Hour, Due"), "2", "wheel: {wheel}");
    }
}

// RC-DATE-TIME-FIELD-1.2, RC-DATE-TIME-FIELD-4.1: the segments are read again when the clock
// changes between 12 and 24 hours, so an edit keeps the half of the day.
#[test]
fn a_changed_hour_cycle_keeps_the_time() {
    let mut harness = Harness::new_ui_state(
        |ui, (state, cycle): &mut (State, HourCycle)| {
            let response = time(&mut state.value).hour_cycle(*cycle).show(ui);
            record(state, &response);
        },
        (
            State {
                value: Some("21:05".to_owned()),
                ..State::default()
            },
            HourCycle::H12,
        ),
    );
    harness.run();
    let segment = |harness: &Harness<'_, (State, HourCycle)>, name: &str| {
        harness.value_of(Role::SpinButton, name).unwrap_or_default()
    };
    let step_minutes = |harness: &mut Harness<'_, (State, HourCycle)>| {
        harness.focus(Role::SpinButton, "Minute, Due").run();
        harness.press(Key::ArrowUp).run();
        harness.state().0.value.clone()
    };
    harness.state_mut().1 = HourCycle::H24;
    harness.run();
    assert_eq!(segment(&harness, "Hour, Due"), "21");
    assert_eq!(step_minutes(&mut harness).as_deref(), Some("21:06"));
    harness.state_mut().1 = HourCycle::H12;
    harness.run();
    assert_eq!(segment(&harness, "Hour, Due"), "9");
    assert_eq!(segment(&harness, "AM/PM, Due"), "PM");
    assert_eq!(step_minutes(&mut harness).as_deref(), Some("21:07"));
}

/// The days of March 2026 the open calendar announces as chosen.
fn chosen_days<S>(harness: &Harness<'_, S>) -> Vec<String> {
    harness
        .query_all_by_role(Role::Button)
        .filter(|node| node.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True))
        .filter_map(|node| node.accesskit_node().label())
        .filter_map(|name| {
            let day = name.split_once("March ")?.1.strip_suffix(", 2026")?;
            Some(day.to_owned())
        })
        .collect()
}

// RC-DATE-TIME-FIELD-4.3: while a range's last day is chosen, every day from the first to the one
// pointed at, or the one the keys moved to, is marked.
#[test]
fn the_days_of_a_range_being_chosen_are_marked() {
    let mut harness = Harness::new_ui_state(
        |ui, state: &mut State| {
            let response = DateTimeField::date_range("Trip", &mut state.range)
                .now(now())
                .show(ui);
            record(state, &response);
        },
        State::default(),
    );
    open_calendar(&mut harness);
    harness.click(Role::Button, "Monday, March 9, 2026").run();
    assert_eq!(chosen_days(&harness), ["9"]);
    harness
        .get_by_role_and_label(Role::Button, "Friday, March 13, 2026")
        .hover();
    harness.run();
    harness.run();
    assert_eq!(chosen_days(&harness), ["9", "10", "11", "12", "13"]);
    // The keys go on from the day pointed at, though the pointer rests on it.
    press(&mut harness, Key::ArrowLeft);
    assert_eq!(chosen_days(&harness), ["9", "10", "11", "12"]);
    press(&mut harness, Key::ArrowUp);
    assert_eq!(chosen_days(&harness), ["5", "6", "7", "8", "9"]);
    press(&mut harness, Key::Enter);
    assert_eq!(
        harness.state().range,
        Some(DateRange::new("2026-03-05", "2026-03-09"))
    );
}

// RC-DATE-TIME-FIELD-1.5: a read-only field's segments are read-only, not disabled, and its
// calendar button, which opens nothing, is no Tab stop.
#[test]
fn a_read_only_field_is_not_disabled() {
    let mut harness = single(date, |field| field.read_only(true));
    harness.state_mut().value = Some("2026-03-05".to_owned());
    harness.run();
    for name in ["Month, Due", "Day, Due", "Year, Due"] {
        let node = harness.get_by_role_and_label(Role::SpinButton, name);
        assert!(!node.accesskit_node().is_disabled(), "{name}");
        assert!(node.accesskit_node().is_read_only(), "{name}");
    }
    let mut stops = Vec::new();
    for _ in 0..4 {
        press(&mut harness, Key::Tab);
        stops.extend(focused_label(&harness));
    }
    assert_eq!(stops, ["Month, Due", "Day, Due", "Year, Due", "Elsewhere"]);
    assert_eq!(harness.state().value.as_deref(), Some("2026-03-05"));
}

// RC-DATE-TIME-FIELD-1.4: the field's own issues name their kind, so a host can word its own message.
#[test]
fn own_issues_name_their_kind() {
    let mut harness = single(date, |field| {
        field
            .min_value("2026-03-10")
            .max_value("2026-03-20")
            .unavailable(|date: Date| date.weekday() == 0)
    });
    for (value, kind) in [
        ("2026-03-05", Some(Validity::RangeUnderflow)),
        ("2026-03-25", Some(Validity::RangeOverflow)),
        ("2026-03-15", Some(Validity::CustomError)),
        ("2026-02-30", Some(Validity::BadInput)),
        ("2026-03-12", None),
    ] {
        harness.state_mut().value = Some(value.to_owned());
        harness.run();
        assert_eq!(
            harness.state().seen.validity,
            Vec::from_iter(kind),
            "{value}"
        );
    }
    let mut harness = single(date, |field| field);
    type_in(&mut harness, "Month, Due", "3");
    assert_eq!(harness.state().seen.validity, [Validity::BadInput]);
    let harness = trip(Some(DateRange::new("2026-03-13", "2026-03-09")), |field| {
        field
    });
    assert_eq!(harness.state().seen.validity, [Validity::RangeUnderflow]);
}

// RC-DATE-TIME-FIELD-1.1: a segment tells its number and bounds and takes a number; the calendar
// button is named after its field and says whether its calendar is open, which no segment does.
#[test]
fn assistive_technology_reads_the_segments_and_the_calendar_button() {
    let mut harness = single(date, |field| field);
    let bounds = |now, min, max| [now, Some(min), Some(max), Some(1.0)];
    let month = |harness: &Harness<'_, State>| reach(harness, Role::SpinButton, "Month, Due");
    assert_eq!(month(&harness), bounds(None, 1.0, 12.0));
    harness.state_mut().value = Some("2026-02-05".to_owned());
    harness.run();
    assert_eq!(month(&harness), bounds(Some(2.0), 1.0, 12.0));
    let day = reach(&harness, Role::SpinButton, "Day, Due");
    assert_eq!(day, bounds(Some(5.0), 1.0, 28.0));
    ask(
        &mut harness,
        Role::SpinButton,
        "Month, Due",
        Action::SetValue,
        Some(4.0),
    );
    assert_eq!(harness.state().value.as_deref(), Some("2026-04-05"));

    let expanded = |harness: &Harness<'_, State>, role: Role, label: &str| {
        let node = harness.get_by_role_and_label(role, label);
        node.accesskit_node().data().is_expanded()
    };
    assert_eq!(expanded(&harness, Role::SpinButton, "Month, Due"), None);
    assert_eq!(
        expanded(&harness, Role::Button, "Calendar, Due"),
        Some(false)
    );
    harness.click(Role::Button, "Calendar, Due").run();
    assert_eq!(
        expanded(&harness, Role::Button, "Calendar, Due"),
        Some(true)
    );
    let harness = single(time, |field| field);
    assert_eq!(expanded(&harness, Role::SpinButton, "Hour, Due"), None);
}

/// The lines painted in the last frame inside `area`, and those crossing its edge.
fn lines_at(harness: &Harness<'_, State>, area: egui::Rect) -> Vec<egui::Rect> {
    let shapes = harness.output().shapes.iter();
    shapes
        .filter_map(|clipped| {
            let line = clipped.shape.visual_bounding_rect();
            let is_line = matches!(clipped.shape, egui::Shape::LineSegment { .. });
            (is_line && area.intersects(line)).then_some(line)
        })
        .collect()
}

// RC-DATE-TIME-FIELD-3.2: the rule after the presets ends with the calendar beside it.
#[test]
fn the_rule_beside_the_presets_stays_in_the_popup() {
    let mut harness = single(date, |field| {
        field.presets([DatePreset::new("Monday", "2026-03-09")])
    });
    calendar_button(&harness).click();
    harness.run();
    let days = harness.query_all_by_role(Role::Button);
    let days = days.map(|day| day.rect().bottom()).fold(0.0, f32::max);
    let rules: Vec<egui::Rect> = lines_at(&harness, egui::Rect::EVERYTHING)
        .into_iter()
        .filter(|line| line.height() > 100.0)
        .collect();
    assert_eq!(rules.len(), 1, "one rule: {rules:?}");
    // At most the calendar's padding under the last week.
    let past = rules[0].bottom() - days;
    assert!((-1.0..=12.5).contains(&past), "{:?} by {days}", rules[0]);
}

// RC-DATE-TIME-FIELD-2.1: a refused day, a day of another month and a day outside the bounds look
// different from one another and from a day to pick.
#[test]
fn days_that_cannot_be_picked_say_why() {
    let mut harness = single(date, |field| {
        field
            .min_value("2026-03-03")
            .unavailable(|date: Date| date.to_string() == "2026-03-12")
    });
    calendar_button(&harness).click();
    harness.run();
    let look = |name: &str| {
        let day = harness.rect_of(Role::Button, name);
        let mut texts = painted_texts(&harness).into_iter();
        let number = texts.find(|text| day.contains(text.rect.center()));
        let number = number.expect("the day has a number");
        (number.color, lines_at(&harness, day.shrink(1.0)).len())
    };
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let faded = theme.disabled(theme.muted());
    assert_eq!(look("Wednesday, March 11, 2026"), (theme.text(), 0));
    assert_eq!(
        look("Monday, March 2, 2026"),
        (theme.muted(), 0),
        "too early"
    );
    assert_eq!(look("Thursday, April 2, 2026"), (faded, 0), "another month");
    assert_eq!(look("Thursday, March 12, 2026"), (faded, 7), "refused");
}

// RC-DATE-TIME-FIELD-1.5, RC-FIELD-3.3: a required field shows its validation once the reader
// has left it, whether it waits for a change or for the focus to leave; the owner's error shows
// from the start.
#[test]
fn a_field_shows_its_validation_once_left() {
    use rusty_components::ValidationMode;
    for mode in [ValidationMode::Change, ValidationMode::Blur] {
        let mut harness = single(date, move |field| {
            field.required(true).validation_mode(mode)
        });
        harness.run();
        assert_eq!(harness.state().seen.message, None, "{mode:?}");
        harness.focus(Role::SpinButton, "Month, Due").run();
        leave(&mut harness);
        assert_eq!(
            harness.state().seen.message.as_deref(),
            Some("A value is required."),
            "{mode:?}"
        );
        assert!(harness.shows_label("A value is required."), "{mode:?}");
    }
    let mut harness = single(date, |field| field.error(Some("Choose a working day.")));
    harness.run();
    assert!(harness.shows_label("Choose a working day."));
    assert_eq!(harness.state().seen.status, ValidationStatus::Invalid);
}

// RC-DATE-TIME-FIELD-1.3, RC-DATE-TIME-FIELD-4.6: a step by the wheel or by assistive technology
// commits at once, whether the field has focus or not; a value out of bounds commits nothing.
#[test]
fn a_stepped_time_commits_at_once() {
    use egui::accesskit::Action;

    let hour = "Hour, Due";
    let mut harness = single(time, |field| field.max_value("10:59"));
    harness.state_mut().value = Some("08:30".to_owned());
    harness.run();
    let step = |harness: &mut Harness<'_, _>, action| {
        super::assistive::ask(harness, Role::SpinButton, hour, action, None);
    };
    step(&mut harness, Action::Increment);
    assert_eq!(harness.state().value.as_deref(), Some("09:30"));
    assert_eq!(harness.state().seen.commits, 1);

    harness
        .get_by_role_and_label(Role::SpinButton, hour)
        .hover();
    harness.run();
    let notch = Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, 1.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
        source: egui::MouseWheelSource::Wheel,
    };
    harness.event(notch.clone());
    harness.run();
    assert_eq!(harness.state().value.as_deref(), Some("10:30"));
    assert_eq!(harness.state().seen.commits, 2);

    harness.event(notch);
    harness.run();
    assert_eq!(harness.state().value.as_deref(), Some("11:30"));
    assert_eq!(harness.state().seen.commits, 2);
}

// RC-DATE-TIME-FIELD-1.3: a date that assistive technology steps in a field without focus commits,
// since no focus leaves the field later; typed digits still wait for Enter.
#[test]
fn a_date_stepped_without_focus_commits() {
    let mut harness = single(date, |field| field);
    harness.state_mut().value = Some("2026-04-13".to_owned());
    harness.run();
    super::assistive::ask(
        &mut harness,
        Role::SpinButton,
        "Day, Due",
        egui::accesskit::Action::Increment,
        None,
    );
    assert_eq!(harness.state().value.as_deref(), Some("2026-04-14"));
    assert_eq!(harness.state().seen.commits, 1);
    type_in(&mut harness, "Day, Due", "20");
    assert_eq!(harness.state().value.as_deref(), Some("2026-04-20"));
    assert_eq!(harness.state().seen.commits, 1);
}
