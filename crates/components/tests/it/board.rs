//! Behaviour of the board, driven through its accessibility tree by role and label, with keys and
//! pointer drags as a user would. The harness state owns the cards and applies each move, as an
//! owner does.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Role};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{
    Board, BoardCell, BoardColumn, BoardColumnMove, BoardLane, BoardMove, BoardPosition,
    apply_board_move, apply_column_move,
};

#[derive(Clone, Debug, PartialEq)]
struct Card {
    id: &'static str,
    column: String,
    lane: String,
}

fn card(id: &'static str, column: &str, lane: &str) -> Card {
    Card {
        id,
        column: column.to_owned(),
        lane: lane.to_owned(),
    }
}

struct Desk {
    columns: Vec<BoardColumn>,
    cards: Vec<Card>,
    lanes: bool,
    actions: Vec<String>,
    moves: Vec<BoardMove>,
    column_moves: Vec<BoardColumnMove>,
    added: Vec<BoardCell>,
    collapses: usize,
}

fn desk() -> Desk {
    Desk {
        columns: vec![
            BoardColumn::new("todo", "To do"),
            BoardColumn::new("doing", "Doing").limit(1),
            BoardColumn::new("done", "Done"),
        ],
        cards: vec![
            card("apples", "todo", "home"),
            card("pears", "todo", "home"),
            card("plums", "todo", "work"),
            card("figs", "doing", "work"),
            card("limes", "doing", "home"),
        ],
        lanes: false,
        actions: Vec::new(),
        moves: Vec::new(),
        column_moves: Vec::new(),
        added: Vec::new(),
        collapses: 0,
    }
}

fn board(desk: Desk) -> Harness<'static, Desk> {
    Harness::builder()
        .with_size(egui::vec2(1100.0, 800.0))
        .build_ui_state(
            |ui, desk: &mut Desk| {
                let lanes = [
                    BoardLane::new("home", "Home"),
                    BoardLane::new("work", "Work"),
                ];
                let mut board = Board::new(
                    "Chores",
                    &desk.columns,
                    &desk.cards,
                    |card: &Card| card.id.to_owned(),
                    |card: &Card| card.column.clone(),
                )
                .text(|card: &Card| format!("Pick {}", card.id))
                .reorder(true)
                .column_moves(true)
                .add_card(true);
                if desk.lanes {
                    board = board.lanes(&lanes, |card: &Card| card.lane.clone());
                }
                let response = board.show(ui, |ui, card, _| {
                    ui.label(card.id);
                });
                if let Some(id) = response.action {
                    desk.actions.push(id);
                }
                if let Some(moved) = response.moved {
                    desk.cards = apply_board_move(
                        &desk.cards,
                        &moved,
                        |card| card.id.to_owned(),
                        |card, column, lane| {
                            column.clone_into(&mut card.column);
                            if let Some(lane) = lane {
                                lane.clone_into(&mut card.lane);
                            }
                        },
                    );
                    desk.moves.push(moved);
                }
                if let Some(moved) = response.column_moved {
                    desk.columns = apply_column_move(&desk.columns, &moved);
                    desk.column_moves.push(moved);
                }
                if let Some(cell) = response.add_card {
                    desk.added.push(cell);
                }
                if response.collapsed_changed {
                    desk.collapses += 1;
                }
            },
            desk,
        )
}

fn order(harness: &Harness<'_, Desk>) -> Vec<(&'static str, String)> {
    harness
        .state()
        .cards
        .iter()
        .map(|card| (card.id, card.column.clone()))
        .collect()
}

#[test]
fn columns_cells_cards_and_counts_are_named() {
    // RC-BOARD-1.1, 1.2, 1.5, 1.6, 4.1
    let mut harness = board(desk());
    harness.run();
    harness.get_by_role_and_label(Role::Group, "Chores");
    harness.get_by_role_and_label(Role::Grid, "To do");
    harness.get_by_role_and_label(Role::Row, "Pick apples");
    harness.get_by_label("3 cards");
    harness.get_by_label("2 cards, over the limit of 1");
    harness.get_by_label("No cards");
    harness.get_by_role_and_label(Role::Button, "Collapse Doing");
    harness.get_by_role_and_label(Role::Button, "Move column Done");
    let adds = harness.get_all_by_label("Add card").count();
    assert_eq!(adds, 3);
    harness
        .get_all_by_label("Add card")
        .last()
        .expect("an add button")
        .click();
    harness.run();
    assert_eq!(
        harness.state().added,
        vec![BoardCell {
            column: "done".to_owned(),
            lane: None
        }]
    );
}

#[test]
fn presses_and_arrows_reach_every_card_of_a_cell() {
    // RC-BOARD-1.1, 4.1
    let mut harness = board(desk());
    harness.run();
    harness
        .get_by_role_and_label(Role::Row, "Pick pears")
        .click();
    harness.run();
    assert_eq!(harness.state().actions, vec!["pears".to_owned()]);
    harness
        .get_by_role_and_label(Role::Row, "Pick apples")
        .focus();
    harness.run();
    harness.key_press(Key::ArrowDown);
    harness.run();
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::Row, "Pick pears")
            .is_focused()
    );
    harness.key_press(Key::End);
    harness.run();
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::Row, "Pick plums")
            .is_focused()
    );
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(
        harness.state().actions,
        vec!["pears".to_owned(), "plums".to_owned()]
    );
}

#[test]
fn alt_arrows_move_a_card_and_keep_its_focus() {
    // RC-BOARD-2.3
    let mut harness = board(desk());
    harness.run();
    harness
        .get_by_role_and_label(Role::Row, "Pick apples")
        .focus();
    harness.run();
    harness.key_press_modifiers(Modifiers::ALT, Key::ArrowDown);
    harness.run();
    assert_eq!(
        harness.state().moves.last(),
        Some(&BoardMove {
            key: "apples".to_owned(),
            column: "todo".to_owned(),
            lane: None,
            target: Some("pears".to_owned()),
            position: BoardPosition::After,
        })
    );
    assert_eq!(order(&harness)[0].0, "pears");
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::Row, "Pick apples")
            .is_focused()
    );
    // To the same place in the next column, or its end.
    harness.key_press_modifiers(Modifiers::ALT, Key::ArrowRight);
    harness.run();
    harness.run();
    assert_eq!(
        harness
            .state()
            .moves
            .last()
            .map(|moved| (moved.target.clone(), moved.position)),
        Some((Some("limes".to_owned()), BoardPosition::Before))
    );
    assert!(order(&harness).contains(&("apples", "doing".to_owned())));
    assert!(
        harness
            .get_by_role_and_label(Role::Row, "Pick apples")
            .is_focused()
    );
    // At the top, Alt+Up moves nothing.
    harness.key_press_modifiers(Modifiers::ALT, Key::ArrowUp);
    harness.run();
    let count = harness.state().moves.len();
    harness.key_press_modifiers(Modifiers::ALT, Key::ArrowUp);
    harness.run();
    assert_eq!(harness.state().moves.len(), count);
}

fn press(harness: &mut Harness<'_, Desk>, at: Pos2, pressed: bool) {
    harness.event(Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
}

fn drag(harness: &mut Harness<'_, Desk>, from: Pos2, to: Pos2) {
    harness.event(Event::PointerMoved(from));
    harness.run();
    press(harness, from, true);
    harness.run();
    for step in 1..=4 {
        let t = step as f32 / 4.0;
        harness.event(Event::PointerMoved(from + (to - from) * t));
        harness.run();
    }
    press(harness, to, false);
    harness.run();
}

#[test]
fn dragging_a_card_drops_it_beside_another_or_in_an_empty_cell() {
    // RC-BOARD-2.2
    let mut harness = board(desk());
    harness.run();
    let from = harness
        .get_by_role_and_label(Role::Row, "Pick plums")
        .rect()
        .center();
    let target = harness.get_by_role_and_label(Role::Row, "Pick figs").rect();
    drag(
        &mut harness,
        from,
        egui::pos2(target.center().x, target.min.y + 4.0),
    );
    assert_eq!(
        harness.state().moves,
        vec![BoardMove {
            key: "plums".to_owned(),
            column: "doing".to_owned(),
            lane: None,
            target: Some("figs".to_owned()),
            position: BoardPosition::Before,
        }]
    );
    assert_eq!(
        harness.state().actions,
        Vec::<String>::new(),
        "a drop is no press"
    );
    let empty = harness.get_by_role_and_label(Role::Grid, "Done").rect();
    let from = harness
        .get_by_role_and_label(Role::Row, "Pick apples")
        .rect()
        .center();
    drag(
        &mut harness,
        from,
        egui::pos2(empty.center().x, empty.min.y + 20.0),
    );
    assert_eq!(
        harness
            .state()
            .moves
            .last()
            .map(|moved| (moved.column.clone(), moved.target.clone())),
        Some(("done".to_owned(), None))
    );
    // A drop that leaves the card where it is reports nothing.
    harness.run();
    let count = harness.state().moves.len();
    let pears = harness
        .get_by_role_and_label(Role::Row, "Pick pears")
        .rect();
    drag(
        &mut harness,
        pears.center(),
        pears.center() + egui::vec2(0.0, 6.0),
    );
    assert_eq!(harness.state().moves.len(), count);
}

#[test]
fn column_handles_move_columns_by_key() {
    // RC-BOARD-3.2
    let mut harness = board(desk());
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Move column To do")
        .focus();
    harness.run();
    harness.key_press_modifiers(Modifiers::ALT, Key::ArrowRight);
    harness.run();
    harness.run();
    let ids: Vec<&str> = harness
        .state()
        .columns
        .iter()
        .map(|column| column.id.as_str())
        .collect();
    assert_eq!(ids, vec!["doing", "todo", "done"]);
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Move column To do")
            .is_focused()
    );
    harness
        .get_by_role_and_label(Role::Button, "Move column Done")
        .focus();
    harness.run();
    harness.key_press_modifiers(Modifiers::ALT, Key::ArrowRight);
    harness.run();
    assert_eq!(
        harness.state().column_moves.len(),
        1,
        "the last column moves no further"
    );
}

#[test]
fn collapsing_keeps_cards_and_lanes_name_their_cells() {
    // RC-BOARD-1.3, 1.4
    let mut harness = board(Desk {
        lanes: true,
        ..desk()
    });
    harness.run();
    harness.get_by_role_and_label(Role::Group, "Work");
    harness.get_by_role_and_label(Role::Grid, "To do, Home");
    harness
        .get_by_role_and_label(Role::Button, "Collapse To do")
        .click();
    harness.run();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Expand To do");
    // A collapsed column keeps its cards, and its cells add nothing.
    harness.get_by_role_and_label(Role::Row, "Pick apples");
    assert_eq!(harness.get_all_by_label("Add card").count(), 4);
    harness
        .get_by_role_and_label(Role::Button, "Collapse Work")
        .click();
    harness.run();
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::Row, "Pick figs")
            .is_none()
    );
    assert_eq!(harness.state().collapses, 2);
}

// RC-FOCUS-3.1, 3.2
#[test]
fn only_the_primary_button_moves_a_card() {
    super::drags::only_the_primary_button_drags(
        "board",
        || board(desk()),
        |harness| {
            let rect = |label| harness.get_by_role_and_label(Role::Row, label).rect();
            let to = rect("Pick figs");
            let to = egui::pos2(to.center().x, to.min.y + 4.0);
            (rect("Pick plums").center(), to)
        },
        |harness| format!("{:?}", harness.state().moves),
    );
}

// RC-LAYOUT-4.1
#[test]
fn stands_in_its_place_from_the_first_frame() {
    super::first_frame::stands_from_its_first_frame("Board", &mut board(desk()));
}

#[test]
fn a_card_held_at_the_edge_scrolls_to_the_columns_out_of_view() {
    // RC-BOARD-2.2, RC-DRAG-HANDLE-1.5
    let mut harness = board(desk());
    harness.set_size(egui::vec2(400.0, 600.0));
    harness.run();
    let from = harness
        .get_by_role_and_label(Role::Row, "Pick plums")
        .rect()
        .center();
    let edge = egui::pos2(390.0, from.y);
    harness.event(Event::PointerMoved(from));
    harness.step();
    press(&mut harness, from, true);
    harness.step();
    harness.event(Event::PointerMoved(edge));
    for _ in 0..120 {
        harness.step();
    }
    press(&mut harness, edge, false);
    harness.run();
    let moved: Vec<&str> = harness
        .state()
        .moves
        .iter()
        .map(|moved| moved.column.as_str())
        .collect();
    assert_eq!(moved, ["done"]);
}

fn focused(harness: &Harness<'_, Desk>, card: &str) -> bool {
    harness
        .get_by_role_and_label(Role::Row, &format!("Pick {card}"))
        .is_focused()
}

#[test]
fn a_press_or_a_drop_gives_a_card_focus_for_its_keys() {
    // RC-BOARD-4.1
    let mut harness = board(desk());
    harness.run();
    harness
        .get_by_role_and_label(Role::Row, "Pick pears")
        .click();
    harness.run();
    assert!(focused(&harness, "pears"));
    harness.key_press_modifiers(Modifiers::ALT, Key::ArrowDown);
    harness.run();
    assert_eq!(
        harness
            .state()
            .moves
            .last()
            .map(|moved| moved.target.clone()),
        Some(Some("plums".to_owned()))
    );
    // A dropped card takes focus where it lands.
    let from = harness
        .get_by_role_and_label(Role::Row, "Pick apples")
        .rect()
        .center();
    let target = harness.get_by_role_and_label(Role::Row, "Pick figs").rect();
    drag(
        &mut harness,
        from,
        egui::pos2(target.center().x, target.min.y + 4.0),
    );
    harness.run();
    assert!(order(&harness).contains(&("apples", "doing".to_owned())));
    assert!(focused(&harness, "apples"));
}

#[test]
fn focus_moves_to_the_nearest_card_when_the_focused_one_goes() {
    // RC-BOARD-4.1
    let mut harness = board(desk());
    harness.run();
    harness
        .get_by_role_and_label(Role::Row, "Pick apples")
        .focus();
    harness.run();
    harness.key_press(Key::ArrowDown);
    harness.run();
    assert!(focused(&harness, "pears"));
    harness.state_mut().cards.retain(|card| card.id != "pears");
    harness.run();
    assert!(focused(&harness, "plums"), "the card that took its place");
    harness.state_mut().cards.retain(|card| card.id != "plums");
    harness.run();
    assert!(focused(&harness, "apples"), "the last card of the cell");
    // Focus elsewhere stays there.
    harness
        .get_by_role_and_label(Role::Button, "Collapse Doing")
        .focus();
    harness.run();
    harness.state_mut().cards.retain(|card| card.id != "apples");
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Collapse Doing")
            .is_focused()
    );
}
