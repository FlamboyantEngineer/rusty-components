//! Behaviour of relation columns, driven through their accessibility tree.

use egui::{Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    RelationColumns, RelationDirection, RelationItem, RelationPath, choose_relation,
    resolve_relation_columns,
};

const LINKS: [(&str, &str); 6] = [
    ("a", "b"),
    ("x", "b"),
    ("b", "c"),
    ("b", "d"),
    ("c", "e"),
    ("w", "x"),
];

fn item(id: &str) -> RelationItem {
    RelationItem::new(id, id.to_uppercase())
}

fn related(of: &RelationItem, direction: RelationDirection) -> Vec<RelationItem> {
    LINKS
        .iter()
        .filter_map(|(from, to)| match direction {
            RelationDirection::Upstream if *to == of.id => Some(item(from)),
            RelationDirection::Downstream if *from == of.id => Some(item(to)),
            RelationDirection::Upstream | RelationDirection::Downstream => None,
        })
        .collect()
}

#[derive(Default)]
struct Lab {
    path: RelationPath,
    actions: Vec<String>,
}

fn harness() -> Harness<'static, Lab> {
    let start = item("b");
    Harness::builder()
        .with_size(egui::vec2(1400.0, 600.0))
        .build_ui_state(
            move |ui, lab: &mut Lab| {
                let response =
                    RelationColumns::new("walk", "Links", &start).show(ui, &mut lab.path, related);
                lab.actions.extend(response.action);
            },
            Lab::default(),
        )
}

fn columns(harness: &Harness<'_, Lab>) -> Vec<String> {
    harness
        .query_all_by_role(Role::Grid)
        .filter_map(|node| node.accesskit_node().label())
        .collect()
}

// RC-RELATION-COLUMNS-1.1, RC-RELATION-COLUMNS-3.1: the item's column between its upstream and
// downstream columns, each a named grid with counts read as words.
#[test]
fn item_between_upstream_and_downstream() {
    let mut harness = harness();
    harness.run();
    harness.get_by_role_and_label(Role::Group, "Links");
    assert_eq!(
        columns(&harness),
        ["Upstream of B", "Item", "Downstream of B"]
    );
    harness.get_by_role_and_label(Role::Group, "Downstream of B");
    harness.get_by_role_and_label(Role::Row, "C, 1 downstream");
    harness.get_by_role_and_label(Role::Row, "D, 0 downstream");
    harness.get_by_role_and_label(Role::Row, "X, 1 upstream");
    assert!(harness.query_all_by_label("2 items").count() >= 2);
}

// RC-RELATION-COLUMNS-1.2, RC-RELATION-COLUMNS-1.3: choosing an item opens its column further
// along; an empty side reads its empty state.
#[test]
fn choosing_opens_the_next_column() {
    let mut harness = harness();
    harness.run();
    harness
        .get_by_role_and_label(Role::Row, "C, 1 downstream")
        .click();
    harness.run();
    assert_eq!(harness.state().path.downstream, ["c"]);
    assert_eq!(
        columns(&harness),
        [
            "Upstream of B",
            "Item",
            "Downstream of B",
            "Downstream of C"
        ]
    );
    harness
        .get_by_role_and_label(Role::Row, "E, 0 downstream")
        .click();
    harness.run();
    harness.get_by_label("No downstream items");
    harness
        .get_by_role_and_label(Role::Row, "D, 0 downstream")
        .click();
    harness.run();
    assert_eq!(harness.state().path.downstream, ["d"]);
}

// RC-RELATION-COLUMNS-1.4: the trail lists the chosen chain; a crumb cuts the chain back to it.
#[test]
fn trail_cuts_the_chain() {
    let mut harness = harness();
    harness.state_mut().path = RelationPath {
        upstream: vec!["x".to_owned(), "w".to_owned()],
        downstream: vec!["c".to_owned(), "e".to_owned()],
    };
    harness.run();
    harness.get_by_role_and_label(Role::Link, "X").click();
    harness.run();
    assert_eq!(harness.state().path.upstream, ["x"]);
    assert_eq!(harness.state().path.downstream, ["c", "e"]);
    harness.get_by_role_and_label(Role::Link, "B").click();
    harness.run();
    assert_eq!(harness.state().path, RelationPath::default());
}

// RC-RELATION-COLUMNS-1.5: Enter on a side item reports it to start the walk again.
#[test]
fn enter_reports_an_action() {
    let mut harness = harness();
    harness.run();
    harness
        .get_by_role_and_label(Role::Row, "D, 0 downstream")
        .focus();
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().actions, ["d"]);
}

// RC-RELATION-COLUMNS-2.1: Arrow Right moves focus to the next column, onto its chosen item.
#[test]
fn arrows_move_between_columns() {
    let mut harness = harness();
    harness.state_mut().path.downstream = vec!["d".to_owned()];
    harness.run();
    harness.get_by_role_and_label(Role::Row, "B").focus();
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::Row, "D, 0 downstream")
            .accesskit_node()
            .is_focused()
    );
    harness.key_press(Key::ArrowLeft);
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::Row, "B")
            .accesskit_node()
            .is_focused()
    );
}

// RC-RELATION-COLUMNS-1.2, RC-RELATION-COLUMNS-1.3: the pure walk.
#[test]
fn resolving_and_choosing() {
    let path = RelationPath {
        upstream: vec!["gone".to_owned()],
        downstream: vec!["c".to_owned()],
    };
    let walk = resolve_relation_columns(&item("b"), &path, related);
    let titles: Vec<(Option<RelationDirection>, usize, usize)> = walk
        .iter()
        .map(|column| (column.direction, column.depth, column.items.len()))
        .collect();
    assert_eq!(
        titles,
        [
            (Some(RelationDirection::Upstream), 1, 2),
            (None, 0, 1),
            (Some(RelationDirection::Downstream), 1, 2),
            (Some(RelationDirection::Downstream), 2, 1),
        ]
    );
    let chosen = choose_relation(
        &path,
        RelationDirection::Downstream,
        1,
        Some("d".to_owned()),
    );
    assert_eq!(chosen.downstream, ["d"]);
    assert_eq!(chosen.upstream, ["gone"]);
}

// RC-RELATION-COLUMNS-3.1: the host is asked for the relations of the rows drawn, not of the whole
// column.
#[test]
fn counts_are_asked_for_the_rows_drawn() {
    let start = item("start");
    let asked = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = std::rc::Rc::clone(&asked);
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1400.0, 600.0))
        .build_ui_state(
            move |ui, path: &mut RelationPath| {
                let _ = RelationColumns::new("walk", "Links", &start).show(
                    ui,
                    path,
                    |of, direction| {
                        count.set(count.get() + 1);
                        if direction == RelationDirection::Upstream {
                            Vec::new()
                        } else if of.id == "start" {
                            (0..300).map(|n| item(&format!("row {n}"))).collect()
                        } else {
                            vec![item("end")]
                        }
                    },
                );
            },
            RelationPath::default(),
        );
    harness.run();
    harness.get_by_role_and_label(Role::Row, "ROW 0, 1 downstream");
    asked.set(0);
    harness.step();
    assert!(asked.get() < 60, "asked {} times", asked.get());
}
