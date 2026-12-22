//! How a reader selects, drags, resizes and pages the table by pointer, finger and keyboard. The
//! harness state owns the rows and the table's state; each test configures the table it shows.

use egui::{Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    GroupBy, SelectionBehavior, SelectionMode, Table, TableColumn, TableResponse, TableState,
};

#[derive(Clone)]
struct Item {
    id: &'static str,
    color: &'static str,
    parts: Vec<Item>,
}

fn item(id: &'static str, color: &'static str) -> Item {
    Item {
        id,
        color,
        parts: Vec::new(),
    }
}

/// What a test sets on the table, on top of its rows and columns.
type Configure = for<'a> fn(Table<'a, Item>) -> Table<'a, Item>;

/// The rows, the table's state and what the table reported so far.
struct Sheet {
    rows: Vec<Item>,
    state: TableState,
    configure: Configure,
    columns: fn() -> Vec<TableColumn<'static, Item>>,
    loading: bool,
    seen: Vec<TableResponse>,
}

fn plain_columns() -> Vec<TableColumn<'static, Item>> {
    vec![
        TableColumn::new("name", "Name", |row: &Item| row.id.into()),
        TableColumn::new("color", "Color", |row: &Item| row.color.into()),
    ]
}

fn sheet(rows: Vec<Item>, configure: Configure) -> Sheet {
    Sheet {
        rows,
        state: TableState::default(),
        configure,
        columns: plain_columns,
        loading: false,
        seen: Vec::new(),
    }
}

fn show(sheet: Sheet) -> Harness<'static, Sheet> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 700.0))
        .build_ui_state(
            |ui, sheet: &mut Sheet| {
                let columns = (sheet.columns)();
                let table = Table::new("Items", &sheet.rows, &columns, |row| row.id.to_owned())
                    .loading(sheet.loading);
                let response = (sheet.configure)(table).show(ui, &mut sheet.state);
                sheet.seen.push(response);
            },
            sheet,
        );
    harness.run();
    harness
}

/// Presses the middle of the row, holding `modifiers`.
fn press_row(harness: &mut Harness<'_, Sheet>, row: &str, modifiers: Modifiers) {
    harness
        .get_by_role_and_label(Role::RowHeader, row)
        .click_modifiers(modifiers);
    harness.run();
}

fn key(harness: &mut Harness<'_, Sheet>, modifiers: Modifiers, key: Key) {
    harness.key_press_modifiers(modifiers, key);
    harness.run();
}

fn selected<'h>(harness: &'h Harness<'_, Sheet>) -> Vec<&'h str> {
    let selected = &harness.state().state.selected;
    selected.iter().map(String::as_str).collect()
}

fn focused_row(harness: &Harness<'_, Sheet>, row: &str) -> bool {
    harness
        .query_by_role_and_label(Role::Row, row)
        .is_some_and(|node| node.is_focused())
}

fn colors() -> Vec<Item> {
    vec![
        item("a", "Red"),
        item("b", "Blue"),
        item("c", "Red"),
        item("d", "Blue"),
        item("e", "Green"),
    ]
}

fn grouped(table: Table<'_, Item>) -> Table<'_, Item> {
    table
        .group_by(vec![GroupBy::column("color")])
        .selection_mode(SelectionMode::Multiple)
        .selection_behavior(SelectionBehavior::Replace)
}

#[test]
fn a_range_in_a_grouped_table_follows_the_drawn_rows() {
    // RC-TABLE-3.1, RC-TABLE-13.1: drawn as Blue (b, d), Green (e), Red (a, c).
    let mut harness = show(sheet(colors(), grouped));
    press_row(&mut harness, "b", Modifiers::NONE);
    press_row(&mut harness, "d", Modifiers::SHIFT);
    assert_eq!(selected(&harness), ["b", "d"], "inside one group");
    press_row(&mut harness, "d", Modifiers::NONE);
    press_row(&mut harness, "a", Modifiers::SHIFT);
    assert_eq!(selected(&harness), ["a", "d", "e"], "across groups");
    // A collapsed group's rows are not between the two ends.
    press_row(&mut harness, "d", Modifiers::NONE);
    harness.get_by_label("Collapse Color: Green").click();
    harness.run();
    press_row(&mut harness, "a", Modifiers::SHIFT);
    assert_eq!(selected(&harness), ["a", "d"], "across a collapsed group");
}
