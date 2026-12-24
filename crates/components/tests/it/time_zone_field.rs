//! Behaviour of the time zone field, driven through its accessibility tree by role and label,
//! with keys and clicks as a user would.

use egui::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{TimeZoneField, ValidationStatus};

use super::support::{Drive as _, Seen, names_of};

#[derive(Default)]
struct State {
    value: Option<String>,
    seen: Seen,
}

/// 1 July 2026, noon UTC.
const JULY: f64 = 1_782_907_200.0;

fn field(
    value: Option<&str>,
    build: impl Fn(TimeZoneField<'_>) -> TimeZoneField<'_> + 'static,
) -> Harness<'static, State> {
    Harness::new_ui_state(
        move |ui, state: &mut State| {
            let response = build(TimeZoneField::new("Zone", &mut state.value)).show(ui);
            state.seen.changes += usize::from(response.changed);
            state.seen.validation(&response.validation);
        },
        State {
            value: value.map(str::to_owned),
            ..State::default()
        },
    )
}

fn open(harness: &mut Harness<'_, State>) {
    harness.click(Role::ComboBox, "Zone").run();
    harness.run();
}

fn trigger_text(harness: &Harness<'_, State>) -> String {
    harness.value_of(Role::ComboBox, "Zone").unwrap_or_default()
}

// RC-TIME-ZONE-FIELD-1.2: the zones are ordered by their offset at the reference instant, west to
// east, shown with spaces for underscores and described by their offset.
#[test]
fn zones_in_offset_order() {
    let mut harness = field(None, |field| {
        field.reference_time(JULY).zones([
            "Asia/Kathmandu",
            "America/New_York",
            "UTC",
            "Europe/Paris",
        ])
    });
    open(&mut harness);
    assert_eq!(
        names_of(&harness, Role::ListBoxOption),
        [
            "America/New York GMT-04:00",
            "UTC GMT",
            "Europe/Paris GMT+02:00",
            "Asia/Kathmandu GMT+05:45",
        ]
    );
    harness
        .click(Role::ListBoxOption, "Europe/Paris GMT+02:00")
        .run();
    assert_eq!(harness.state().value.as_deref(), Some("Europe/Paris"));
    assert_eq!(harness.state().seen.changes, 1);
}

// RC-TIME-ZONE-FIELD-1.2: the filter matches the identifier and the offset.
#[test]
fn the_filter_matches_offsets() {
    let mut harness = field(None, |field| {
        field
            .reference_time(JULY)
            .zones(["Asia/Kathmandu", "America/New_York", "Europe/Paris"])
    });
    open(&mut harness);
    harness.get_by_label("Filter Zone").type_text("+05:45");
    harness.run();
    assert_eq!(
        names_of(&harness, Role::ListBoxOption),
        ["Asia/Kathmandu GMT+05:45"]
    );
}

// RC-TIME-ZONE-FIELD-1.2: the default list holds the database's geographic zones and UTC.
#[test]
fn every_zone_by_default() {
    let mut harness = field(None, |field| field.reference_time(JULY));
    open(&mut harness);
    let count = harness
        .query_all_by_role(Role::ListBoxOption)
        .next()
        .and_then(|zone| zone.accesskit_node().data().size_of_set());
    assert!(count.is_some_and(|count| count > 300), "{count:?} zones");
    harness.get_by_label("Filter Zone").type_text("Kiritimati");
    harness.run();
    assert!(
        names_of(&harness, Role::ListBoxOption)
            .iter()
            .any(|label| label.starts_with("Pacific/Kiritimati"))
    );
}

// RC-TIME-ZONE-FIELD-1.3: an alias the database reads is kept and offered; an unknown zone shows
// as itself and is invalid.
#[test]
fn aliases_and_unknown_zones() {
    let mut harness = field(Some("US/Eastern"), |field| {
        field.reference_time(JULY).zones(["Europe/Paris"])
    });
    assert_eq!(trigger_text(&harness), "US/Eastern");
    assert_eq!(harness.state().seen.status, ValidationStatus::Valid);
    open(&mut harness);
    assert_eq!(
        names_of(&harness, Role::ListBoxOption),
        ["US/Eastern GMT-04:00", "Europe/Paris GMT+02:00"]
    );

    let harness = field(Some("Mars/Olympus_Mons"), |field| {
        field.reference_time(JULY)
    });
    assert_eq!(trigger_text(&harness), "Mars/Olympus_Mons");
    assert_eq!(
        harness.state().seen.message.as_deref(),
        Some("Not a known time zone")
    );
}

// RC-TIME-ZONE-FIELD-1.1: a required field is empty without a zone.
#[test]
fn required() {
    let harness = field(None, |field| field.required(true));
    assert_eq!(harness.state().seen.status, ValidationStatus::Invalid);
}

// RC-TIME-ZONE-FIELD-1.2: each zone is listed once, under the name the database keeps; an older
// name still finds it, and a stored one still shows.
#[test]
fn older_names_find_the_zone_that_replaced_them() {
    let names = rusty_components::time_zone_names();
    for (older, kept) in [
        ("Asia/Calcutta", "Asia/Kolkata"),
        ("Asia/Katmandu", "Asia/Kathmandu"),
        ("Australia/ACT", "Australia/Sydney"),
        ("Europe/Kiev", "Europe/Kyiv"),
    ] {
        assert!(names.iter().any(|name| name == kept), "{kept}");
        assert!(!names.iter().any(|name| name == older), "{older}");
    }
    // A country's own name is no older name.
    assert!(names.iter().any(|name| name == "Europe/Vatican"));

    let mut harness = field(None, |field| field.reference_time(JULY));
    open(&mut harness);
    harness.get_by_label("Filter Zone").type_text("calcutta");
    harness.run();
    assert_eq!(
        names_of(&harness, Role::ListBoxOption),
        ["Asia/Kolkata GMT+05:30"]
    );

    let harness = field(Some("Europe/Kiev"), |field| field.reference_time(JULY));
    assert_eq!(trigger_text(&harness), "Europe/Kiev");
    assert_eq!(harness.state().seen.status, ValidationStatus::Valid);
}
