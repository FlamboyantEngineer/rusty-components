//! Behaviour of the list rows and the list view, driven through their accessibility tree as a
//! user would: by role and label, with clicks and keys.

use std::collections::BTreeSet;

use egui::{Event, Key, Modifiers, Role, pos2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Columns, DragTrigger, DropPosition, Grid, List, ListLoading, ListMove, ListRow, ListView,
    ListViewEntry, ListViewItem, ListViewSection, SelectionBehavior, SelectionMode,
};

use super::support::{Drive as _, focused_label, primary, wheel_event};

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
    harness.focus_label("Apples").run();
    harness.press(Key::ArrowDown).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Pears"));
    harness.press(Key::ArrowDown).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Plums"));
    harness.press(Key::ArrowDown).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Plums"));
    harness.press(Key::Home).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Apples"));
    harness.press(Key::End).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Plums"));
    assert_eq!(harness.state().pressed, Vec::<String>::new());
}

// RC-LIST-ROW-1.4: Arrow Up on the first row reports the boundary.
#[test]
fn arrow_up_on_the_first_row_reports_the_start() {
    let mut harness = Harness::new_ui_state(fruit_list, reports());
    harness.focus_label("Apples").run();
    harness.press(Key::ArrowUp).run();
    assert!(harness.state().past_start);
    assert_eq!(focused_label(&harness).as_deref(), Some("Apples"));
}

// RC-LIST-ROW-1.5: removing the focused row moves focus to the nearest remaining row, the next
// one at equal distance; a disabled row cannot take it.
#[test]
fn removing_the_focused_row_focuses_its_neighbour() {
    let mut harness = Harness::new_ui_state(fruit_list, reports());
    harness.focus_label("Apples").run();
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
    harness.click(Role::Button, "Pears").run();
    harness.click_label("Cherries").run();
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
    assert_eq!(link.accesskit_node().toggled(), None);
    assert_eq!(
        link.accesskit_node().data().aria_current(),
        Some(egui::accesskit::AriaCurrent::True)
    );
    harness.click_label("Notes").run();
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
    harness.click(Role::CheckBox, "Select Pears").run();
    harness.click(Role::CheckBox, "Select Quinces").run();
    harness.focus(Role::Row, "Apples").run();
    harness.press(Key::Space).run();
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
            .is_selected(),
        Some(true)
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
    harness.click(Role::Row, "Pears").run();
    harness.run();
    harness.press(Key::ArrowDown).run();
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Plums"));
    let selected: Vec<&str> = harness
        .state()
        .selection
        .iter()
        .map(String::as_str)
        .collect();
    assert_eq!(selected, ["plums"]);
    harness.press(Key::Enter).run();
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
    assert!(harness.shows(Role::RowHeader, "Late"));
    harness.focus(Role::Row, "Apples").run();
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
    harness.focus(Role::Row, "Apples").run();
    harness.press(Key::ArrowRight).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Drag Apples"));
    // The drag starts at the first spot that moves the row: before Quinces.
    harness.press(Key::Enter).run();
    harness.press(Key::ArrowDown).run();
    harness.press(Key::Enter).run();
    assert_eq!(
        harness.state().moves,
        vec![ListMove {
            keys: vec!["apples".to_owned()],
            target: "plums".to_owned(),
            position: DropPosition::Before,
        }]
    );
    // The list draws the order it is given.
    assert!(harness.rect_of(Role::Row, "Apples").top() < harness.rect_of(Role::Row, "Pears").top());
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
    assert!(harness.shows(Role::Row, "Packet 1"));
    assert!(!harness.shows(Role::Row, "Packet 400"));
    assert!(!harness.state().load_more);
    harness.focus(Role::Row, "Packet 1").run();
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
    assert!(harness.shows_label("Nothing here"));
}

// RC-LIST-ROW-1.2: a list with no row to stop at (empty, or every row disabled) is at rest.
#[test]
fn a_list_with_no_enabled_row_is_at_rest() {
    let mut empty = Harness::new_ui(|ui| {
        List::new("empty").show(ui, |_| {});
    });
    assert!(empty.try_run().is_ok(), "an empty list rests");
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
    assert!(harness.try_run().is_ok(), "a list of disabled rows rests");
    harness.key_press(egui::Key::Tab);
    assert_eq!(
        focused_label(&harness),
        None,
        "a list of disabled rows has no tab stop"
    );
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
    harness.click(Role::Row, "C").run();
    harness.press_with(Modifiers::SHIFT, Key::ArrowDown).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("D"));
    assert_eq!(selected(&harness), "cd");
    for expected in ["c", "bc"] {
        harness.press_with(Modifiers::SHIFT, Key::ArrowUp).run();
        assert_eq!(selected(&harness), expected);
    }
    harness.press_with(Modifiers::COMMAND, Key::ArrowUp).run();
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
    harness.focus(Role::Row, "Apples").run();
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
    harness.focus(Role::Row, "Row a");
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
    let from = harness.rect_of(Role::Row, "Row 2").center();
    let edge = pos2(from.x, 200.0);
    harness.event(Event::PointerMoved(from));
    harness.step();
    harness.event(primary(from, true));
    harness.step();
    harness.event(Event::PointerMoved(edge));
    for _ in 0..120 {
        harness.step();
    }
    let last = harness.rect_of(Role::Row, "Row 40");
    assert!(last.top() < 200.0, "the last row came into view: {last:?}");
    // The dragged row left the view long ago; the drop still lands under the pointer.
    harness.event(primary(edge, false));
    harness.step();
    harness.step();
    let moves = &harness.state().moves;
    assert_eq!(moves.len(), 1, "one drop: {moves:?}");
    assert_eq!(moves[0].keys, ["2"]);
    assert_ne!(moves[0].target, "2");
}

/// Presses at `from` and moves to `to` in steps, leaving the button down.
fn drag_to(harness: &mut Harness<'_, impl Sized>, from: egui::Pos2, to: egui::Pos2) {
    harness.event(egui::Event::PointerMoved(from));
    harness.run();
    harness.event(primary(from, true));
    harness.run();
    for step in 1..=4_u8 {
        harness.event(egui::Event::PointerMoved(
            from.lerp(to, f32::from(step) / 4.0),
        ));
        harness.run();
    }
}

fn drag_and_drop(harness: &mut Harness<'_, impl Sized>, from: egui::Pos2, to: egui::Pos2) {
    drag_to(harness, from, to);
    harness.event(primary(to, false));
    harness.run();
    harness.run();
}

/// A list view of the rows `rows`, named "Row <n>", in two sections when `split` is set.
struct Movable {
    rows: Vec<usize>,
    trigger: DragTrigger,
    split: Option<usize>,
    moves: Vec<ListMove>,
}

impl Movable {
    fn new(count: usize, trigger: DragTrigger) -> Self {
        Self {
            rows: (0..count).collect(),
            trigger,
            split: None,
            moves: Vec::new(),
        }
    }
}

fn movable_list(state: Movable) -> Harness<'static, Movable> {
    Harness::builder()
        .with_size(egui::vec2(400.0, 420.0))
        .build_ui_state(
            |ui, state: &mut Movable| {
                let items = |rows: &[usize]| -> Vec<ListViewItem<'static>> {
                    rows.iter()
                        .map(|row| ListViewItem::new(format!("k{row}"), format!("Row {row}")))
                        .collect()
                };
                let entries: Vec<ListViewEntry> = match state.split {
                    Some(at) => vec![
                        ListViewSection::new("a", "Early", items(&state.rows[..at])).into(),
                        ListViewSection::new("b", "Late", items(&state.rows[at..])).into(),
                    ],
                    None => items(&state.rows).into_iter().map(Into::into).collect(),
                };
                let response = ListView::new("movable")
                    .reorder(Some(state.trigger))
                    .max_height(400.0)
                    .show(ui, &entries, &mut BTreeSet::new(), |_, _| ());
                state.moves.extend(response.moved);
            },
            state,
        )
}

fn row_rect(harness: &Harness<'_, Movable>, row: usize) -> egui::Rect {
    harness.rect_of(Role::Row, &format!("Row {row}"))
}

fn list_move(key: usize, target: usize, position: DropPosition) -> ListMove {
    ListMove {
        keys: vec![format!("k{key}")],
        target: format!("k{target}"),
        position,
    }
}

// RC-LIST-ROW-3.5: a pointer drag moves a row down as well as up, to the end and across a
// section, from the row or its handle, in a short list and a virtualized one.
#[test]
fn pointer_drags_move_rows_both_ways() {
    for (count, trigger) in [
        (6, DragTrigger::Row),
        (6, DragTrigger::Handle),
        (150, DragTrigger::Row),
    ] {
        let mut harness = movable_list(Movable::new(count, trigger));
        harness.run();
        let grab = |harness: &Harness<'_, Movable>, row: usize| match trigger {
            DragTrigger::Row => row_rect(harness, row).center(),
            DragTrigger::Handle => harness.rect_of_label(&format!("Drag Row {row}")).center(),
        };
        let below = |rect: egui::Rect| egui::pos2(rect.center().x, rect.bottom() - 4.0);
        let above = |rect: egui::Rect| egui::pos2(rect.center().x, rect.top() + 4.0);
        let (from, to) = (grab(&harness, 1), below(row_rect(&harness, 3)));
        drag_and_drop(&mut harness, from, to);
        let (from, to) = (grab(&harness, 4), above(row_rect(&harness, 2)));
        drag_and_drop(&mut harness, from, to);
        assert_eq!(
            harness.state().moves,
            [
                list_move(1, 4, DropPosition::Before),
                list_move(4, 2, DropPosition::Before)
            ],
            "{count} rows, {trigger:?}"
        );
    }
    let mut harness = movable_list(Movable::new(4, DragTrigger::Row));
    harness.run();
    let (from, to) = (
        row_rect(&harness, 0).center(),
        row_rect(&harness, 3).center_bottom() - egui::vec2(0.0, 2.0),
    );
    drag_and_drop(&mut harness, from, to);
    assert_eq!(
        harness.state().moves,
        [list_move(0, 3, DropPosition::After)]
    );

    let mut harness = movable_list(Movable {
        split: Some(2),
        ..Movable::new(4, DragTrigger::Row)
    });
    harness.run();
    let (from, to) = (
        row_rect(&harness, 0).center(),
        row_rect(&harness, 2).center_bottom() - egui::vec2(0.0, 2.0),
    );
    drag_and_drop(&mut harness, from, to);
    assert_eq!(
        harness.state().moves,
        [list_move(0, 3, DropPosition::Before)]
    );
}

/// The accent-filled 2-point lines painted this frame.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "an egui enum: only the named variants act here, and egui adds more"
)]
fn accent_lines(harness: &Harness<'_, impl Sized>) -> usize {
    let accent = rusty_theme::Theme::of_ctx(&harness.ctx).accent();
    harness
        .output()
        .shapes
        .iter()
        .filter(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect) => rect.fill == accent && rect.rect.height() <= 2.5,
            _ => false,
        })
        .count()
}

// RC-LIST-ROW-3.5: a drag whose row leaves the view drops where the pointer is, and one whose
// row leaves the list ends with the button, leaving no line behind.
#[test]
fn a_drag_ends_without_its_row() {
    let mut harness = movable_list(Movable::new(200, DragTrigger::Row));
    harness.run();
    let from = row_rect(&harness, 3).center();
    let to = from + egui::vec2(0.0, 30.0);
    drag_to(&mut harness, from, to);
    for _ in 0..12 {
        harness.event(wheel_event(egui::vec2(0.0, -120.0)));
        harness.run();
    }
    assert!(!harness.shows(Role::Row, "Row 3"));
    harness.event(primary(to, false));
    harness.run();
    let moves = &harness.state().moves;
    assert_eq!(moves.len(), 1);
    assert_eq!(moves[0].keys, ["k3"]);
    assert!(!["k3", "k4"].contains(&moves[0].target.as_str()));
    harness.event(egui::Event::PointerMoved(to + egui::vec2(0.0, 60.0)));
    harness.run();
    assert_eq!(accent_lines(&harness), 0);

    let mut harness = movable_list(Movable::new(8, DragTrigger::Row));
    harness.run();
    let from = row_rect(&harness, 1).center();
    let to = from + egui::vec2(0.0, 100.0);
    drag_to(&mut harness, from, to);
    assert_eq!(accent_lines(&harness), 1);
    harness.state_mut().rows.remove(1);
    harness.run();
    harness.event(primary(to, false));
    harness.run();
    harness.event(egui::Event::PointerMoved(to + egui::vec2(0.0, 60.0)));
    harness.run();
    assert_eq!(harness.state().moves, []);
    assert_eq!(accent_lines(&harness), 0);
}

// RC-LIST-ROW-3.6: a list long enough to virtualize draws its rows where its container offers
// no bounded height, and with a row height too small to draw.
#[test]
fn long_lists_draw_in_unbounded_containers() {
    let rows: Vec<ListViewEntry> = (0..150)
        .map(|n| ListViewItem::new(n.to_string(), format!("Packet {n}")).into())
        .collect();
    for (row_height, max_height) in [(48.0, None), (1e-20, None), (48.0, Some(f32::INFINITY))] {
        let mut harness = Harness::new_ui(|ui| {
            Grid::new(Columns::Count(2)).show(ui, |grid| {
                grid.cell(|ui| {
                    let mut list = ListView::new("packets").row_height(row_height);
                    if let Some(height) = max_height {
                        list = list.max_height(height);
                    }
                    list.show(ui, &rows, &mut BTreeSet::new(), |_, _| ());
                });
            });
        });
        harness.run();
        assert!(harness.shows(Role::Row, "Packet 0"));
        if row_height > 1.0 {
            assert!(!harness.shows(Role::Row, "Packet 149"));
        }
    }
}

struct Pages {
    rows: usize,
    loading: bool,
    asks: usize,
}

fn paged_list(rows: usize) -> Harness<'static, Pages> {
    Harness::new_ui_state(
        |ui, pages: &mut Pages| {
            let entries: Vec<ListViewEntry> = (1..=pages.rows)
                .map(|n| ListViewItem::new(n.to_string(), format!("Packet {n}")).into())
                .collect();
            let response = ListView::new("pages")
                .max_height(400.0)
                .loads_more(true)
                .loading(pages.loading.then_some(ListLoading::LoadingMore))
                .show(ui, &entries, &mut BTreeSet::new(), |_, _| ());
            pages.asks += usize::from(response.load_more);
        },
        Pages {
            rows,
            loading: false,
            asks: 0,
        },
    )
}

// RC-LIST-ROW-3.6: a list whose end shows asks for more rows once per number of rows, also when
// it has none yet, and a page that brought nothing is not asked for again.
#[test]
fn a_list_asks_for_more_rows_once() {
    for rows in [0, 3] {
        let mut harness = paged_list(rows);
        harness.run_steps(10);
        assert_eq!(harness.state().asks, 1, "{rows} rows");
        harness.state_mut().loading = true;
        harness.run_steps(3);
        harness.state_mut().loading = false;
        harness.run_steps(3);
        assert_eq!(harness.state().asks, 1, "{rows} rows: nothing new came");
        harness.state_mut().rows += 2;
        harness.run_steps(3);
        assert_eq!(harness.state().asks, 2, "{rows} rows and two more");
    }
}

// RC-LIST-ROW-3.5: a keyboard drag ends when its handle loses focus, and Escape gives the handle
// focus back.
#[test]
fn a_keyboard_drag_ends_with_its_handles_focus() {
    let mut harness = movable_list(Movable::new(5, DragTrigger::Handle));
    harness.run();
    let to_handle = |harness: &mut Harness<'_, Movable>, row: usize| {
        harness.focus(Role::Row, &format!("Row {row}")).run();
        harness.press(Key::ArrowRight).run();
        assert_eq!(
            focused_label(harness),
            Some(format!("Drag Row {row}")),
            "the handle has focus"
        );
    };
    to_handle(&mut harness, 1);
    harness.press(Key::Enter).run();
    assert_eq!(accent_lines(&harness), 1, "a drag is under way");
    harness.click(Role::Row, "Row 3").run();
    assert_eq!(accent_lines(&harness), 0);
    harness.press(Key::ArrowRight).run();
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().moves, Vec::new(), "Enter starts a new drag");
    harness.press(Key::Escape).run();
    assert_eq!(accent_lines(&harness), 0);
    assert_eq!(focused_label(&harness).as_deref(), Some("Drag Row 3"));
    harness.press(Key::Enter).run();
    harness.press(Key::Enter).run();
    assert_eq!(
        harness.state().moves,
        vec![list_move(3, 4, DropPosition::After)]
    );
}

// RC-LIST-ROW-3.1: when the focused row leaves the list, focus moves to the nearest row left; a
// row that leaves without focus only hands on the tab stop.
#[test]
fn focus_moves_to_the_nearest_row_when_the_focused_one_goes() {
    for count in [6, 150] {
        let mut harness = movable_list(Movable::new(count, DragTrigger::Handle));
        harness.run();
        harness.focus(Role::Row, "Row 2").run();
        harness.state_mut().rows.retain(|row| *row != 2);
        harness.run();
        assert_eq!(focused_label(&harness).as_deref(), Some("Row 3"), "{count}");
        // The nearest left when several go at once, looking after the row first.
        harness.state_mut().rows.retain(|row| *row < 2);
        harness.run();
        assert_eq!(focused_label(&harness).as_deref(), Some("Row 1"));
        harness.press(Key::ArrowUp).run();
        assert_eq!(focused_label(&harness).as_deref(), Some("Row 0"));
        // Focus elsewhere stays there, and Tab comes back to the row's neighbour.
        harness.ctx.memory_mut(|memory| {
            memory.surrender_focus(memory.focused().expect("the row has focus"));
        });
        harness.run();
        harness.state_mut().rows = vec![5, 1];
        harness.run();
        assert_eq!(focused_label(&harness), None);
        harness.press(Key::Tab).run();
        assert_eq!(focused_label(&harness).as_deref(), Some("Row 1"));
    }
}

/// Horizontal rules the frame painted, by their height on screen.
fn rules<S>(harness: &Harness<'_, S>) -> Vec<f32> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::LineSegment { points, .. } = &clipped.shape
                && (points[0].y - points[1].y).abs() < 0.01
            {
                Some(points[0].y)
            } else {
                None
            }
        })
        .collect()
}

/// The text the frame painted, with its color.
fn painted<S>(harness: &Harness<'_, S>) -> Vec<(String, egui::Color32, egui::Pos2)> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Text(text) = &clipped.shape {
                let color = text
                    .galley
                    .job
                    .sections
                    .first()
                    .map(|section| section.format.color)
                    .filter(|color| *color != egui::Color32::PLACEHOLDER)
                    .unwrap_or(text.fallback_color);
                Some((text.galley.text().to_owned(), color, text.pos))
            } else {
                None
            }
        })
        .collect()
}

// RC-LIST-ROW-1.1: a list is a list named by its label; a row with no command is a focusable
// read-only row.
#[test]
fn a_named_list_of_rows() {
    let mut harness = Harness::new_ui(|ui| {
        let _ = List::new("pages").label("Pages").show(ui, |list| {
            list.row(ListRow::new("notes", "Notes"));
        });
    });
    harness.run();
    harness.get_by_role_and_label(Role::List, "Pages");
    harness.focus_label("Notes").run();
    assert!(harness.get_by_label("Notes").is_focused());
}

fn divided_list(ui: &mut egui::Ui, loading: &mut Option<ListLoading>) {
    let _ = List::new("rows")
        .label("Rows")
        .divided(true)
        .loading(*loading)
        .show(ui, |list| {
            list.row(ListRow::new("a", "Alpha"));
            list.row(ListRow::new("b", "Beta"));
            list.separator();
            list.row(ListRow::new("c", "Gamma"));
            list.row(ListRow::new("d", "Delta"));
        });
}

// RC-LIST-ROW-1.6, RC-LIST-ROW-1.8: a divided list rules between neighbouring rows but not beside
// a separator, which stands 4 px clear of the rows on each side; a loading list is busy.
#[test]
fn dividers_separators_and_loading() {
    let mut harness = Harness::new_ui_state(divided_list, None);
    harness.run();
    let row = |label: &str| harness.rect_of_label(label);
    let (beta, gamma) = (row("Beta"), row("Gamma"));
    assert!(
        (gamma.top() - beta.bottom() - 9.0).abs() < 1.0,
        "{beta:?} {gamma:?}"
    );
    let lines = rules(&harness);
    assert_eq!(
        lines.len(),
        3,
        "Alpha|Beta, the separator, Gamma|Delta: {lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|y| (y - f32::midpoint(beta.bottom(), gamma.top())).abs() < 1.0),
        "{lines:?}"
    );
    assert!(
        !harness
            .get_by_role_and_label(Role::List, "Rows")
            .accesskit_node()
            .is_busy()
    );
    *harness.state_mut() = Some(ListLoading::Loading);
    harness.step();
    assert!(
        harness
            .get_by_role_and_label(Role::List, "Rows")
            .accesskit_node()
            .is_busy()
    );
}

// RC-LIST-ROW-2.2: trailing controls follow the primary control in the row, not inside it.
#[test]
fn trailing_controls_follow_the_primary_control() {
    let mut harness = Harness::new_ui_state(
        |ui, end: &mut f32| {
            ui.set_width(400.0);
            let _ = List::new("files").show(ui, |list| {
                let _ = list.row_with(ListRow::new("a", "Report").action(), |ui| {
                    let _remove = ui.button("Remove");
                });
            });
            *end = ui.min_rect().right();
        },
        0.0,
    );
    harness.run();
    let primary = harness.rect_of(Role::Button, "Report");
    let remove = harness.rect_of(Role::Button, "Remove");
    let end = *harness.state();
    assert!(remove.left() >= primary.right(), "{primary:?} {remove:?}");
    assert!((end - remove.right() - 8.0).abs() < 1.5, "{remove:?} {end}");
}

// RC-LIST-ROW-2.13: leading controls stand before the primary control, 8 px from the row's start
// and from it, and Tab goes from them to it. RC-LIST-ROW-1.2: focus on one makes its row the stop.
#[test]
fn leading_controls_come_before_the_primary_control() {
    let mut harness = Harness::new_ui_state(
        |ui, start: &mut f32| {
            ui.set_width(400.0);
            *start = ui.cursor().left();
            let _ = List::new("files").show(ui, |list| {
                for (key, name) in [("a", "Report"), ("b", "Notes")] {
                    let row = ListRow::new(key, name).action();
                    let _ = list.row_between(
                        row,
                        |ui| {
                            let _pin = ui.button(format!("Pin {name}"));
                            let _mark = ui.button(format!("Mark {name}"));
                        },
                        |ui| {
                            let _remove = ui.button(format!("Remove {name}"));
                        },
                    );
                }
            });
        },
        0.0,
    );
    harness.run();
    let button = |harness: &Harness<'_, f32>, name: &str| harness.rect_of(Role::Button, name);
    let pin = button(&harness, "Pin Report");
    let mark = button(&harness, "Mark Report");
    let primary = button(&harness, "Report");
    let remove = button(&harness, "Remove Report");
    assert!((pin.left() - *harness.state() - 8.0).abs() < 1.5, "{pin:?}");
    assert!((mark.left() - pin.right() - 4.0).abs() < 1.5, "{mark:?}");
    assert!((primary.left() - mark.right() - 8.0).abs() < 1.5);
    assert!(remove.left() >= primary.right(), "{primary:?} {remove:?}");

    harness
        .get_by_role_and_label(Role::Button, "Mark Notes")
        .focus();
    harness.run();
    harness.key_press(egui::Key::Tab);
    harness.run();
    let notes = harness.get_by_role_and_label(Role::Button, "Notes");
    assert!(
        notes.is_focused(),
        "the row of the focused control is the stop"
    );
}

// RC-LIST-ROW-2.13, RC-LIST-ROW-2.10: a muted row's fill goes under its leading and trailing
// controls, so their labels stay in sight.
#[test]
fn a_muted_row_draws_its_fill_under_its_controls() {
    let mut harness = Harness::new_ui(|ui| {
        ui.set_width(400.0);
        let _ = List::new("crops").show(ui, |list| {
            let row = ListRow::new("beans", "Beans")
                .variant(rusty_components::RowVariant::Muted)
                .action();
            let _ = list.row_between(
                row,
                |ui| {
                    let _show = ui.button("Show");
                },
                |ui| {
                    let _remove = ui.button("Remove");
                },
            );
        });
    });
    harness.run();
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let fill =
        rusty_components::Theme::mix(theme.surface(), theme.text(), theme.tokens.tint_subtle);
    let shapes = &harness.output().shapes;
    let fill_at = shapes
        .iter()
        .position(|clipped| matches!(&clipped.shape, egui::Shape::Rect(rect) if rect.fill == fill));
    let text_at = |word: &str| {
        shapes.iter().position(|clipped| {
            matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text() == word)
        })
    };
    assert!(fill_at.is_some(), "the muted fill is painted");
    for word in ["Show", "Remove"] {
        assert!(text_at(word) > fill_at, "{word} is painted over the fill");
    }
}

// RC-LIST-ROW-2.14: a dimmed row has a grey title and is pressed as any other.
#[test]
fn a_dimmed_row_is_greyed_and_still_works() {
    let mut harness = Harness::new_ui_state(
        |ui, pressed: &mut Option<String>| {
            let listed = List::new("parts").show(ui, |list| {
                list.row(ListRow::new("lid", "Lid").action().dimmed(true));
                list.row(ListRow::new("base", "Base").action());
            });
            if listed.pressed.is_some() {
                *pressed = listed.pressed;
            }
        },
        None,
    );
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let color = |harness: &Harness<'_, Option<String>>, text: &str| {
        super::drawing::painted_text(harness, text).color
    };
    assert_eq!(color(&harness, "Lid"), theme.disabled(theme.text()));
    assert_eq!(color(&harness, "Base"), theme.text());
    harness.get_by_role_and_label(Role::Button, "Lid").click();
    harness.run();
    assert_eq!(harness.state().as_deref(), Some("lid"));
}

// RC-LIST-ROW-2.7: a danger row draws its meta line in the danger color.
#[test]
fn a_danger_row_draws_its_meta_in_danger() {
    let mut harness = Harness::new_ui(|ui| {
        let _ = List::new("jobs").show(ui, |list| {
            list.row(
                ListRow::new("a", "Upload")
                    .meta("Failed")
                    .tone(rusty_components::Tone::Danger),
            );
            list.row(ListRow::new("b", "Export").meta("Done"));
        });
    });
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let text = painted(&harness);
    let color = |word: &str| {
        text.iter()
            .find(|(painted, _, _)| painted == word)
            .map(|(_, color, _)| *color)
    };
    assert_eq!(color("Failed"), Some(theme.tokens.danger.color()));
    assert_ne!(color("Done"), Some(theme.tokens.danger.color()));
}

// RC-LIST-ROW-2.10: row sizes are 40, 32 and 24 px tall.
#[test]
fn row_sizes() {
    let mut harness = Harness::new_ui(|ui| {
        let _ = List::new("sizes").show(ui, |list| {
            for (key, size) in [
                ("md", rusty_components::Size::Md),
                ("sm", rusty_components::Size::Sm),
                ("xs", rusty_components::Size::Xs),
            ] {
                list.row(ListRow::new(key, key).action().size(size));
            }
        });
    });
    harness.run();
    let height = |label: &str| harness.rect_of(Role::Button, label).height();
    assert!((height("md") - 40.0).abs() < 0.5, "{}", height("md"));
    assert!((height("sm") - 32.0).abs() < 0.5, "{}", height("sm"));
    assert!((height("xs") - 24.0).abs() < 0.5, "{}", height("xs"));
}

// RC-LIST-ROW-2.11: `header` draws a muted line before the primary control and `footer` one
// after it.
#[test]
fn header_and_footer_lines() {
    let mut harness = Harness::new_ui(|ui| {
        let _ = List::new("files").show(ui, |list| {
            list.row(
                ListRow::new("a", "Report")
                    .action()
                    .header("Shared folder")
                    .footer("Edited today"),
            );
        });
    });
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let primary = harness.rect_of(Role::Button, "Report");
    let text = painted(&harness);
    let line = |word: &str| text.iter().find(|(painted, _, _)| painted == word).cloned();
    let header = line("Shared folder");
    let footer = line("Edited today");
    assert!(
        header
            .as_ref()
            .is_some_and(|(_, color, pos)| *color == theme.muted() && pos.y < primary.top()),
        "{header:?} {primary:?}"
    );
    assert!(
        footer
            .as_ref()
            .is_some_and(|(_, color, pos)| *color == theme.muted() && pos.y >= primary.bottom()),
        "{footer:?} {primary:?}"
    );
}

// RC-LIST-ROW-4.1: drag handles, then checkboxes, precede the row text, vertically centred,
// 8 px apart.
#[test]
fn handles_and_checkboxes_lead_the_row() {
    let mut harness = Harness::new_ui_state(
        |ui, view: &mut View| {
            let entries: Vec<ListViewEntry> = ["a", "b"]
                .map(|key| ListViewItem::new(key, format!("Row {key}")).into())
                .into();
            let _ = ListView::new("leading")
                .selection_mode(SelectionMode::Multiple)
                .reorder(Some(DragTrigger::Handle))
                .show(ui, &entries, &mut view.selection, |_, _| ());
        },
        View::default(),
    );
    harness.run();
    let row = harness.rect_of(Role::Row, "Row a");
    let handle = harness.rect_of_label("Drag Row a");
    // The checkbox answers 2 px around its mark.
    let check = harness.rect_of(Role::CheckBox, "Select Row a").shrink(2.0);
    let text = crate::drawing::painted_text(&harness, "Row a").rect;
    assert!(
        (handle.left() - (row.left() + 8.0)).abs() < 0.5,
        "{handle:?} {row:?}"
    );
    assert!(
        (check.left() - handle.right() - 8.0).abs() < 0.5,
        "{check:?} {handle:?}"
    );
    assert!(
        (text.left() - check.right() - 8.0).abs() < 0.5,
        "{text:?} {check:?}"
    );
    for (name, rect) in [("handle", handle), ("checkbox", check), ("text", text)] {
        assert!(
            (rect.center().y - row.center().y).abs() < 0.5,
            "{name} centred: {rect:?} {row:?}"
        );
    }
}

/// The textured and the bordered surface squares the rows painted.
fn leading_squares(harness: &Harness<'_>) -> (Vec<(egui::Rect, egui::Rect)>, Vec<egui::Rect>) {
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let mut images = Vec::new();
    let mut frames = Vec::new();
    for clipped in &harness.output().shapes {
        if let egui::Shape::Rect(rect) = &clipped.shape {
            if let Some(brush) = &rect.brush {
                images.push((rect.rect, brush.uv));
            } else if rect.fill == theme.surface()
                && (rect.stroke.width - 1.0).abs() < 0.01
                && rect.stroke.color == theme.border()
            {
                frames.push(rect.rect);
            }
        }
    }
    (images, frames)
}

// RC-LIST-ROW-2.12: `Icon` frames a glyph in a bordered 32 px square; `Image` crops a picture to
// a square of 40, 32 or 24 px by row size.
#[test]
fn leading_icons_frame_and_images_crop() {
    let mut harness = Harness::new_ui(|ui| {
        let wide = ui.ctx().load_texture(
            "wide",
            egui::ColorImage::filled([4, 2], egui::Color32::GRAY),
            egui::TextureOptions::default(),
        );
        let _ = List::new("leading").show(ui, |list| {
            list.row(
                ListRow::new("icon", "Framed")
                    .leading(rusty_components::Leading::Glyph(
                        rusty_components::Glyph::Plus,
                    ))
                    .leading_variant(rusty_components::LeadingVariant::Icon),
            );
            for (key, size) in [
                ("md", rusty_components::Size::Md),
                ("sm", rusty_components::Size::Sm),
                ("xs", rusty_components::Size::Xs),
            ] {
                list.row(
                    ListRow::new(key, key)
                        .leading(rusty_components::Leading::Image(wide.id()))
                        .leading_variant(rusty_components::LeadingVariant::Image)
                        .size(size),
                );
            }
        });
    });
    harness.run();
    let (images, frames) = leading_squares(&harness);
    let [frame] = frames[..] else {
        panic!("one framed icon: {frames:?}")
    };
    assert!((frame.width() - 32.0).abs() < 0.01 && (frame.height() - 32.0).abs() < 0.01);
    let sides: Vec<f32> = images.iter().map(|(rect, _)| rect.width()).collect();
    assert_eq!(sides.len(), 3, "{sides:?}");
    for (side, expected) in sides.iter().zip([40.0, 32.0, 24.0]) {
        assert!((side - expected).abs() < 0.01, "{sides:?}");
    }
    for (rect, uv) in &images {
        assert!(
            (rect.width() - rect.height()).abs() < 0.01,
            "square: {rect:?}"
        );
        // The 4 by 2 picture shows its middle 2 by 2.
        assert_eq!(
            *uv,
            egui::Rect::from_min_max(egui::pos2(0.25, 0.0), egui::pos2(0.75, 1.0))
        );
    }
}

/// A list of `count` rows, `Row 1` first, as `configure` sets it.
fn numbered(
    count: usize,
    configure: fn(ListView) -> ListView,
) -> Harness<'static, BTreeSet<String>> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(400.0, 300.0))
        .build_ui_state(
            move |ui, selection: &mut BTreeSet<String>| {
                let entries: Vec<ListViewEntry> = (1..=count)
                    .map(|n| ListViewItem::new(format!("{n}"), format!("Row {n}")).into())
                    .collect();
                configure(ListView::new("numbered")).show(ui, &entries, selection, |_, _| ());
            },
            BTreeSet::new(),
        );
    harness.run();
    harness.focus(Role::Row, "Row 1").run();
    harness
}

fn chosen(harness: &Harness<'_, BTreeSet<String>>) -> Vec<String> {
    harness.state().iter().cloned().collect()
}

// RC-LIST-ROW-3.3: Shift with an arrow and no row pressed yet starts the range at the first row
// it reaches, and the next arrows extend it.
#[test]
fn shift_with_no_anchor_grows_a_range() {
    let mut harness = numbered(5, |list| {
        list.selection_mode(SelectionMode::Multiple)
            .selection_behavior(SelectionBehavior::Replace)
    });
    for expected in [&["2"][..], &["2", "3"], &["2", "3", "4"]] {
        harness.press_with(Modifiers::SHIFT, Key::ArrowDown).run();
        assert_eq!(chosen(&harness), expected);
    }
}

// RC-LIST-ROW-3.3: Enter selects as a press does on a row with nothing to act on.
#[test]
fn enter_selects_a_row_without_an_action() {
    for behavior in [SelectionBehavior::Toggle, SelectionBehavior::Replace] {
        let configure: fn(ListView) -> ListView = match behavior {
            SelectionBehavior::Toggle => |list| list.selection_mode(SelectionMode::Multiple),
            SelectionBehavior::Replace => |list| {
                list.selection_mode(SelectionMode::Multiple)
                    .selection_behavior(SelectionBehavior::Replace)
            },
        };
        let mut harness = numbered(3, configure);
        harness.press(Key::Enter).run();
        assert_eq!(chosen(&harness), ["1"], "{behavior:?}");
    }
}

// RC-LIST-ROW-3.1: Page Down and Page Up move focus by the rows in view, to the ends at most.
#[test]
fn page_keys_move_by_a_view_of_rows() {
    for count in [40, 400] {
        let mut harness = numbered(count, |list| list.max_height(200.0));
        let row = |harness: &Harness<'_, _>| -> usize {
            let label = focused_label(harness).expect("a focused row");
            label.trim_start_matches("Row ").parse().expect("a number")
        };
        harness.press(Key::PageDown).run_steps(20);
        let first = row(&harness);
        assert!((4..=8).contains(&first), "Page Down went to {first}");
        harness.press(Key::PageDown).run_steps(20);
        assert_eq!(row(&harness), 2 * first - 1);
        harness.press(Key::PageUp).run_steps(20);
        assert_eq!(row(&harness), first);
        harness.press(Key::PageUp).run_steps(20);
        assert_eq!(row(&harness), 1);
    }
}

// RC-DRAG-HANDLE-1.5, RC-LIST-ROW-3.5: a row held at the edge scrolls the page around a list that
// has no height of its own.
#[test]
fn a_row_held_at_the_edge_scrolls_the_page_around_the_list() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(400.0, 300.0))
        .build_ui_state(
            |ui, offset: &mut f32| {
                let entries: Vec<ListViewEntry> = (1..=40)
                    .map(|n| ListViewItem::new(format!("{n}"), format!("Row {n}")).into())
                    .collect();
                *offset = egui::ScrollArea::vertical()
                    .max_height(200.0)
                    .show(ui, |ui| {
                        ui.set_max_height(3000.0);
                        ListView::new("numbered")
                            .reorder(Some(DragTrigger::Row))
                            .show(ui, &entries, &mut BTreeSet::new(), |_, _| ());
                    })
                    .state
                    .clamped_offset()
                    .y;
            },
            0.0,
        );
    harness.run();
    let from = harness.rect_of(Role::Row, "Row 2").center();
    harness.event(Event::PointerMoved(from));
    harness.step();
    harness.event(primary(from, true));
    harness.step();
    let edge = pos2(from.x, 204.0);
    harness.event(Event::PointerMoved(edge));
    harness.run_steps(120);
    assert!(*harness.state() > 100.0, "scrolled {}", harness.state());
    harness.event(primary(edge, false));
    harness.run();
}

// RC-LIST-ROW-3.3: with either behavior a Shift range replaces the last one and keeps the other
// selected rows, a deselected row leaves its start, typing a capital never extends, and Escape
// clears the selection and leaves the row its focus.
#[test]
fn ranges_keep_the_other_rows_and_escape_clears() {
    for behavior in [SelectionBehavior::Toggle, SelectionBehavior::Replace] {
        let configure: fn(ListView) -> ListView = match behavior {
            SelectionBehavior::Toggle => |list| list.selection_mode(SelectionMode::Multiple),
            SelectionBehavior::Replace => |list| {
                list.selection_mode(SelectionMode::Multiple)
                    .selection_behavior(SelectionBehavior::Replace)
            },
        };
        let mut harness = numbered(6, configure);
        let press = |harness: &mut Harness<'_, BTreeSet<String>>, row: &str, modifiers| {
            harness
                .get_by_role_and_label(Role::Row, row)
                .click_modifiers(modifiers);
            harness.run();
        };
        press(&mut harness, "Row 1", Modifiers::NONE);
        press(&mut harness, "Row 3", Modifiers::COMMAND);
        press(&mut harness, "Row 5", Modifiers::SHIFT);
        assert_eq!(chosen(&harness), ["1", "3", "4", "5"], "{behavior:?}");
        press(&mut harness, "Row 4", Modifiers::SHIFT);
        assert_eq!(chosen(&harness), ["1", "3", "4"], "{behavior:?}");
        press(&mut harness, "Row 1", Modifiers::COMMAND);
        harness.press_with(Modifiers::SHIFT, Key::ArrowDown).run();
        assert_eq!(chosen(&harness), ["2", "3"], "{behavior:?}");
        harness.press(Key::Escape).run();
        assert!(harness.state().is_empty(), "{behavior:?}");
        assert!(harness.has_focus(Role::Row, "Row 2"), "{behavior:?}");
        harness.key_down_modifiers(Modifiers::SHIFT, Key::R);
        harness.event(egui::Event::Text("R".to_owned()));
        harness.run();
        assert!(harness.state().len() < 2, "{behavior:?}: typing extends");
    }
}

// RC-LIST-ROW-3.3: the last row of a list that keeps one stays selected through Escape too.
#[test]
fn escape_keeps_the_last_row_of_a_list_that_needs_one() {
    let mut harness = numbered(3, |list| {
        list.selection_mode(SelectionMode::Multiple)
            .disallow_empty_selection(true)
    });
    harness.click(Role::Row, "Row 1").run();
    harness.press(Key::Escape).run();
    assert_eq!(chosen(&harness), ["1"]);
}

// RC-LIST-ROW-2.4: the title of a row in the usual size is the page's text, not a control's.
#[test]
fn a_row_title_takes_the_page_text_size() {
    let mut harness = Harness::new_ui(|ui| {
        List::new("files").show(ui, |list| {
            list.row(ListRow::new("report", "Report.pdf").meta("Updated yesterday"));
        });
    });
    harness.run();
    let tokens = rusty_theme::Theme::of_ctx(&harness.ctx).tokens;
    let title = crate::drawing::painted_text(&harness, "Report.pdf");
    assert_eq!(title.format.font_id.size, tokens.font_size);
    let meta = crate::drawing::painted_text(&harness, "Updated yesterday");
    assert_eq!(meta.format.font_id.size, tokens.font_size_sm);
}

// RC-LIST-ROW-3.3: with single selection a set that holds more, as one kept from several, shows its
// first key, reports nothing, and the next pick is the whole selection.
#[test]
fn a_single_selection_shows_one_row_of_a_larger_set() {
    let names = ["Apples", "Beans", "Corn"];
    let all: BTreeSet<String> = names.iter().map(|name| (*name).to_owned()).collect();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(400.0, 700.0))
        .build_ui_state(
            move |ui, sets: &mut [BTreeSet<String>; 4]| {
                let [list, tree, cards, tags] = sets;
                let entries: Vec<ListViewEntry<'_>> = names
                    .iter()
                    .map(|name| ListViewItem::new(*name, *name).into())
                    .collect();
                let _ = ListView::new("list")
                    .label("List")
                    .selection_mode(SelectionMode::Single)
                    .show(ui, &entries, list, |_, _| {});
                let nodes: Vec<rusty_components::TreeNode> = names
                    .iter()
                    .map(|name| rusty_components::TreeNode::new(*name, *name))
                    .collect();
                let mut state = rusty_components::TreeState {
                    selected: tree.clone(),
                    ..rusty_components::TreeState::default()
                };
                let _ = rusty_components::Tree::new("tree", "Tree")
                    .selection_mode(SelectionMode::Single)
                    .show(ui, &nodes, &mut state, |_, _| {});
                *tree = state.selected;
                let items = names.map(|name| rusty_components::CardGridItem::new(name, name));
                let _ = rusty_components::CardGrid::new("cards")
                    .label("Cards")
                    .selection_mode(SelectionMode::Single)
                    .show(ui, &items, cards, |ui, _, _| {
                        ui.label("bed");
                    });
                let shown = names.map(|name| rusty_components::Tag::new(name, name));
                let _ = rusty_components::TagGroup::new("Tags")
                    .selection_mode(SelectionMode::Single)
                    .show(ui, &shown, tags);
            },
            [all.clone(), all.clone(), all.clone(), all.clone()],
        );
    harness.run();
    let selected = |harness: &Harness<'_, _>, role| {
        harness
            .query_all_by_role(role)
            .filter(|node| node.accesskit_node().is_selected() == Some(true))
            .count()
    };
    assert_eq!(selected(&harness, Role::Row), 3, "a list, a grid, tags");
    assert_eq!(selected(&harness, Role::TreeItem), 1);
    assert_eq!(
        *harness.state(),
        [all.clone(), all.clone(), all.clone(), all]
    );
    harness.click(Role::TreeItem, "Beans").run();
    assert_eq!(harness.state()[1], BTreeSet::from(["Beans".to_owned()]));
}

// RC-LIST-ROW-3.6: beside a page, in a row that grows with its content, a list shows every row.
#[test]
fn a_list_in_a_row_takes_its_full_height() {
    let entries: Vec<ListViewEntry> = (1..=20)
        .map(|n| ListViewItem::new(format!("{n}"), format!("Row {n}")).into())
        .collect();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 1200.0))
        .build_ui_state(
            move |ui, selection: &mut BTreeSet<String>| {
                ui.horizontal_top(|ui| {
                    ui.allocate_ui(egui::vec2(200.0, 0.0), |ui| {
                        ListView::new("side").show(ui, &entries, selection, |_, _| ());
                    });
                    ui.label("Page");
                });
            },
            BTreeSet::new(),
        );
    harness.run();
    let first = harness.rect_of(Role::Row, "Row 1");
    let last = harness.rect_of(Role::Row, "Row 20");
    let clip = harness
        .output()
        .shapes
        .iter()
        .filter(|clipped| clipped.clip_rect.contains(first.center()))
        .map(|clipped| clipped.clip_rect.bottom())
        .fold(f32::INFINITY, f32::min);
    assert!(clip >= last.bottom() - 0.5, "cut at {clip}: {last:?}");
}

// RC-LIST-ROW-1.6: a loading list shows the progress cursor over its rows, those with a command
// too, and leaves the pointer alone elsewhere in the window.
#[test]
fn a_loading_list_changes_the_cursor_over_itself_only() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 300.0))
        .build_ui(|ui| {
            ui.set_max_width(300.0);
            let _ = List::new("rows")
                .label("Rows")
                .loading(Some(ListLoading::Loading))
                .show(ui, |list| {
                    list.row(ListRow::new("open", "Open").action());
                    list.row(ListRow::new("plain", "Plain"));
                });
        });
    harness.step();
    let mut cursor = |at: egui::Pos2| {
        harness.event(Event::PointerMoved(at));
        harness.run_steps(2);
        harness.output().platform_output.cursor_icon
    };
    assert_eq!(cursor(pos2(500.0, 200.0)), egui::CursorIcon::Default);
    let open = cursor(pos2(100.0, 20.0));
    assert_eq!(open, egui::CursorIcon::Progress, "over a command");
    let plain = harness.rect_of_label("Plain").center();
    harness.event(Event::PointerMoved(plain));
    harness.run_steps(2);
    let over = harness.output().platform_output.cursor_icon;
    assert_eq!(over, egui::CursorIcon::Progress, "over a plain row");
}

// RC-LIST-ROW-2.10: an outlined row stands in a bordered box, a muted one on a faint fill, a plain
// one on neither.
#[test]
fn row_variants_draw_their_box() {
    use rusty_components::RowVariant;
    let mut harness = Harness::new_ui(|ui| {
        let _ = List::new("variants").show(ui, |list| {
            for (key, variant) in [
                ("Plain", RowVariant::Default),
                ("Outlined", RowVariant::Outline),
                ("Muted", RowVariant::Muted),
            ] {
                list.row(ListRow::new(key, key).variant(variant));
            }
        });
    });
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let faint =
        rusty_components::Theme::mix(theme.surface(), theme.text(), theme.tokens.tint_subtle);
    let rects = crate::drawing::painted_rects(&harness.output().shapes);
    let around = |name: &str| {
        let text = crate::drawing::assert_painted(&harness, name).center();
        let boxes = rects.iter().filter(|rect| rect.rect.height() < 60.0);
        let boxes = boxes.filter(|rect| rect.rect.contains(text));
        (
            boxes
                .clone()
                .any(|rect| rect.stroke == egui::Stroke::new(1.0, theme.border())),
            boxes.clone().any(|rect| rect.fill == faint),
        )
    };
    assert_eq!(around("Plain"), (false, false));
    assert_eq!(around("Outlined"), (true, false));
    assert_eq!(around("Muted"), (false, true));
}
