//! Behaviour of the relation matrix, driven through its accessibility tree by role and label, with
//! keys, presses and menus as a user would. The harness state owns the items and relations and
//! applies each action, as an owner does.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    MatrixItem, MatrixRelation, RelationAxis, RelationAxisAction, RelationAxisGroup,
    RelationAxisOperation, RelationKind, RelationMatrix, Tone, set_relation, toggle_relation,
};

struct Desk {
    rows: Vec<MatrixItem>,
    columns: Vec<MatrixItem>,
    relations: Vec<MatrixRelation>,
    axis: Vec<RelationAxisAction>,
}

fn items(prefix: &str, count: usize) -> Vec<MatrixItem> {
    (1..=count)
        .map(|n| MatrixItem::new(format!("{prefix}{n}"), format!("{prefix} {n}")))
        .collect()
}

fn desk() -> Desk {
    Desk {
        rows: items("Row", 3),
        columns: items("Col", 3),
        relations: vec![
            MatrixRelation::new("Row1", "Col1").kind("full"),
            MatrixRelation::new("Row2", "Col1").kind("part"),
            MatrixRelation::new("Row2", "Col9"),
        ],
        axis: Vec::new(),
    }
}

fn matrix(desk: Desk) -> Harness<'static, Desk> {
    Harness::builder()
        .with_size(egui::vec2(700.0, 500.0))
        .build_ui_state(
            |ui, desk: &mut Desk| {
                let kinds = [
                    RelationKind::new("full", "Covers").tone(Tone::Success),
                    RelationKind::new("part", "Partly covers").tone(Tone::Warning),
                ];
                let response =
                    RelationMatrix::new("Coverage", &desk.rows, &desk.columns, &desk.relations)
                        .kinds(&kinds)
                        .cell_actions(true)
                        .relation_menu(true)
                        .axis_menu(&[
                            RelationAxisGroup::Move,
                            RelationAxisGroup::Insert,
                            RelationAxisGroup::Remove,
                        ])
                        .show(ui);
                if let Some(cell) = response.cell_action {
                    desk.relations =
                        toggle_relation(&desk.relations, &cell.row, &cell.column, Some("full"));
                }
                if let Some(cell) = response.relation_change {
                    desk.relations =
                        set_relation(&desk.relations, &cell.row, &cell.column, cell.relation);
                }
                if let Some(action) = response.axis_action {
                    desk.axis.push(action);
                }
            },
            desk,
        )
}

fn value(harness: &Harness<'_, Desk>, label: &str) -> Option<String> {
    harness.get_by_label(label).accesskit_node().value()
}

fn focused(harness: &Harness<'_, Desk>, label: &str) -> bool {
    harness.get_by_label(label).is_focused()
}

fn right_click(harness: &mut Harness<'_, Desk>, at: Pos2) {
    harness.event(Event::PointerMoved(at));
    harness.run();
    for pressed in [true, false] {
        harness.event(Event::PointerButton {
            pos: at,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        harness.run();
    }
    harness.run();
}

#[test]
fn headers_count_relations_and_cells_read_their_marks() {
    // RC-RELATION-MATRIX-1.1, 1.2, 1.3, 4.1
    let mut harness = matrix(desk());
    harness.run();
    harness.get_by_role_and_label(Role::Grid, "Coverage");
    harness.get_by_role_and_label(Role::ColumnHeader, "Items");
    harness.get_by_role_and_label(Role::RowHeader, "Row 1");
    assert_eq!(value(&harness, "Col 1").as_deref(), Some("2 relations"));
    assert_eq!(value(&harness, "Col 2").as_deref(), Some("No relations"));
    assert_eq!(value(&harness, "Row 2").as_deref(), Some("1 relation"));
    assert_eq!(value(&harness, "Row 1, Col 1").as_deref(), Some("Covers"));
    assert_eq!(
        value(&harness, "Row 2, Col 1").as_deref(),
        Some("Partly covers")
    );
    assert_eq!(value(&harness, "Row 3, Col 3"), None);
}

#[test]
fn one_tab_stop_moves_by_arrows_home_end_and_command() {
    // RC-RELATION-MATRIX-2.1
    let mut harness = matrix(desk());
    harness.run();
    harness.key_press(Key::Tab);
    harness.run();
    assert!(focused(&harness, "Row 1, Col 1"));
    for (modifiers, key, label) in [
        (Modifiers::NONE, Key::ArrowRight, "Row 1, Col 2"),
        (Modifiers::NONE, Key::ArrowDown, "Row 2, Col 2"),
        (Modifiers::NONE, Key::End, "Row 2, Col 3"),
        (Modifiers::NONE, Key::Home, "Row 2"),
        (Modifiers::NONE, Key::ArrowUp, "Row 1"),
        (Modifiers::COMMAND, Key::End, "Row 3, Col 3"),
        (Modifiers::COMMAND, Key::Home, "Items"),
        (Modifiers::NONE, Key::ArrowRight, "Col 1"),
    ] {
        harness.key_press_modifiers(modifiers, key);
        harness.run();
        harness.run();
        assert!(focused(&harness, label), "{label} has focus");
    }
    harness.key_press_modifiers(Modifiers::SHIFT, Key::ArrowDown);
    harness.run();
    assert!(
        focused(&harness, "Col 1"),
        "Shift with an arrow does not move"
    );
}

#[test]
fn presses_and_enter_report_cell_actions_the_owner_applies() {
    // RC-RELATION-MATRIX-2.2
    let mut harness = matrix(desk());
    harness.run();
    harness.get_by_label("Row 3, Col 2").click();
    harness.run();
    harness.run();
    assert_eq!(value(&harness, "Row 3, Col 2").as_deref(), Some("Covers"));
    assert!(focused(&harness, "Row 3, Col 2"));
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(value(&harness, "Row 3, Col 2"), None);
    assert_eq!(value(&harness, "Row 3").as_deref(), Some("No relations"));
}

#[test]
fn the_cell_menu_sets_a_kind_or_removes_the_relation() {
    // RC-RELATION-MATRIX-2.4
    let mut harness = matrix(desk());
    harness.run();
    let cell = harness.get_by_label("Row 1, Col 1").rect().center();
    right_click(&mut harness, cell);
    harness.get_by_label("Partly covers").click();
    harness.run();
    harness.run();
    assert_eq!(
        value(&harness, "Row 1, Col 1").as_deref(),
        Some("Partly covers")
    );
    assert!(focused(&harness, "Row 1, Col 1"));
    harness.key_press_modifiers(Modifiers::SHIFT, Key::F10);
    harness.run();
    harness.get_by_label("Remove relation").click();
    harness.run();
    assert_eq!(value(&harness, "Row 1, Col 1"), None);
}

#[test]
fn header_menus_report_axis_actions() {
    // RC-RELATION-MATRIX-2.5
    let mut harness = matrix(desk());
    harness.run();
    let row = harness.get_by_label("Row 1").rect().center();
    right_click(&mut harness, row);
    assert!(harness.query_by_label("Move up").is_some());
    harness.get_by_label("Move down").click();
    harness.run();
    let column = harness.get_by_label("Col 3").rect().center();
    right_click(&mut harness, column);
    harness.get_by_label("Remove Col 3").click();
    harness.run();
    assert_eq!(
        harness.state().axis,
        vec![
            RelationAxisAction {
                axis: RelationAxis::Row,
                key: "Row1".to_owned(),
                action: RelationAxisOperation::MoveAfter,
            },
            RelationAxisAction {
                axis: RelationAxis::Column,
                key: "Col3".to_owned(),
                action: RelationAxisOperation::Remove,
            },
        ]
    );
}

#[test]
fn focus_follows_its_items_and_falls_back_to_their_place() {
    // RC-RELATION-MATRIX-2.3
    let mut harness = matrix(desk());
    harness.run();
    harness.get_by_label("Row 2, Col 2").click();
    harness.run();
    harness.run();
    harness.state_mut().rows.reverse();
    harness.run();
    harness.run();
    assert!(focused(&harness, "Row 2, Col 2"));
    harness.key_press(Key::ArrowDown);
    harness.run();
    harness.run();
    assert!(focused(&harness, "Row 1, Col 2"), "rows now read 3, 2, 1");
    harness.state_mut().rows.pop();
    harness.run();
    harness.run();
    harness.key_press(Key::ArrowLeft);
    harness.run();
    harness.run();
    assert!(
        focused(&harness, "Row 2, Col 1"),
        "the last row took the tab stop"
    );
}

#[test]
fn large_matrices_draw_only_the_cells_in_view() {
    // RC-RELATION-MATRIX-3.1
    let mut harness = matrix(Desk {
        rows: items("Row", 150),
        columns: items("Col", 120),
        ..desk()
    });
    harness.run();
    harness.get_by_label("Row 1, Col 1");
    assert!(harness.query_by_label("Row 140, Col 1").is_none());
    assert!(harness.query_by_label("Row 1, Col 100").is_none());
    harness.get_by_label("Row 1, Col 1").focus();
    harness.run();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::End);
    for _ in 0..6 {
        harness.run();
    }
    assert!(focused(&harness, "Row 150, Col 120"));
    assert!(harness.query_by_label("Row 1, Col 1").is_none());
}

#[test]
fn a_matrix_filled_later_starts_on_its_first_cell() {
    // RC-RELATION-MATRIX-2.1
    let mut empty = desk();
    let (rows, columns) = (
        std::mem::take(&mut empty.rows),
        std::mem::take(&mut empty.columns),
    );
    let mut harness = matrix(empty);
    harness.run();
    harness.state_mut().rows.clone_from(&rows);
    harness.run();
    harness.state_mut().columns = columns;
    harness.run();
    harness.key_press(Key::Tab);
    harness.run();
    assert!(focused(&harness, "Row 1, Col 1"));
    // A reload that empties it for a moment keeps the place and the focus.
    harness.key_press(Key::ArrowDown);
    harness.run();
    assert!(focused(&harness, "Row 2, Col 1"));
    harness.state_mut().rows.clear();
    harness.run();
    harness.state_mut().rows = rows;
    harness.run();
    assert!(focused(&harness, "Row 2, Col 1"));
}

#[test]
fn a_press_on_the_tab_stop_focuses_it() {
    // RC-RELATION-MATRIX-2.1
    let mut harness = matrix(desk());
    harness.run();
    harness.get_by_label("Row 1, Col 1").click();
    harness.run();
    assert!(focused(&harness, "Row 1, Col 1"));
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert!(focused(&harness, "Row 1, Col 2"));
}
