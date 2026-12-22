//! Behaviour of the tree comparison, driven by role and label as a user would.

use egui::{Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{CompareTreeNode, ComparedTreeRow, TreeCompare, TreeCompareSide};

struct Host {
    left: Vec<CompareTreeNode>,
    right: Vec<CompareTreeNode>,
    custom: bool,
}

fn node(id: &str, label: &str, children: Vec<CompareTreeNode>) -> CompareTreeNode {
    CompareTreeNode::new(id, label).children(children)
}

fn trees() -> (Vec<CompareTreeNode>, Vec<CompareTreeNode>) {
    let left = vec![
        node(
            "beds",
            "Beds",
            vec![
                node("north", "North bed", vec![node("beans", "Beans", vec![])]),
                node("south", "South bed", vec![]),
            ],
        ),
        node("tools", "Tools", vec![node("hoe", "Hoe", vec![])]),
    ];
    let right = vec![
        node(
            "beds",
            "Beds",
            vec![
                node("north", "North bed", vec![]),
                node("south", "South plot", vec![node("beans", "Beans", vec![])]),
                node("east", "East bed", vec![]),
            ],
        ),
        node("tools", "Tools", vec![]),
    ];
    (left, right)
}

fn harness(custom: bool) -> Harness<'static, Host> {
    let (left, right) = trees();
    Harness::builder()
        .with_size(egui::vec2(720.0, 520.0))
        .build_ui_state(
            |ui, host: &mut Host| {
                let mut render =
                    |ui: &mut egui::Ui, row: &ComparedTreeRow, side: TreeCompareSide| {
                        let label = match side {
                            TreeCompareSide::Left => row.left.clone(),
                            TreeCompareSide::Right => row.right.clone(),
                        };
                        ui.label(format!("[{}]", label.unwrap_or_default()));
                    };
                let mut compare = TreeCompare::new("garden", &host.left, &host.right);
                if host.custom {
                    compare = compare.render_label(&mut render);
                }
                let _ = compare.show(ui);
            },
            Host {
                left,
                right,
                custom,
            },
        )
}

fn focused_label(harness: &Harness<'_, Host>) -> Option<String> {
    harness
        .query_by(|node| node.is_focused() && node.label().is_some())
        .and_then(|node| node.accesskit_node().label())
}

// RC-TREE-COMPARE-2.1, 2.2, 3.1, 5.1, 6.1: rows read their differences, rows above a difference
// start expanded, and the summary counts each kind.
#[test]
fn rows_read_their_differences() {
    let mut harness = harness(false);
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::Tree, "Comparison")
            .is_some()
    );
    for name in [
        "Beds",
        "North bed",
        "South plot, changed from South bed",
        "East bed, added",
        "Beans, moved away",
        "Beans, moved here",
        "Hoe, removed",
    ] {
        assert!(
            harness
                .query_by_role_and_label(Role::TreeItem, name)
                .is_some(),
            "{name}"
        );
    }
    for count in ["1 added", "1 removed", "1 changed", "1 moved"] {
        assert!(harness.query_by_label(count).is_some(), "{count}");
    }
}

// RC-TREE-COMPARE-3.2: only differences keeps the changed rows and the rows above them.
#[test]
fn only_differences() {
    let mut harness = harness(false);
    harness.run();
    harness.get_by_label("Only differences").click();
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::TreeItem, "North bed")
            .is_some()
    );
    assert!(
        harness
            .query_by_role_and_label(Role::TreeItem, "Hoe, removed")
            .is_some()
    );
    let (left, _) = trees();
    harness.state_mut().right = left;
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::TreeItem, "Beds")
            .is_none()
    );
    // The summary and the tree's empty state both say so.
    assert_eq!(harness.query_all_by_label("No differences").count(), 2);
    assert!(
        harness
            .get_by_label("Next difference")
            .accesskit_node()
            .is_disabled()
    );
}

// RC-TREE-COMPARE-4.1: the buttons, F7 and Shift+F7 step between differences, wrapping.
#[test]
fn steps_between_differences() {
    let mut harness = harness(false);
    harness.run();
    harness.get_by_label("Next difference").click();
    harness.run();
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Beans, moved away")
    );
    harness.key_press(Key::F7);
    harness.run();
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("South plot, changed from South bed")
    );
    harness.key_press_modifiers(Modifiers::SHIFT, Key::F7);
    harness.run();
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Beans, moved away")
    );
    harness.key_press_modifiers(Modifiers::SHIFT, Key::F7);
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Hoe, removed"));
}

// RC-TREE-COMPARE-4.2: a moved row goes to its other position, opening the rows above it.
#[test]
fn moved_rows_link_their_positions() {
    let mut harness = harness(false);
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Collapse South plot, changed from South bed")
        .click();
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::TreeItem, "Beans, moved here")
            .is_none()
    );
    harness.get_by_label("Go to new position").click();
    harness.run();
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Beans, moved here")
    );
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Beans, moved away")
    );
}

// RC-TREE-COMPARE-2.1, RC-TREE-1.4: a host draws each cell's label.
#[test]
fn draws_host_labels() {
    let mut harness = harness(true);
    harness.run();
    assert!(harness.query_by_label("[South bed]").is_some());
    assert!(harness.query_by_label("[South plot]").is_some());
}

// RC-TREE-COMPARE-1.1: a comparison several thousand levels deep draws, filters and drops
// without recursion.
#[test]
fn draws_deep_trees() {
    let chain = |label: &str| {
        let mut deep = node("n0", label, vec![]);
        for level in 1..4_000 {
            deep = node(&format!("n{level}"), "Level", vec![deep]);
        }
        vec![deep]
    };
    let (left, right) = (chain("Old"), chain("New"));
    let mut harness = Harness::builder()
        .with_size(egui::vec2(720.0, 400.0))
        .build_ui_state(
            |ui, (left, right, changes_only): &mut (Vec<_>, Vec<_>, bool)| {
                let _ = TreeCompare::new("deep", left, right)
                    .changes_only(changes_only)
                    .max_height(300.0)
                    .show(ui);
            },
            (left, right, false),
        );
    harness.step();
    assert!(harness.query_by_label("1 changed").is_some());
    harness.state_mut().2 = true;
    harness.step();
    assert!(
        harness
            .query_all_by_role_and_label(Role::TreeItem, "Level")
            .next()
            .is_some()
    );
    // The host's own nested nodes: taken apart from the top.
    let (left, right, _) = std::mem::take(harness.state_mut());
    let mut stack = left;
    stack.extend(right);
    while let Some(mut next) = stack.pop() {
        stack.append(&mut next.children);
    }
}
