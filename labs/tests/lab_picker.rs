//! The lab picker, driven through its accessibility tree by role and label as a user would.

use egui::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_labs::{Lab, LabGroup, lab_picker};

fn picker(lab: Lab) -> Harness<'static, Lab> {
    Harness::new_ui_state(
        |ui, lab: &mut Lab| {
            lab_picker(ui, lab);
        },
        lab,
    )
}

fn options(harness: &Harness<'_, Lab>) -> Vec<String> {
    harness
        .query_all_by_role(Role::ListBoxOption)
        .filter_map(|node| node.accesskit_node().label())
        .collect()
}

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
}

// RC-LABS-1.4: the picker names the current lab, and its search box narrows the list by title;
// picking a match opens that lab.
#[test]
fn searching_narrows_the_labs_and_picking_opens_one() {
    let mut harness = picker(Lab::Button);
    let trigger = harness.get_by_role_and_label(Role::ComboBox, "Lab");
    assert_eq!(trigger.accesskit_node().value().as_deref(), Some("Button"));
    trigger.click();
    harness.run();
    harness.get_by_label("Filter Lab").type_text("chart");
    harness.run();
    assert_eq!(
        options(&harness),
        ["Chart", "Event chart", "Linked line chart"]
    );
    harness
        .get_by_role_and_label(Role::ListBoxOption, "Event chart")
        .click();
    harness.run();
    assert_eq!(*harness.state(), Lab::EventChart);
}
