//! Behaviour of the time zone field, driven through its accessibility tree by role and label,
//! with keys and clicks as a user would.

use egui::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{TimeZoneField, ValidationStatus};

#[derive(Default)]
struct State {
    value: Option<String>,
    changes: usize,
    status: ValidationStatus,
    message: Option<String>,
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
            state.changes += usize::from(response.changed);
            state.status = response.validation.status;
            state.message.clone_from(&response.validation.message);
        },
        State {
            value: value.map(str::to_owned),
            ..State::default()
        },
    )
}

fn open(harness: &mut Harness<'_, State>) {
    harness
        .get_by_role_and_label(Role::ComboBox, "Zone")
        .click();
    harness.run();
    harness.run();
}

fn options(harness: &Harness<'_, State>) -> Vec<String> {
    harness
        .query_all_by_role(Role::ListBoxOption)
        .filter_map(|node| node.accesskit_node().label())
        .collect()
}

fn trigger_text(harness: &Harness<'_, State>) -> String {
    harness
        .get_by_role_and_label(Role::ComboBox, "Zone")
        .accesskit_node()
        .value()
        .unwrap_or_default()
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
        options(&harness),
        [
            "America/New York GMT-04:00",
            "UTC GMT",
            "Europe/Paris GMT+02:00",
            "Asia/Kathmandu GMT+05:45",
        ]
    );
    harness
        .get_by_role_and_label(Role::ListBoxOption, "Europe/Paris GMT+02:00")
        .click();
    harness.run();
    assert_eq!(harness.state().value.as_deref(), Some("Europe/Paris"));
    assert_eq!(harness.state().changes, 1);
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
    assert_eq!(options(&harness), ["Asia/Kathmandu GMT+05:45"]);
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
        options(&harness)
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
    assert_eq!(harness.state().status, ValidationStatus::Valid);
    open(&mut harness);
    assert_eq!(
        options(&harness),
        ["US/Eastern GMT-04:00", "Europe/Paris GMT+02:00"]
    );

    let harness = field(Some("Mars/Olympus_Mons"), |field| {
        field.reference_time(JULY)
    });
    assert_eq!(trigger_text(&harness), "Mars/Olympus_Mons");
    assert_eq!(
        harness.state().message.as_deref(),
        Some("Not a known time zone")
    );
}

// RC-TIME-ZONE-FIELD-1.1: a required field is empty without a zone.
#[test]
fn required() {
    let harness = field(None, |field| field.required(true));
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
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
    assert_eq!(options(&harness), ["Asia/Kolkata GMT+05:30"]);

    let harness = field(Some("Europe/Kiev"), |field| field.reference_time(JULY));
    assert_eq!(trigger_text(&harness), "Europe/Kiev");
    assert_eq!(harness.state().status, ValidationStatus::Valid);
}
