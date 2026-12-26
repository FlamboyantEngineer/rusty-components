//! Behaviour of the transfer list, driven through its accessibility tree.

use std::collections::BTreeSet;

use egui::{Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Announcer, DropPosition, ListMove, Politeness, TransferItem, TransferList, TransferSide,
    add_chosen_keys, can_step_chosen_keys, drop_chosen_keys, step_chosen_keys, step_shown_keys,
    transfer_count_text,
};

use super::support::{Drive as _, focused_label};

fn items() -> Vec<TransferItem> {
    ["Apple", "Banana", "Cherry", "Crème", "Date"]
        .into_iter()
        .map(|label| TransferItem::new(label.to_lowercase(), label))
        .collect()
}

fn keys(list: &[&str]) -> Vec<String> {
    list.iter().map(|key| (*key).to_owned()).collect()
}

fn set(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|key| (*key).to_owned()).collect()
}

#[derive(Default)]
struct Lab {
    value: Vec<String>,
    changes: usize,
    moves: Vec<(usize, TransferSide)>,
}

const ANNOUNCER: &str = "transfer test announcer";

fn harness(
    value: &[&str],
    configure: fn(TransferList<'_>) -> TransferList<'_>,
) -> Harness<'static, Lab> {
    let items = items();
    Harness::builder()
        .with_size(egui::vec2(800.0, 600.0))
        .build_ui_state(
            move |ui, lab: &mut Lab| {
                let announcer = Announcer::new(ANNOUNCER);
                let response = configure(TransferList::new("fruit", "Fruit", &items))
                    .announcer(announcer)
                    .show(ui, &mut lab.value);
                if response.changed {
                    lab.changes += 1;
                }
                lab.moves.extend(response.transferred);
                announcer.show(ui);
            },
            Lab {
                value: keys(value),
                ..Lab::default()
            },
        )
}

/// The row labels of one side, top to bottom: the available side is the left half.
fn rows_of(harness: &Harness<'_, Lab>, side: TransferSide) -> Vec<String> {
    let middle = harness
        .get_by_role_and_label(Role::Group, "Fruit")
        .accesskit_node()
        .bounding_box()
        .map_or(0.0, |rect| f64::midpoint(rect.x0, rect.x1));
    harness
        .query_all_by_role(Role::Row)
        .filter(|node| {
            let x = node
                .accesskit_node()
                .bounding_box()
                .map_or(0.0, |rect| rect.x0);
            (x < middle) == (side == TransferSide::Available)
        })
        .filter_map(|node| node.accesskit_node().label())
        .collect()
}

// RC-TRANSFER-LIST-1.1, RC-TRANSFER-LIST-1.2, RC-TRANSFER-LIST-1.3: a named group of two named
// lists, the available side in the items' order and the chosen side in the value's, with counts.
#[test]
fn sides_list_items_in_order_with_counts() {
    let mut harness = harness(&["date", "apple", "apple", "missing"], |list| list);
    harness.run();
    assert_eq!(
        rows_of(&harness, TransferSide::Available),
        ["Banana", "Cherry", "Crème"]
    );
    assert_eq!(rows_of(&harness, TransferSide::Chosen), ["Date", "Apple"]);
    harness.get_by_label("3 items");
    harness.get_by_label("2 items");
    harness.get_by_role_and_label(Role::SearchInput, "Filter Available");
    harness.get_by_role_and_label(Role::SearchInput, "Filter Chosen");
    assert_eq!(transfer_count_text(1, 0), "1 item");
    assert_eq!(transfer_count_text(8, 2), "8 items, 2 selected");
    assert_eq!(
        transfer_count_text(12_345, 1_234),
        "12,345 items, 1,234 selected"
    );
}

// RC-TRANSFER-LIST-2.1, RC-TRANSFER-LIST-2.2, RC-TRANSFER-LIST-2.6: selected rows move with the
// button, land selected, and the move is announced.
#[test]
fn move_selected_moves_and_announces() {
    let mut harness = harness(&[], |list| list);
    harness.run();
    harness.click(Role::Row, "Cherry").run();
    harness.get_by_label("5 items, 1 selected");
    harness.click(Role::Button, "Move selected to Chosen").run();
    harness.run();
    assert_eq!(harness.state().value, ["cherry"]);
    assert_eq!(harness.state().moves, [(1, TransferSide::Available)]);
    harness.get_by_label("1 item, 1 selected");
    let ctx = harness.ctx.clone();
    assert_eq!(
        Announcer::new(ANNOUNCER).messages(&ctx, Politeness::Polite),
        ["1 item moved to Chosen"]
    );
}

// RC-TRANSFER-LIST-2.2: move all takes every shown movable row; the moved rows keep the items'
// order after the chosen ones.
#[test]
fn move_all_follows_item_order() {
    let mut harness = harness(&["date"], |list| list.disabled_keys(["banana"]));
    harness.run();
    harness.click(Role::Button, "Move all to Chosen").run();
    assert_eq!(harness.state().value, ["date", "apple", "cherry", "crème"]);
    harness.click(Role::Button, "Move all to Available").run();
    assert_eq!(harness.state().value, Vec::<String>::new());
}

// RC-TRANSFER-LIST-2.3: a row that Enter moves across leaves the focus in its list, on the row that
// took its place, else the one before; the last row leaves it on the filter of its side.
#[test]
fn a_moved_row_leaves_the_focus_in_its_list() {
    for (value, from, rest, filter) in [
        (
            &["date"][..],
            "Banana",
            &["Cherry", "Crème", "Apple"][..],
            "Filter Available",
        ),
        (
            &["date", "apple", "cherry"][..],
            "Apple",
            &["Cherry", "Date"][..],
            "Filter Chosen",
        ),
    ] {
        let mut harness = harness(value, |list| list);
        harness.run();
        harness.focus(Role::Row, from).run();
        for next in rest {
            harness.press(Key::Enter).run();
            assert_eq!(focused_label(&harness).as_deref(), Some(*next));
        }
        harness.press(Key::Enter).run();
        assert_eq!(focused_label(&harness).as_deref(), Some(filter));
    }
}

// RC-TRANSFER-LIST-2.3: Enter on a focused row moves it across.
#[test]
fn enter_moves_the_focused_row() {
    let mut harness = harness(&["apple"], |list| list);
    harness.run();
    harness.focus(Role::Row, "Apple").run();
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value, Vec::<String>::new());
    assert_eq!(harness.state().moves, [(1, TransferSide::Chosen)]);
}

// RC-TRANSFER-LIST-1.4: the filter matches every word, ignoring case and accents, and an empty
// side reads "No results" while it filters.
#[test]
fn filter_ignores_case_and_accents() {
    let mut harness = harness(&[], |list| list);
    harness.run();
    harness.focus(Role::SearchInput, "Filter Available").run();
    harness
        .type_in(Role::SearchInput, "Filter Available", "CREME")
        .run();
    assert_eq!(rows_of(&harness, TransferSide::Available), ["Crème"]);
    harness
        .type_in(Role::SearchInput, "Filter Available", " zzz")
        .run();
    assert_eq!(
        rows_of(&harness, TransferSide::Available),
        Vec::<String>::new()
    );
    harness.get_by_label("No results");
}

// RC-TRANSFER-LIST-2.1, RC-LIST-ROW-3.3: Ctrl+A selects every shown movable row.
#[test]
fn select_all_takes_shown_movable_rows() {
    let mut harness = harness(&[], |list| list.disabled_keys(["date"]));
    harness.run();
    harness.focus(Role::Row, "Apple").run();
    harness.press_with(Modifiers::COMMAND, Key::A).run();
    harness.get_by_label("5 items, 4 selected");
}

// RC-TRANSFER-LIST-2.4: move up and move down step the selected chosen items.
#[test]
fn reorder_buttons_step_the_selection() {
    let mut harness = harness(&["apple", "banana", "cherry"], |list| list.reordering(true));
    harness.run();
    let up = harness.get_by_role_and_label(Role::Button, "Move up");
    assert!(up.accesskit_node().is_disabled());
    harness.click(Role::Row, "Cherry").run();
    harness.click(Role::Button, "Move up").run();
    assert_eq!(harness.state().value, ["apple", "cherry", "banana"]);
    assert_eq!(harness.state().moves, Vec::<(usize, TransferSide)>::new());
}

// RC-TRANSFER-LIST-2.5: a disabled list moves nothing.
#[test]
fn disabled_list_moves_nothing() {
    let mut harness = harness(&["apple"], |list| list.enabled(false));
    harness.run();
    let button = harness.get_by_role_and_label(Role::Button, "Move all to Chosen");
    assert!(button.accesskit_node().is_disabled());
    harness.click(Role::Row, "Apple").run();
    assert_eq!(harness.state().value, ["apple"]);
    assert_eq!(harness.state().changes, 0);
}

// RC-TRANSFER-LIST-2.2, RC-TRANSFER-LIST-2.4: the pure moves.
#[test]
fn pure_moves() {
    let order = keys(&["a", "b", "c", "d"]);
    assert_eq!(
        add_chosen_keys(&keys(&["c"]), &set(&["d", "a", "c"]), &order),
        ["c", "a", "d"]
    );
    let drop = ListMove {
        keys: keys(&["a", "c"]),
        target: "d".to_owned(),
        position: DropPosition::After,
    };
    assert_eq!(drop_chosen_keys(&order, &drop), ["b", "d", "a", "c"]);
    assert_eq!(
        step_chosen_keys(&order, &set(&["b", "c"]), false),
        ["b", "c", "a", "d"]
    );
    assert_eq!(
        step_chosen_keys(&order, &set(&["a", "d"]), true),
        ["b", "a", "c", "d"]
    );
    assert!(!can_step_chosen_keys(&order, &set(&["a"]), false));
    assert!(can_step_chosen_keys(&order, &set(&["a"]), true));
    assert_eq!(
        step_shown_keys(&order, &keys(&["a", "c", "d"]), &set(&["c"]), false),
        ["c", "b", "a", "d"]
    );
}

// RC-TRANSFER-LIST-1.2: only a change writes the value without its repeats.
#[test]
fn a_repeated_id_waits_for_the_next_change() {
    let mut harness = harness(&["apple", "apple"], |list| list);
    harness.run();
    assert_eq!(harness.state().changes, 0);
    assert_eq!(harness.state().value, keys(&["apple", "apple"]));
    harness
        .query_all_by_role_and_label(Role::Row, "Banana")
        .next()
        .unwrap()
        .focus();
    harness.run();
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().changes, 1);
    assert_eq!(harness.state().value, keys(&["apple", "banana"]));
}

/// A transfer list of `count` items, all available, configured by `configure`.
fn many(
    count: usize,
    configure: fn(TransferList<'_>) -> TransferList<'_>,
) -> Harness<'static, Lab> {
    let items: Vec<TransferItem> = (0..count)
        .map(|n| TransferItem::new(format!("k{n}"), format!("Item {n:03}")))
        .collect();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(800.0, 600.0))
        .build_ui_state(
            move |ui, lab: &mut Lab| {
                let response =
                    configure(TransferList::new("many", "Fruit", &items)).show(ui, &mut lab.value);
                lab.moves.extend(response.transferred);
            },
            Lab::default(),
        );
    harness.run();
    harness
}

// RC-TRANSFER-LIST-1.5: unset, a side of more than 100 shown rows draws only the rows in view; a
// row height alone also virtualizes; counts, filtering, Ctrl+A and the moves reach every shown
// row, drawn or not.
#[test]
fn long_sides_draw_only_the_rows_in_view() {
    let rows = |harness: &Harness<'_, Lab>| harness.query_all_by_role(Role::Row).count();
    let small = many(100, |list| list);
    assert_eq!(rows(&small), 100, "100 rows all draw");
    let mut large = many(150, |list| list);
    assert!(rows(&large) < 60, "only those in view: {}", rows(&large));
    large.get_by_label("150 items");
    large.focus(Role::Row, "Item 000").run();
    large.press_with(Modifiers::COMMAND, Key::A).run();
    large.get_by_label("150 items, 150 selected");
    large.click(Role::Button, "Move selected to Chosen").run();
    large.run();
    assert_eq!(large.state().value.len(), 150, "the undrawn rows moved too");
    assert_eq!(large.state().value.last().map(String::as_str), Some("k149"));
    let mut filtered = many(150, |list| list);
    filtered.focus(Role::SearchInput, "Filter Available").run();
    filtered
        .type_in(Role::SearchInput, "Filter Available", "149")
        .run();
    assert_eq!(
        rows_of(&filtered, TransferSide::Available),
        ["Item 149"],
        "found past the drawn rows"
    );
    let fixed = many(40, |list| list.row_height(40.0));
    assert!(
        rows(&fixed) < 40,
        "a row height virtualizes: {}",
        rows(&fixed)
    );
    let all = many(150, |list| list.virtualized(Some(false)));
    assert_eq!(rows(&all), 150, "virtualized(false) draws every row");
}

// RC-TRANSFER-LIST-1.1: a row with a label alone is 32 px tall, less than a list view's own 40.
#[test]
fn rows_are_as_dense_as_the_reference() {
    let harness = harness(&[], |list| list);
    let height = harness
        .get_by_role_and_label(Role::Row, "Apple")
        .rect()
        .height();
    assert!((height - 32.0).abs() < 0.5, "{height}");
}

// RC-TRANSFER-LIST-2.7: the rows of a read-only list take focus and its filters work, and nothing
// is selected, moved or reordered.
#[test]
fn a_read_only_list_is_read_and_filtered_only() {
    let mut harness = harness(&["apple", "date"], |list| {
        list.read_only(true).reordering(true)
    });
    harness.run();
    for name in [
        "Move selected to Chosen",
        "Move all to Chosen",
        "Move selected to Available",
        "Move all to Available",
        "Move up",
        "Move down",
    ] {
        assert!(harness.is_disabled(Role::Button, name), "{name}");
    }
    assert!(!harness.is_disabled(Role::Row, "Banana"));
    harness.click(Role::Row, "Banana").run();
    harness.press(Key::ArrowDown).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Cherry"));
    harness.press(Key::Enter).run();
    harness.press_with(Modifiers::COMMAND, Key::A).run();
    assert!(harness.shows_label("3 items"));
    let (from, to) = (
        harness.rect_of(Role::Row, "Date").center(),
        harness.rect_of(Role::Row, "Apple").center_top(),
    );
    super::support::drag(&mut harness, from, to, 5);
    harness.run();
    harness.focus(Role::SearchInput, "Filter Available").run();
    harness
        .type_in(Role::SearchInput, "Filter Available", "crem")
        .run();
    assert_eq!(rows_of(&harness, TransferSide::Available), ["Crème"]);
    assert_eq!(harness.state().value, ["apple", "date"]);
    assert_eq!(harness.state().changes, 0);
}
