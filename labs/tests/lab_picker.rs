//! The lab picker's groups. Its search box is the select field's own (RC-SELECT-FIELD-3.5,
//! `crates/components/tests/select_field.rs`); the screenshots of `tools/interactions/lab-picker.mjs`
//! show it in the labs bar.

use rusty_labs::{Lab, LabGroup};

// RC-LABS-1.4: every lab sits in one group, and the groups follow ui-components' lab index.
#[test]
fn every_lab_is_listed_under_one_group() {
    let listed: Vec<Lab> = LabGroup::ALL
        .iter()
        .flat_map(|group| group.labs())
        .collect();
    assert_eq!(listed.len(), Lab::ALL.len());
    for lab in Lab::ALL {
        assert_eq!(listed.iter().filter(|other| *other == lab).count(), 1);
    }
    assert!(LabGroup::ALL.iter().all(|group| !group.labs().is_empty()));
    let tiers: Vec<&str> = LabGroup::ALL.iter().map(|group| group.tier()).collect();
    let mut order = tiers.clone();
    order.dedup();
    assert_eq!(
        order,
        [
            "Foundations",
            "Primitives",
            "Fields",
            "Assemblies",
            "Widgets"
        ]
    );
    assert_eq!(Lab::Button.group().title(), "Actions");
    assert_eq!(Lab::LinkedLineChart.group().title(), "Charts and diagrams");
    let charts: Vec<&str> = LabGroup::ChartsAndDiagrams
        .labs()
        .iter()
        .map(|lab| lab.title())
        .collect();
    let mut sorted = charts.clone();
    sorted.sort_by_key(|title| title.to_lowercase());
    assert_eq!(charts, sorted);
}
