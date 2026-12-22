//! Behaviour of the list rows and the list view, driven through their accessibility tree as a
//! user would: by role and label, with clicks and keys.

use std::collections::BTreeSet;

use egui::{Event, Key, Modifiers, PointerButton, Role, accesskit::Toggled, pos2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    DragTrigger, DropPosition, List, ListMove, ListRow, ListView, ListViewEntry, ListViewItem,
    ListViewSection, SelectionBehavior, SelectionMode,
};

fn focused_label(harness: &Harness<'_, impl Sized>) -> Option<String> {
    harness
        .query_by(|node| node.is_focused() && node.label().is_some())
        .and_then(|node| node.accesskit_node().label())
}

/// What the list samples report.
#[derive(Default)]
struct Reports {
    pressed: Vec<String>,
    past_start: bool,
    rows: Vec<&'static str>,
}

fn fruit_list(ui: &mut egui::Ui, reports: &mut Reports) {
    let response = List::new("fruit").label("Fruit").show(ui, |list| {
        for key in reports.rows.clone() {
            let row = ListRow::new(key, key).action().enabled(key != "Cherries");
            list.row(row);
        }
    });
    reports.pressed.extend(response.pressed);
    reports.past_start |= response.navigated_past_start;
}

fn reports() -> Reports {
    Reports {
        rows: vec!["Apples", "Pears", "Cherries", "Plums"],
        ..Reports::default()
    }
}

// RC-LIST-ROW-1.2, RC-LIST-ROW-1.3: the arrow keys move between enabled rows, skipping disabled
// ones, without wrapping; Home and End reach the ends; the focused row is the tab stop.
#[test]
fn arrows_move_between_enabled_rows() {
    let mut harness = Harness::new_ui_state(fruit_list, reports());
    harness.get_by_label("Apples").focus();
    harness.run();
    harness.key_press(Key::ArrowDown);
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Pears"));
    harness.key_press(Key::ArrowDown);
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Plums"));
    harness.key_press(Key::ArrowDown);
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Plums"));
    harness.key_press(Key::Home);
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Apples"));
    harness.key_press(Key::End);
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Plums"));
    assert_eq!(harness.state().pressed, Vec::<String>::new());
}

// RC-LIST-ROW-1.4: Arrow Up on the first row reports the boundary.
#[test]
fn arrow_up_on_the_first_row_reports_the_start() {
    let mut harness = Harness::new_ui_state(fruit_list, reports());
    harness.get_by_label("Apples").focus();
    harness.run();
    harness.key_press(Key::ArrowUp);
    harness.run();
    assert!(harness.state().past_start);
    assert_eq!(focused_label(&harness).as_deref(), Some("Apples"));
}

// RC-LIST-ROW-1.5: removing the focused row moves focus to the nearest remaining row, the next
// one at equal distance; a disabled row cannot take it.
#[test]
fn removing_the_focused_row_focuses_its_neighbour() {
    let mut harness = Harness::new_ui_state(fruit_list, reports());
    harness.get_by_label("Apples").focus();
    harness.run();
    harness.state_mut().rows.retain(|row| *row != "Apples");
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Pears"));
    harness.state_mut().rows.retain(|row| *row != "Pears");
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Plums"));
}

// RC-LIST-ROW-2.1, RC-LIST-ROW-2.6: an action row reports presses; a disabled one does not.
#[test]
fn action_rows_report_presses() {
    let mut harness = Harness::new_ui_state(fruit_list, reports());
    harness.get_by_role_and_label(Role::Button, "Pears").click();
    harness.run();
    harness.get_by_label("Cherries").click();
    harness.run();
    assert_eq!(harness.state().pressed, vec!["Pears".to_owned()]);
    assert!(
        harness
            .get_by_label("Cherries")
            .accesskit_node()
            .is_disabled()
    );
}

// RC-LIST-ROW-2.1, RC-LIST-ROW-2.4, RC-LIST-ROW-2.5: a link row is a link named by its title and
// meta; a read-only row offers no command; the current row reports itself.
#[test]
fn link_and_read_only_rows() {
    let mut harness = Harness::new_ui_state(
        |ui, pressed: &mut Vec<String>| {
            let response = List::new("pages").show(ui, |list| {
                list.row(
                    ListRow::new("plan", "Plan")
                        .meta("Today")
                        .url("https://example.com/plan")
                        .current(true),
                );
                list.row(ListRow::new("notes", "Notes"));
            });
            pressed.extend(response.pressed);
        },
        Vec::new(),
    );
    let link = harness.get_by_role_and_label(Role::Link, "Plan, Today");
    assert_eq!(link.accesskit_node().toggled(), Some(Toggled::True));
    harness.get_by_label("Notes").click();
    harness.run();
    assert_eq!(harness.state(), &Vec::<String>::new());
}

/// The list view samples' state.
#[derive(Default)]
struct View {
    selection: BTreeSet<String>,
    changed: usize,
    actions: Vec<String>,
    moves: Vec<ListMove>,
    load_more: bool,
}

fn fruit_items() -> Vec<ListViewEntry<'static>> {
    ["Apples", "Pears", "Quinces", "Plums"]
        .iter()
        .map(|title| ListViewItem::new(title.to_lowercase(), *title).into())
        .collect()
}

// RC-LIST-ROW-3.3: with toggled selection each row draws a checkbox that toggles it; Space on a
// focused row toggles it; disabled rows stay unselected.
#[test]
fn toggled_selection_uses_checkboxes_and_space() {
    let mut harness = Harness::new_ui_state(
        |ui, view: &mut View| {
            let response = ListView::new("toggle")
                .selection_mode(SelectionMode::Multiple)
                .disabled_keys(["quinces"])
                .show(ui, &fruit_items(), &mut view.selection, |_, _| ());
            view.changed += usize::from(response.selection_changed);
        },
        View::default(),
    );
    harness
        .get_by_role_and_label(Role::CheckBox, "Select Pears")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(Role::CheckBox, "Select Quinces")
        .click();
    harness.run();
    harness.get_by_role_and_label(Role::Row, "Apples").focus();
    harness.run();
    harness.key_press(Key::Space);
    harness.run();
    let selected: Vec<&str> = harness
        .state()
        .selection
        .iter()
        .map(String::as_str)
        .collect();
    assert_eq!(selected, ["apples", "pears"]);
    assert_eq!(
        harness
            .get_by_role_and_label(Role::Row, "Pears")
            .accesskit_node()
            .toggled(),
        Some(Toggled::True)
    );
}

// RC-LIST-ROW-3.3, RC-LIST-ROW-3.1: with replaced selection a press selects one row, the arrow
// keys move the selection with focus, and Enter acts.
#[test]
fn replaced_selection_follows_the_keys() {
    let mut harness = Harness::new_ui_state(
        |ui, view: &mut View| {
            let response = ListView::new("replace")
                .selection_mode(SelectionMode::Single)
                .selection_behavior(SelectionBehavior::Replace)
                .actions(true)
                .disabled_keys(["quinces"])
                .show(ui, &fruit_items(), &mut view.selection, |_, _| ());
            view.actions.extend(response.action);
        },
        View::default(),
    );
    harness.get_by_role_and_label(Role::Row, "Pears").click();
    harness.run();
    harness.run();
    harness.key_press(Key::ArrowDown);
    harness.run();
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Plums"));
    let selected: Vec<&str> = harness
        .state()
        .selection
        .iter()
        .map(String::as_str)
        .collect();
    assert_eq!(selected, ["plums"]);
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().actions, vec!["plums".to_owned()]);
}

// RC-LIST-ROW-3.2, RC-LIST-ROW-3.4: typing moves focus to the next row whose text starts with
// the typed text, across sections, skipping headers.
#[test]
fn typeahead_finds_rows_across_sections() {
    let mut harness = Harness::new_ui_state(
        |ui, view: &mut View| {
            let entries: Vec<ListViewEntry> = vec![
                ListViewSection::new("a", "Early", vec![ListViewItem::new("apples", "Apples")])
                    .into(),
                ListViewSection::new(
                    "b",
                    "Late",
                    vec![
                        ListViewItem::new("pears", "Pears"),
                        ListViewItem::new("plums", "Plums"),
                    ],
                )
                .into(),
            ];
            ListView::new("typeahead").show(ui, &entries, &mut view.selection, |_, _| ());
        },
        View::default(),
    );
    assert!(
        harness
            .query_by_role_and_label(Role::RowHeader, "Late")
            .is_some()
    );
    harness.get_by_role_and_label(Role::Row, "Apples").focus();
    harness.run();
    harness.event(egui::Event::Text("p".to_owned()));
    harness.run();
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Pears"));
    harness.event(egui::Event::Text("l".to_owned()));
    harness.run();
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Plums"));
}

// RC-LIST-ROW-3.5: a keyboard drag from a row's handle reports one move and leaves the order to
// the owner.
#[test]
fn keyboard_drag_reports_a_move() {
    let mut harness = Harness::new_ui_state(
        |ui, view: &mut View| {
            let response = ListView::new("reorder")
                .reorder(Some(DragTrigger::Row))
                .show(ui, &fruit_items(), &mut view.selection, |_, _| ());
            view.moves.extend(response.moved);
        },
        View::default(),
    );
    harness.get_by_role_and_label(Role::Row, "Apples").focus();
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Drag Apples"));
    // The drag starts at the first spot that moves the row: before Quinces.
    harness.key_press(Key::Enter);
    harness.run();
    harness.key_press(Key::ArrowDown);
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(
        harness.state().moves,
        vec![ListMove {
            keys: vec!["apples".to_owned()],
            target: "plums".to_owned(),
            position: DropPosition::Before,
        }]
    );
    // The list draws the order it is given.
    assert!(
        harness
            .get_by_role_and_label(Role::Row, "Apples")
            .rect()
            .top()
            < harness
                .get_by_role_and_label(Role::Row, "Pears")
                .rect()
                .top()
    );
}

// RC-LIST-ROW-3.6: a long list draws only the rows in view and asks for more at its end.
#[test]
fn long_lists_draw_the_rows_in_view() {
    let mut harness = Harness::new_ui_state(
        |ui, view: &mut View| {
            let entries: Vec<ListViewEntry> = (1..=500)
                .map(|n| ListViewItem::new(n.to_string(), format!("Packet {n}")).into())
                .collect();
            let response = ListView::new("long")
                .max_height(200.0)
                .loads_more(true)
                .show(ui, &entries, &mut view.selection, |_, _| ());
            view.load_more |= response.load_more;
        },
        View::default(),
    );
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::Row, "Packet 1")
            .is_some()
    );
    assert!(
        harness
            .query_by_role_and_label(Role::Row, "Packet 400")
            .is_none()
    );
    assert!(!harness.state().load_more);
    harness.get_by_role_and_label(Role::Row, "Packet 1").focus();
    harness.run();
    harness.key_press(Key::End);
    // The list scrolls the row in, animated, before focusing it.
    harness.run_steps(12);
    assert_eq!(focused_label(&harness).as_deref(), Some("Packet 500"));
    assert!(harness.state().load_more);
}

// RC-LIST-ROW-3.6: an empty list shows its empty state.
#[test]
fn empty_lists_show_their_empty_state() {
    let harness = Harness::new_ui(|ui| {
        ListView::new("empty").empty_state("Nothing here").show(
            ui,
            &[],
            &mut BTreeSet::new(),
            |_, _| (),
        );
    });
    assert!(harness.query_by_label("Nothing here").is_some());
}

// RC-LIST-ROW-1.2: a list with no row to stop at (empty, or every row disabled) is at rest.
#[test]
fn a_list_with_no_enabled_row_is_at_rest() {
    Harness::new_ui(|ui| {
        List::new("empty").show(ui, |_| {});
    })
    .run();
    let mut harness = Harness::new_ui_state(
        |ui, enabled: &mut bool| {
            List::new("disabled").show(ui, |list| {
                list.row(ListRow::new("a", "Apples").action().enabled(*enabled));
            });
        },
        true,
    );
    harness.run();
    *harness.state_mut() = false;
    harness.run();
}

// RC-LIST-ROW-3.3: with replaced selection, Shift with an arrow extends the range from the last
// pressed row, and Ctrl with an arrow moves focus alone.
#[test]
fn shift_and_control_arrows_extend_and_keep_the_selection() {
    let mut harness = Harness::new_ui_state(
        |ui, view: &mut View| {
            let entries: Vec<ListViewEntry> = ["a", "b", "c", "d"]
                .into_iter()
                .map(|key| ListViewItem::new(key, key.to_uppercase()).into())
                .collect();
            ListView::new("range")
                .selection_mode(SelectionMode::Multiple)
                .selection_behavior(SelectionBehavior::Replace)
                .show(ui, &entries, &mut view.selection, |_, _| ());
        },
        View::default(),
    );
    let selected = |harness: &Harness<'_, View>| {
        let keys: Vec<&str> = harness.state().selection.iter().map(|k| &**k).collect();
        keys.join("")
    };
    harness.get_by_role_and_label(Role::Row, "C").click();
    harness.run();
    harness.key_press_modifiers(Modifiers::SHIFT, Key::ArrowDown);
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("D"));
    assert_eq!(selected(&harness), "cd");
    for expected in ["c", "bc"] {
        harness.key_press_modifiers(Modifiers::SHIFT, Key::ArrowUp);
        harness.run();
        assert_eq!(selected(&harness), expected);
    }
    harness.key_press_modifiers(Modifiers::COMMAND, Key::ArrowUp);
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("A"));
    assert_eq!(selected(&harness), "bc");
}

/// Types `text` into what has focus as a keyboard does: a space is a key press and a text.
fn type_keys(harness: &mut Harness<'_, impl Sized>, text: &str) {
    for c in text.chars() {
        if c == ' ' {
            harness.key_down(Key::Space);
        }
        harness.event(egui::Event::Text(c.to_string()));
        if c == ' ' {
            harness.key_up(Key::Space);
        }
        harness.run_steps(2);
    }
}

// RC-LIST-ROW-3.2: a space inside a search belongs to it and selects nothing; a letter that
// matches nothing ends the search; accents do not matter.
#[test]
fn typeahead_takes_spaces_restarts_after_a_miss_and_ignores_accents() {
    let mut harness = Harness::new_ui_state(
        |ui, view: &mut View| {
            let entries: Vec<ListViewEntry> = ["Apples", "Éclairs", "New Jersey", "New York"]
                .into_iter()
                .map(|title| ListViewItem::new(title, title).into())
                .collect();
            ListView::new("places")
                .selection_mode(SelectionMode::Multiple)
                .show(ui, &entries, &mut view.selection, |_, _| ());
        },
        View::default(),
    );
    harness.run();
    harness.get_by_role_and_label(Role::Row, "Apples").focus();
    harness.run();
    type_keys(&mut harness, "new y");
    assert_eq!(focused_label(&harness).as_deref(), Some("New York"));
    assert!(harness.state().selection.is_empty());
    harness.run_steps(8);
    type_keys(&mut harness, "xa");
    assert_eq!(focused_label(&harness).as_deref(), Some("Apples"));
    harness.run_steps(8);
    type_keys(&mut harness, "e");
    assert_eq!(focused_label(&harness).as_deref(), Some("Éclairs"));
    harness.run_steps(8);
    type_keys(&mut harness, " ");
    assert_eq!(harness.state().selection.len(), 1, "no search is running");
}

// RC-LIST-ROW-3.5: rows selected apart from each other land together beside one of them.
#[test]
fn rows_selected_apart_drop_together_beside_one_of_them() {
    let mut harness = Harness::new_ui_state(
        |ui, view: &mut View| {
            let entries: Vec<ListViewEntry> = ["a", "b", "c", "d"]
                .map(|key| ListViewItem::new(key, format!("Row {key}")).into())
                .into();
            let response = ListView::new("apart")
                .selection_mode(SelectionMode::Multiple)
                .reorder(Some(DragTrigger::Handle))
                .show(ui, &entries, &mut view.selection, |_, _| ());
            view.moves.extend(response.moved);
        },
        View::default(),
    );
    harness.state_mut().selection = ["a", "c"].map(str::to_owned).into();
    harness.run();
    harness.get_by_role_and_label(Role::Row, "Row a").focus();
    for key in [Key::ArrowRight, Key::Enter, Key::ArrowDown, Key::Enter] {
        harness.run();
        harness.key_press(key);
    }
    harness.run();
    assert_eq!(
        harness.state().moves,
        vec![ListMove {
            keys: vec!["a".to_owned(), "c".to_owned()],
            target: "b".to_owned(),
            position: DropPosition::After,
        }]
    );
}

// RC-DRAG-HANDLE-1.5: a row held at the list's edge scrolls the rows under it.
#[test]
fn a_row_held_at_the_edge_scrolls_the_list() {
    let mut harness = Harness::new_ui_state(
        |ui, view: &mut View| {
            let entries: Vec<ListViewEntry> = (1..=40)
                .map(|n| ListViewItem::new(n.to_string(), format!("Row {n}")).into())
                .collect();
            let response = ListView::new("edge")
                .max_height(200.0)
                .virtualized(Some(false))
                .reorder(Some(DragTrigger::Row))
                .show(ui, &entries, &mut view.selection, |_, _| ());
            view.moves.extend(response.moved);
        },
        View::default(),
    );
    harness.run();
    let from = harness
        .get_by_role_and_label(Role::Row, "Row 2")
        .rect()
        .center();
    let edge = pos2(from.x, 200.0);
    harness.event(Event::PointerMoved(from));
    harness.step();
    harness.event(Event::PointerButton {
        pos: from,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    harness.step();
    harness.event(Event::PointerMoved(edge));
    for _ in 0..120 {
        harness.step();
    }
    let last = harness.get_by_role_and_label(Role::Row, "Row 40").rect();
    assert!(last.top() < 200.0, "the last row came into view: {last:?}");
}
