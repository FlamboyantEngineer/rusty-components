//! Behaviour of relation columns, driven through their accessibility tree.

use egui::{Key, Role};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{
    RelationColumns, RelationDirection, RelationItem, RelationPath, choose_relation,
    resolve_relation_columns,
};

use super::support::{Drive as _, names_of};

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
    names_of(harness, Role::Grid)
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
    harness.click(Role::Row, "C, 1 downstream").run();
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
    harness.click(Role::Row, "E, 0 downstream").run();
    harness.get_by_label("No downstream items");
    harness.click(Role::Row, "D, 0 downstream").run();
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
    harness.click(Role::Link, "X").run();
    assert_eq!(harness.state().path.upstream, ["x"]);
    assert_eq!(harness.state().path.downstream, ["c", "e"]);
    harness.click(Role::Link, "B").run();
    assert_eq!(harness.state().path, RelationPath::default());
}

// RC-RELATION-COLUMNS-1.5: Enter on a side item reports it to start the walk again.
#[test]
fn enter_reports_an_action() {
    let mut harness = harness();
    harness.run();
    harness.focus(Role::Row, "D, 0 downstream").run();
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().actions, ["d"]);
}

// RC-RELATION-COLUMNS-2.1: Arrow Right moves focus to the next column, onto its chosen item.
#[test]
fn arrows_move_between_columns() {
    let mut harness = harness();
    harness.state_mut().path.downstream = vec!["d".to_owned()];
    harness.run();
    harness.focus(Role::Row, "B").run();
    harness.press(Key::ArrowRight).run();
    assert!(harness.has_focus(Role::Row, "D, 0 downstream"));
    harness.press(Key::ArrowLeft).run();
    assert!(harness.has_focus(Role::Row, "B"));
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

// RC-RELATION-COLUMNS-3.2: the host is asked for the relations of the rows drawn, not of the whole
// column, also in a short one.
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
                            (0..50).map(|n| item(&format!("row {n}"))).collect()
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
    assert!(asked.get() < 25, "asked {} times", asked.get());
}

/// The height of the first row and how many rows are drawn of a column of `count` items.
fn drawn_rows(count: usize) -> (f32, usize) {
    let start = item("start");
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1400.0, 600.0))
        .build_ui_state(
            move |ui, path: &mut RelationPath| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                let _ = RelationColumns::new("walk", "Links", &start).show(
                    ui,
                    path,
                    |of, direction| {
                        if direction == RelationDirection::Downstream && of.id == "start" {
                            (0..count).map(|n| item(&format!("row {n}"))).collect()
                        } else {
                            Vec::new()
                        }
                    },
                );
            },
            RelationPath::default(),
        );
    harness.run();
    let first = harness.get_by_role_and_label(Role::Row, "ROW 0, 0 downstream");
    let height = first.rect().height();
    let rows = names_of(&harness, Role::Row).len();
    (height, rows)
}

// RC-RELATION-COLUMNS-3.2: a row is as high in a long column as in a short one, two lines and its
// padding, and a column holds only the rows near the view at every size.
#[test]
fn columns_draw_the_rows_near_the_view_at_every_size() {
    let (short, few) = drawn_rows(3);
    let (middle, near) = drawn_rows(50);
    let (long, nearby) = drawn_rows(150);
    // Two lines of text and 8 px, not the 48 px of a list windowed by itself.
    assert!((40.0..=43.0).contains(&short), "{short}");
    assert_eq!([middle, long], [short, short]);
    // The start item's row is drawn too.
    assert_eq!(few, 4);
    assert!(near < 12 && nearby < 12, "{near} and {nearby} rows");
}
