//! Behaviour of the board, driven through its accessibility tree by role and label, with keys and
//! pointer drags as a user would. The harness state owns the cards and applies each move, as an
//! owner does.

use egui::{Event, Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Board, BoardCell, BoardColumn, BoardColumnMove, BoardLane, BoardMove, BoardPosition,
    apply_board_move, apply_column_move,
};

use super::support::{Drive as _, drag, primary, wheel_event};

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
    harness.click(Role::Row, "Pick pears").run();
    assert_eq!(harness.state().actions, vec!["pears".to_owned()]);
    harness.focus(Role::Row, "Pick apples").run();
    harness.press(Key::ArrowDown).run();
    harness.run();
    assert!(harness.has_focus(Role::Row, "Pick pears"));
    harness.press(Key::End).run();
    harness.run();
    assert!(harness.has_focus(Role::Row, "Pick plums"));
    harness.press(Key::Enter).run();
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
    harness.focus(Role::Row, "Pick apples").run();
    harness.press_with(Modifiers::ALT, Key::ArrowDown).run();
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
    assert!(harness.has_focus(Role::Row, "Pick apples"));
    // To the same place in the next column, or its end.
    harness.press_with(Modifiers::ALT, Key::ArrowRight).run();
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
    assert!(harness.has_focus(Role::Row, "Pick apples"));
    // At the top, Alt+Up moves nothing.
    harness.press_with(Modifiers::ALT, Key::ArrowUp).run();
    let count = harness.state().moves.len();
    harness.press_with(Modifiers::ALT, Key::ArrowUp).run();
    assert_eq!(harness.state().moves.len(), count);
}

#[test]
fn dragging_a_card_drops_it_beside_another_or_in_an_empty_cell() {
    // RC-BOARD-2.2
    let mut harness = board(desk());
    harness.run();
    let from = harness.rect_of(Role::Row, "Pick plums").center();
    let target = harness.rect_of(Role::Row, "Pick figs");
    drag(
        &mut harness,
        from,
        egui::pos2(target.center().x, target.min.y + 4.0),
        4,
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
    let empty = harness.rect_of(Role::Grid, "Done");
    let from = harness.rect_of(Role::Row, "Pick apples").center();
    drag(
        &mut harness,
        from,
        egui::pos2(empty.center().x, empty.min.y + 20.0),
        4,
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
    let pears = harness.rect_of(Role::Row, "Pick pears");
    drag(
        &mut harness,
        pears.center(),
        pears.center() + egui::vec2(0.0, 6.0),
        4,
    );
    assert_eq!(harness.state().moves.len(), count);
}

#[test]
fn column_handles_move_columns_by_key() {
    // RC-BOARD-3.2
    let mut harness = board(desk());
    harness.run();
    harness.focus(Role::Button, "Move column To do").run();
    harness.press_with(Modifiers::ALT, Key::ArrowRight).run();
    harness.run();
    let ids: Vec<&str> = harness
        .state()
        .columns
        .iter()
        .map(|column| column.id.as_str())
        .collect();
    assert_eq!(ids, vec!["doing", "todo", "done"]);
    assert!(harness.has_focus(Role::Button, "Move column To do"));
    harness.focus(Role::Button, "Move column Done").run();
    harness.press_with(Modifiers::ALT, Key::ArrowRight).run();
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
    harness.click(Role::Button, "Collapse To do").run();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Expand To do");
    // A collapsed column keeps its cards, and its cells add nothing.
    harness.get_by_role_and_label(Role::Row, "Pick apples");
    assert_eq!(harness.get_all_by_label("Add card").count(), 4);
    harness.click(Role::Button, "Collapse Work").run();
    harness.run();
    assert!(!harness.shows(Role::Row, "Pick figs"));
    assert_eq!(harness.state().collapses, 2);
}

// RC-FOCUS-3.1, 3.2
#[test]
fn only_the_primary_button_moves_a_card() {
    super::drags::assert_only_the_primary_button_drags(
        "board",
        || board(desk()),
        |harness| {
            let rect = |label| harness.rect_of(Role::Row, label);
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
    super::first_frame::assert_stands_from_its_first_frame("Board", &mut board(desk()));
}

#[test]
fn a_card_held_at_the_edge_scrolls_to_the_columns_out_of_view() {
    // RC-BOARD-2.2, RC-DRAG-HANDLE-1.5
    let mut harness = board(desk());
    harness.set_size(egui::vec2(400.0, 600.0));
    harness.run();
    let from = harness.rect_of(Role::Row, "Pick plums").center();
    let edge = egui::pos2(390.0, from.y);
    harness.event(Event::PointerMoved(from));
    harness.step();
    harness.event(primary(from, true));
    harness.step();
    harness.event(Event::PointerMoved(edge));
    for _ in 0..120 {
        harness.step();
    }
    harness.event(primary(edge, false));
    harness.run();
    let moved: Vec<&str> = harness
        .state()
        .moves
        .iter()
        .map(|moved| moved.column.as_str())
        .collect();
    assert_eq!(moved, ["done"]);
}

/// A board of 30 cards in one column with a list of its own after it, both in host scroll areas
/// when `inside` is set, else only the list. The state is the offsets of the two areas and the
/// moves.
fn tall_board(inside: bool) -> Harness<'static, (f32, f32, Vec<BoardMove>)> {
    let columns = [BoardColumn::new("todo", "To do")];
    let cards: Vec<String> = (0..30).map(|n| format!("card {n}")).collect();
    Harness::builder()
        .with_size(egui::vec2(400.0, 600.0))
        .build_ui_state(
            move |ui, state: &mut (f32, f32, Vec<BoardMove>)| {
                let mut draw = |ui: &mut egui::Ui, height: f32| {
                    ui.set_max_height(height);
                    let response = Board::new(
                        "Chores",
                        &columns,
                        &cards,
                        |card: &String| card.clone(),
                        |_: &String| "todo".to_owned(),
                    )
                    .reorder(true)
                    .show(ui, |ui, card, _| {
                        ui.label(card.as_str());
                    });
                    state.2.extend(response.moved);
                };
                if inside {
                    state.0 = egui::ScrollArea::vertical()
                        .id_salt("host")
                        .max_height(300.0)
                        .show(ui, |ui| draw(ui, 300.0))
                        .state
                        .clamped_offset()
                        .y;
                } else {
                    let place =
                        egui::Rect::from_min_size(ui.cursor().min, egui::vec2(380.0, 300.0));
                    ui.scope_builder(egui::UiBuilder::new().max_rect(place), |ui| {
                        ui.set_clip_rect(place);
                        draw(ui, 300.0);
                    });
                }
                let place =
                    egui::Rect::from_min_size(egui::pos2(8.0, 400.0), egui::vec2(380.0, 150.0));
                ui.scope_builder(egui::UiBuilder::new().max_rect(place), |ui| {
                    state.1 = egui::ScrollArea::vertical()
                        .id_salt("other")
                        .max_height(150.0)
                        .show(ui, |ui| ui.allocate_space(egui::vec2(100.0, 2000.0)))
                        .state
                        .clamped_offset()
                        .y;
                });
            },
            (0.0, 0.0, Vec::new()),
        )
}

#[test]
fn a_card_held_at_the_edge_scrolls_the_host_around_the_board() {
    // RC-DRAG-HANDLE-1.5
    for inside in [true, false] {
        let mut harness = tall_board(inside);
        harness.run();
        let from = harness.rect_of(Role::Row, "card 1").center();
        harness.event(Event::PointerMoved(from));
        harness.step();
        harness.event(primary(from, true));
        harness.step();
        let edge = egui::pos2(from.x, 300.0);
        harness.event(Event::PointerMoved(edge));
        for _ in 0..200 {
            harness.step();
        }
        let (host, other, _) = harness.state();
        assert!(other.abs() < 0.1, "another area stays: {other}");
        if !inside {
            continue;
        }
        assert!(*host > 200.0, "the host scrolled: {host}");
        harness.event(primary(edge, false));
        harness.run();
        let moves = &harness.state().2;
        assert_eq!(moves.len(), 1);
        assert_eq!(moves[0].key, "card 1");
        assert_eq!(moves[0].target.as_deref(), Some("card 29"));
        // And back up, from where the reader finds the last cards: the focus on the moved card
        // has the page show it.
        harness.event(wheel_event(egui::vec2(0.0, -5000.0)));
        harness.run_steps(30);
        let from = harness.rect_of(Role::Row, "card 28").center();
        harness.event(Event::PointerMoved(from));
        harness.step();
        harness.event(primary(from, true));
        harness.step();
        harness.event(Event::PointerMoved(egui::pos2(from.x, 10.0)));
        for _ in 0..200 {
            harness.step();
        }
        let host = harness.state().0;
        assert!(host < 5.0, "the start came back: {host}");
    }
}

fn focused(harness: &Harness<'_, Desk>, card: &str) -> bool {
    harness.has_focus(Role::Row, &format!("Pick {card}"))
}

#[test]
fn a_press_or_a_drop_gives_a_card_focus_for_its_keys() {
    // RC-BOARD-4.1
    let mut harness = board(desk());
    harness.run();
    harness.click(Role::Row, "Pick pears").run();
    assert!(focused(&harness, "pears"));
    harness.press_with(Modifiers::ALT, Key::ArrowDown).run();
    assert_eq!(
        harness
            .state()
            .moves
            .last()
            .map(|moved| moved.target.clone()),
        Some(Some("plums".to_owned()))
    );
    // A dropped card takes focus where it lands.
    let from = harness.rect_of(Role::Row, "Pick apples").center();
    let target = harness.rect_of(Role::Row, "Pick figs");
    drag(
        &mut harness,
        from,
        egui::pos2(target.center().x, target.min.y + 4.0),
        4,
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
    harness.focus(Role::Row, "Pick apples").run();
    harness.press(Key::ArrowDown).run();
    assert!(focused(&harness, "pears"));
    harness.state_mut().cards.retain(|card| card.id != "pears");
    harness.run();
    assert!(focused(&harness, "plums"), "the card that took its place");
    harness.state_mut().cards.retain(|card| card.id != "plums");
    harness.run();
    assert!(focused(&harness, "apples"), "the last card of the cell");
    // Focus elsewhere stays there.
    harness.focus(Role::Button, "Collapse Doing").run();
    harness.state_mut().cards.retain(|card| card.id != "apples");
    harness.run();
    assert!(harness.has_focus(Role::Button, "Collapse Doing"));
}

#[test]
fn cards_sort_into_cells_in_item_order() {
    // RC-BOARD-2.1
    let mut harness = board(desk());
    harness.run();
    let top = |card: &str| harness.rect_of(Role::Row, &format!("Pick {card}")).top();
    let todo = harness.rect_of(Role::Grid, "To do");
    let doing = harness.rect_of(Role::Grid, "Doing");
    for card in ["apples", "pears", "plums"] {
        assert!(todo.contains(harness.rect_of(Role::Row, &format!("Pick {card}")).center()));
    }
    for card in ["figs", "limes"] {
        assert!(doing.contains(harness.rect_of(Role::Row, &format!("Pick {card}")).center()));
    }
    assert!(top("apples") < top("pears") && top("pears") < top("plums"));
    assert!(top("figs") < top("limes"));

    let mut desk = desk();
    desk.lanes = true;
    let mut harness = board(desk);
    harness.run();
    let top = |card: &str| harness.rect_of(Role::Row, &format!("Pick {card}")).top();
    // Home's cells come before Work's, each keeping the items' order.
    assert!(top("apples") < top("pears") && top("pears") < top("plums"));
    assert!(top("limes") < top("figs"), "limes is Home's, figs Work's");
}

/// A board whose columns carry icons and actions, and lanes an icon.
fn decorated() -> Harness<'static, Desk> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1100.0, 800.0))
        .build_ui_state(
            |ui, desk: &mut Desk| {
                let lanes = [BoardLane::new("home", "Home").icon(rusty_components::Glyph::Star)];
                let _ = Board::new(
                    "Chores",
                    &desk.columns,
                    &desk.cards,
                    |card: &Card| card.id.to_owned(),
                    |card: &Card| card.column.clone(),
                )
                .text(|card: &Card| format!("Pick {}", card.id))
                .lanes(&lanes, |_| "home".to_owned())
                .column_actions(|ui, column| {
                    if ui
                        .add(rusty_components::Button::new(format!(
                            "Sort {}",
                            column.title
                        )))
                        .clicked()
                    {
                        desk.actions.push(column.id.clone());
                    }
                })
                .show(ui, |ui, card, _| {
                    ui.label(card.id);
                });
            },
            {
                let mut desk = desk();
                desk.columns = vec![
                    BoardColumn::new("todo", "To do").icon(rusty_components::Glyph::Star),
                    BoardColumn::new("doing", "Doing"),
                ];
                desk
            },
        );
    harness.run();
    harness
}

#[test]
fn column_actions_end_the_open_headers() {
    // RC-BOARD-1.9
    let mut harness = decorated();
    let sort = harness.rect_of(Role::Button, "Sort To do");
    let title = harness.rect_of(Role::Label, "To do");
    let count = harness.rect_of_label("3 cards");
    assert!(title.right() <= count.left() && count.right() <= sort.left());
    assert!(
        (sort.center().y - title.center().y).abs() < 2.0,
        "on the header row"
    );
    assert!(harness.shows(Role::Button, "Sort Doing"));
    harness.click(Role::Button, "Sort Doing").run();
    assert_eq!(harness.state().actions, ["doing"]);
}

/// Each solid color a shape paints, with the shape's box.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "an egui enum: only the named variants act here, and egui adds more"
)]
fn colors(shape: &egui::Shape, found: &mut Vec<(egui::Color32, egui::Rect)>) {
    match shape {
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| colors(shape, found)),
        egui::Shape::Path(path) => {
            if let egui::epaint::ColorMode::Solid(color) = path.stroke.color {
                found.push((color, shape.visual_bounding_rect()));
            }
            found.push((path.fill, shape.visual_bounding_rect()));
        }
        egui::Shape::Mesh(mesh) => {
            if let Some(vertex) = mesh.vertices.first() {
                found.push((vertex.color, shape.visual_bounding_rect()));
            }
        }
        egui::Shape::Circle(circle) => {
            found.push((circle.fill, shape.visual_bounding_rect()));
            found.push((circle.stroke.color, shape.visual_bounding_rect()));
        }
        egui::Shape::LineSegment { stroke, .. } => {
            found.push((stroke.color, shape.visual_bounding_rect()));
        }
        _ => {}
    }
}

/// The muted shapes painted between `from` and `to` on the row of `row`.
fn muted_between(harness: &Harness<'_, Desk>, from: f32, to: f32, row: egui::Rect) -> usize {
    let muted = rusty_components::Theme::of_ctx(&harness.ctx).muted();
    let mut found = Vec::new();
    for clipped in &harness.output().shapes {
        colors(&clipped.shape, &mut found);
    }
    found
        .iter()
        .filter(|(color, rect)| {
            *color == muted
                && rect.left() >= from - 0.5
                && rect.right() <= to + 0.5
                && rect.center().y > row.top()
                && rect.center().y < row.bottom()
        })
        .count()
}

#[test]
fn column_and_lane_icons_sit_between_toggle_and_title() {
    // RC-BOARD-1.10
    let harness = decorated();
    let toggle = harness.rect_of(Role::Button, "Collapse To do");
    let title = harness.rect_of(Role::Label, "To do");
    assert!(muted_between(&harness, toggle.right(), title.left(), title) > 0);
    let plain_toggle = harness.rect_of(Role::Button, "Collapse Doing");
    let plain_title = harness.rect_of(Role::Label, "Doing");
    assert_eq!(
        muted_between(
            &harness,
            plain_toggle.right(),
            plain_title.left(),
            plain_title
        ),
        0,
        "a column without an icon draws none"
    );
    assert!(title.left() - toggle.right() > plain_title.left() - plain_toggle.right() + 10.0);
    let lane_toggle = harness.rect_of(Role::Button, "Collapse Home");
    let lane_title = harness.rect_of(Role::Label, "Home");
    assert!(muted_between(&harness, lane_toggle.right(), lane_title.left(), lane_title) > 0);
}

#[test]
fn dragging_a_column_handle_onto_a_header_moves_it() {
    // RC-BOARD-3.1
    let mut harness = board(desk());
    harness.run();
    let handle = harness.rect_of(Role::Button, "Move column To do").center();
    let done = harness.rect_of(Role::Button, "Move column Done").center();
    drag(&mut harness, handle, done + egui::vec2(20.0, 0.0), 4);
    assert_eq!(
        harness.state().column_moves,
        vec![BoardColumnMove {
            key: "todo".to_owned(),
            target: "done".to_owned(),
            position: BoardPosition::After,
        }],
        "from the start side it lands after"
    );
    let handle = harness.rect_of(Role::Button, "Move column Done").center();
    let doing = harness.rect_of(Role::Button, "Move column Doing").center();
    drag(&mut harness, handle, doing + egui::vec2(20.0, 0.0), 4);
    assert_eq!(
        harness.state().column_moves.last(),
        Some(&BoardColumnMove {
            key: "done".to_owned(),
            target: "doing".to_owned(),
            position: BoardPosition::Before,
        }),
        "from the end side it lands before"
    );
}

#[test]
fn a_dragged_column_shows_its_landing_bar() {
    // RC-BOARD-3.1
    let mut harness = board(desk());
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let from = harness.rect_of(Role::Button, "Move column To do").center();
    let to = harness.rect_of(Role::Button, "Move column Done").center() + egui::vec2(20.0, 0.0);
    harness.event(Event::PointerMoved(from));
    harness.run();
    harness.event(primary(from, true));
    harness.run();
    for step in 1..=4 {
        harness.event(Event::PointerMoved(
            from + (to - from) * (step as f32 / 4.0),
        ));
        harness.run();
    }
    let bars: Vec<egui::Rect> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Rect(rect) = &clipped.shape
                && rect.fill == theme.accent()
            {
                Some(rect.rect)
            } else {
                None
            }
        })
        .filter(|rect| (rect.width() - 3.0).abs() < 0.01)
        .collect();
    let done = harness.rect_of(Role::Grid, "Done");
    assert!(
        bars.iter()
            .any(|bar| (bar.right() - done.right()).abs() < 2.0),
        "no accent bar on Done's end side: {bars:?}"
    );
    harness.event(primary(to, false));
    harness.run();
}

// RC-FOCUS-3.3: a card or a column let go while the board is not drawn stays where it was, also
// after the next click.
#[test]
fn a_drag_let_go_unseen_moves_nothing() {
    super::drags::assert_a_drag_let_go_unseen_is_over(
        "card",
        || board(desk()),
        |harness| {
            let rect = |label| harness.rect_of(Role::Row, label);
            (rect("Pick plums").center(), rect("Pick figs").center())
        },
        |harness| format!("{:?}", harness.state().moves),
    );
    super::drags::assert_a_drag_let_go_unseen_is_over(
        "column",
        || board(desk()),
        |harness| {
            let title = |label| harness.rect_of_label(label).center();
            (title("Move column To do"), title("Move column Done"))
        },
        |harness| format!("{:?}", harness.state().column_moves),
    );
}

// RC-BOARD-1.1: a card scrolled out of view costs no shapes, and is still there for a screen
// reader.
#[test]
fn only_the_cards_in_view_draw_their_frames() {
    let drawn = |count: usize| {
        let columns = [BoardColumn::new("todo", "To do")];
        let cards: Vec<usize> = (0..count).collect();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(400.0, 400.0))
            .build_ui(move |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let _ = Board::new(
                        "Chores",
                        &columns,
                        &cards,
                        ToString::to_string,
                        |_: &usize| "todo".to_owned(),
                    )
                    .text(|card: &usize| format!("Pick {card}"))
                    .reorder(true)
                    .show(ui, |ui, card, _| {
                        ui.label(format!("Card {card}"));
                    });
                });
            });
        harness.run();
        let last = format!("Card {}", count - 1);
        harness.get_by_label(&last);
        harness.output().shapes.len()
    };
    assert_eq!(drawn(60), drawn(240));
}

// RC-BOARD-1.2: a column's count reads its number of cards, its limit, and that it is over it.
#[test]
fn a_columns_count_reads_its_limit() {
    let mut state = desk();
    if let Some(done) = state.columns.last_mut() {
        *done = BoardColumn::new("done", "Done").limit(5);
    }
    let mut harness = board(state);
    harness.run();
    for text in [
        "3 cards",
        "2 cards, over the limit of 1",
        "0 cards, limit 5",
    ] {
        assert!(
            harness.query_all_by_label_contains(text).next().is_some(),
            "{text}"
        );
    }
}

// RC-BOARD-1.4, RC-FOCUS-1.5: a column's toggle keeps the focus as the column collapses and
// opens, by either key.
#[test]
fn a_column_toggle_keeps_the_focus() {
    for key in [Key::Enter, Key::Space] {
        let mut harness = board(desk());
        harness.run();
        harness.focus(Role::Button, "Collapse To do").run();
        harness.press(key).run();
        assert!(harness.has_focus(Role::Button, "Expand To do"), "{key:?}");
        harness.press(key).run();
        assert!(harness.has_focus(Role::Button, "Collapse To do"), "{key:?}");
        assert_eq!(harness.state().collapses, 2);
    }
}

// RC-BOARD-3.2, 1.4: a collapsed column moves by key again and again, and tells its title and
// count.
#[test]
fn a_collapsed_column_moves_by_key_and_tells_its_count() {
    let mut harness = board(desk());
    harness.run();
    harness.click(Role::Button, "Collapse Doing").run();
    let toggle = harness.get_by_role_and_label(Role::Button, "Expand Doing");
    let told = toggle.accesskit_node().description().unwrap_or_default();
    assert!(
        told.starts_with("Doing, 2 ") && told.contains('1'),
        "{told}"
    );
    harness.focus(Role::Button, "Expand Doing").run();
    harness.press_with(Modifiers::ALT, Key::ArrowLeft).run();
    assert!(harness.has_focus(Role::Button, "Expand Doing"));
    harness.press_with(Modifiers::ALT, Key::ArrowRight).run();
    harness.press_with(Modifiers::ALT, Key::ArrowRight).run();
    assert!(harness.has_focus(Role::Button, "Expand Doing"));
    assert_eq!(harness.state().column_moves.len(), 3);
}

// RC-BOARD-1.3: a lane's count stands at the end of its header, whatever its title.
#[test]
fn lane_counts_stand_at_the_end_of_the_line() {
    let mut desk = desk();
    desk.lanes = true;
    desk.cards.push(card("dates", "done", "work"));
    let mut harness = board(desk);
    harness.run();
    let counts: Vec<egui::Rect> = harness
        .query_all_by_role_and_label(Role::Label, "3 cards")
        .map(|node| node.rect())
        .collect();
    let toggle = harness.rect_of(Role::Button, "Collapse Home");
    assert_eq!(counts.len(), 3, "a column and the two lanes: {counts:?}");
    let ends = counts
        .iter()
        .filter(|rect| (rect.right() - toggle.left() - 400.0).abs() < 4.0);
    assert_eq!(ends.count(), 2, "{counts:?} {toggle:?}");
}

// RC-BOARD-3.1: a column dragged toward the start shows its bar on the start side of the target,
// and its own header fades while it is dragged.
#[test]
fn a_column_dragged_back_fades_and_shows_its_bar_before() {
    let mut harness = board(desk());
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let title_alpha = |harness: &Harness<'_, _>| {
        let texts = super::drawing::painted_texts(harness);
        let mut title = texts.iter().filter(|text| text.text == "Done");
        title.next().map(|title| title.color.a())
    };
    assert_eq!(title_alpha(&harness), Some(255));
    let from = harness.rect_of(Role::Button, "Move column Done").center();
    let to = harness.rect_of(Role::Button, "Move column Doing").center() + egui::vec2(20.0, 0.0);
    harness.event(Event::PointerMoved(from));
    harness.run();
    harness.event(primary(from, true));
    harness.run();
    for step in 1..=4 {
        let at = from + (to - from) * (step as f32 / 4.0);
        harness.event(Event::PointerMoved(at));
        harness.run();
    }
    let mut bars = super::drawing::fills_in(&harness, theme.accent());
    bars.retain(|bar| (bar.width() - 3.0).abs() < 0.01);
    let doing = harness.rect_of(Role::Grid, "Doing");
    assert!(
        matches!(bars[..], [bar] if (bar.left() - doing.left()).abs() < 2.0),
        "one bar on Doing's start side {doing:?}: {bars:?}"
    );
    let faded = title_alpha(&harness).map(f32::from);
    let expected = 255.0 * theme.tokens.dragging_opacity;
    assert!(
        faded.is_some_and(|alpha| (alpha - expected).abs() < 2.0),
        "{faded:?} for {expected}"
    );
    let frame = theme
        .surface()
        .gamma_multiply(theme.tokens.dragging_opacity);
    assert_ne!(super::drawing::fills_in(&harness, frame), []);
    harness.event(primary(to, false));
    harness.run();
}
