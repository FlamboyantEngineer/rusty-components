//! Behaviour of the table, driven through its accessibility tree by role and label, with keys
//! and presses as a user would. The harness state owns the rows and the table's state.

use std::collections::BTreeSet;

use egui::{Event, Key, Modifiers, Role, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Aggregate, CellChange, CellValue, ColumnAlign, ColumnFilter, ColumnFilterValue, ColumnGroup,
    ColumnPin, ColumnWidth, CsvOptions, Decimal, DragTrigger, DropPosition, EditHistory, GroupBy,
    NumberBounds, SelectionMode, SortDescriptor, Table, TableColumn, TableMove, TableRevealMiss,
    TableSlot, TableState, apply_table_move, column_filter_matches, format_table_csv,
};

use super::support::{Drive as _, names_of, primary};

#[derive(Clone)]
struct Fruit {
    id: String,
    name: String,
    color: &'static str,
    weight: Option<u32>,
}

fn fruit() -> Vec<Fruit> {
    [
        ("apple", "Red", Some(180)),
        ("banana", "Yellow", Some(120)),
        ("cherry", "Red", Some(8)),
        ("date", "Brown", None),
        ("éclair", "Brown", Some(90)),
    ]
    .into_iter()
    .map(|(id, color, weight)| Fruit {
        id: id.to_owned(),
        name: {
            let mut chars = id.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect())
                .unwrap_or_default()
        },
        color,
        weight,
    })
    .collect()
}

fn columns<'a>() -> Vec<TableColumn<'a, Fruit>> {
    vec![
        TableColumn::new("name", "Name", |row: &Fruit| row.name.as_str().into())
            .sortable(true)
            .width(ColumnWidth::Points(160.0))
            .min_width(100.0)
            .max_width(240.0)
            .resizable(true),
        TableColumn::new("color", "Color", |row: &Fruit| row.color.into()).sortable(true),
        TableColumn::new("weight", "Weight", |row: &Fruit| row.weight.into())
            .align(ColumnAlign::End)
            .sortable(true),
    ]
}

#[derive(Default)]
struct Desk {
    rows: Vec<Fruit>,
    state: TableState,
    selection: SelectionMode,
    filterable: bool,
    multiple: bool,
    actions: Vec<String>,
    pressed: Vec<String>,
    loading: bool,
    error: bool,
    retried: bool,
    page_size: Option<usize>,
    max_height: Option<f32>,
    widths_changed: usize,
}

fn desk() -> Desk {
    Desk {
        rows: fruit(),
        ..Desk::default()
    }
}

fn table(desk: Desk) -> Harness<'static, Desk> {
    Harness::builder()
        .with_size(egui::vec2(700.0, 700.0))
        .build_ui_state(
            |ui, desk: &mut Desk| {
                let columns = columns();
                let mut table = Table::new("Fruit", &desk.rows, &columns, |row| row.id.clone())
                    .selection_mode(desk.selection)
                    .disabled_keys(&["date"])
                    .filterable(desk.filterable)
                    .multiple_sort(desk.multiple)
                    .loading(desk.loading)
                    .row_actions(true)
                    .row_controls(44.0);
                if desk.error {
                    table = table.error("Could not load.", true);
                }
                if let Some(size) = desk.page_size {
                    table = table.page_size(size);
                }
                if let Some(height) = desk.max_height {
                    table = table.max_height(height);
                }
                let pressed = &mut desk.pressed;
                let response = table.show_with(ui, &mut desk.state, |ui, row, slot| {
                    if slot == TableSlot::Actions
                        && ui.button(format!("Open {}", row.name)).clicked()
                    {
                        pressed.push(row.id.clone());
                    }
                });
                if let Some(key) = response.row_action {
                    desk.actions.push(key);
                }
                desk.retried |= response.retry;
                desk.widths_changed += usize::from(response.widths_changed);
            },
            desk,
        )
}

fn row_top(harness: &Harness<'_, Desk>, name: &str) -> f32 {
    harness.rect_of(Role::Row, name).min.y
}

fn order(harness: &Harness<'_, Desk>, names: &[&str]) -> Vec<String> {
    let mut found: Vec<(f32, String)> = names
        .iter()
        .filter(|name| harness.shows(Role::Row, name))
        .map(|name| (row_top(harness, name), (*name).to_owned()))
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, name)| name).collect()
}

const NAMES: [&str; 5] = ["Apple", "Banana", "Cherry", "Date", "Éclair"];

fn focused(harness: &Harness<'_, Desk>, role: Role, label: &str) -> bool {
    harness
        .query_all_by_role_and_label(role, label)
        .any(|node| node.is_focused())
}

#[test]
fn rows_and_cells_read_their_values() {
    // RC-TABLE-1.1, RC-TABLE-1.3, RC-TABLE-3.3
    let mut harness = table(desk());
    harness.run();
    harness.get_by_role_and_label(Role::Grid, "Fruit");
    for header in ["Name", "Color", "Weight", "Actions"] {
        harness.get_by_role_and_label(Role::ColumnHeader, header);
    }
    harness.get_by_role_and_label(Role::RowHeader, "Banana");
    harness.get_by_role_and_label(Role::Cell, "Yellow");
    harness.get_by_role_and_label(Role::Cell, "120");
    assert_eq!(order(&harness, &NAMES), NAMES);
    harness.click_label("Open Cherry").run();
    assert_eq!(harness.state().pressed, vec!["cherry".to_owned()]);
    assert_eq!(harness.state().actions, Vec::<String>::new());
}

#[test]
fn header_presses_cycle_the_sort_with_empty_values_first() {
    // RC-TABLE-2.1, RC-TABLE-2.2, RC-TABLE-2.4
    let mut harness = table(desk());
    harness.run();
    harness.click(Role::ColumnHeader, "Weight").run();
    assert_eq!(
        harness.state().state.sort,
        vec![SortDescriptor::ascending("weight")]
    );
    assert_eq!(
        order(&harness, &NAMES),
        ["Date", "Cherry", "Éclair", "Banana", "Apple"]
    );
    harness.click(Role::ColumnHeader, "Weight").run();
    assert_eq!(
        order(&harness, &NAMES),
        ["Apple", "Banana", "Éclair", "Cherry", "Date"]
    );
    harness.click(Role::ColumnHeader, "Weight").run();
    assert_eq!(harness.state().state.sort, Vec::<SortDescriptor>::new());
    assert_eq!(order(&harness, &NAMES), NAMES);
}

#[test]
fn shift_adds_columns_to_a_multiple_sort() {
    // RC-TABLE-2.6
    let mut harness = table(Desk {
        multiple: true,
        ..desk()
    });
    harness.run();
    harness.press(Key::Tab).run();
    // From the first row, Up reaches the header row; Right moves past Name's resizer to Color.
    for key in [Key::ArrowUp, Key::ArrowRight, Key::ArrowRight] {
        harness.press(key).run();
        harness.run();
    }
    assert!(focused(&harness, Role::ColumnHeader, "Color"));
    harness.press(Key::Enter).run();
    harness.press(Key::ArrowRight).run();
    harness.run();
    assert!(focused(&harness, Role::ColumnHeader, "Weight"));
    harness.press_with(Modifiers::SHIFT, Key::Enter).run();
    harness.press_with(Modifiers::SHIFT, Key::Enter).run();
    assert_eq!(
        harness.state().state.sort,
        vec![
            SortDescriptor::ascending("color"),
            SortDescriptor::descending("weight")
        ]
    );
    assert_eq!(
        order(&harness, &NAMES),
        ["Éclair", "Date", "Apple", "Cherry", "Banana"]
    );
}

#[test]
fn the_search_box_keeps_rows_holding_every_term() {
    // RC-TABLE-2.5, RC-TABLE-6.3
    let mut harness = table(Desk {
        filterable: true,
        ..desk()
    });
    harness.run();
    harness.click_label("Filter rows").run();
    harness.get_by_label("Filter rows").type_text("ecl brown");
    harness.run();
    harness.run();
    assert_eq!(order(&harness, &NAMES), ["Éclair"]);
    harness.get_by_label("Filter rows").type_text(" zzz");
    harness.run();
    harness.run();
    assert_eq!(order(&harness, &NAMES), Vec::<String>::new());
    harness.get_by_role_and_label(Role::Row, "No results");
}

#[test]
fn checkboxes_select_rows_and_the_header_selects_every_enabled_row() {
    // RC-TABLE-3.1
    let mut harness = table(Desk {
        selection: SelectionMode::Multiple,
        ..desk()
    });
    harness.run();
    // RC-TABLE-3.5: each box is named by its row, and the headings come before the rows.
    let read: Vec<String> = harness
        .query_all_by(|node| [Role::CheckBox, Role::ColumnHeader].contains(&node.role()))
        .filter_map(|node| node.accesskit_node().label())
        .collect();
    assert_eq!(
        read,
        [
            "Select All",
            "Name",
            "Color",
            "Weight",
            "Actions",
            "Select Apple",
            "Select Banana",
            "Select Cherry",
            "Select Date",
            "Select Éclair",
        ]
    );
    harness.click(Role::CheckBox, "Select All").run();
    let selected: Vec<&str> = harness
        .state()
        .state
        .selected
        .iter()
        .map(String::as_str)
        .collect();
    assert_eq!(selected, ["apple", "banana", "cherry", "éclair"]);
    harness.click(Role::CheckBox, "Select All").run();
    assert_eq!(harness.state().state.selected.len(), 0);
    // Space on a focused checkbox cell toggles its row; a disabled row stays unselected.
    assert!(focused(&harness, Role::CheckBox, "Select All"));
    harness.press(Key::ArrowDown).run();
    harness.run();
    harness.press(Key::Space).run();
    for _ in 0..3 {
        harness.press(Key::ArrowDown).run();
        harness.run();
    }
    harness.press(Key::Space).run();
    let selected: Vec<&str> = harness
        .state()
        .state
        .selected
        .iter()
        .map(String::as_str)
        .collect();
    assert_eq!(selected, ["apple"]);
    assert_eq!(
        harness
            .get_by_role_and_label(Role::Row, "Apple")
            .accesskit_node()
            .is_selected(),
        Some(true)
    );
}

#[test]
fn presses_and_enter_report_row_actions() {
    // RC-TABLE-3.2
    let mut harness = table(desk());
    harness.run();
    harness.click(Role::Cell, "Yellow").run();
    harness.press(Key::ArrowUp).run();
    harness.run();
    assert!(focused(&harness, Role::Row, "Apple"));
    harness.press(Key::Enter).run();
    assert_eq!(
        harness.state().actions,
        vec!["banana".to_owned(), "apple".to_owned()]
    );
}

#[test]
fn arrows_move_between_rows_cells_and_headers() {
    // RC-TABLE-3.4
    let mut harness = table(desk());
    harness.run();
    harness.press(Key::Tab).run();
    assert!(focused(&harness, Role::Row, "Apple"));
    for (modifiers, key, role, label) in [
        (Modifiers::NONE, Key::ArrowRight, Role::RowHeader, "Apple"),
        (Modifiers::NONE, Key::ArrowRight, Role::Cell, "Red"),
        (Modifiers::NONE, Key::ArrowDown, Role::Cell, "Yellow"),
        (Modifiers::COMMAND, Key::End, Role::Cell, "Brown"),
        (Modifiers::NONE, Key::Home, Role::RowHeader, "Éclair"),
        (Modifiers::NONE, Key::ArrowLeft, Role::Row, "Éclair"),
        (Modifiers::NONE, Key::Home, Role::Row, "Apple"),
        (Modifiers::NONE, Key::ArrowUp, Role::ColumnHeader, "Name"),
    ] {
        harness.press_with(modifiers, key).run();
        harness.run();
        assert!(focused(&harness, role, label), "{label} has focus");
    }
}

#[test]
fn the_keyboard_resizes_a_column_and_escape_cancels() {
    // RC-TABLE-4.1, RC-TABLE-4.2, RC-TABLE-4.3
    let mut harness = table(desk());
    harness.run();
    let resizer = harness.get_by_role_and_label(Role::Slider, "Resize Name");
    assert_eq!(resizer.accesskit_node().numeric_value(), Some(160.0));
    harness.press(Key::Tab).run();
    for key in [
        Key::ArrowUp,
        Key::ArrowRight,
        Key::Enter,
        Key::ArrowRight,
        Key::ArrowRight,
    ] {
        harness.press(key).run();
        harness.run();
    }
    let value = |harness: &Harness<'_, Desk>| {
        harness
            .get_by_role_and_label(Role::Slider, "Resize Name")
            .accesskit_node()
            .numeric_value()
    };
    assert_eq!(value(&harness), Some(180.0));
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().state.widths.get("name"), Some(&180.0));
    assert_eq!(harness.state().widths_changed, 1);
    // A resize Escape cancels keeps nothing; the bounds hold.
    for key in [Key::Enter, Key::ArrowLeft, Key::ArrowLeft, Key::Escape] {
        harness.press(key).run();
        harness.run();
    }
    assert_eq!(value(&harness), Some(180.0));
    assert_eq!(harness.state().widths_changed, 1);
    assert!(focused(&harness, Role::Slider, "Resize Name"));
    harness.press(Key::Enter).run();
    for _ in 0..12 {
        harness.press(Key::ArrowRight).run();
    }
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().state.widths.get("name"), Some(&240.0));
}

#[test]
fn notices_replace_the_rows() {
    // RC-TABLE-6.1, RC-TABLE-6.2, RC-TABLE-6.4
    let mut harness = table(Desk {
        loading: true,
        ..desk()
    });
    // The spinner keeps repainting.
    harness.run_steps(3);
    assert!(harness.query_all_by_label("Loading").count() > 0);
    assert_eq!(order(&harness, &NAMES), Vec::<String>::new());
    harness.state_mut().error = true;
    harness.run_steps(3);
    harness.click_label("Retry").run();
    assert!(harness.state().retried);
    harness.get_by_role_and_label(Role::ColumnHeader, "Name");
}

// RC-TABLE-6.1, RC-TABLE-6.4, RC-FOCUS-1.5: Retry hands its focus to the notice that follows, and that to the
// row that had it before the failure, else to the first one. From the header it goes there too.
#[test]
fn retry_hands_its_focus_on() {
    let starts = [
        (None, "Apple"),
        (Some(Key::ArrowDown), "Banana"),
        (Some(Key::ArrowUp), "Apple"),
    ];
    for (start, row) in starts {
        for loads in [true, false] {
            let mut harness = table(desk());
            harness.run();
            if let Some(key) = start {
                // To the second row, or up to the header.
                harness.focus(Role::Row, "Apple").run();
                harness.press(key).run();
            }
            harness.state_mut().error = true;
            harness.run_steps(3);
            harness.focus_label("Retry").run_steps(2);
            harness.press(Key::Enter).run_steps(3);
            assert!(harness.state().retried);
            harness.state_mut().error = false;
            if loads {
                harness.state_mut().loading = true;
                harness.run_steps(4);
                assert!(focused(&harness, Role::Row, "Loading"), "from {start:?}");
                harness.state_mut().loading = false;
            }
            harness.run_steps(4);
            assert!(
                focused(&harness, Role::Row, row),
                "from {start:?}, loading {loads}"
            );
        }
    }
}

#[test]
fn pages_show_a_slice_and_a_sort_returns_to_the_first() {
    // RC-TABLE-10.1, RC-TABLE-10.3
    let mut harness = table(Desk {
        page_size: Some(2),
        state: TableState {
            page: 9,
            ..TableState::default()
        },
        ..desk()
    });
    harness.run();
    assert_eq!(harness.state().state.page, 9, "the page asked for stays");
    assert_eq!(order(&harness, &NAMES), ["Éclair"]);
    harness.click_label("Previous page").run();
    assert_eq!(order(&harness, &NAMES), ["Cherry", "Date"]);
    harness.click(Role::ColumnHeader, "Name").run();
    assert_eq!(harness.state().state.page, 1);
}

#[test]
fn long_tables_draw_only_the_rows_in_view() {
    // RC-TABLE-7.2, RC-TABLE-7.3
    let rows: Vec<Fruit> = (1..=5000)
        .map(|n| Fruit {
            id: format!("f{n}"),
            name: format!("Item {n}"),
            color: "Red",
            weight: Some(n),
        })
        .collect();
    let mut harness = table(Desk {
        rows,
        max_height: Some(300.0),
        ..desk()
    });
    harness.run();
    assert!(harness.shows(Role::Row, "Item 2"));
    assert!(!harness.shows(Role::Row, "Item 4000"));
    let drawn = harness.query_all_by_role(Role::Row).count();
    assert!(drawn < 20, "{drawn} rows drawn");
    harness.press(Key::Tab).run();
    harness.key_press(Key::End);
    for _ in 0..4 {
        harness.run();
    }
    assert!(focused(&harness, Role::Row, "Item 5000"));
}

// RC-TABLE-6.3, RC-TABLE-7.5
#[test]
fn a_frameless_empty_grid_fills_the_pane_and_keeps_only_its_header() {
    for limit in [None, Some(48.0_f32), Some(320.0)] {
        let mut harness = Harness::builder()
            .with_size(vec2(420.0, 216.0))
            .build_ui_state(
                move |ui, pane| {
                    *pane = ui.available_rect_before_wrap();
                    let columns = [TableColumn::new("item", "Item", |n: &usize| {
                        n.to_string().into()
                    })];
                    let mut grid = Table::new("Entries", &[], &columns, ToString::to_string)
                        .empty_text("")
                        .frameless(true)
                        .fill_height(true);
                    if let Some(height) = limit {
                        grid = grid.max_height(height);
                    }
                    let _ = grid.show(ui, &mut TableState::default());
                },
                egui::Rect::NOTHING,
            );
        harness.run();
        let pane = *harness.state();
        let grid = harness.rect_of(Role::Grid, "Entries");
        let header = harness.rect_of(Role::ColumnHeader, "Item");
        assert_eq!(grid.min, pane.min);
        assert_eq!(grid.width(), pane.width());
        assert_eq!(
            grid.height(),
            pane.height().min(limit.unwrap_or(f32::INFINITY))
        );
        assert_eq!(header.x_range(), grid.x_range());
        // The interactive column heading leaves the last point to the row divider.
        assert_eq!(header.height(), 39.0);
        assert_eq!(harness.query_all_by_role(Role::Row).count(), 1);
        assert!(!harness.shows_label("No results"));
    }
}

// RC-TABLE-7.5, RC-TABLE-10.1: the grid that fills a pane leaves the pagination its place in it.
#[test]
fn a_grid_that_fills_the_pane_leaves_room_for_the_pagination() {
    for limit in [None, Some(120.0_f32)] {
        let mut harness = Harness::builder()
            .with_size(vec2(420.0, 300.0))
            .build_ui_state(
                move |ui, pane| {
                    *pane = ui.available_rect_before_wrap();
                    let columns = [TableColumn::new("item", "Item", |n: &usize| {
                        n.to_string().into()
                    })];
                    let rows: Vec<usize> = (0..40).collect();
                    let mut grid = Table::new("Entries", &rows, &columns, ToString::to_string)
                        .page_size(20)
                        .fill_height(true);
                    if let Some(height) = limit {
                        grid = grid.max_height(height);
                    }
                    let _ = grid.show(ui, &mut TableState::default());
                },
                egui::Rect::NOTHING,
            );
        harness.run();
        let pane = *harness.state();
        let grid = harness.rect_of(Role::Grid, "Entries");
        let pages = harness.rect_of(Role::Navigation, "Entries pagination");
        assert!(pages.top() >= grid.bottom(), "{grid} {pages}");
        assert!(
            pages.bottom() <= pane.bottom() + 0.5,
            "{grid} {pages} {pane}"
        );
        if let Some(height) = limit {
            // The border stands around the height asked for.
            assert_eq!(grid.height(), height + 2.0);
        } else {
            assert!(
                pages.bottom() >= pane.bottom() - 1.0,
                "{grid} {pages} {pane}"
            );
        }
    }
}

// RC-TABLE-7.7, RC-TABLE-7.3, RC-TABLE-19.1
#[test]
fn a_table_that_scrolls_with_its_page_has_no_vertical_scroll_of_its_own() {
    let mut harness = Harness::builder()
        .with_size(vec2(400.0, 300.0))
        .build_ui_state(
            |ui, reveal: &mut Option<String>| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add_space(200.0);
                    let rows: Vec<usize> = (1..=1000).collect();
                    let columns = [TableColumn::new("name", "Item", |n: &usize| {
                        format!("Item {n}").into()
                    })];
                    let mut table = Table::new("Entries", &rows, &columns, ToString::to_string)
                        .sticky_header(true)
                        .page_scroll(true);
                    if let Some(key) = reveal.take() {
                        table = table.reveal(key, None, false);
                    }
                    let _ = table.show(ui, &mut TableState::default());
                    ui.label("After the table");
                });
            },
            None,
        );
    harness.run_steps(4);
    let grid = harness.rect_of(Role::Grid, "Entries");
    assert!(grid.height() > 40_000.0, "{grid}");
    assert!(harness.shows(Role::Row, "Item 1"));
    assert!(harness.query_all_by_role(Role::Row).count() < 20);

    // The wheel over the rows moves the page: all of the table goes up, and its header stays.
    harness.event(Event::PointerMoved(egui::pos2(100.0, 280.0)));
    harness.event(super::support::wheel_event(vec2(0.0, -1000.0)));
    harness.run_steps(32);
    let moved = harness.rect_of(Role::Grid, "Entries");
    assert!((grid.top() - moved.top() - 1000.0).abs() < 1.0, "{moved}");
    let header = harness.rect_of(Role::ColumnHeader, "Item");
    assert!((0.0..20.0).contains(&header.top()), "{header}");
    assert!(harness.query_all_by_role(Role::Row).count() < 20);

    // A revealed row scrolls the page to it, clear of the header, in both directions.
    for name in ["Item 900", "Item 3"] {
        *harness.state_mut() = name.strip_prefix("Item ").map(str::to_owned);
        harness.run_steps(60);
        let row = harness.rect_of(Role::Row, name);
        let header = harness.rect_of(Role::ColumnHeader, "Item");
        assert!(row.top() >= header.bottom() - 1.0, "{name}: {row} {header}");
        assert!(row.bottom() <= 300.0, "{name}: {row}");
    }

    // The page goes on after the last row.
    harness.event(super::support::wheel_event(vec2(0.0, -60_000.0)));
    harness.run_steps(60);
    let after = harness.get_by_label("After the table").rect();
    let row = harness.rect_of(Role::Row, "Item 1000");
    assert!(
        row.bottom() <= after.top() && after.bottom() <= 300.0,
        "{row} {after}"
    );
}

// RC-TABLE-7.6
#[test]
fn a_following_table_waits_for_the_reader_to_return_to_the_bottom() {
    let mut harness = Harness::builder()
        .with_size(vec2(420.0, 216.0))
        .build_ui_state(
            |ui, rows: &mut Vec<usize>| {
                let columns = [TableColumn::new("item", "Item", |n: &usize| {
                    format!("Entry {n}").into()
                })];
                let _ = Table::new("Entries", rows, &columns, ToString::to_string)
                    .fill_height(true)
                    .sticky_header(true)
                    .stick_to_bottom(true)
                    .show(ui, &mut TableState::default());
            },
            (1..=40).collect(),
        );
    harness.run_steps(4);
    let grid = harness.rect_of(Role::Grid, "Entries");
    let end = |h: &Harness<'_, Vec<usize>>, name| h.rect_of(Role::Row, name).bottom();
    assert!((end(&harness, "Entry 40") - grid.bottom()).abs() <= 1.0);
    harness.state_mut().push(41);
    harness.run_steps(4);
    assert!((end(&harness, "Entry 41") - grid.bottom()).abs() <= 1.0);

    harness.event(Event::PointerMoved(grid.center()));
    harness.event(super::support::wheel_event(vec2(0.0, 3000.0)));
    harness.run_steps(32);
    let before = end(&harness, "Entry 2");
    harness.state_mut().push(42);
    harness.run_steps(4);
    assert_eq!(end(&harness, "Entry 2"), before);
    assert!(!harness.shows(Role::Row, "Entry 42"));

    harness.event(super::support::wheel_event(vec2(0.0, -3000.0)));
    harness.run_steps(32);
    harness.state_mut().push(43);
    harness.run_steps(4);
    assert!((end(&harness, "Entry 43") - grid.bottom()).abs() <= 1.0);
}

#[test]
fn cell_values_convert_from_plain_types() {
    // RC-TABLE-1.1
    assert_eq!(CellValue::from("a"), CellValue::Text("a".to_owned()));
    assert_eq!(CellValue::from(Some(3_u32)), CellValue::Number(3.0));
    assert_eq!(CellValue::from(None::<u32>), CellValue::Empty);
    assert_eq!(CellValue::Number(120.0).text().as_deref(), Some("120"));
    assert_eq!(CellValue::Bool(true).text(), None);
}

#[test]
fn dragging_the_resizer_keeps_the_new_width() {
    // RC-TABLE-4.2
    let mut harness = table(desk());
    harness.run();
    let start = harness.rect_of(Role::Slider, "Resize Name").center();
    let press = |pressed| primary(start + vec2(if pressed { 0.0 } else { 30.0 }, 0.0), pressed);
    harness.event(Event::PointerMoved(start));
    harness.run();
    harness.event(press(true));
    harness.run();
    for step in [10.0, 20.0, 30.0] {
        harness.event(Event::PointerMoved(start + vec2(step, 0.0)));
        harness.run();
    }
    harness.event(press(false));
    harness.run();
    harness.run();
    assert_eq!(harness.state().state.widths.get("name"), Some(&190.0));
    assert_eq!(harness.state().widths_changed, 1);
}

/// A wide table with hideable, reorderable, pinned and grouped columns.
fn layout_table(state: TableState) -> Harness<'static, (TableState, usize)> {
    Harness::builder()
        .with_size(egui::vec2(500.0, 400.0))
        .build_ui_state(
            |ui, (state, changes): &mut (TableState, usize)| {
                let rows = fruit();
                let columns = vec![
                    TableColumn::new("name", "Name", |row: &Fruit| row.name.as_str().into())
                        .pin(ColumnPin::Start)
                        .width(ColumnWidth::Points(120.0)),
                    TableColumn::new("color", "Color", |row: &Fruit| row.color.into())
                        .width(ColumnWidth::Points(200.0))
                        .hideable(true)
                        .reorderable(true),
                    TableColumn::new("weight", "Weight", |row: &Fruit| row.weight.into())
                        .width(ColumnWidth::Points(200.0))
                        .hideable(true)
                        .reorderable(true),
                    TableColumn::new("id", "Code", |row: &Fruit| row.id.as_str().into())
                        .width(ColumnWidth::Points(200.0))
                        .reorderable(true),
                ];
                let groups = [ColumnGroup::new("look", "Look", &["color", "weight"])];
                let response = Table::new("Wide fruit", &rows, &columns, |row| row.id.clone())
                    .column_groups(&groups)
                    .show(ui, state);
                *changes += usize::from(response.layout_changed);
            },
            (state, 0),
        )
}

fn header_left(harness: &Harness<'_, (TableState, usize)>, label: &str) -> f32 {
    harness.rect_of(Role::ColumnHeader, label).min.x
}

#[test]
fn the_columns_menu_hides_and_shows_columns() {
    // RC-TABLE-8.1, RC-TABLE-8.2
    let mut harness = layout_table(TableState::default());
    harness.run();
    harness.click_label("Columns").run();
    harness.click(Role::MenuItemCheckBox, "Weight").run();
    assert!(!harness.shows(Role::ColumnHeader, "Weight"));
    assert!(harness.state().0.layout.hidden.contains("weight"));
    assert_eq!(harness.state().1, 1);
    // The menu stays open, and the item shows the column again.
    harness.click(Role::MenuItemCheckBox, "Weight").run();
    harness.get_by_role_and_label(Role::ColumnHeader, "Weight");
}

#[test]
fn alt_and_the_arrows_move_a_column_within_its_group() {
    // RC-TABLE-8.5, RC-TABLE-8.8
    let mut harness = layout_table(TableState::default());
    harness.run();
    // The columns menu comes first, then the grid.
    for _ in 0..2 {
        harness.press(Key::Tab).run();
    }
    for key in [Key::ArrowUp, Key::ArrowRight] {
        harness.press(key).run();
        harness.run();
    }
    assert!(harness.has_focus(Role::ColumnHeader, "Color"));
    harness.press_with(Modifiers::ALT, Key::ArrowRight).run();
    harness.run();
    assert_eq!(
        harness.state().0.layout.order,
        ["name", "weight", "color", "id"]
    );
    assert!(header_left(&harness, "Weight") < header_left(&harness, "Color"));
    assert!(harness.has_focus(Role::ColumnHeader, "Color"));
    // The pinned Name column is another group: Weight cannot step past it.
    harness.press(Key::ArrowLeft).run();
    harness.run();
    harness.press_with(Modifiers::ALT, Key::ArrowLeft).run();
    harness.press_with(Modifiers::ALT, Key::ArrowLeft).run();
    assert_eq!(
        harness.state().0.layout.order,
        ["name", "weight", "color", "id"]
    );
    assert_eq!(harness.state().1, 1);
}

#[test]
fn dragging_a_header_moves_its_column() {
    // RC-TABLE-8.4
    let mut harness = layout_table(TableState::default());
    harness.run();
    let from = harness.rect_of(Role::ColumnHeader, "Color").center();
    let to = harness.rect_of(Role::ColumnHeader, "Code").left_center() + vec2(10.0, 0.0);
    harness.event(Event::PointerMoved(from));
    harness.run();
    harness.event(primary(from, true));
    harness.run();
    for step in 1..=4 {
        let at = from + (to - from) * (step as f32 / 4.0);
        harness.event(Event::PointerMoved(at));
        harness.run();
    }
    harness.event(primary(to, false));
    harness.run();
    assert_eq!(
        harness.state().0.layout.order,
        ["name", "weight", "color", "id"]
    );
}

#[test]
fn pinned_columns_stay_while_the_table_scrolls_and_groups_head_their_runs() {
    // RC-TABLE-8.6, RC-TABLE-8.7
    let mut harness = layout_table(TableState::default());
    harness.run();
    let name = header_left(&harness, "Name");
    let color = header_left(&harness, "Color");
    let group = harness.get_by_role_and_label(Role::ColumnHeader, "Look");
    assert!(
        (group.rect().width() - 400.0).abs() < 1.0,
        "Look spans its two columns"
    );
    assert!((group.rect().min.x - color).abs() < 1.0);
    // Focus moves to the last cell, which scrolls the table sideways.
    // The columns menu comes first, then the grid.
    for _ in 0..2 {
        harness.press(Key::Tab).run();
    }
    for key in [Key::ArrowRight, Key::End] {
        harness.press(key).run_steps(10);
    }
    assert!(harness.has_focus(Role::Cell, "apple"));
    assert!(
        (header_left(&harness, "Name") - name).abs() < 1.0,
        "Name stays"
    );
    assert!(
        header_left(&harness, "Color") < color - 100.0,
        "Color scrolled"
    );
}

fn filter_table(state: TableState, owner: bool) -> Harness<'static, (TableState, usize)> {
    Harness::builder()
        .with_size(egui::vec2(700.0, 600.0))
        .build_ui_state(
            move |ui, (state, changes): &mut (TableState, usize)| {
                let rows = fruit();
                let columns = vec![
                    TableColumn::new("name", "Name", |row: &Fruit| row.name.as_str().into())
                        .filter(ColumnFilter::Text),
                    TableColumn::new("color", "Color", |row: &Fruit| row.color.into())
                        .filter(ColumnFilter::Set(Vec::new())),
                    TableColumn::new("weight", "Weight", |row: &Fruit| row.weight.into())
                        .filter(ColumnFilter::Number),
                ];
                let response = Table::new("Fruit", &rows, &columns, |row| row.id.clone())
                    .filtered_by_owner(owner)
                    .show(ui, state);
                *changes += usize::from(response.filter_changed);
            },
            (state, 0),
        )
}

fn shown_rows(harness: &Harness<'_, (TableState, usize)>) -> Vec<String> {
    NAMES
        .iter()
        .filter(|name| harness.shows(Role::Row, name))
        .map(|name| (*name).to_owned())
        .collect()
}

#[test]
fn a_set_filter_lists_the_column_values_and_keeps_the_ticked_ones() {
    // RC-TABLE-2.7, RC-TABLE-2.8, RC-TABLE-2.9
    let mut harness = filter_table(TableState::default(), false);
    harness.run();
    harness.click(Role::Button, "Filter Color").run();
    harness.get_by_role_and_label(Role::Dialog, "Filter Color");
    for value in ["Brown", "Red", "Yellow"] {
        harness.get_by_role_and_label(Role::CheckBox, value);
    }
    harness.click(Role::CheckBox, "Red").run();
    assert_eq!(shown_rows(&harness), ["Apple", "Cherry"]);
    assert_eq!(
        harness.state().0.filters.get("color"),
        Some(&ColumnFilterValue::Set(vec!["Red".to_owned()]))
    );
    assert_eq!(harness.state().1, 1);
    // Clear filter empties it and every row returns.
    harness.click_label("Clear filter").run();
    assert_eq!(shown_rows(&harness), NAMES);
    assert!(!harness.state().0.filters.contains_key("color"));
}

#[test]
fn a_text_filter_keeps_rows_containing_its_text() {
    // RC-TABLE-2.8, RC-TABLE-2.9
    let mut harness = filter_table(TableState::default(), false);
    harness.run();
    harness.click(Role::Button, "Filter Name").run();
    harness.focus(Role::TextInput, "Contains").run();
    harness.type_in(Role::TextInput, "Contains", "ECL").run();
    assert_eq!(shown_rows(&harness), ["Éclair"]);
}

#[test]
fn number_filters_keep_numbers_within_bounds_unless_the_owner_filters() {
    // RC-TABLE-2.7, RC-TABLE-2.9
    let mut state = TableState::default();
    state.filters.insert(
        "weight".to_owned(),
        ColumnFilterValue::Number(NumberBounds {
            min: Some(Decimal::from(100)),
            max: None,
        }),
    );
    let mut harness = filter_table(state.clone(), false);
    harness.run();
    assert_eq!(shown_rows(&harness), ["Apple", "Banana"]);
    let mut owned = filter_table(state, true);
    owned.run();
    assert_eq!(shown_rows(&owned), NAMES);
}

#[test]
fn the_filter_button_is_reached_with_the_right_arrow_and_keeps_focus() {
    // RC-TABLE-2.8
    let mut harness = filter_table(TableState::default(), false);
    harness.run();
    harness.press(Key::Tab).run();
    for key in [Key::ArrowUp, Key::ArrowRight] {
        harness.press(key).run();
        harness.run();
    }
    let button =
        |harness: &Harness<'_, (TableState, usize)>| harness.has_focus(Role::Button, "Filter Name");
    assert!(button(&harness));
    harness.press(Key::Enter).run();
    harness.get_by_role_and_label(Role::Dialog, "Filter Name");
    harness.press(Key::Escape).run();
    harness.run();
    assert!(harness.query_by_role(Role::Dialog).is_none());
    assert!(button(&harness));
    // Enter opens it again rather than sorting.
    harness.press(Key::Enter).run();
    harness.get_by_role_and_label(Role::Dialog, "Filter Name");
    assert_eq!(harness.state().0.sort, Vec::<SortDescriptor>::new());
}

struct Piece {
    id: &'static str,
    name: &'static str,
    count: u32,
    parts: Vec<Piece>,
}

fn piece(id: &'static str, name: &'static str, count: u32, parts: Vec<Piece>) -> Piece {
    Piece {
        id,
        name,
        count,
        parts,
    }
}

fn pieces() -> Vec<Piece> {
    vec![
        piece(
            "frame",
            "Frame",
            1,
            vec![
                piece("plate", "Plate", 2, vec![]),
                piece(
                    "bolt",
                    "Bolt",
                    8,
                    vec![piece("washer", "Washer", 8, vec![])],
                ),
            ],
        ),
        piece("wheel", "Wheel", 2, vec![]),
    ]
}

#[derive(Default)]
struct Shelf {
    state: TableState,
    filterable: bool,
    expanded_changes: usize,
    actions: Vec<String>,
}

fn nested_table(shelf: Shelf) -> Harness<'static, Shelf> {
    Harness::builder()
        .with_size(egui::vec2(600.0, 500.0))
        .build_ui_state(
            |ui, shelf: &mut Shelf| {
                let rows = pieces();
                let columns = vec![
                    TableColumn::new("name", "Name", |row: &Piece| row.name.into()).sortable(true),
                    TableColumn::new("count", "Count", |row: &Piece| row.count.into()),
                ];
                let response = Table::new("Parts", &rows, &columns, |row| row.id.to_owned())
                    .child_rows(|row| row.parts.as_slice())
                    .row_details(|row| row.id == "wheel")
                    .selection_mode(SelectionMode::Multiple)
                    .row_actions(true)
                    .filterable(shelf.filterable)
                    .show_with(ui, &mut shelf.state, |ui, row, slot| {
                        if slot == TableSlot::Detail {
                            ui.label(format!("{} spokes each", row.count * 16));
                        }
                    });
                shelf.expanded_changes += usize::from(response.expanded_changed);
                shelf.actions.extend(response.row_action);
            },
            shelf,
        )
}

fn shown_pieces(harness: &Harness<'_, Shelf>) -> Vec<String> {
    let mut found: Vec<(f32, String)> = ["Frame", "Plate", "Bolt", "Washer", "Wheel"]
        .into_iter()
        .filter_map(|name| {
            let node = harness.query_by_role_and_label(Role::Row, name)?;
            Some((node.rect().min.y, name.to_owned()))
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, name)| name).collect()
}

#[test]
fn nested_rows_show_under_their_expanded_row() {
    // RC-TABLE-9.1
    let mut harness = nested_table(Shelf::default());
    harness.run();
    harness.get_by_role_and_label(Role::TreeGrid, "Parts");
    assert_eq!(shown_pieces(&harness), ["Frame", "Wheel"]);
    harness.click(Role::Button, "Expand Frame").run();
    assert_eq!(shown_pieces(&harness), ["Frame", "Plate", "Bolt", "Wheel"]);
    assert!(harness.state().state.expanded.contains("frame"));
    assert_eq!(harness.state().expanded_changes, 1);
    harness.get_by_role_and_label(Role::Button, "Collapse Frame");
    // The expand button neither selects nor acts on its row.
    assert_eq!(harness.state().state.selected, BTreeSet::new());
    assert_eq!(harness.state().actions, Vec::<String>::new());
}

#[test]
fn the_arrows_expand_collapse_and_climb_to_the_parent_row() {
    // RC-TABLE-9.1
    let mut harness = nested_table(Shelf::default());
    harness.run();
    let press = |harness: &mut Harness<'_, Shelf>, key| {
        harness.press(key).run();
        harness.run();
    };
    press(&mut harness, Key::Tab);
    assert!(harness.has_focus(Role::Row, "Frame"));
    press(&mut harness, Key::ArrowRight);
    assert_eq!(shown_pieces(&harness), ["Frame", "Plate", "Bolt", "Wheel"]);
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::ArrowRight);
    assert_eq!(
        shown_pieces(&harness),
        ["Frame", "Plate", "Bolt", "Washer", "Wheel"]
    );
    press(&mut harness, Key::ArrowDown);
    assert!(harness.has_focus(Role::Row, "Washer"));
    // A row with nothing to collapse moves to the row it is nested under.
    press(&mut harness, Key::ArrowLeft);
    assert!(harness.has_focus(Role::Row, "Bolt"));
    press(&mut harness, Key::ArrowLeft);
    assert_eq!(shown_pieces(&harness), ["Frame", "Plate", "Bolt", "Wheel"]);
}

#[test]
fn searching_and_sorting_reach_the_nested_rows() {
    // RC-TABLE-9.3
    let mut state = TableState::default();
    state.expanded.insert("frame".to_owned());
    state.sort = vec![SortDescriptor::descending("name")];
    let mut harness = nested_table(Shelf {
        state,
        filterable: true,
        ..Shelf::default()
    });
    harness.run();
    assert_eq!(shown_pieces(&harness), ["Wheel", "Frame", "Plate", "Bolt"]);
    harness.focus_label("Filter rows").run();
    harness.get_by_label("Filter rows").type_text("bolt");
    harness.run();
    assert_eq!(shown_pieces(&harness), ["Frame", "Bolt"]);
}

#[test]
fn detail_rows_draw_the_owner_content_and_are_never_selected() {
    // RC-TABLE-9.2
    let mut harness = nested_table(Shelf::default());
    harness.run();
    assert!(!harness.shows_label("32 spokes each"));
    harness.click(Role::Button, "Expand Wheel").run();
    harness.run();
    let detail = harness.get_by_label("32 spokes each");
    let wheel = harness
        .query_all_by_role_and_label(Role::Row, "Wheel")
        .map(|node| node.rect().min.y)
        .fold(f32::INFINITY, f32::min);
    assert!(detail.rect().min.y > wheel);
    let named = harness.query_all_by_role_and_label(Role::Row, "Wheel");
    assert_eq!(named.count(), 2, "the row and its details");
    detail.click();
    harness.run();
    assert_eq!(harness.state().state.selected, BTreeSet::new());
    assert_eq!(harness.state().actions, Vec::<String>::new());
}

#[derive(Default)]
struct Bench {
    rows: Vec<Fruit>,
    state: TableState,
    trigger: Option<DragTrigger>,
    moves: Vec<TableMove>,
}

fn reorder_table(bench: Bench) -> Harness<'static, Bench> {
    Harness::builder()
        .with_size(egui::vec2(600.0, 500.0))
        .build_ui_state(
            |ui, bench: &mut Bench| {
                let columns = columns();
                let response =
                    Table::new("Fruit", &bench.rows, &columns, |row: &Fruit| row.id.clone())
                        .reorder(bench.trigger)
                        .can_move(|row| row.id != "cherry")
                        .show(ui, &mut bench.state);
                if let Some(moved) = response.row_move {
                    bench.rows = apply_table_move(&bench.rows, |row| row.id.clone(), &moved);
                    bench.moves.push(moved);
                }
            },
            bench,
        )
}

fn bench_order(harness: &Harness<'_, Bench>) -> Vec<String> {
    harness
        .state()
        .rows
        .iter()
        .map(|row| row.id.clone())
        .collect()
}

fn press_key(harness: &mut Harness<'_, Bench>, modifiers: Modifiers, key: Key) {
    harness.press_with(modifiers, key).run();
    harness.run();
}

#[test]
fn alt_and_the_arrows_move_the_focused_row() {
    // RC-TABLE-5.2, RC-TABLE-5.3, RC-TABLE-5.4
    let mut harness = reorder_table(Bench {
        rows: fruit(),
        trigger: Some(DragTrigger::Row),
        ..Bench::default()
    });
    harness.run();
    press_key(&mut harness, Modifiers::NONE, Key::Tab);
    press_key(&mut harness, Modifiers::ALT, Key::ArrowDown);
    assert_eq!(
        harness.state().moves,
        [TableMove {
            keys: vec!["apple".to_owned()],
            target: "banana".to_owned(),
            position: DropPosition::After,
        }]
    );
    assert_eq!(
        bench_order(&harness),
        ["banana", "apple", "cherry", "date", "éclair"]
    );
    // Focus follows the moved row; at the top, nothing moves.
    press_key(&mut harness, Modifiers::ALT, Key::ArrowUp);
    press_key(&mut harness, Modifiers::ALT, Key::ArrowUp);
    assert_eq!(harness.state().moves.len(), 2);
    assert_eq!(bench_order(&harness)[0], "apple");
    // A fixed row keeps its place.
    harness.focus(Role::Row, "Cherry").run();
    press_key(&mut harness, Modifiers::ALT, Key::ArrowUp);
    assert_eq!(harness.state().moves.len(), 2);
}

#[test]
fn the_handle_drags_from_the_keyboard_and_a_sort_suspends_it() {
    // RC-TABLE-5.1, RC-TABLE-5.2
    let mut harness = reorder_table(Bench {
        rows: fruit(),
        trigger: Some(DragTrigger::Handle),
        ..Bench::default()
    });
    harness.run();
    assert!(
        harness
            .get_by_label("Drag Cherry")
            .accesskit_node()
            .is_disabled()
    );
    press_key(&mut harness, Modifiers::NONE, Key::Tab);
    press_key(&mut harness, Modifiers::NONE, Key::ArrowRight);
    assert!(harness.get_by_label("Drag Apple").is_focused());
    press_key(&mut harness, Modifiers::NONE, Key::Enter);
    press_key(&mut harness, Modifiers::NONE, Key::ArrowDown);
    press_key(&mut harness, Modifiers::NONE, Key::Enter);
    assert_eq!(
        bench_order(&harness),
        ["banana", "cherry", "apple", "date", "éclair"]
    );
    // Escape cancels a keyboard drag.
    press_key(&mut harness, Modifiers::NONE, Key::Enter);
    press_key(&mut harness, Modifiers::NONE, Key::ArrowDown);
    press_key(&mut harness, Modifiers::NONE, Key::Escape);
    press_key(&mut harness, Modifiers::NONE, Key::Enter);
    assert_eq!(harness.state().moves.len(), 1);
    // A sort the table owns hides the handles.
    harness.state_mut().state.sort = vec![SortDescriptor::ascending("name")];
    harness.run();
    assert!(!harness.shows_label("Drag Apple"));
}

#[test]
fn dragging_a_row_drops_it_where_the_line_shows() {
    // RC-TABLE-5.1
    let mut harness = reorder_table(Bench {
        rows: fruit(),
        trigger: Some(DragTrigger::Row),
        ..Bench::default()
    });
    harness.run();
    let from = harness.rect_of(Role::Cell, "Yellow").center();
    let to = harness.rect_of(Role::Row, "Apple").left_top() + vec2(200.0, 4.0);
    harness.event(Event::PointerMoved(from));
    harness.run();
    harness.event(primary(from, true));
    harness.run();
    for step in 1..=4 {
        let at = from + (to - from) * (step as f32 / 4.0);
        harness.event(Event::PointerMoved(at));
        harness.run();
    }
    harness.event(primary(to, false));
    harness.run();
    harness.run();
    assert_eq!(
        bench_order(&harness),
        ["banana", "apple", "cherry", "date", "éclair"]
    );
}

#[derive(Default)]
struct Ledger {
    rows: Vec<Fruit>,
    state: TableState,
    disabled: Vec<String>,
    changes: Vec<CellChange>,
    history: EditHistory,
    /// The owner saves first: changes wait here instead of going into the rows.
    saves_first: bool,
    /// The owner refuses changes to this value.
    refuses: Option<CellValue>,
}

impl Ledger {
    fn apply(&mut self, change: &CellChange) {
        let Some(row) = self.rows.iter_mut().find(|row| row.id == change.row) else {
            return;
        };
        match (change.column.as_str(), &change.value) {
            ("name", CellValue::Text(text)) => row.name.clone_from(text),
            ("color", CellValue::Text(text)) if text == "Green" => row.color = "Green",
            ("color", CellValue::Text(_)) => row.color = "Red",
            ("weight", CellValue::Number(number)) => row.weight = Some(*number as u32),
            _ => {}
        }
    }
}

fn editing_table(rows: Vec<Fruit>) -> Harness<'static, Ledger> {
    Harness::builder()
        .with_size(egui::vec2(700.0, 500.0))
        // Short steps keep two clicks within egui's double click delay.
        .with_step_dt(0.1)
        .build_ui_state(
            |ui, ledger: &mut Ledger| {
                let columns = vec![
                    TableColumn::new("name", "Name", |row: &Fruit| row.name.as_str().into())
                        .editable(true),
                    TableColumn::new("color", "Color", |row: &Fruit| row.color.into())
                        .editable(true)
                        .custom_editor(true),
                    TableColumn::new("weight", "Weight", |row: &Fruit| row.weight.into())
                        .align(ColumnAlign::End)
                        .editable(true)
                        .validate(|value, _| match value {
                            CellValue::Number(number) if *number < 0.0 => {
                                Some("Weight can't be negative.".to_owned())
                            }
                            CellValue::Text(_) => Some("Enter a number.".to_owned()),
                            CellValue::Empty
                            | CellValue::Number(_)
                            | CellValue::Bool(_)
                            | CellValue::Date(_) => None,
                        }),
                ];
                if ui.button("Undo").clicked() {
                    ledger.history.undo();
                }
                let response = Table::new("Fruit", &ledger.rows, &columns, |row| row.id.clone())
                    .disabled_keys(&ledger.disabled)
                    .edit_history(&mut ledger.history)
                    .show_with(ui, &mut ledger.state, |ui, _, slot| {
                        if let TableSlot::Editor(editor) = slot {
                            for color in ["Red", "Green"] {
                                if ui.button(color).clicked() {
                                    let _ = editor.commit(color.into());
                                }
                            }
                            if ui.button("Keep").clicked() {
                                editor.cancel();
                            }
                        }
                    });
                for change in response.cells_changed {
                    if ledger.refuses.as_ref() == Some(&change.value) {
                        ledger.history.refuse(std::slice::from_ref(&change));
                    } else if !ledger.saves_first {
                        ledger.apply(&change);
                    }
                    ledger.changes.push(change);
                }
            },
            Ledger {
                rows,
                ..Ledger::default()
            },
        )
}

/// Focuses a row by a press on its first cell, then steps right to the cell in column `at`.
fn focus_cell(harness: &mut Harness<'_, Ledger>, row: &str, at: usize) {
    harness.click(Role::RowHeader, row).run();
    harness.run();
    for _ in 0..at {
        press(harness, Key::ArrowRight);
    }
}

fn press(harness: &mut Harness<'_, Ledger>, key: Key) {
    harness.press(key).run();
    harness.run();
}

fn type_into_editor(harness: &mut Harness<'_, Ledger>, label: &str, text: &str) {
    let editor = harness.get_by_role_and_label(Role::TextInput, label);
    editor.focus();
    harness.run();
    harness.press_with(Modifiers::COMMAND, Key::A).run();
    harness.type_in(Role::TextInput, label, text).run();
}

#[test]
fn f2_opens_the_default_editor_and_enter_commits() {
    // RC-TABLE-11.1, RC-TABLE-11.2
    let mut harness = editing_table(fruit());
    harness.run();
    focus_cell(&mut harness, "Banana", 1);
    press(&mut harness, Key::F2);
    let editor = harness.get_by_role_and_label(Role::TextInput, "Name");
    assert!(editor.is_focused(), "the editor takes focus");
    assert_eq!(editor.value().as_deref(), Some("Banana"));
    type_into_editor(&mut harness, "Name", "Plantain");
    press(&mut harness, Key::Enter);
    assert_eq!(
        harness.state().changes,
        [CellChange {
            row: "banana".to_owned(),
            column: "name".to_owned(),
            before: CellValue::Text("Banana".to_owned()),
            value: CellValue::Text("Plantain".to_owned()),
        }]
    );
    assert!(!harness.shows(Role::TextInput, "Name"));
    assert!(
        harness.has_focus(Role::RowHeader, "Plantain"),
        "focus returns to the cell"
    );
}

fn rename_banana(harness: &mut Harness<'_, Ledger>) {
    focus_cell(harness, "Banana", 1);
    press(harness, Key::F2);
    type_into_editor(harness, "Name", "Plantain");
    press(harness, Key::Enter);
}

fn command(harness: &mut Harness<'_, Ledger>, modifiers: Modifiers, key: Key) {
    harness.press_with(modifiers, key).run();
    harness.run();
}

#[test]
fn control_z_undoes_and_shift_or_y_redoes_through_cells_changed() {
    // RC-TABLE-17.1, RC-TABLE-17.2
    let mut harness = editing_table(fruit());
    harness.run();
    rename_banana(&mut harness);
    assert!(harness.state().history.can_undo());
    command(&mut harness, Modifiers::COMMAND, Key::Z);
    let undone = CellChange {
        row: "banana".to_owned(),
        column: "name".to_owned(),
        before: CellValue::Text("Plantain".to_owned()),
        value: CellValue::Text("Banana".to_owned()),
    };
    assert_eq!(harness.state().changes.get(1), Some(&undone));
    harness.get_by_role_and_label(Role::RowHeader, "Banana");
    assert!(!harness.state().history.can_undo());
    assert!(harness.state().history.can_redo());
    command(&mut harness, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    assert_eq!(harness.state().changes.len(), 3);
    assert_eq!(harness.state().changes[2], harness.state().changes[0]);
    harness.get_by_role_and_label(Role::RowHeader, "Plantain");
    command(&mut harness, Modifiers::COMMAND, Key::Z);
    command(&mut harness, Modifiers::COMMAND, Key::Y);
    assert_eq!(harness.state().changes.len(), 5);
    harness.get_by_role_and_label(Role::RowHeader, "Plantain");
    assert!(harness.state().history.can_undo());
    assert!(!harness.state().history.can_redo());
}

#[test]
fn an_undo_never_overwrites_a_change_made_since() {
    // RC-TABLE-17.3
    let mut harness = editing_table(fruit());
    harness.run();
    rename_banana(&mut harness);
    // The owner renames the row elsewhere, so the entry no longer applies.
    harness.state_mut().rows[1].name = "Musa".to_owned();
    harness.run();
    harness.click(Role::Button, "Undo").run();
    harness.run();
    assert_eq!(harness.state().changes.len(), 1, "nothing is reported");
    assert!(!harness.state().history.can_undo(), "the entry is dropped");
    assert!(!harness.state().history.can_redo());
    harness.get_by_role_and_label(Role::RowHeader, "Musa");
}

#[test]
fn rows_export_as_csv_under_the_column_headers() {
    // RC-TABLE-16.2
    let rows = &fruit()[..3];
    let columns = vec![
        TableColumn::new("name", "Name", |row: &Fruit| row.name.as_str().into()),
        TableColumn::new("weight", "Weight (g)", |row: &Fruit| row.weight.into()),
        TableColumn::new("color", "Color", |row: &Fruit| row.color.into())
            .export_text(|row: &Fruit| format!("={}", row.color)),
    ];
    let text = format_table_csv(rows, &columns, CsvOptions::default());
    assert_eq!(
        text.as_deref(),
        Ok("Name,Weight (g),Color\r\nApple,180,'=Red\r\nBanana,120,'=Yellow\r\nCherry,8,'=Red")
    );
}

#[test]
fn escape_cancels_and_an_unchanged_commit_reports_nothing() {
    // RC-TABLE-11.2
    let mut harness = editing_table(fruit());
    harness.run();
    focus_cell(&mut harness, "Apple", 1);
    press(&mut harness, Key::Enter);
    type_into_editor(&mut harness, "Name", "Quince");
    press(&mut harness, Key::Escape);
    assert!(!harness.shows(Role::TextInput, "Name"));
    assert_eq!(harness.state().changes, []);
    assert!(harness.has_focus(Role::RowHeader, "Apple"));
    // Opening and committing the same text writes nothing.
    press(&mut harness, Key::F2);
    press(&mut harness, Key::Enter);
    assert!(!harness.shows(Role::TextInput, "Name"));
    assert_eq!(harness.state().changes, []);
}

#[test]
fn numbers_read_back_and_a_refused_value_stays_open() {
    // RC-TABLE-11.2, RC-TABLE-11.3
    let mut harness = editing_table(fruit());
    harness.run();
    focus_cell(&mut harness, "Banana", 3);
    press(&mut harness, Key::F2);
    type_into_editor(&mut harness, "Weight", "-5");
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().changes, []);
    let editor = harness.get_by_role_and_label(Role::TextInput, "Weight");
    assert_eq!(editor.value().as_deref(), Some("-5"), "the draft stays");
    type_into_editor(&mut harness, "Weight", "150");
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().changes.len(), 1);
    assert_eq!(harness.state().changes[0].value, CellValue::Number(150.0));
    harness.get_by_role_and_label(Role::Cell, "150");
}

#[test]
fn a_double_click_opens_and_leaving_commits() {
    // RC-TABLE-11.1, RC-TABLE-11.2
    let mut harness = editing_table(fruit());
    harness.run();
    let center = harness.rect_of(Role::RowHeader, "Cherry").center();
    harness.hover_at(center);
    harness.run();
    // Two clicks a step apart.
    for _ in 0..2 {
        for pressed in [true, false] {
            harness.event(primary(center, pressed));
        }
        harness.step();
    }
    harness.run();
    type_into_editor(&mut harness, "Name", "Sour cherry");
    // A press on another row takes focus away.
    harness.click(Role::Cell, "Yellow").run();
    harness.run();
    assert_eq!(harness.state().changes.len(), 1);
    assert_eq!(
        harness.state().changes[0].value,
        CellValue::Text("Sour cherry".to_owned())
    );
    assert!(!harness.shows(Role::TextInput, "Name"));
}

#[test]
fn disabled_rows_never_edit_and_a_disabled_edit_closes() {
    // RC-TABLE-11.4, RC-TABLE-11.5
    let mut harness = editing_table(fruit());
    harness.state_mut().disabled = vec!["date".to_owned()];
    harness.run();
    focus_cell(&mut harness, "Date", 1);
    press(&mut harness, Key::F2);
    press(&mut harness, Key::Enter);
    assert!(!harness.shows(Role::TextInput, "Name"));
    // An open editor whose row becomes disabled closes without an edit.
    focus_cell(&mut harness, "Apple", 1);
    press(&mut harness, Key::F2);
    type_into_editor(&mut harness, "Name", "Crab apple");
    harness.state_mut().disabled.push("apple".to_owned());
    harness.run();
    harness.run();
    assert!(!harness.shows(Role::TextInput, "Name"));
    assert_eq!(harness.state().changes, []);
    harness.state_mut().disabled.pop();
    harness.run();
    assert!(
        !harness.shows(Role::TextInput, "Name"),
        "the row coming back does not reopen it"
    );
}

#[test]
fn a_custom_editor_commits_and_cancels_through_its_handle() {
    // RC-TABLE-11.3
    let mut harness = editing_table(fruit());
    harness.run();
    focus_cell(&mut harness, "Banana", 2);
    press(&mut harness, Key::F2);
    harness.click(Role::Button, "Green").run();
    harness.run();
    assert_eq!(
        harness.state().changes,
        [CellChange {
            row: "banana".to_owned(),
            column: "color".to_owned(),
            before: CellValue::Text("Yellow".to_owned()),
            value: CellValue::Text("Green".to_owned()),
        }]
    );
    assert!(!harness.shows(Role::Button, "Green"));
    focus_cell(&mut harness, "Banana", 2);
    press(&mut harness, Key::Enter);
    harness.click(Role::Button, "Keep").run();
    harness.run();
    assert_eq!(harness.state().changes.len(), 1);
    assert!(!harness.shows(Role::Button, "Keep"));
}

#[derive(Default)]
struct Tally {
    rows: Vec<Fruit>,
    state: TableState,
    page_size: Option<usize>,
    loading_more: bool,
    asks: usize,
}

fn tally_table(tally: Tally) -> Harness<'static, Tally> {
    Harness::builder()
        .with_size(egui::vec2(700.0, 600.0))
        .build_ui_state(
            |ui, tally: &mut Tally| {
                let columns = vec![
                    TableColumn::new("name", "Name", |row: &Fruit| row.name.as_str().into())
                        .footer(|rows| format!("{} fruit", rows.len())),
                    TableColumn::new("color", "Color", |row: &Fruit| row.color.into()),
                    TableColumn::new("weight", "Weight", |row: &Fruit| row.weight.into())
                        .align(ColumnAlign::End)
                        .footer(|rows| {
                            rows.iter()
                                .filter_map(|row| row.weight)
                                .sum::<u32>()
                                .to_string()
                        }),
                ];
                let mut table = Table::new("Fruit", &tally.rows, &columns, |row| row.id.clone())
                    .selection_mode(SelectionMode::Multiple)
                    .load_more(true)
                    .loading_more(tally.loading_more)
                    .loading_message("Loading more fruit");
                if let Some(size) = tally.page_size {
                    table = table.page_size(size);
                }
                let response = table.show(ui, &mut tally.state);
                tally.asks += usize::from(response.load_more);
            },
            tally,
        )
}

#[test]
fn the_summary_row_sums_every_presented_row_and_takes_focus() {
    // RC-TABLE-12.1
    let mut harness = tally_table(Tally {
        rows: fruit(),
        page_size: Some(2),
        ..Tally::default()
    });
    harness.run();
    // Every row on every page counts, not just the page's two.
    harness.get_by_label("5 fruit");
    harness.get_by_label("398");
    harness.press(Key::Tab).run();
    for _ in 0..3 {
        harness.press(Key::ArrowDown).run();
        harness.run();
    }
    assert!(harness.has_focus(Role::Row, "Summary"));
    // Space selects nothing on the summary row.
    harness.press(Key::Space).run();
    assert_eq!(harness.state().state.selected, BTreeSet::new());
    harness.press(Key::ArrowUp).run();
    harness.run();
    assert!(harness.has_focus(Role::Row, "Banana"));
}

#[test]
fn the_end_of_the_rows_asks_for_more_once_and_the_loader_follows_them() {
    // RC-TABLE-12.2
    let mut harness = tally_table(Tally {
        rows: fruit(),
        ..Tally::default()
    });
    harness.run();
    harness.run();
    assert_eq!(
        harness.state().asks,
        1,
        "asked once while the end stays in view"
    );
    harness.state_mut().loading_more = true;
    // The loader's spinner keeps repainting.
    harness.run_steps(2);
    assert!(
        harness
            .query_all_by_label("Loading more fruit")
            .next()
            .is_some()
    );
    harness.get_by_role_and_label(Role::Row, "Apple");
    // New rows arrive: the end is in view again, so it asks again.
    harness.state_mut().loading_more = false;
    let mut more = fruit();
    for row in &mut more {
        row.id.push('2');
    }
    harness.state_mut().rows.extend(more);
    harness.run();
    assert_eq!(harness.state().asks, 2);
    assert!(
        harness
            .query_all_by_label("Loading more fruit")
            .next()
            .is_none()
    );
}

#[test]
fn an_empty_table_loading_more_shows_only_the_loader() {
    // RC-TABLE-12.2
    let mut harness = tally_table(Tally {
        loading_more: true,
        ..Tally::default()
    });
    harness.run_steps(2);
    assert!(
        harness
            .query_all_by_label("Loading more fruit")
            .next()
            .is_some()
    );
    assert!(!harness.shows_label("No results"));
    assert_eq!(harness.state().asks, 0);
}

#[derive(Default)]
struct Sorter {
    rows: Vec<Fruit>,
    state: TableState,
    changes: usize,
}

fn grouped_table(sorter: Sorter) -> Harness<'static, Sorter> {
    Harness::builder()
        .with_size(egui::vec2(700.0, 600.0))
        .build_ui_state(
            |ui, sorter: &mut Sorter| {
                let columns = vec![
                    TableColumn::new("name", "Name", |row: &Fruit| row.name.as_str().into()),
                    TableColumn::new("color", "Color", |row: &Fruit| row.color.into())
                        .sortable(true)
                        .aggregate(Aggregate::Count),
                    TableColumn::new("weight", "Weight", |row: &Fruit| row.weight.into())
                        .align(ColumnAlign::End)
                        .aggregate(Aggregate::Sum),
                ];
                let response = Table::new("Fruit", &sorter.rows, &columns, |row| row.id.clone())
                    .selection_mode(SelectionMode::Multiple)
                    .group_by(vec![GroupBy::column("color")])
                    .show(ui, &mut sorter.state);
                sorter.changes += usize::from(response.groups_changed);
            },
            sorter,
        )
}

fn group_order(harness: &Harness<'_, Sorter>) -> Vec<String> {
    let mut found: Vec<(f32, String)> = harness
        .query_all_by_role(Role::Row)
        .filter_map(|node| {
            let label = node.accesskit_node().label()?;
            label
                .starts_with("Color: ")
                .then(|| (node.rect().min.y, label))
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, label)| label).collect()
}

#[test]
fn rows_group_under_header_rows_with_counts_and_aggregates() {
    // RC-TABLE-13.1, RC-TABLE-13.2, RC-TABLE-13.3
    let mut harness = grouped_table(Sorter {
        rows: fruit(),
        ..Sorter::default()
    });
    harness.run();
    assert_eq!(
        group_order(&harness),
        [
            "Color: Brown 2 items",
            "Color: Red 2 items",
            "Color: Yellow 1 item"
        ]
    );
    // Each group's rows follow it, a level deeper.
    let red = row_top_of(&harness, "Color: Red 2 items");
    let apple = row_top_of(&harness, "Apple");
    let banana = row_top_of(&harness, "Banana");
    assert!(red < apple && apple < banana);
    // Weight sums the group's numbers; Brown's empty weight counts nothing.
    harness.get_by_label("188");
    assert_eq!(
        harness.query_all_by_label("90").count(),
        2,
        "Éclair's 90 and Brown's sum"
    );
    // Sorting the grouping's column descending reverses the groups.
    harness.click(Role::ColumnHeader, "Color").run();
    harness.click(Role::ColumnHeader, "Color").run();
    assert_eq!(
        group_order(&harness),
        [
            "Color: Yellow 1 item",
            "Color: Red 2 items",
            "Color: Brown 2 items"
        ]
    );
}

fn row_top_of(harness: &Harness<'_, Sorter>, name: &str) -> f32 {
    harness.rect_of(Role::Row, name).min.y
}

#[test]
fn groups_collapse_by_their_button_and_the_arrows_and_are_never_selected() {
    // RC-TABLE-13.2, RC-TABLE-13.4
    let mut harness = grouped_table(Sorter {
        rows: fruit(),
        ..Sorter::default()
    });
    harness.run();
    harness.click(Role::Button, "Collapse Color: Red").run();
    assert!(!harness.shows(Role::Row, "Apple"));
    assert_eq!(
        harness.state().state.collapsed_groups,
        BTreeSet::from(["ui-table-group:color=Red".to_owned()])
    );
    assert_eq!(harness.state().changes, 1);
    // The first group row holds focus first: Left collapses it, Right expands it again.
    harness.press(Key::Tab).run();
    assert!(harness.has_focus(Role::Row, "Color: Brown 2 items"));
    harness.press(Key::ArrowLeft).run();
    assert!(!harness.shows(Role::Row, "Date"));
    harness.press(Key::ArrowRight).run();
    harness.get_by_role_and_label(Role::Row, "Date");
    // Space on a group row selects nothing.
    harness.press(Key::Space).run();
    assert_eq!(harness.state().state.selected, BTreeSet::new());
}

#[derive(Default)]
struct Pinboard {
    rows: Vec<Fruit>,
    state: TableState,
    top: Vec<&'static str>,
    bottom: Vec<&'static str>,
    page_size: Option<usize>,
    max_height: Option<f32>,
    reveal: Option<(String, Option<&'static str>, bool)>,
    answers: Vec<Result<(), TableRevealMiss>>,
}

fn many_fruit(count: u32) -> Vec<Fruit> {
    (1..=count)
        .map(|n| Fruit {
            id: format!("item-{n}"),
            name: format!("Item {n}"),
            color: "Red",
            weight: Some(n),
        })
        .collect()
}

fn pinboard(board: Pinboard) -> Harness<'static, Pinboard> {
    Harness::builder()
        .with_size(egui::vec2(700.0, 700.0))
        .build_ui_state(
            |ui, board: &mut Pinboard| {
                let columns = vec![
                    TableColumn::new("name", "Name", |row: &Fruit| row.name.as_str().into())
                        .sortable(true)
                        .footer(|rows| format!("{} rows", rows.len())),
                    TableColumn::new("weight", "Weight", |row: &Fruit| row.weight.into())
                        .align(ColumnAlign::End),
                ];
                let mut table = Table::new("Fruit", &board.rows, &columns, |row| row.id.clone())
                    .filterable(true)
                    .sticky_header(true)
                    .pinned_rows(&board.top, &board.bottom);
                if let Some(size) = board.page_size {
                    table = table.page_size(size);
                }
                if let Some(height) = board.max_height {
                    table = table.max_height(height);
                }
                if let Some((key, column, focus)) = board.reveal.take() {
                    table = table.reveal(key, column, focus);
                }
                let response = table.show(ui, &mut board.state);
                board.answers.extend(response.reveal);
            },
            board,
        )
}

fn top_of(harness: &Harness<'_, Pinboard>, label: &str) -> f32 {
    harness.rect_of(Role::RowHeader, label).top()
}

#[test]
fn pinned_rows_stand_outside_the_sort_search_and_pages() {
    // RC-TABLE-18.1, RC-TABLE-18.2
    let mut harness = pinboard(Pinboard {
        rows: fruit(),
        top: vec!["cherry", "nothing", "cherry"],
        bottom: vec!["apple", "cherry"],
        page_size: Some(2),
        state: TableState {
            sort: vec![SortDescriptor::descending("name")],
            ..TableState::default()
        },
        ..Pinboard::default()
    });
    harness.run();
    // Sorted descending, the page holds Éclair and Date; Cherry tops it and Apple ends it.
    let order = ["Cherry", "Éclair", "Date", "Apple"].map(|name| top_of(&harness, name));
    assert!(order.is_sorted(), "{order:?}");
    assert_eq!(
        harness
            .query_all_by_role_and_label(Role::RowHeader, "Cherry")
            .count(),
        1,
        "a row pinned at both edges stays at the top, once"
    );
    // Three unpinned rows make two pages; the summary counts the pinned rows too.
    harness.get_by_label("Next page");
    harness.get_by_label("5 rows");
    harness.state_mut().state.query = "date".to_owned();
    harness.run();
    harness.run();
    for name in ["Cherry", "Date", "Apple"] {
        harness.get_by_role_and_label(Role::RowHeader, name);
    }
    assert!(!harness.shows(Role::RowHeader, "Banana"));
}

#[test]
fn pinned_rows_stick_to_the_edges_of_a_bounded_table() {
    // RC-TABLE-18.4, RC-TABLE-19.1
    let mut harness = pinboard(Pinboard {
        rows: many_fruit(40),
        top: vec!["item-20"],
        bottom: vec!["item-30"],
        max_height: Some(300.0),
        ..Pinboard::default()
    });
    harness.run();
    harness.run();
    let header = harness.rect_of(Role::ColumnHeader, "Name");
    // The scroll area is 300 points tall from the header's top.
    let view_bottom = header.top() + 300.0;
    let top = harness.rect_of(Role::RowHeader, "Item 20");
    let bottom = harness.rect_of(Role::RowHeader, "Item 30");
    assert!(
        (top.top() - header.bottom()).abs() < 2.0,
        "first, under the header"
    );
    assert!(
        bottom.bottom() <= view_bottom + 1.0,
        "the bottom pin stays in view"
    );
    assert!(bottom.top() > top.bottom());
    // A revealed row stops clear of the pinned rows (RC-TABLE-19.1).
    harness.state_mut().reveal = Some(("item-35".to_owned(), None, false));
    for _ in 0..3 {
        harness.run();
    }
    let revealed = harness.rect_of(Role::RowHeader, "Item 35");
    let bottom = harness.rect_of(Role::RowHeader, "Item 30");
    assert!(
        revealed.bottom() <= bottom.top() + 1.0,
        "{revealed:?} {bottom:?}"
    );
}

#[test]
fn reveal_scrolls_or_focuses_a_row_and_says_why_it_cannot() {
    // RC-TABLE-19.1, RC-TABLE-19.2
    let mut harness = pinboard(Pinboard {
        rows: many_fruit(40),
        max_height: Some(300.0),
        ..Pinboard::default()
    });
    harness.run();
    assert!(
        !harness.shows(Role::RowHeader, "Item 35"),
        "a far row is not drawn"
    );
    harness.state_mut().reveal = Some(("item-35".to_owned(), None, false));
    harness.run();
    harness.run();
    harness.run();
    assert_eq!(harness.state().answers, [Ok(())]);
    let header = harness.rect_of(Role::ColumnHeader, "Name");
    let row = harness.get_by_role_and_label(Role::RowHeader, "Item 35");
    assert!(
        row.rect().top() >= header.bottom() - 1.0 && row.rect().bottom() <= header.top() + 301.0,
        "scrolled into view below the header"
    );
    assert!(!row.is_focused(), "focus stays where it was");

    harness.state_mut().reveal = Some(("item-2".to_owned(), Some("weight"), true));
    harness.run();
    harness.run();
    harness.run();
    assert!(
        harness.has_focus(Role::Cell, "2"),
        "focuses the column's cell"
    );

    let ask = |harness: &mut Harness<'_, Pinboard>, key: &str| {
        harness.state_mut().reveal = Some((key.to_owned(), None, false));
        harness.run();
        harness.state().answers.last().copied()
    };
    assert_eq!(
        ask(&mut harness, "plum"),
        Some(Err(TableRevealMiss::Missing))
    );
    harness.state_mut().page_size = Some(10);
    harness.run();
    assert_eq!(
        ask(&mut harness, "item-15"),
        Some(Err(TableRevealMiss::Paged))
    );
    harness.state_mut().state.query = "Item 3".to_owned();
    harness.run();
    assert_eq!(
        ask(&mut harness, "item-15"),
        Some(Err(TableRevealMiss::Filtered))
    );
}

#[test]
fn display_text_names_cells_while_values_sort_and_custom_cells_align() {
    // RC-TABLE-1.1, RC-TABLE-1.2
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 400.0))
        .build_ui_state(
            |ui, state: &mut TableState| {
                let rows = fruit();
                let columns = vec![
                    TableColumn::new("name", "Name", |row: &Fruit| row.name.as_str().into()),
                    TableColumn::new("weight", "Weight", |row: &Fruit| row.weight.into())
                        .align(ColumnAlign::End)
                        .sortable(true)
                        .display(|row: &Fruit| {
                            row.weight
                                .map_or_else(String::new, |weight| format!("{weight} g"))
                        })
                        .strong(|row: &Fruit| row.id == "apple"),
                    TableColumn::new("tag", "Tag", |_: &Fruit| CellValue::Empty)
                        .align(ColumnAlign::End)
                        .custom(true),
                ];
                Table::new("Fruit", &rows, &columns, |row| row.id.clone()).show_with(
                    ui,
                    state,
                    |ui, row, slot| {
                        if slot == TableSlot::Cell("tag") {
                            ui.label(format!("#{}", row.id));
                        }
                    },
                );
            },
            TableState::default(),
        );
    harness.run();
    harness.get_by_role_and_label(Role::Cell, "180 g");
    harness.click(Role::ColumnHeader, "Weight").run();
    // The numbers sort, not their text: 8 g before 90 g before 120 g.
    let top = |label: &str| harness.rect_of(Role::Cell, label).min.y;
    assert!(top("8 g") < top("90 g") && top("90 g") < top("120 g"));
    let tag = harness.rect_of_label("#apple");
    let header = harness.rect_of(Role::ColumnHeader, "Tag");
    assert!(header.max.x - tag.max.x < 16.0, "{tag:?} in {header:?}");
}

/// A harness over a table's state and its numbered rows.
type Numbers = Harness<'static, (TableState, Vec<u32>)>;

/// A table of `count` numbered rows sorted by a column whose value closure counts its calls.
fn counted_table(
    count: usize,
    revision: Option<u64>,
) -> (Numbers, std::rc::Rc<std::cell::Cell<usize>>) {
    let calls = std::rc::Rc::new(std::cell::Cell::new(0));
    let seen = std::rc::Rc::clone(&calls);
    let rows: Vec<u32> = (0..u32::try_from(count).unwrap_or(u32::MAX)).collect();
    let state = TableState {
        sort: vec![SortDescriptor::ascending("number")],
        ..TableState::default()
    };
    let harness = Harness::builder()
        .with_size(egui::vec2(400.0, 400.0))
        .build_ui_state(
            move |ui, (state, rows): &mut (TableState, Vec<u32>)| {
                let (value_seen, footer_seen) =
                    (std::rc::Rc::clone(&seen), std::rc::Rc::clone(&seen));
                let columns = vec![
                    TableColumn::new("number", "Number", move |row: &u32| {
                        value_seen.set(value_seen.get() + 1);
                        CellValue::from(f64::from(*row % 7))
                    })
                    .sortable(true)
                    // A summary that reads every row, as a sum would.
                    .footer(move |rows: &[&u32]| {
                        footer_seen.set(footer_seen.get() + rows.len());
                        rows.len().to_string()
                    }),
                ];
                let mut table =
                    Table::new("Numbers", rows, &columns, ToString::to_string).max_height(300.0);
                if let Some(revision) = revision {
                    table = table.revision(revision);
                }
                let _ = table.show(ui, state);
            },
            (state, rows),
        );
    (harness, calls)
}

#[test]
fn a_revision_keeps_the_order_between_idle_passes() {
    // RC-TABLE-7.4, RC-TABLE-12.1
    let order = |harness: &Harness<'_, (TableState, Vec<u32>)>| {
        harness
            .query_all_by_role(Role::Row)
            .take(6)
            .filter_map(|row| row.accesskit_node().label())
            .collect::<Vec<_>>()
    };
    let (mut kept, kept_calls) = counted_table(2_000, Some(1));
    let (mut afresh, afresh_calls) = counted_table(2_000, None);
    kept.run();
    afresh.run();
    // Both present the same rows in the same order.
    assert_eq!(order(&kept), order(&afresh));
    assert!(order(&kept).len() > 1);
    kept_calls.set(0);
    afresh_calls.set(0);
    kept.run();
    afresh.run();
    // Without a revision every pass sorts every row and sums them again; with one, an idle
    // pass reads only the drawn cells.
    assert!(afresh_calls.get() >= 4_000, "{}", afresh_calls.get());
    assert!(kept_calls.get() < 200, "{}", kept_calls.get());
    assert_eq!(order(&kept), order(&afresh));
    assert!(kept.shows(Role::Cell, "2000"));
}

// RC-FOCUS-2.1: assistive technology steps and sets a column's width within its bounds.
#[test]
fn assistive_technology_resizes_a_column() {
    use egui::accesskit::Action;

    let mut harness = table(desk());
    harness.run();
    let name = "Resize Name";
    for (action, value, width) in [
        (Action::Increment, None, 170.0),
        (Action::Decrement, None, 160.0),
        (Action::SetValue, Some(120.0), 120.0),
        (Action::SetValue, Some(9000.0), 240.0),
    ] {
        super::assistive::ask(&mut harness, Role::Slider, name, action, value);
        assert_eq!(
            super::assistive::reach(&harness, Role::Slider, name),
            [Some(width), Some(100.0), Some(240.0), Some(10.0)],
            "{action:?} {value:?}"
        );
    }
    assert_eq!(harness.state().state.widths.get("name"), Some(&240.0));
}

// RC-FOCUS-3.1, 3.2
#[test]
fn only_the_primary_button_resizes_a_column() {
    super::drags::assert_only_the_primary_button_drags(
        "table",
        || table(desk()),
        |harness| {
            let resizer = harness.get_by_role_and_label(Role::Slider, "Resize Name");
            let from = resizer.rect().center();
            (from, from + egui::vec2(40.0, 0.0))
        },
        |harness| format!("{:?}", harness.state().state.widths),
    );
}

// RC-LAYOUT-4.1
#[test]
fn stands_in_its_place_from_the_first_frame() {
    super::first_frame::assert_stands_from_its_first_frame(
        "Table",
        &mut table(Desk {
            page_size: Some(2),
            ..desk()
        }),
    );
}

#[test]
fn a_table_pages_through_the_largest_row_count() {
    // RC-TABLE-10.1, 10.2
    let mut harness = Harness::builder()
        .with_size(vec2(900.0, 400.0))
        .build_ui_state(
            |ui, state: &mut TableState| {
                let rows = fruit();
                let columns = columns();
                Table::new("Fruit", &rows, &columns, |row| row.id.clone())
                    .page_size(1)
                    .row_count(usize::MAX)
                    .show(ui, state);
            },
            TableState {
                page: usize::MAX,
                ..TableState::default()
            },
        );
    harness.run();
    assert_eq!(harness.state().page, usize::MAX);
    let last = rusty_components::format::integer(usize::MAX as u64);
    harness.get_by_label(&format!("Page {last}"));
}

type BuildTable = for<'a> fn(Table<'a, Fruit>) -> Table<'a, Fruit>;

/// A table of the fruit with `build` setting its options, and the rect of what came after it.
fn built_table(rows: Vec<Fruit>, build: BuildTable) -> Harness<'static, (TableState, egui::Rect)> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 700.0))
        .build_ui_state(
            move |ui, (state, after): &mut (TableState, egui::Rect)| {
                let columns = columns();
                let _ = build(Table::new("Fruit", &rows, &columns, |row| row.id.clone()))
                    .show(ui, state);
                *after = ui.label("After").rect;
            },
            (TableState::default(), egui::Rect::NOTHING),
        );
    harness.run();
    harness
}

fn mark_of(row: &Fruit) -> rusty_components::RowMark {
    use rusty_components::{RowMark, Tone};
    match row.id.as_str() {
        "apple" => RowMark {
            tint: Some(Tone::Success),
            ..RowMark::default()
        },
        "banana" => RowMark {
            muted: true,
            ..RowMark::default()
        },
        "cherry" => RowMark {
            struck: true,
            ..RowMark::default()
        },
        "date" => RowMark {
            last_cell: Some(Tone::Danger),
            ..RowMark::default()
        },
        _ => RowMark::default(),
    }
}

/// The text the frame painted, with the color each piece was painted in.
fn painted_text<S>(harness: &Harness<'_, S>) -> Vec<(String, egui::Color32, egui::Pos2)> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Text(text) = &clipped.shape {
                Some((text.galley.text().to_owned(), text.fallback_color, text.pos))
            } else {
                None
            }
        })
        .collect()
}

// RC-TABLE-1.5: a mark tints the whole row, mutes or strikes its text, or tints its last cell.
#[test]
fn row_marks_tint_mute_and_strike() {
    let harness = built_table(fruit(), |table| table.row_mark(mark_of));
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let row = |name: &str| harness.rect_of(Role::Row, name);
    let shapes = &harness.output().shapes;
    let fills_in = |area: egui::Rect| -> Vec<egui::Rect> {
        shapes
            .iter()
            .filter_map(|clipped| {
                if let egui::Shape::Rect(rect) = &clipped.shape
                    && rect.fill != egui::Color32::TRANSPARENT
                    && area.expand(0.5).contains_rect(rect.rect)
                {
                    Some(rect.rect)
                } else {
                    None
                }
            })
            .collect()
    };
    let apple = row("Apple");
    assert!(
        fills_in(apple)
            .iter()
            .any(|fill| (fill.width() - apple.width()).abs() < 1.0),
        "the whole row is tinted"
    );
    let date = row("Date");
    assert!(
        fills_in(date)
            .iter()
            .any(|fill| fill.width() < date.width() / 2.0 && fill.right() > date.center().x),
        "the last cell is tinted"
    );
    assert_eq!(fills_in(row("Éclair")), Vec::<egui::Rect>::new());
    let text = painted_text(&harness);
    let color_of = |word: &str| {
        text.iter()
            .find(|(painted, _, _)| painted == word)
            .map(|(_, color, _)| *color)
    };
    assert_eq!(color_of("Banana"), Some(theme.muted()));
    assert_eq!(color_of("Éclair"), Some(theme.text()));
    let strikes_in = |area: egui::Rect| {
        shapes
            .iter()
            .filter(|clipped| {
                matches!(&clipped.shape, egui::Shape::LineSegment { points, .. }
                    if area.contains(points[0])
                        && (points[0].y - points[1].y).abs() < 0.01
                        && (points[0].y - area.center().y).abs() < 2.0)
            })
            .count()
    };
    assert_eq!(
        strikes_in(row("Cherry")),
        3,
        "each cell of the row is struck"
    );
    assert_eq!(strikes_in(row("Banana")), 0);
}

// RC-TABLE-1.6: wrapping cells grow the row to hold a long value; one-line cells keep it.
#[test]
fn cell_wrap_sets_how_text_breaks() {
    let long = || {
        let mut rows = fruit();
        if let Some(first) = rows.first_mut() {
            first.name = "An apple with a name far longer than its column".to_owned();
        }
        rows
    };
    let height = |build: BuildTable| {
        let harness = built_table(long(), build);
        harness
            .query_all_by_role(Role::Row)
            .filter(|row| {
                row.accesskit_node()
                    .label()
                    .is_some_and(|name| name.starts_with("An apple"))
            })
            .map(|row| row.rect().height())
            .next()
            .unwrap_or_default()
    };
    let one_line = height(|table| table);
    let wrapped = height(|table| table.wrap(rusty_components::CellWrap::Wrap));
    assert!((one_line - 40.0).abs() < 0.5, "{one_line}");
    assert!(wrapped > one_line + 8.0, "{one_line} {wrapped}");
}

// RC-TABLE-1.7: `trailing` draws its controls in a final row after the rows.
#[test]
fn trailing_controls_follow_the_rows() {
    let harness = built_table(fruit(), |table| {
        table.trailing(|ui| {
            let _add = ui.button("Add fruit");
        })
    });
    let add = harness.rect_of(Role::Button, "Add fruit");
    let last = harness.rect_of(Role::Row, "Éclair");
    assert!(add.top() >= last.bottom(), "{add:?} {last:?}");
    assert!(harness.state().1.top() >= add.bottom());
}

// RC-TABLE-7.1: rows are 40 points tall at Md and 32 at Sm.
#[test]
fn size_sets_the_row_height() {
    let height = |build: BuildTable| {
        built_table(fruit(), build)
            .get_by_role_and_label(Role::Row, "Banana")
            .rect()
            .height()
    };
    assert!((height(|table| table) - 40.0).abs() < 0.5);
    assert!((height(|table| table.size(rusty_components::Size::Sm)) - 32.0).abs() < 0.5);
}

// RC-TABLE-1.2: a custom cell of a centred column and the row's actions stand in the middle of
// their cell, as text does.
#[test]
fn centred_cells_of_controls_stand_in_the_middle() {
    let mut harness = Harness::builder()
        .with_size(vec2(700.0, 300.0))
        .build_ui(|ui| {
            let columns = [
                TableColumn::new("name", "Name", |row: &Fruit| row.name.as_str().into())
                    .width(ColumnWidth::Points(120.0)),
                TableColumn::new("go", "Go", |_: &Fruit| CellValue::Empty)
                    .custom(true)
                    .align(ColumnAlign::Center)
                    .width(ColumnWidth::Points(300.0)),
            ];
            let rows = fruit();
            let _ = Table::new("Fruit", &rows, &columns, |row| row.id.clone())
                .row_controls(100.0)
                .show_with(ui, &mut TableState::default(), |ui, row, slot| {
                    let verb = if matches!(slot, TableSlot::Actions) {
                        "Do"
                    } else {
                        "Go"
                    };
                    let _button = ui.button(format!("{verb} {}", row.id));
                });
        });
    harness.run();
    for verb in ["Go", "Do"] {
        for row in ["apple", "banana"] {
            let button = harness.rect_of(Role::Button, &format!("{verb} {row}"));
            let cell = harness
                .query_all_by_role(Role::Cell)
                .map(|cell| cell.rect())
                .find(|cell| cell.contains(button.center()))
                .expect("the button's cell");
            let off = button.center().x - cell.center().x;
            assert!(off.abs() < 1.0, "{verb} {row} is {off} off the middle");
        }
    }
}

#[test]
fn an_open_set_filter_lists_its_values_once_a_revision() {
    // RC-TABLE-2.8, RC-TABLE-7.4
    let calls = std::rc::Rc::new(std::cell::Cell::new(0_usize));
    let seen = std::rc::Rc::clone(&calls);
    let rows: Vec<u32> = (0..500).collect();
    let mut harness = Harness::builder()
        .with_size(vec2(600.0, 700.0))
        .build_ui_state(
            move |ui, (state, revision): &mut (TableState, u64)| {
                let seen = std::rc::Rc::clone(&seen);
                let last = 3 + *revision as u32;
                let columns = [
                    TableColumn::new("number", "Number", |row: &u32| f64::from(*row).into()),
                    TableColumn::new("shelf", "Shelf", move |row: &u32| {
                        seen.set(seen.get() + 1);
                        format!("Shelf {}", row % last).into()
                    })
                    .filter(ColumnFilter::Set(Vec::new())),
                ];
                let _ = Table::new("Numbers", &rows, &columns, ToString::to_string)
                    .max_height(300.0)
                    .revision(*revision)
                    .show(ui, state);
            },
            (TableState::default(), 0),
        );
    harness.run();
    harness.click(Role::Button, "Filter Shelf").run_steps(20);
    let options = |harness: &Harness<'_, (TableState, u64)>| names_of(harness, Role::CheckBox);
    assert_eq!(options(&harness), ["Shelf 0", "Shelf 1", "Shelf 2"]);
    calls.set(0);
    harness.step();
    // Only the drawn cells are read again.
    assert!(calls.get() < 100, "{} values were read", calls.get());
    harness.state_mut().1 = 1;
    harness.run_steps(3);
    assert_eq!(
        options(&harness),
        ["Shelf 0", "Shelf 1", "Shelf 2", "Shelf 3"]
    );
}

#[test]
fn a_revision_keeps_the_keys_between_idle_passes() {
    // RC-TABLE-7.4, RC-TABLE-10.1: with pages, an idle pass asks for the keys it draws.
    let calls = std::rc::Rc::new(std::cell::Cell::new(0_usize));
    let seen = std::rc::Rc::clone(&calls);
    let rows: Vec<u32> = (0..2_000).collect();
    let columns = [TableColumn::new("number", "Number", |row: &u32| {
        f64::from(*row).into()
    })];
    let mut harness = Harness::builder()
        .with_size(vec2(600.0, 700.0))
        .build_ui_state(
            move |ui, state: &mut TableState| {
                let seen = std::rc::Rc::clone(&seen);
                let key = move |row: &u32| {
                    seen.set(seen.get() + 1);
                    row.to_string()
                };
                let _ = Table::new("Numbers", &rows, &columns, key)
                    .selection_mode(SelectionMode::Multiple)
                    .page_size(10)
                    .revision(1)
                    .show(ui, state);
            },
            TableState::default(),
        );
    harness.run();
    calls.set(0);
    harness.step();
    assert!(calls.get() < 100, "{} keys were asked for", calls.get());
    // The rows of every page are still there to select.
    harness.click(Role::CheckBox, "Select All").run();
    assert_eq!(harness.state().selected.len(), 2_000);
}

// RC-FOCUS-3.3: a row, a column or a column's edge let go while the table is not drawn stays where
// it was, and the header is no longer faded.
#[test]
fn a_drag_let_go_unseen_moves_nothing_in_a_table() {
    super::drags::assert_a_drag_let_go_unseen_is_over(
        "row",
        || {
            reorder_table(Bench {
                rows: fruit(),
                trigger: Some(DragTrigger::Row),
                ..Bench::default()
            })
        },
        |harness| {
            let cell = |label| harness.rect_of(Role::RowHeader, label);
            (cell("Apple").center(), cell("Date").center())
        },
        |harness| format!("{:?}", harness.state().moves),
    );
    super::drags::assert_a_drag_let_go_unseen_is_over(
        "column",
        || layout_table(TableState::default()),
        |harness| {
            let header = |label| harness.rect_of(Role::ColumnHeader, label);
            let from = header("Color").center();
            (from, egui::pos2(from.x + 200.0, from.y))
        },
        |harness| {
            let filled = harness
                .output()
                .shapes
                .iter()
                .filter(|clipped| matches!(clipped.shape, egui::Shape::Rect(_)))
                .count();
            format!("{} {filled}", harness.state().1)
        },
    );
    super::drags::assert_a_drag_let_go_unseen_is_over(
        "width",
        || table(desk()),
        |harness| {
            let resizer = harness.get_by_role_and_label(Role::Slider, "Resize Name");
            let from = resizer.rect().center();
            (from, from + egui::vec2(40.0, 0.0))
        },
        |harness| {
            let width = harness.rect_of(Role::ColumnHeader, "Name");
            format!("{:?} {width:?}", harness.state().state.widths)
        },
    );
}

// RC-TABLE-4.2: a width being dragged when the table is disabled is given up, and nothing is
// reported.
#[test]
fn a_width_dragged_in_a_table_disabled_under_it_is_given_up() {
    struct Sizing {
        state: TableState,
        enabled: bool,
        reports: usize,
    }
    let mut harness =
        Harness::builder()
            .with_size(egui::vec2(600.0, 400.0))
            .build_ui_state(
                |ui, sizing: &mut Sizing| {
                    ui.add_enabled_ui(sizing.enabled, |ui| {
                        let rows = fruit();
                        let columns = [TableColumn::new("name", "Name", |row: &Fruit| {
                            row.name.as_str().into()
                        })
                        .width(ColumnWidth::Points(160.0))
                        .resizable(true)];
                        let response =
                            Table::new("Fruit", &rows, &columns, |row: &Fruit| row.id.clone())
                                .show(ui, &mut sizing.state);
                        sizing.reports += usize::from(response.widths_changed);
                    });
                },
                Sizing {
                    state: TableState::default(),
                    enabled: true,
                    reports: 0,
                },
            );
    harness.run();
    let from = harness.rect_of(Role::Slider, "Resize Name").center();
    let to = from + egui::vec2(24.0, 0.0);
    harness.event(egui::Event::PointerMoved(from));
    harness.event(primary(from, true));
    harness.run();
    harness.event(egui::Event::PointerMoved(to));
    harness.run();
    harness.state_mut().enabled = false;
    harness.run();
    harness.event(primary(to, false));
    harness.run();
    assert!(harness.state().state.widths.is_empty());
    assert_eq!(harness.state().reports, 0);
}

#[test]
fn rc_table_2_3_rows_sorted_by_the_owner_keep_their_order() {
    // RC-TABLE-2.3: with `sorted_by_owner` the rows show in the order given; the header still
    // shows the sort.
    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 700.0))
        .build_ui_state(
            |ui, state: &mut TableState| {
                let rows = fruit();
                let columns = columns();
                let _ = Table::new("Fruit", &rows, &columns, |row| row.id.clone())
                    .sorted_by_owner(true)
                    .show(ui, state);
            },
            TableState {
                sort: vec![SortDescriptor::descending("name")],
                ..TableState::default()
            },
        );
    harness.run();
    let mut rows: Vec<(f32, String)> = NAMES
        .iter()
        .map(|name| (harness.rect_of(Role::Row, name).top(), (*name).to_owned()))
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(
        rows.into_iter().map(|(_, name)| name).collect::<Vec<_>>(),
        NAMES
    );
    assert_eq!(
        harness
            .get_by_role_and_label(Role::ColumnHeader, "Name")
            .accesskit_node()
            .data()
            .sort_direction(),
        Some(egui::accesskit::SortDirection::Descending)
    );
}

#[test]
fn rc_table_18_3_pinned_rows_act_but_never_move() {
    // RC-TABLE-18.3: a pinned row selects and reports its action like any row; its drag handle is
    // disabled, Alt and the arrows leave it, and no move lands beside it.
    #[derive(Default)]
    struct Pinned {
        rows: Vec<Fruit>,
        state: TableState,
        moves: Vec<TableMove>,
        actions: Vec<String>,
    }
    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 700.0))
        .build_ui_state(
            |ui, pinned: &mut Pinned| {
                let columns = columns();
                let response = Table::new("Fruit", &pinned.rows, &columns, |row: &Fruit| {
                    row.id.clone()
                })
                .selection_mode(SelectionMode::Single)
                .row_actions(true)
                .reorder(Some(DragTrigger::Handle))
                .pinned_rows(&["banana"], &[])
                .show(ui, &mut pinned.state);
                pinned.actions.extend(response.row_action);
                if let Some(moved) = response.row_move {
                    pinned.rows = apply_table_move(&pinned.rows, |row| row.id.clone(), &moved);
                    pinned.moves.push(moved);
                }
            },
            Pinned {
                rows: fruit(),
                ..Pinned::default()
            },
        );
    harness.run();
    assert!(
        harness
            .get_by_label("Drag Banana")
            .accesskit_node()
            .is_disabled()
    );
    assert!(
        !harness
            .get_by_label("Drag Apple")
            .accesskit_node()
            .is_disabled()
    );
    harness.click(Role::Cell, "Yellow").run();
    assert_eq!(harness.state().actions, ["banana"], "its row action");
    harness.press(Key::Space).run();
    assert_eq!(
        harness.state().state.selected,
        BTreeSet::from(["banana".to_owned()]),
        "it selects"
    );
    harness.press_with(Modifiers::ALT, Key::ArrowDown).run();
    harness.run();
    assert_eq!(
        harness.state().moves,
        Vec::<TableMove>::new(),
        "Alt and the arrows leave it"
    );
    harness.press(Key::ArrowDown).run();
    harness.run();
    assert!(
        focused_in(&harness, "Apple"),
        "the row under the pinned one"
    );
    harness.press_with(Modifiers::ALT, Key::ArrowUp).run();
    harness.run();
    assert!(
        harness
            .state()
            .moves
            .iter()
            .all(|moved| moved.target != "banana"),
        "no move lands beside it: {:?}",
        harness.state().moves
    );
    assert_eq!(
        harness.state().rows.first().map(|row| row.id.as_str()),
        Some("apple"),
        "the pinned row's place is not taken"
    );
}

#[expect(
    clippy::redundant_closure_for_method_calls,
    reason = "the trait path clippy offers does not name the node type, so it does not compile"
)]
fn focused_in<S>(harness: &Harness<'_, S>, row: &str) -> bool {
    let row = harness.rect_of(Role::Row, row);
    harness
        .query_by(|node| node.is_focused())
        .is_some_and(|node| row.contains_rect(node.rect()))
}

fn rename(harness: &mut Harness<'_, Ledger>, from: &str, to: &str) {
    focus_cell(harness, from, 1);
    press(harness, Key::F2);
    type_into_editor(harness, "Name", to);
    press(harness, Key::Enter);
}

/// The names reported so far, oldest first.
fn reported_names(harness: &Harness<'_, Ledger>) -> Vec<String> {
    let changes = harness.state().changes.iter();
    changes.filter_map(|change| change.value.text()).collect()
}

#[test]
fn undo_before_the_owner_applied_an_edit_reverts_that_edit() {
    // RC-TABLE-17.3
    let mut harness = editing_table(fruit());
    harness.run();
    rename(&mut harness, "Apple", "Pear");
    harness.state_mut().saves_first = true;
    rename(&mut harness, "Banana", "Plantain");
    command(&mut harness, Modifiers::COMMAND, Key::Z);
    command(&mut harness, Modifiers::COMMAND, Key::Z);
    assert_eq!(
        reported_names(&harness),
        ["Pear", "Plantain", "Banana", "Apple"],
        "several undos in a row revert several entries"
    );
    // The answers arrive in order, and redo starts from what they left.
    for change in harness.state().changes.clone().iter().skip(1) {
        harness.state_mut().apply(change);
        harness.run();
    }
    command(&mut harness, Modifiers::COMMAND, Key::Y);
    assert_eq!(
        reported_names(&harness).last().map(String::as_str),
        Some("Pear")
    );
    // A value set elsewhere ends the wait: the entry no longer applies.
    harness.state_mut().rows[0].name = "Quince".to_owned();
    harness.run();
    let count = harness.state().changes.len();
    command(&mut harness, Modifiers::COMMAND, Key::Z);
    assert_eq!(harness.state().changes.len(), count);
}

#[test]
fn undo_never_reports_a_value_the_owner_refused() {
    // RC-TABLE-17.4
    let mut harness = editing_table(fruit());
    harness.run();
    harness.state_mut().refuses = Some("Bad".into());
    rename(&mut harness, "Banana", "Bad");
    assert!(!harness.state().history.can_undo());
    rename(&mut harness, "Banana", "Plantain");
    command(&mut harness, Modifiers::COMMAND, Key::Z);
    assert_eq!(reported_names(&harness), ["Bad", "Plantain", "Banana"]);
    harness.get_by_role_and_label(Role::RowHeader, "Banana");
    assert!(!harness.state().history.can_undo());
}

#[test]
fn an_infinite_number_reads_the_same_everywhere() {
    // RC-TABLE-1.1, RC-TABLE-2.9, RC-TABLE-11.2, RC-TABLE-13.1
    let rows = [f64::INFINITY, f64::NEG_INFINITY];
    let columns = [
        TableColumn::new("price", "Price", |row: &f64| (*row).into()).editable(true),
        TableColumn::new("cost", "Cost", |row: &f64| (*row).into()),
    ];
    let mut harness = Harness::new_ui_state(
        |ui, state: &mut TableState| {
            let _ = Table::new("Prices", &rows, &columns, ToString::to_string)
                .group_by(vec![GroupBy::column("cost")])
                .show(ui, state);
        },
        TableState::default(),
    );
    harness.run();
    harness.get_by_label("Cost: Infinity 1 item");
    harness.get_by_label("Cost: -Infinity 1 item");
    harness.get_by_role_and_label(Role::RowHeader, "-Infinity");
    harness.click(Role::RowHeader, "Infinity").run();
    for key in [Key::ArrowRight, Key::F2] {
        harness.press(key).run();
    }
    let editor = harness.get_by_role_and_label(Role::TextInput, "Price");
    assert_eq!(editor.value().as_deref(), Some("Infinity"));
    let infinite = CellValue::Number(f64::INFINITY);
    let filter = ColumnFilterValue::Set(vec!["Infinity".to_owned()]);
    assert!(column_filter_matches(&infinite, &filter));
}

// RC-TABLE-3.3, 11.3: a control in a cell works in every row though it has the same name in each,
// wherever its column aligns it and in the row's details.
#[test]
fn controls_of_one_name_work_in_every_row() {
    for align in [ColumnAlign::Start, ColumnAlign::Center, ColumnAlign::End] {
        let mut harness = Harness::builder()
            .with_size(vec2(600.0, 300.0))
            .build_ui_state(
                move |ui, notes: &mut [String; 2]| {
                    let columns = [
                        TableColumn::new("name", "Name", |row: &usize| row.to_string().into())
                            .width(ColumnWidth::Points(80.0)),
                        TableColumn::new("note", "Notes", |_: &usize| CellValue::Empty)
                            .custom(true)
                            .align(align),
                    ];
                    let _ = Table::new("Orders", &[0_usize, 1], &columns, ToString::to_string)
                        .show_with(ui, &mut TableState::default(), |ui, row, slot| {
                            if let TableSlot::Cell(_) = slot
                                && let Some(note) = notes.get_mut(*row)
                            {
                                ui.add(rusty_components::Input::new(note).label("Note"));
                            }
                        });
                },
                ["a", "b"].map(str::to_owned),
            );
        harness.run();
        for row in 0..2 {
            let at = harness
                .query_all_by_role_and_label(Role::TextInput, "Note")
                .map(|node| node.rect().center())
                .nth(row)
                .expect("a field in the row");
            harness.event(primary(at, true));
            harness.run();
            harness.event(primary(at, false));
            harness.run();
            harness.press(Key::End).run();
            harness.event(Event::Text("X".to_owned()));
            harness.run();
        }
        assert_eq!(*harness.state(), ["aX", "bX"], "{align:?}");
    }
}

// RC-TABLE-3.3: the same for the row's own controls and for two open rows' details.
#[test]
fn row_controls_and_details_of_one_name_work_in_every_row() {
    let mut harness = Harness::builder()
        .with_size(vec2(600.0, 500.0))
        .build_ui_state(
            move |ui, (state, notes): &mut (TableState, [String; 4])| {
                let columns = [TableColumn::new("name", "Name", |row: &usize| {
                    row.to_string().into()
                })];
                let _ = Table::new("Orders", &[0_usize, 1], &columns, ToString::to_string)
                    .row_controls(200.0)
                    .row_details(|_| true)
                    .show_with(ui, state, |ui, row, slot| {
                        let (label, at) = match slot {
                            TableSlot::Actions => ("Note", *row),
                            TableSlot::Detail => ("Detail", row + 2),
                            TableSlot::Cell(_) | TableSlot::Editor(_) => return,
                        };
                        if let Some(note) = notes.get_mut(at) {
                            ui.add(rusty_components::Input::new(note).label(label));
                        }
                    });
            },
            (
                TableState {
                    expanded: ["0", "1"].map(str::to_owned).into(),
                    ..TableState::default()
                },
                Default::default(),
            ),
        );
    harness.run();
    for label in ["Note", "Detail"] {
        for row in 0..2 {
            let at = harness
                .query_all_by_role_and_label(Role::TextInput, label)
                .map(|node| node.rect().center())
                .nth(row)
                .expect("a field in the row");
            harness.event(primary(at, true));
            harness.run();
            harness.event(primary(at, false));
            harness.run();
            harness.event(Event::Text(format!("{row}")));
            harness.run();
        }
    }
    assert_eq!(harness.state().1, ["0", "1", "0", "1"]);
}

// RC-TABLE-1.2: content that fills a centred cell has the whole cell from its second frame on, also
// after a row whose content was narrow.
#[test]
fn a_bar_that_fills_a_centred_cell_does_not_grow_into_place() {
    let mut harness = Harness::builder()
        .with_size(vec2(500.0, 200.0))
        .build_ui_state(
            |ui, widths: &mut Vec<f32>| {
                let columns = [
                    TableColumn::new("done", "Done", |_: &usize| CellValue::Empty)
                        .custom(true)
                        .align(ColumnAlign::Center),
                ];
                let rows = [0_usize, 1];
                let _ = Table::new("Work", &rows, &columns, ToString::to_string).show_with(
                    ui,
                    &mut TableState::default(),
                    |ui, row, slot| {
                        if !matches!(slot, TableSlot::Cell(_)) {
                            return;
                        }
                        if *row == 0 {
                            let _ = ui.label("x");
                        } else {
                            let bar = ui.add(rusty_components::ProgressBar::new(0.5));
                            widths.push(bar.rect.width());
                        }
                    },
                );
            },
            Vec::new(),
        );
    harness.run_steps(2);
    let early = harness.state().last().copied().expect("a bar");
    harness.run_steps(12);
    let late = harness.state().last().copied().expect("a bar");
    assert!((early - late).abs() < 0.5, "{early}, then {late}");
    assert!(late > 400.0, "{late}");
}

// RC-TABLE-4.1: columns that share the width end at the frame, and a table that fits does not
// scroll sideways.
#[test]
fn sharing_columns_reach_the_frame_and_do_not_scroll() {
    for width in [700.0_f32, 701.0, 703.0, 705.5, 708.0] {
        let mut harness = Harness::builder()
            .with_size(vec2(width, 200.0))
            .build_ui(|ui| {
                egui::Frame::NONE.show(ui, |ui| {
                    let columns = ["A", "B", "C", "D", "E", "F", "G"].map(|name| {
                        TableColumn::new(name, name, |row: &usize| row.to_string().into())
                    });
                    let _ = Table::new("Sums", &[1_usize, 2], &columns, ToString::to_string)
                        .show(ui, &mut TableState::default());
                });
            });
        harness.run();
        let edge = |harness: &Harness<'_>, name| {
            harness
                .get_by_role_and_label(Role::ColumnHeader, name)
                .rect()
        };
        // The harness keeps 8 points free, the frame draws in the first and last one.
        let gap = width - 8.0 - edge(&harness, "G").right();
        assert!((0.0..=2.0).contains(&gap), "{gap} left at {width}");
        let before = edge(&harness, "A").left();
        harness.event(Event::PointerMoved(edge(&harness, "C").center()));
        harness.event(super::support::wheel_event(vec2(-40.0, 0.0)));
        harness.run();
        assert_eq!(edge(&harness, "A").left(), before, "at {width}");
    }
}

// RC-TABLE-10.3: a sort the owner applies returns to the first page as well.
#[test]
fn a_sort_of_the_owners_returns_to_the_first_page() {
    let rows: Vec<usize> = (0..6).collect();
    let state = TableState {
        page: 3,
        ..TableState::default()
    };
    let mut harness = Harness::builder()
        .with_size(vec2(600.0, 400.0))
        .build_ui_state(
            move |ui, (state, turned): &mut (TableState, usize)| {
                let columns =
                    [
                        TableColumn::new("n", "Number", |row: &usize| row.to_string().into())
                            .sortable(true),
                    ];
                let response = Table::new("Orders", &rows, &columns, ToString::to_string)
                    .sorted_by_owner(true)
                    .page_size(2)
                    .show(ui, state);
                *turned += usize::from(response.page_changed);
            },
            (state, 0),
        );
    harness.run();
    harness.click(Role::ColumnHeader, "Number").run();
    assert_eq!(harness.state().0.page, 1);
    assert_eq!(harness.state().1, 1, "the owner is told");
}

// RC-TABLE-3.4: assistive technology can focus any row, header or resizer, not only the tab
// stop: it becomes the tab stop, and the arrow keys go on from it.
#[test]
fn assistive_technology_focuses_any_row() {
    let mut harness = table(desk());
    harness.run();
    harness.focus(Role::Row, "Apple").run();
    assert!(harness.has_focus(Role::Row, "Apple"));
    harness.focus(Role::Row, "Banana").run();
    assert!(harness.has_focus(Role::Row, "Banana"));
    harness.press(Key::ArrowDown).run();
    assert!(harness.has_focus(Role::Row, "Cherry"));
    for (role, name) in [
        (Role::ColumnHeader, "Color"),
        (Role::Slider, "Resize Name"),
        (Role::Cell, "Yellow"),
        (Role::Row, "Apple"),
    ] {
        let node = harness.get_by_role_and_label(role, name);
        let offered = node
            .accesskit_node()
            .data()
            .supports_action(egui::accesskit::Action::Focus);
        assert!(offered, "{name} offers the focus");
        node.focus();
        harness.run();
        assert!(harness.has_focus(role, name), "{name}");
    }
}

// RC-TABLE-17.3: an edit made while an earlier one still waits for the owner reaches the undo
// history too.
#[test]
fn undo_reverts_every_edit_the_owner_still_holds() {
    let mut harness = editing_table(fruit());
    harness.run();
    harness.state_mut().saves_first = true;
    rename(&mut harness, "Apple", "Pear");
    rename(&mut harness, "Banana", "Plantain");
    command(&mut harness, Modifiers::COMMAND, Key::Z);
    command(&mut harness, Modifiers::COMMAND, Key::Z);
    assert_eq!(
        reported_names(&harness),
        ["Pear", "Plantain", "Banana", "Apple"]
    );
}

// RC-TABLE-4.2, RC-TABLE-4.3: leaving the resizer during a keyboard resize keeps the width, by
// Tab as by a press elsewhere, and reports it once.
#[test]
fn leaving_the_resizer_keeps_the_width() {
    for by_press in [false, true] {
        let mut harness = table(desk());
        harness.run();
        harness.press(Key::Tab).run();
        for key in [Key::ArrowUp, Key::ArrowRight, Key::Enter, Key::ArrowRight] {
            harness.press(key).run();
            harness.run();
        }
        assert!(focused(&harness, Role::Slider, "Resize Name"));
        if by_press {
            harness.click(Role::RowHeader, "Banana").run();
        } else {
            harness.press(Key::Tab).run();
        }
        harness.run();
        assert_eq!(
            harness.state().state.widths.get("name"),
            Some(&170.0),
            "{by_press}"
        );
        assert_eq!(harness.state().widths_changed, 1, "{by_press}");
    }
}

// RC-TABLE-17.3: `clear` forgets the edits, so that nothing is left to undo.
#[test]
fn a_cleared_history_undoes_nothing() {
    let mut harness = editing_table(fruit());
    harness.run();
    rename(&mut harness, "Apple", "Pear");
    assert!(harness.state().history.can_undo());
    harness.state_mut().history.clear();
    assert!(!harness.state().history.can_undo());
    command(&mut harness, Modifiers::COMMAND, Key::Z);
    assert_eq!(reported_names(&harness), ["Pear"]);
    assert_eq!(harness.state().rows[0].name, "Pear");
}

// RC-TABLE-1.6: a column's own `wrap` takes the place of the table's.
#[test]
fn a_column_wraps_on_its_own() {
    let height = |own: Option<rusty_components::CellWrap>| {
        let mut rows = fruit();
        rows.truncate(1);
        rows[0].name = "An apple with a name far longer than its column".to_owned();
        let mut harness = Harness::new_ui_state(
            move |ui, state: &mut TableState| {
                let mut name =
                    TableColumn::new("name", "Name", |row: &Fruit| row.name.as_str().into())
                        .width(ColumnWidth::Points(120.0));
                if let Some(own) = own {
                    name = name.wrap(own);
                }
                let _ = Table::new("Fruit", &rows, &[name], |row| row.id.clone()).show(ui, state);
            },
            TableState::default(),
        );
        harness.run();
        let rows = harness.query_all_by_role(Role::Row);
        rows.map(|row| row.rect().height()).fold(0.0, f32::max)
    };
    let one_line = height(None);
    let wrapped = height(Some(rusty_components::CellWrap::Wrap));
    assert!(wrapped > one_line + 8.0, "{one_line} {wrapped}");
}

// RC-TABLE-2.8: a set filter of more than ten values folds them, the ticked ones first, and
// searches them all; it opens folded and without the last search.
#[test]
fn a_set_filter_of_many_values_folds_and_searches_them() {
    let rows: Vec<u32> = (0..3000).collect();
    let mut harness = Harness::builder()
        .with_size(vec2(600.0, 700.0))
        .build_ui_state(
            move |ui, state: &mut TableState| {
                let name = |row: &u32| format!("Shelf {row:04}").into();
                let columns =
                    [TableColumn::new("shelf", "Shelf", name)
                        .filter(ColumnFilter::Set(Vec::new()))];
                let _ = Table::new("Shelves", &rows, &columns, ToString::to_string)
                    .max_height(300.0)
                    .revision(1)
                    .show(ui, state);
            },
            TableState::default(),
        );
    harness.run();
    harness.click(Role::Button, "Filter Shelf").run_steps(20);
    let options = |harness: &Harness<'_, TableState>| names_of(harness, Role::CheckBox);
    let first: Vec<String> = (0..10).map(|n| format!("Shelf {n:04}")).collect();
    assert_eq!(options(&harness), first);
    assert!(harness.shows(Role::Button, "Show 100 more"));
    let search = Role::SearchInput;
    harness.focus(search, "Filter Shelf").run();
    harness.type_in(search, "Filter Shelf", "2987").run();
    assert_eq!(options(&harness), ["Shelf 2987"]);
    harness.click(Role::CheckBox, "Shelf 2987").run();
    assert_eq!(
        harness.state().filters.get("shelf"),
        Some(&ColumnFilterValue::Set(vec!["Shelf 2987".to_owned()]))
    );
    harness.press(Key::Escape).run_steps(20);
    assert!(harness.query_by_role(Role::Dialog).is_none());
    harness.click(Role::Button, "Filter Shelf").run_steps(20);
    let mut ticked_first = vec!["Shelf 2987".to_owned()];
    ticked_first.extend(first.into_iter().take(9));
    assert_eq!(options(&harness), ticked_first);
    let field = harness.rect_of(search, "Filter Shelf");
    assert!(
        field.width() <= 216.5,
        "as wide as the other filters: {field:?}"
    );
}

// RC-TABLE-1.5: a marked cell and a marked row take the tone's fill at the reference sheet's tint
// (`color-mix(in srgb, var(--ref-warning-fill) var(--ref-tint), transparent)`), in every look, and
// a selected row's fill shows through the cell's.
#[test]
fn row_marks_tint_with_the_tones_fill_in_every_look() {
    use rusty_components::{Flavor, RowMark, Tone};
    for (flavor, mode) in [
        (Flavor::Reference, egui::Theme::Light),
        (Flavor::Reference, egui::Theme::Dark),
        (Flavor::Shadcn, egui::Theme::Light),
        (Flavor::Shadcn, egui::Theme::Dark),
    ] {
        let mut harness = built_table(fruit(), |table| {
            table.row_mark(|row| match row.id.as_str() {
                "apple" => RowMark {
                    tint: Some(Tone::Warning),
                    ..RowMark::default()
                },
                "date" => RowMark {
                    last_cell: Some(Tone::Warning),
                    ..RowMark::default()
                },
                _ => RowMark::default(),
            })
        });
        rusty_components::theme::install(&harness.ctx, flavor);
        harness.ctx.set_theme(mode);
        harness.run();
        let theme = rusty_components::Theme::of_ctx(&harness.ctx);
        let tokens = theme.tokens;
        let gold = tokens.warning_fill.color();
        let fills = |name: &str| -> Vec<egui::Color32> {
            let row = harness.rect_of(Role::Row, name).expand(0.5);
            harness
                .output()
                .shapes
                .iter()
                .filter_map(|clipped| {
                    if let egui::Shape::Rect(rect) = &clipped.shape
                        && rect.fill != egui::Color32::TRANSPARENT
                        && row.contains_rect(rect.rect)
                    {
                        Some(rect.fill)
                    } else {
                        None
                    }
                })
                .collect()
        };
        assert_eq!(
            fills("Date"),
            [gold.gamma_multiply(tokens.tint)],
            "{flavor:?} {mode:?}: the flagged cell"
        );
        assert_eq!(
            fills("Apple"),
            [gold.gamma_multiply(tokens.tint_subtle)],
            "{flavor:?} {mode:?}: the marked row"
        );
    }
}
