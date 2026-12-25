//! Behaviour of the tree comparison, driven by role and label as a user would.

use egui::{Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{CompareTreeNode, ComparedTreeRow, TreeCompare, TreeCompareSide};

use super::support::{Drive as _, focused_label};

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

// RC-TREE-COMPARE-2.1, 2.2, 3.1, 5.1, 6.1: rows read their differences, rows above a difference
// start expanded, and the summary counts each kind.
#[test]
fn rows_read_their_differences() {
    let mut harness = harness(false);
    harness.run();
    assert!(harness.shows(Role::Tree, "Comparison"));
    for name in [
        "Beds",
        "North bed",
        "South plot, changed from South bed",
        "East bed, added",
        "Beans, moved away",
        "Beans, moved here",
        "Hoe, removed",
    ] {
        assert!(harness.shows(Role::TreeItem, name), "{name}");
    }
    for count in ["1 added", "1 removed", "1 changed", "1 moved"] {
        assert!(harness.shows_label(count), "{count}");
    }
}

// RC-TREE-COMPARE-3.2: only differences keeps the changed rows and the rows above them.
#[test]
fn only_differences() {
    let mut harness = harness(false);
    harness.run();
    harness.click_label("Only differences").run();
    assert!(harness.shows(Role::TreeItem, "North bed"));
    assert!(harness.shows(Role::TreeItem, "Hoe, removed"));
    let (left, _) = trees();
    harness.state_mut().right = left;
    harness.run();
    assert!(!harness.shows(Role::TreeItem, "Beds"));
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
    harness.click_label("Next difference").run();
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Beans, moved away")
    );
    harness.press(Key::F7).run();
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("South plot, changed from South bed")
    );
    harness.press_with(Modifiers::SHIFT, Key::F7).run();
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Beans, moved away")
    );
    harness.press_with(Modifiers::SHIFT, Key::F7).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Hoe, removed"));
}

// RC-TREE-COMPARE-4.2: a moved row goes to its other position, opening the rows above it.
#[test]
fn moved_rows_link_their_positions() {
    let mut harness = harness(false);
    harness.run();
    harness
        .click(Role::Button, "Collapse South plot, changed from South bed")
        .run();
    assert!(!harness.shows(Role::TreeItem, "Beans, moved here"));
    harness.click_label("Go to new position").run();
    assert_eq!(
        focused_label(&harness).as_deref(),
        Some("Beans, moved here")
    );
    harness.press(Key::Enter).run();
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
    assert!(harness.shows_label("[South bed]"));
    assert!(harness.shows_label("[South plot]"));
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
    assert!(harness.shows_label("1 changed"));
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

/// The left edges of each painted run of `text`, left to right.
fn lefts(harness: &Harness<'_, Host>, text: &str) -> Vec<f32> {
    let mut found: Vec<f32> = crate::drawing::painted_texts(harness)
        .into_iter()
        .filter(|painted| painted.text == text)
        .map(|painted| painted.rect.left())
        .collect();
    found.sort_by(f32::total_cmp);
    found
}

// RC-TREE-COMPARE-2.3: both cells indent 16 px a level; the right cell repeats the chevron of a
// branch row.
#[test]
fn rc_tree_compare_2_3_both_cells_indent() {
    let mut harness = harness(false);
    harness.run();
    let beds = lefts(&harness, "Beds");
    let north = lefts(&harness, "North bed");
    assert_eq!((beds.len(), north.len()), (2, 2), "{beds:?} {north:?}");
    for (outer, inner) in beds.iter().zip(&north) {
        assert!(
            (inner - outer - 16.0).abs() < 0.5,
            "16 px a level: {outer} then {inner}"
        );
    }
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let right = crate::drawing::painted_texts(&harness)
        .into_iter()
        .filter(|painted| painted.text == "Beds")
        .max_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))
        .map_or(egui::Rect::NOTHING, |painted| painted.rect);
    let chevron: Vec<egui::Pos2> = [theme.muted(), theme.text()]
        .into_iter()
        .flat_map(|color| crate::drawing::points_in(&harness.output().shapes, color))
        .filter(|point| {
            point.x < right.left()
                && point.x > right.left() - 24.0
                && right.y_range().contains(point.y)
        })
        .collect();
    assert!(
        !chevron.is_empty(),
        "the right cell's chevron before its label"
    );
}

// RC-TREE-COMPARE-3.3: the comparison runs again only when either tree changes, reading
// `is_equal` then.
#[test]
fn rc_tree_compare_3_3_compares_only_when_the_trees_change() {
    struct Counted {
        left: Vec<CompareTreeNode>,
        right: Vec<CompareTreeNode>,
        reads: std::rc::Rc<std::cell::Cell<usize>>,
    }
    let (left, right) = trees();
    let reads = std::rc::Rc::new(std::cell::Cell::new(0));
    let mut harness = Harness::new_ui_state(
        |ui, host: &mut Counted| {
            let reads = host.reads.clone();
            let equal = move |a: &CompareTreeNode, b: &CompareTreeNode| {
                reads.set(reads.get() + 1);
                a.label == b.label
            };
            let _ = TreeCompare::new("garden", &host.left, &host.right)
                .is_equal(&equal)
                .show(ui);
        },
        Counted {
            left,
            right,
            reads: reads.clone(),
        },
    );
    harness.run();
    let first = reads.get();
    assert!(first > 0, "the first frame compares");
    harness.run_steps(4);
    assert_eq!(reads.get(), first, "unchanged trees are not compared again");
    harness
        .state_mut()
        .right
        .push(node("seeds", "Seeds", vec![]));
    harness.run();
    assert!(reads.get() > first, "a changed tree is compared again");
    let second = reads.get();
    harness.run_steps(3);
    assert_eq!(reads.get(), second);
    assert!(harness.shows(Role::TreeItem, "Seeds, added"));
}

// RC-TREE-COMPARE-2.2, 4.2: a changed row takes the warning fill's tint, a moved one the arrows of a
// move, and its jump button the info color.
#[test]
fn rows_take_the_colors_of_their_change() {
    let mut harness = harness(false);
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let tokens = theme.tokens;
    let tint = theme.tint(tokens.warning_fill.color(), tokens.tint);
    let fills = super::drawing::fills_in(&harness, tint);
    let name = super::drawing::painted_text(&harness, "South plot").rect;
    assert!(
        fills.iter().any(|fill| fill.contains_rect(name)),
        "{tint:?}: {name:?} in {fills:?}"
    );
    let jump = harness
        .get_all_by_role(Role::Button)
        .find(|button| {
            (button.accesskit_node().label()).is_some_and(|label| label.contains("position"))
        })
        .expect("a jump button")
        .rect();
    let shapes = &harness.output().shapes;
    let arrow = super::drawing::points_in(shapes, tokens.info.color());
    assert!(arrow.iter().any(|point| jump.contains(*point)), "{jump:?}");
}
