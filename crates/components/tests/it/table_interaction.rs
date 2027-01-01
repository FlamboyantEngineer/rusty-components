//! How a reader selects, drags, resizes and pages the table by pointer, finger and keyboard. The
//! harness state owns the rows and the table's state; each test configures the table it shows.

use egui::{Event, Key, Modifiers, Pos2, Role, accesskit::Toggled, pos2, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    CellValue, ColumnFilter, ColumnWidth, DragTrigger, GroupBy, SelectionBehavior, SelectionMode,
    Table, TableColumn, TableMove, TableResponse, TableState, apply_table_move,
};

use super::fingers::{swipe, tap};
use super::support::{
    Drive as _, assert_edge_scrolls_the_page, calendar_button, focused_label, primary, right_click,
    window_of,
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
        // Short steps keep two clicks within egui's double click delay.
        .with_step_dt(0.1)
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
    harness.press_with(modifiers, key).run();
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
    harness.click_label("Collapse Color: Green").run();
    press_row(&mut harness, "a", Modifiers::SHIFT);
    assert_eq!(selected(&harness), ["a", "d"], "across a collapsed group");
}

fn many() -> Vec<Item> {
    const IDS: [&str; 26] = [
        "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q", "r",
        "s", "t", "u", "v", "w", "x", "y", "z",
    ];
    IDS.iter().map(|id| item(id, "Red")).collect()
}

fn row_y(harness: &Harness<'_, Sheet>, row: &str) -> f32 {
    let node = harness.get_by_role_and_label(Role::RowHeader, row);
    node.rect().center().y
}

/// The rows' ids once the owner applied `moved`.
fn moved_order(harness: &Harness<'_, Sheet>, moved: &TableMove) -> Vec<&'static str> {
    let rows = &harness.state().rows;
    apply_table_move(rows, |row| row.id.to_owned(), moved)
        .iter()
        .map(|row| row.id)
        .collect()
}

fn moves(harness: &Harness<'_, Sheet>) -> Vec<TableMove> {
    let seen = &harness.state().seen;
    seen.iter()
        .filter_map(|response| response.row_move.clone())
        .collect()
}

#[test]
fn a_finger_scrolls_rows_that_drag_and_a_long_press_moves_them() {
    // RC-TABLE-5.1
    let mut harness = show(sheet(many(), |table| {
        table.max_height(300.0).reorder(Some(DragTrigger::Row))
    }));
    tap(&mut harness, pos2(590.0, 690.0));
    let from = harness.rect_of(Role::RowHeader, "f").center();
    let before = row_y(&harness, "e");
    swipe(&mut harness, from, vec2(0.0, -90.0), 0);
    assert_eq!(moves(&harness), [], "a swipe moves no row");
    assert!(
        before - row_y(&harness, "e") > 60.0,
        "the rows follow the finger"
    );
    harness.run();
    // Held for a moment, the finger picks the row up instead.
    let from = harness.rect_of(Role::RowHeader, "f").center();
    let before = row_y(&harness, "f");
    swipe(&mut harness, from, vec2(0.0, 90.0), 60);
    let moved = moves(&harness);
    assert_eq!(moved.len(), 1, "one move");
    assert_eq!(
        moved_order(&harness, &moved[0])[4..9],
        ["e", "g", "h", "f", "i"]
    );
    assert!(
        (before - row_y(&harness, "f")).abs() < 1.0,
        "the rows stay under a dragged row"
    );
}

#[test]
fn a_mouse_still_drags_a_row_after_a_finger_scrolled() {
    // RC-TABLE-5.1
    let mut harness = show(sheet(many(), |table| {
        table.max_height(300.0).reorder(Some(DragTrigger::Row))
    }));
    let at = harness.rect_of(Role::RowHeader, "b").center();
    swipe(&mut harness, at, vec2(0.0, 0.0), 0);
    mouse_drag(&mut harness, at, at + vec2(0.0, 80.0));
    assert_eq!(moves(&harness).len(), 1);
}

/// Moves the mouse to `from`, presses, moves to `to` in steps and lets go.
fn mouse_drag(harness: &mut Harness<'_, Sheet>, from: Pos2, to: Pos2) {
    mouse_carry(harness, from, to);
    release(harness, to);
}

/// [`mouse_drag`] with the button still down.
fn mouse_carry(harness: &mut Harness<'_, Sheet>, from: Pos2, to: Pos2) {
    harness.event(Event::PointerMoved(from));
    harness.step();
    harness.event(primary(from, true));
    for step in 1..=8_u8 {
        let at = from + (to - from) * (f32::from(step) / 8.0);
        harness.event(Event::PointerMoved(at));
        harness.step();
    }
}

fn release(harness: &mut Harness<'_, Sheet>, at: Pos2) {
    harness.event(primary(at, false));
    for _ in 0..4 {
        harness.step();
    }
}

fn header_width(harness: &Harness<'_, Sheet>, header: &str) -> f32 {
    let node = harness.get_by_role_and_label(Role::ColumnHeader, header);
    node.rect().width()
}

fn resizable_columns() -> Vec<TableColumn<'static, Item>> {
    vec![
        TableColumn::new("name", "Name", |row: &Item| row.id.into())
            .width(ColumnWidth::Points(160.0))
            .resizable(true),
        TableColumn::new("color", "Color", |row: &Item| row.color.into()),
    ]
}

/// A table whose Name column resizes, with the button down on its resizer.
fn resizing() -> (Harness<'static, Sheet>, Pos2) {
    let mut harness = show(Sheet {
        columns: resizable_columns,
        ..sheet(colors(), |table| table)
    });
    let edge = harness.rect_of(Role::Slider, "Resize Name").center();
    mouse_carry(&mut harness, edge, edge);
    (harness, edge)
}

fn move_to(harness: &mut Harness<'_, Sheet>, at: Pos2) {
    harness.event(Event::PointerMoved(at));
    harness.step();
    harness.step();
}

#[test]
fn a_column_dragged_past_its_own_edge_stays_at_its_narrowest() {
    // RC-TABLE-4.2, RC-TABLE-4.3
    let (mut harness, edge) = resizing();
    for (by, width) in [
        (-60.0, 100.0),
        (-159.0, 1.0),
        (-160.0, 1.0),
        (-400.0, 1.0),
        (-150.0, 10.0),
        (-400.0, 1.0),
    ] {
        move_to(&mut harness, edge + vec2(by, 0.0));
        let shown = header_width(&harness, "Name");
        assert!((shown - width).abs() <= 1.0, "{shown} at {by}");
    }
    release(&mut harness, edge + vec2(-400.0, 0.0));
    assert_eq!(harness.state().state.widths.get("name"), Some(&1.0));
    assert!(header_width(&harness, "Name") <= 1.0);
}

#[test]
fn a_column_edge_stays_under_a_pointer_that_ran_past_its_end() {
    // RC-TABLE-4.2
    let (mut harness, edge) = resizing();
    move_to(&mut harness, edge + vec2(-1000.0, 0.0));
    move_to(&mut harness, edge + vec2(-60.0, 0.0));
    release(&mut harness, edge + vec2(-60.0, 0.0));
    assert_eq!(harness.state().state.widths.get("name"), Some(&100.0));
    // A slow drag counts the way travelled before it became a drag.
    let edge = edge + vec2(-60.0, 0.0);
    mouse_carry(&mut harness, edge, edge);
    for step in 1..=60_u8 {
        harness.event(Event::PointerMoved(edge + vec2(f32::from(step), 0.0)));
        harness.step();
    }
    release(&mut harness, edge + vec2(60.0, 0.0));
    assert_eq!(harness.state().state.widths.get("name"), Some(&160.0));
}

#[test]
fn a_page_comes_back_with_its_rows() {
    // RC-TABLE-10.1
    let mut harness = show(Sheet {
        state: TableState {
            page: 4,
            ..TableState::default()
        },
        ..sheet(many(), |table| table.page_size(5))
    });
    row_y(&harness, "p");
    let rows = std::mem::take(&mut harness.state_mut().rows);
    harness.state_mut().loading = true;
    harness.run();
    assert_eq!(harness.state().state.page, 4, "while the rows load");
    harness.state_mut().rows = rows;
    harness.state_mut().loading = false;
    harness.run();
    row_y(&harness, "p");
    // Fewer rows show their last page, and moving goes from there.
    harness.state_mut().rows.truncate(8);
    harness.run();
    row_y(&harness, "h");
    let seen = &harness.state().seen;
    assert!(seen.iter().all(|response| !response.page_changed));
    harness.click_label("Previous page").run();
    row_y(&harness, "a");
    assert_eq!(harness.state().state.page, 1);
    let seen = &harness.state().seen;
    let reported = seen.iter().filter(|response| response.page_changed).count();
    assert_eq!(reported, 1);
}

fn nested() -> Vec<Item> {
    let mut rows = colors();
    rows[0].parts = vec![item("a1", "Red"), item("a2", "Red")];
    rows
}

#[test]
fn select_all_reaches_the_rows_under_closed_rows() {
    // RC-TABLE-3.1
    let mut harness = show(sheet(nested(), |table| {
        table
            .child_rows(|row| &row.parts)
            .selection_mode(SelectionMode::Multiple)
            .disabled_keys(&["a2"])
    }));
    let all = |harness: &Harness<'_, Sheet>| {
        let node = harness.get_by_role_and_label(Role::CheckBox, "Select All");
        node.accesskit_node().toggled()
    };
    for row in ["a", "b", "c", "d", "e"] {
        press_row(&mut harness, row, Modifiers::NONE);
    }
    assert_eq!(all(&harness), Some(Toggled::Mixed), "a1 is left out");
    let select_all = |harness: &mut Harness<'_, Sheet>| {
        harness.click(Role::CheckBox, "Select All").run();
    };
    select_all(&mut harness);
    assert_eq!(selected(&harness), ["a", "a1", "b", "c", "d", "e"]);
    assert_eq!(all(&harness), Some(Toggled::True));
    select_all(&mut harness);
    assert_eq!(selected(&harness), Vec::<&str>::new());
}

#[test]
fn a_notice_takes_focus_and_the_rows_take_it_back() {
    // RC-TABLE-3.4, RC-TABLE-6.1
    let mut harness = show(sheet(colors(), |table| table));
    press_row(&mut harness, "c", Modifiers::NONE);
    assert!(focused_row(&harness, "c"));
    let rows = std::mem::take(&mut harness.state_mut().rows);
    harness.state_mut().loading = true;
    harness.run();
    assert!(focused_row(&harness, "Loading"), "the notice holds focus");
    harness.state_mut().rows = rows;
    harness.state_mut().loading = false;
    harness.run();
    assert!(focused_row(&harness, "c"), "the row takes it back");
    // A notice the reader moves to takes focus too.
    harness.state_mut().loading = true;
    harness.run();
    key(&mut harness, Modifiers::NONE, Key::ArrowUp);
    assert!(!focused_row(&harness, "Loading"));
    key(&mut harness, Modifiers::NONE, Key::ArrowDown);
    assert!(focused_row(&harness, "Loading"));
    key(&mut harness, Modifiers::NONE, Key::ArrowUp);
    harness.click(Role::Row, "Loading").run();
    assert!(focused_row(&harness, "Loading"));
    harness.state_mut().loading = false;
    harness.run();
    assert!(focused_row(&harness, "a"), "the first row");
}

#[test]
fn a_table_that_loads_after_its_first_frame_starts_on_its_first_row() {
    // RC-TABLE-3.4
    let mut harness = show(Sheet {
        loading: true,
        ..sheet(Vec::new(), |table| table)
    });
    harness.state_mut().loading = false;
    harness.run();
    harness.state_mut().rows = colors();
    harness.run();
    key(&mut harness, Modifiers::NONE, Key::Tab);
    assert!(focused_row(&harness, "a"));
}

#[test]
fn a_refresh_leaves_focus_outside_the_table_alone() {
    // RC-TABLE-6.1
    let mut harness = show(sheet(colors(), |table| table));
    harness.state_mut().loading = true;
    harness.run();
    harness.state_mut().loading = false;
    harness.run();
    assert!(!focused_row(&harness, "a"));
}

#[test]
fn negative_zero_reads_and_groups_as_zero() {
    // RC-TABLE-1.1, RC-TABLE-13.1
    let columns = || {
        vec![
            TableColumn::new("name", "Name", |row: &Item| row.id.into()),
            TableColumn::new("change", "Change", |row: &Item| {
                CellValue::Number(if row.id == "a" { -0.0 } else { 0.0 })
            })
            .editable(true),
            TableColumn::new("share", "Share", |_: &Item| 0.1_f32.into()),
        ]
    };
    let mut harness = show(Sheet {
        columns,
        ..sheet(vec![item("a", "Red"), item("b", "Red")], |table| {
            table.group_by(vec![GroupBy::column("change")])
        })
    });
    let cells = |harness: &Harness<'_, Sheet>, text: &str| {
        harness
            .query_all_by_role_and_label(Role::Cell, text)
            .count()
    };
    assert_eq!((cells(&harness, "0"), cells(&harness, "-0")), (2, 0));
    assert_eq!(cells(&harness, "0.1"), 2);
    harness.get_by_role_and_label(Role::Row, "Change: 0 2 items");
    press_row(&mut harness, "a", Modifiers::NONE);
    key(&mut harness, Modifiers::NONE, Key::ArrowRight);
    key(&mut harness, Modifiers::NONE, Key::ArrowRight);
    key(&mut harness, Modifiers::NONE, Key::F2);
    let editor = harness.get_by_role_and_label(Role::TextInput, "Change");
    assert_eq!(editor.value().as_deref(), Some("0"));
}

#[test]
fn a_date_filters_calendar_opens_on_today() {
    // RC-TABLE-2.8
    let columns = || {
        vec![
            TableColumn::new("name", "Name", |row: &Item| row.id.into()).filter(ColumnFilter::Date),
        ]
    };
    let mut harness = show(Sheet {
        columns,
        // Noon, June 15, 2026.
        ..sheet(colors(), |table| table.now(1_781_524_800.0))
    });
    harness.click(Role::Button, "Filter Name").run();
    calendar_button(&harness).click();
    harness.run();
    assert!(harness.query_all_by_label("June 2026").next().is_some());
}

fn focused_role(harness: &Harness<'_, Sheet>, role: Role, label: &str) -> bool {
    harness
        .query_by_role_and_label(role, label)
        .is_some_and(|node| node.is_focused())
}

fn by_handle(table: Table<'_, Item>) -> Table<'_, Item> {
    table
        .reorder(Some(DragTrigger::Handle))
        .selection_mode(SelectionMode::Multiple)
        .selection_behavior(SelectionBehavior::Replace)
}

/// From the focused row, walks to its handle.
fn to_handle(harness: &mut Harness<'_, Sheet>, row: &str) {
    let label = format!("Drag {row}");
    for _ in 0..4 {
        if focused_role(harness, Role::Button, &label) {
            return;
        }
        key(harness, Modifiers::NONE, Key::ArrowRight);
    }
    assert!(focused_role(harness, Role::Button, &label), "on {label}");
}

#[test]
fn a_keyboard_drag_ends_when_focus_leaves_its_handle() {
    // RC-TABLE-5.1
    let mut harness = show(sheet(colors(), by_handle));
    press_row(&mut harness, "a", Modifiers::NONE);
    to_handle(&mut harness, "a");
    key(&mut harness, Modifiers::NONE, Key::Enter);
    // The reader leaves the drag for another row, and drags that one.
    press_row(&mut harness, "c", Modifiers::NONE);
    to_handle(&mut harness, "c");
    key(&mut harness, Modifiers::NONE, Key::Enter);
    assert_eq!(moves(&harness), [], "Enter starts c's drag");
    key(&mut harness, Modifiers::NONE, Key::Enter);
    let moved = moves(&harness);
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0].keys, ["c"]);
}

fn toggles(table: Table<'_, Item>) -> Table<'_, Item> {
    table.selection_mode(SelectionMode::Multiple)
}

fn replaces(table: Table<'_, Item>) -> Table<'_, Item> {
    toggles(table).selection_behavior(SelectionBehavior::Replace)
}

#[test]
fn shift_and_an_arrow_extend_the_selection() {
    // RC-TABLE-3.1
    let configures: [Configure; 2] = [toggles, replaces];
    for configure in configures {
        let mut harness = show(sheet(colors(), configure));
        press_row(&mut harness, "b", Modifiers::NONE);
        key(&mut harness, Modifiers::SHIFT, Key::ArrowDown);
        key(&mut harness, Modifiers::SHIFT, Key::ArrowDown);
        assert_eq!(selected(&harness), ["b", "c", "d"]);
        assert!(focused_row(&harness, "d"), "focus goes along");
        key(&mut harness, Modifiers::SHIFT, Key::ArrowUp);
        assert_eq!(selected(&harness), ["b", "c"], "and back");
        key(
            &mut harness,
            Modifiers::COMMAND | Modifiers::SHIFT,
            Key::End,
        );
        assert_eq!(selected(&harness), ["b", "c", "d", "e"]);
        key(
            &mut harness,
            Modifiers::COMMAND | Modifiers::SHIFT,
            Key::Home,
        );
        assert_eq!(selected(&harness), ["a", "b"], "round the first row");
    }
}

#[test]
fn a_shift_press_selects_the_rows_between_and_keeps_the_others() {
    // RC-TABLE-3.1
    let mut harness = show(sheet(colors(), toggles));
    press_row(&mut harness, "a", Modifiers::NONE);
    press_row(&mut harness, "d", Modifiers::SHIFT);
    assert_eq!(selected(&harness), ["a", "b", "c", "d"], "toggling");
    let mut harness = show(sheet(colors(), replaces));
    press_row(&mut harness, "a", Modifiers::NONE);
    press_row(&mut harness, "c", Modifiers::COMMAND);
    press_row(&mut harness, "e", Modifiers::SHIFT);
    assert_eq!(selected(&harness), ["a", "c", "d", "e"], "a stays");
    press_row(&mut harness, "d", Modifiers::SHIFT);
    assert_eq!(selected(&harness), ["a", "c", "d"], "the range shrinks");
}

#[test]
fn the_selection_follows_the_arrows_when_a_press_replaces_it() {
    // RC-TABLE-3.1
    let mut harness = show(sheet(colors(), |table| {
        replaces(table).disabled_keys(&["d"])
    }));
    press_row(&mut harness, "a", Modifiers::NONE);
    key(&mut harness, Modifiers::NONE, Key::ArrowDown);
    assert_eq!(selected(&harness), ["b"]);
    key(&mut harness, Modifiers::COMMAND, Key::ArrowDown);
    assert_eq!(selected(&harness), ["b"], "Ctrl moves focus alone");
    assert!(focused_row(&harness, "c"));
    key(&mut harness, Modifiers::NONE, Key::End);
    assert_eq!(selected(&harness), ["e"]);
    key(&mut harness, Modifiers::NONE, Key::ArrowUp);
    assert_eq!(
        selected(&harness),
        [""; 0],
        "a disabled row takes focus alone"
    );
    // In toggle mode the arrows move focus only.
    let mut harness = show(sheet(colors(), toggles));
    press_row(&mut harness, "a", Modifiers::NONE);
    key(&mut harness, Modifiers::NONE, Key::ArrowDown);
    assert_eq!(selected(&harness), ["a"]);
}

#[test]
fn escape_clears_the_selection_and_keeps_focus() {
    // RC-TABLE-3.1
    let mut harness = show(sheet(colors(), toggles));
    press_row(&mut harness, "a", Modifiers::NONE);
    press_row(&mut harness, "b", Modifiers::NONE);
    key(&mut harness, Modifiers::NONE, Key::Escape);
    assert_eq!(selected(&harness), [""; 0]);
    assert!(focused_row(&harness, "b"));
    let mut harness = show(sheet(colors(), |table| {
        toggles(table).disallow_empty_selection(true)
    }));
    press_row(&mut harness, "a", Modifiers::NONE);
    key(&mut harness, Modifiers::NONE, Key::Escape);
    assert_eq!(selected(&harness), ["a"], "one row stays selected");
}

#[test]
fn typed_letters_find_a_row() {
    // RC-TABLE-3.4
    let rows = vec![
        item("Apple", "Red"),
        item("Banana", "Blue"),
        item("Blackberry", "Red"),
    ];
    let mut harness = show(sheet(rows, toggles));
    press_row(&mut harness, "Apple", Modifiers::NONE);
    harness.event(Event::Text("b".to_owned()));
    harness.step();
    harness.event(Event::Text("l".to_owned()));
    harness.run();
    assert!(focused_row(&harness, "Blackberry"));
    assert_eq!(selected(&harness), ["Apple"], "a search selects nothing");
}

#[test]
fn rows_selected_apart_drop_together_beside_one_of_them() {
    // RC-TABLE-5.1
    // a and c go to every gap; only a move that changes nothing is refused.
    for (gap, order) in [
        (("b", -8.0), ["a", "c", "b", "d", "e"]),
        (("b", 8.0), ["b", "a", "c", "d", "e"]),
        (("c", 8.0), ["b", "a", "c", "d", "e"]),
        (("e", 8.0), ["b", "d", "e", "a", "c"]),
    ] {
        let mut harness = show(sheet(colors(), |table| {
            replaces(table).reorder(Some(DragTrigger::Row))
        }));
        press_row(&mut harness, "a", Modifiers::NONE);
        press_row(&mut harness, "c", Modifiers::COMMAND);
        let at = |row: &str| {
            let node = harness.get_by_role_and_label(Role::RowHeader, row);
            node.rect().center()
        };
        let (from, to) = (at("a"), at(gap.0) + vec2(0.0, gap.1));
        mouse_drag(&mut harness, from, to);
        let moved = moves(&harness);
        assert_eq!(moved.len(), 1, "{gap:?}");
        assert_eq!(moved_order(&harness, &moved[0]), order, "{gap:?}");
    }
    // Neighbours stay where they are.
    let mut harness = show(sheet(colors(), |table| {
        replaces(table).reorder(Some(DragTrigger::Row))
    }));
    press_row(&mut harness, "a", Modifiers::NONE);
    press_row(&mut harness, "b", Modifiers::COMMAND);
    let from = harness.rect_of(Role::RowHeader, "a").center();
    let to = pos2(from.x, row_y(&harness, "b") + 8.0);
    mouse_drag(&mut harness, from, to);
    assert_eq!(moves(&harness), []);
}

#[test]
fn a_row_held_at_the_edge_scrolls_the_table() {
    // RC-TABLE-5.1, RC-DRAG-HANDLE-1.5
    let mut harness = show(sheet(many(), |table| {
        table.max_height(300.0).reorder(Some(DragTrigger::Row))
    }));
    let from = harness.rect_of(Role::RowHeader, "b").center();
    let edge = pos2(from.x, 295.0);
    mouse_carry(&mut harness, from, edge);
    for _ in 0..120 {
        harness.step();
    }
    assert!(
        harness.shows(Role::RowHeader, "z"),
        "the last row came into view"
    );
    release(&mut harness, edge);
    let moved = moves(&harness);
    assert_eq!(moved.len(), 1);
    let order = moved_order(&harness, &moved[0]);
    let place = order.iter().position(|row| *row == "b");
    assert!(place > Some(20), "dropped far down: {place:?}");
}

fn editable_columns() -> Vec<TableColumn<'static, Item>> {
    vec![
        TableColumn::new("name", "Name", |row: &Item| row.id.into()),
        TableColumn::new("color", "Color", |row: &Item| row.color.into()).editable(true),
    ]
}

#[test]
fn a_double_click_that_opens_an_editor_leaves_the_selection() {
    // RC-TABLE-11.1
    let mut harness = show(Sheet {
        columns: editable_columns,
        ..sheet(colors(), toggles)
    });
    press_row(&mut harness, "a", Modifiers::NONE);
    let at = harness.rect_of(Role::Cell, "Green").center();
    harness.event(Event::PointerMoved(at));
    harness.step();
    for pressed in [true, false, true, false] {
        harness.event(primary(at, pressed));
        harness.step();
    }
    harness.run();
    assert!(
        harness.query_by_role(Role::TextInput).is_some(),
        "the editor opened"
    );
    assert_eq!(selected(&harness), ["a"]);
}

/// Shows the columns `hidden` does not name.
fn hide(harness: &mut Harness<'_, Sheet>, hidden: &[&str]) {
    let hidden = hidden.iter().map(|id| (*id).to_owned()).collect();
    harness.state_mut().state.layout.hidden = hidden;
    for _ in 0..3 {
        harness.step();
    }
}

#[test]
fn a_column_that_went_comes_back_at_rest() {
    // RC-TABLE-2.8, RC-TABLE-4.2
    let columns = || {
        vec![
            TableColumn::new("name", "Name", |row: &Item| row.id.into())
                .width(ColumnWidth::Points(100.0))
                .resizable(true)
                .filter(ColumnFilter::Text),
            TableColumn::new("color", "Color", |row: &Item| row.color.into()),
        ]
    };
    let mut harness = show(Sheet {
        columns,
        ..sheet(colors(), |table| table)
    });
    harness.click(Role::Button, "Filter Name").run();
    assert!(harness.shows(Role::Dialog, "Filter Name"), "open");
    hide(&mut harness, &["name"]);
    hide(&mut harness, &[]);
    assert!(!harness.shows(Role::Dialog, "Filter Name"), "closed");
    // A resize under way when its column goes is abandoned.
    let edge = harness.rect_of(Role::Slider, "Resize Name").center();
    mouse_carry(&mut harness, edge, edge + vec2(60.0, 0.0));
    hide(&mut harness, &["name"]);
    release(&mut harness, edge + vec2(60.0, 0.0));
    hide(&mut harness, &[]);
    assert!((header_width(&harness, "Name") - 100.0).abs() <= 1.0);
}

#[test]
fn a_table_with_every_column_hidden_draws_no_rows() {
    // RC-TABLE-8.4
    let mut harness = show(sheet(colors(), |table| toggles(table).row_controls(44.0)));
    hide(&mut harness, &["name", "color"]);
    assert_eq!(harness.query_all_by_role(Role::CheckBox).count(), 0);
    assert_eq!(harness.query_all_by_role(Role::Row).count(), 0);
}

#[test]
fn a_space_in_a_search_leaves_the_selection() {
    // RC-TABLE-3.4: typing a name with a space in it selects nothing.
    let cities = vec![
        item("Apple", "Red"),
        item("New Delhi", "Blue"),
        item("New York", "Red"),
    ];
    let mut harness = show(sheet(cities, toggles));
    press_row(&mut harness, "Apple", Modifiers::NONE);
    for letter in "New York".chars() {
        if letter == ' ' {
            harness.key_down(Key::Space);
        }
        harness.event(Event::Text(letter.to_string()));
        harness.step();
        if letter == ' ' {
            harness.key_up(Key::Space);
            harness.step();
        }
    }
    assert!(focused_row(&harness, "New York"));
    assert_eq!(selected(&harness), ["Apple"]);
    // Once the search is over, a space toggles the row again.
    harness.run_steps(20);
    key(&mut harness, Modifiers::NONE, Key::Space);
    assert_eq!(selected(&harness), ["Apple", "New York"]);
}

#[test]
fn shift_from_a_row_with_no_anchor_grows_a_range() {
    // RC-TABLE-3.1: the first row reached starts the range, and the next ones extend it.
    let mut harness = show(sheet(colors(), toggles));
    press_row(&mut harness, "a", Modifiers::NONE);
    key(&mut harness, Modifiers::NONE, Key::Escape);
    assert_eq!(selected(&harness), Vec::<&str>::new());
    key(&mut harness, Modifiers::SHIFT, Key::ArrowDown);
    assert_eq!(selected(&harness), ["b"]);
    key(&mut harness, Modifiers::SHIFT, Key::ArrowDown);
    key(&mut harness, Modifiers::SHIFT, Key::ArrowDown);
    assert_eq!(selected(&harness), ["b", "c", "d"]);
    key(&mut harness, Modifiers::SHIFT, Key::ArrowUp);
    assert_eq!(selected(&harness), ["b", "c"]);
}

#[test]
fn a_disabled_table_closes_its_column_filter() {
    // RC-TABLE-2.8, RC-POPOVER-2.5, RC-OVERLAY-3.6
    let rows = colors();
    let columns = [
        TableColumn::new("name", "Name", |row: &Item| row.id.into()),
        TableColumn::new("color", "Color", |row: &Item| row.color.into())
            .filter(ColumnFilter::Text),
    ];
    let mut harness = window_of(
        vec2(600.0, 500.0),
        (true, true, TableState::default()),
        move |ui, (enabled, drawn, state): &mut (bool, bool, TableState)| {
            if *drawn {
                ui.add_enabled_ui(*enabled, |ui| {
                    let _ = Table::new("Items", &rows, &columns, |row| row.id.to_owned())
                        .show(ui, state);
                });
            }
        },
    );
    harness.run();
    let open = |harness: &mut Harness<'_, (bool, bool, TableState)>| {
        harness.click(Role::Button, "Filter Color").run_steps(20);
    };
    let shown = |harness: &Harness<'_, (bool, bool, TableState)>| {
        harness.shows(Role::Dialog, "Filter Color")
    };
    open(&mut harness);
    assert!(shown(&harness));
    harness.state_mut().0 = false;
    harness.run_steps(20);
    assert!(!shown(&harness), "the filter of a disabled table");
    harness.state_mut().0 = true;
    harness.run_steps(20);
    assert!(!shown(&harness), "it stays closed");
    // A second press on the button closes it again.
    open(&mut harness);
    assert!(shown(&harness));
    open(&mut harness);
    assert!(!shown(&harness), "pressed twice");
    // Left open with its page, it comes back closed.
    open(&mut harness);
    assert!(shown(&harness));
    harness.state_mut().1 = false;
    harness.run_steps(20);
    harness.state_mut().1 = true;
    harness.run_steps(20);
    assert!(!shown(&harness), "the page came back");
}

#[test]
fn a_row_held_at_the_edge_scrolls_the_page_around_the_table() {
    // RC-DRAG-HANDLE-1.5: the table has no height of its own.
    let rows: Vec<String> = (0..40).map(|n| format!("row {n}")).collect();
    let columns = [TableColumn::new("name", "Name", |row: &String| {
        row.as_str().into()
    })];
    assert_edge_scrolls_the_page((Role::RowHeader, "row 1"), move |ui| {
        let _ = Table::new("Items", &rows, &columns, String::clone)
            .reorder(Some(DragTrigger::Row))
            .show(ui, &mut TableState::default());
    });
}

#[test]
fn select_all_takes_nothing_while_no_row_shows() {
    // RC-TABLE-3.1: rows behind a loading notice, no rows and rows that are all disabled.
    let mut loading = sheet(colors(), toggles);
    loading.loading = true;
    let disabled: Configure = |table| {
        table
            .selection_mode(SelectionMode::Multiple)
            .disabled_keys(&["a", "b", "c", "d", "e"])
    };
    for (what, sheet) in [
        ("loading", loading),
        ("empty", sheet(Vec::new(), toggles)),
        ("disabled", sheet(colors(), disabled)),
    ] {
        let mut harness = show(sheet);
        assert!(
            harness.is_disabled(Role::CheckBox, "Select All"),
            "{what}: the box is unavailable"
        );
        harness.click(Role::CheckBox, "Select All").run();
        assert_eq!(selected(&harness), Vec::<&str>::new(), "{what}: a press");
        harness.focus(Role::ColumnHeader, "Name").run();
        key(&mut harness, Modifiers::COMMAND, Key::A);
        assert_eq!(selected(&harness), Vec::<&str>::new(), "{what}: Ctrl+A");
    }
    let mut ready = show(sheet(colors(), toggles));
    assert!(!ready.is_disabled(Role::CheckBox, "Select All"));
    ready.click(Role::CheckBox, "Select All").run();
    assert_eq!(selected(&ready).len(), 5);
    ready.click(Role::CheckBox, "Select All").run();
    assert_eq!(selected(&ready), Vec::<&str>::new());
}

// RC-LIST-ROW-3.3: a table in single selection shows one row of a set that holds more.
#[test]
fn a_single_selection_shows_one_row_of_a_table() {
    let rows = [1_usize, 2, 3];
    let mut harness = Harness::new_ui(move |ui| {
        let columns = [TableColumn::new("n", "Number", |row: &usize| {
            row.to_string().into()
        })];
        let mut state = TableState {
            selected: rows.iter().map(ToString::to_string).collect(),
            ..TableState::default()
        };
        let _ = Table::new("Orders", &rows, &columns, ToString::to_string)
            .selection_mode(SelectionMode::Single)
            .show(ui, &mut state);
    });
    harness.run();
    let selected = harness
        .query_all_by_role(Role::Row)
        .filter(|node| node.accesskit_node().is_selected() == Some(true))
        .count();
    assert_eq!(selected, 1);
}

// RC-TABLE-2.5: a change of the search is reported once, in `query_changed`.
#[test]
fn typing_in_the_search_is_reported() {
    let rows = vec![item("apple", "Red"), item("fig", "Green")];
    let mut harness = show(sheet(rows, |table| table.filterable(true)));
    let changes = |harness: &Harness<'_, Sheet>| {
        let seen = harness.state().seen.iter();
        seen.filter(|response| response.query_changed).count()
    };
    assert_eq!(changes(&harness), 0);
    harness.focus_label("Filter rows").run();
    harness.event(Event::Text("e".to_owned()));
    harness.run();
    assert_eq!(changes(&harness), 1);
    assert_eq!(harness.state().state.query, "e");
}

// RC-TABLE-3.1, RC-TABLE-3.2: where a press replaces the selection, the arrows with Command held
// move without selecting, and Enter then selects the row in place of the others.
#[test]
fn enter_replaces_the_selection() {
    let rows = vec![item("a", "Red"), item("b", "Green"), item("c", "Blue")];
    let mut harness = show(sheet(rows, |table| {
        table
            .selection_mode(SelectionMode::Multiple)
            .selection_behavior(SelectionBehavior::Replace)
    }));
    press_row(&mut harness, "a", Modifiers::NONE);
    assert_eq!(selected(&harness), ["a"]);
    key(&mut harness, Modifiers::COMMAND, Key::ArrowDown);
    assert_eq!(selected(&harness), ["a"]);
    key(&mut harness, Modifiers::NONE, Key::Enter);
    assert_eq!(selected(&harness), ["b"]);
}

/// A table with one menu, and what its menu was opened on, with the rows below the last.
fn with_menu() -> Harness<'static, (Vec<Item>, Vec<Option<&'static str>>)> {
    let mut harness = window_of(
        vec2(400.0, 400.0),
        (colors(), Vec::new()),
        |ui, (rows, copied): &mut (Vec<Item>, Vec<Option<&'static str>>)| {
            let columns = plain_columns();
            let _ = Table::new("Items", rows, &columns, |row| row.id.to_owned())
                .fill_height(true)
                .menu(|menu, row| {
                    if menu.item("Copy").clicked() {
                        copied.push(row.map(|row| row.id));
                    }
                })
                .show(ui, &mut TableState::default());
        },
    );
    harness.run();
    harness
}

// RC-TABLE-20.1: a secondary click on any cell, the header and the space under the rows opens the
// table's one menu, for the row it was opened on.
#[test]
fn a_table_has_one_menu_for_every_cell() {
    let mut harness = with_menu();
    let header = harness.rect_of(Role::ColumnHeader, "Color").center();
    let name = harness.rect_of(Role::RowHeader, "b").center();
    let color = pos2(header.x, name.y);
    let below = pos2(header.x, 380.0);
    for at in [color, name, header, below] {
        right_click(&mut harness, at);
        harness.run_steps(10);
        // The pointer elsewhere does not change what it was opened for.
        harness.event(Event::PointerMoved(pos2(5.0, 395.0)));
        harness.run_steps(4);
        harness.click(Role::MenuItem, "Copy").run_steps(10);
    }
    assert_eq!(harness.state().1, [Some("b"), Some("b"), None, None]);
    assert!(!harness.shows(Role::MenuItem, "Copy"));
}

// RC-TABLE-20.2: the keys open it below the focused cell and give the focus back; a row that leaves
// closes it.
#[test]
fn keys_open_a_tables_menu_on_the_focused_row() {
    let mut harness = with_menu();
    harness.click(Role::RowHeader, "b").run_steps(4);
    let cell = harness.rect_of(Role::RowHeader, "b");
    let before = focused_label(&harness);
    assert_eq!(before.as_deref(), Some("b"));
    for (modifiers, key) in [(Modifiers::SHIFT, Key::F10), (Modifiers::NONE, Key::Menu)] {
        harness.press_with(modifiers, key).run_steps(10);
        let copy = harness.rect_of(Role::MenuItem, "Copy");
        assert!(copy.top() >= cell.bottom() - 2.0 && copy.top() < cell.bottom() + 12.0);
        harness.press(Key::Enter).run_steps(10);
        assert_eq!(focused_label(&harness), before);
    }
    assert_eq!(harness.state().1, [Some("b"), Some("b")]);
    harness.press(Key::Menu).run_steps(10);
    harness.state_mut().0.retain(|row| row.id != "b");
    harness.run_steps(10);
    assert!(!harness.shows(Role::MenuItem, "Copy"));
}
