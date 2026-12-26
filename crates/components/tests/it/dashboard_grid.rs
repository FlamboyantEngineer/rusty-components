//! Behaviour of the dashboard grid, driven through its accessibility tree by role and label, with
//! keys, pointer drags and menus as a user would. The harness state owns the layout, as an owner
//! does.

use egui::{Event, Key, Modifiers, PointerButton, Role};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{
    Announcer, DashboardGrid, DashboardItem, DashboardSpaceAction, DashboardTile,
    DashboardTileAction, DashboardTileMenuEntry, MenuEntry, Politeness,
};

use super::support::{Drive as _, button_event, drag, primary, right_click};

const ANNOUNCER: &str = "dashboard test announcer";

struct Desk {
    layout: Vec<DashboardItem>,
    items: Option<Vec<String>>,
    editing: bool,
    width: f32,
    changes: usize,
    removed: Vec<String>,
    actions: Vec<(String, String)>,
    space: Vec<DashboardSpaceAction>,
    reflowed: bool,
}

fn item(id: &str, x: u32, y: u32, w: u32, h: u32) -> DashboardItem {
    DashboardItem::new(id, x, y, w, h)
}

fn desk() -> Desk {
    Desk {
        layout: vec![
            item("a", 0, 0, 2, 1),
            item("b", 2, 0, 2, 1),
            item("c", 0, 1, 4, 1),
        ],
        items: None,
        editing: true,
        width: 400.0,
        changes: 0,
        removed: Vec::new(),
        actions: Vec::new(),
        space: Vec::new(),
        reflowed: false,
    }
}

fn grid(desk: Desk) -> Harness<'static, Desk> {
    Harness::builder()
        .with_size(egui::vec2(500.0, 400.0))
        .build_ui_state(
            |ui, desk: &mut Desk| {
                let announcer = Announcer::new(ANNOUNCER);
                let fallback = [item("d", 0, 0, 2, 1)];
                ui.set_width(desk.width);
                let names = desk.items.clone();
                let mut grid = DashboardGrid::new("Overview", &mut desk.layout)
                    .columns(4)
                    .row_height(40.0)
                    .min_column_width(80.0)
                    .editing(desk.editing)
                    .announcer(announcer)
                    .tile(|item| {
                        DashboardTile::new(format!("Tile {}", item.id.to_uppercase()))
                            .min_columns(if item.id == "c" { 2 } else { 1 })
                    })
                    .tile_menu(vec![
                        DashboardTileMenuEntry::Builtin(DashboardTileAction::Move),
                        DashboardTileMenuEntry::Builtin(DashboardTileAction::Remove),
                        DashboardTileMenuEntry::Entry(MenuEntry::Item(MenuEntry::item(
                            "pin", "Pin",
                        ))),
                    ])
                    .space_menu(vec![MenuEntry::Item(MenuEntry::item(
                        "add",
                        "Add a tile here",
                    ))]);
                if let Some(names) = &names {
                    grid = grid.items(names, &fallback);
                }
                let response = grid.show(ui, |ui, item| {
                    ui.label(format!("Body {}", item.id));
                });
                announcer.show(ui);
                desk.reflowed = response.reflowed;
                if response.changed {
                    desk.changes += 1;
                }
                if let Some(id) = response.removed {
                    if let Some(items) = desk.items.as_mut() {
                        items.retain(|item| item != &id);
                    }
                    desk.removed.push(id);
                }
                if let Some(action) = response.tile_action {
                    desk.actions.push((action.action, action.item.id));
                }
                if let Some(action) = response.space_action {
                    desk.space.push(action);
                }
            },
            desk,
        )
}

fn places(harness: &Harness<'_, Desk>) -> Vec<(String, u32, u32, u32, u32)> {
    harness
        .state()
        .layout
        .iter()
        .map(|item| (item.id.clone(), item.x, item.y, item.w, item.h))
        .collect()
}

fn place(id: &str, x: u32, y: u32, w: u32, h: u32) -> (String, u32, u32, u32, u32) {
    (id.to_owned(), x, y, w, h)
}

fn messages(harness: &Harness<'_, Desk>) -> Vec<String> {
    Announcer::new(ANNOUNCER).messages(&harness.ctx, Politeness::Polite)
}

#[test]
fn the_grid_tiles_and_handles_are_named() {
    // RC-DASHBOARD-GRID-1.1, 2.1
    let mut harness = grid(Desk {
        editing: false,
        ..desk()
    });
    harness.run();
    harness.get_by_role_and_label(Role::Group, "Overview");
    harness.get_by_role_and_label(Role::Group, "Tile A");
    harness.get_by_label("Body c");
    assert!(!harness.shows_label("Move Tile A"));
    harness.state_mut().editing = true;
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Move Tile A");
    harness.get_by_role_and_label(Role::Button, "Resize Tile C");
}

#[test]
fn plain_arrows_move_a_tile_and_push_others_down() {
    // RC-DASHBOARD-GRID-2.2, 2.4, 2.5, 2.6
    let mut harness = grid(desk());
    harness.run();
    harness.focus(Role::Button, "Move Tile A").run();
    harness.press_with(Modifiers::SHIFT, Key::ArrowRight).run();
    harness.press(Key::ArrowLeft).run();
    assert_eq!(
        harness.state().changes,
        0,
        "Shift and an edge change nothing"
    );
    assert_eq!(messages(&harness), Vec::<String>::new());
    harness.press(Key::ArrowRight).run();
    harness.run();
    assert_eq!(
        places(&harness),
        vec![
            place("a", 1, 0, 2, 1),
            place("b", 2, 1, 2, 1),
            place("c", 0, 2, 4, 1)
        ]
    );
    assert_eq!(
        messages(&harness),
        vec!["Tile A moved to column 2, row 1".to_owned()]
    );
    assert!(harness.has_focus(Role::Button, "Move Tile A"));
}

#[test]
fn arrows_resize_a_tile_within_its_minimum_and_the_columns() {
    // RC-DASHBOARD-GRID-2.3, 2.5
    let mut harness = grid(desk());
    harness.run();
    harness.focus(Role::Button, "Resize Tile C").run();
    harness.press(Key::ArrowRight).run();
    assert_eq!(harness.state().changes, 0, "C already spans every column");
    for _ in 0..3 {
        harness.press(Key::ArrowLeft).run();
    }
    harness.press(Key::ArrowDown).run();
    assert_eq!(places(&harness)[2], place("c", 0, 1, 2, 2));
    assert_eq!(
        messages(&harness),
        vec![
            "Tile C resized to 3 columns by 1 row".to_owned(),
            "Tile C resized to 2 columns by 1 row".to_owned(),
            "Tile C resized to 2 columns by 2 rows".to_owned(),
        ]
    );
}

#[test]
fn dragging_a_handle_moves_by_whole_cells_on_release() {
    // RC-DASHBOARD-GRID-2.2, 2.4
    let mut harness = grid(desk());
    harness.run();
    let handle = harness.rect_of(Role::Button, "Move Tile A").center();
    let tile_b = harness.rect_of(Role::Group, "Tile B");
    let tile_a = harness.rect_of(Role::Group, "Tile A");
    let column = tile_b.left() - tile_a.left();
    let to = handle + egui::vec2(column, 0.0);
    drag(&mut harness, handle, to, 4);
    harness.run();
    assert_eq!(
        places(&harness),
        vec![
            place("a", 2, 0, 2, 1),
            place("b", 2, 1, 2, 1),
            place("c", 0, 2, 4, 1)
        ]
    );
    assert_eq!(harness.state().changes, 1);
}

#[test]
fn a_layout_change_under_a_drag_cancels_it() {
    // RC-DASHBOARD-GRID-2.7
    let mut harness = grid(desk());
    harness.run();
    let handle = harness.rect_of(Role::Button, "Move Tile A").center();
    harness.event(Event::PointerMoved(handle));
    harness.run();
    harness.event(button_event(handle, PointerButton::Primary, true));
    harness.run();
    harness.event(Event::PointerMoved(handle + egui::vec2(60.0, 0.0)));
    harness.run();
    harness.state_mut().layout[0].y = 3;
    harness.run();
    harness.event(Event::PointerMoved(handle + egui::vec2(120.0, 0.0)));
    harness.run();
    harness.event(button_event(
        handle + egui::vec2(120.0, 0.0),
        PointerButton::Primary,
        false,
    ));
    harness.run();
    assert_eq!(harness.state().changes, 0);
    assert_eq!(places(&harness)[0], place("a", 0, 3, 2, 1));
}

#[test]
fn a_narrow_grid_reflows_onto_fewer_columns_read_only() {
    // RC-DASHBOARD-GRID-3.1
    let mut harness = grid(Desk {
        width: 200.0,
        ..desk()
    });
    harness.run();
    assert!(harness.state().reflowed);
    assert!(!harness.shows_label("Move Tile A"));
    let a = harness.rect_of(Role::Group, "Tile A");
    let b = harness.rect_of(Role::Group, "Tile B");
    assert!((a.width() - 94.0).abs() < 1.0, "A spans one of two columns");
    assert!((b.top() - a.top()).abs() < 0.5 && b.left() > a.right());
    assert_eq!(places(&harness)[1], place("b", 2, 0, 2, 1));
}

#[test]
fn the_tile_menu_moves_removes_and_reports_entries() {
    // RC-DASHBOARD-GRID-5.1
    let mut harness = grid(Desk {
        items: Some(vec!["a".to_owned(), "b".to_owned(), "c".to_owned()]),
        ..desk()
    });
    harness.run();
    let body = harness.rect_of(Role::Group, "Tile B");
    right_click(&mut harness, body.left_bottom() + egui::vec2(40.0, -8.0));
    assert!(harness.shows(Role::Menu, "Tile B actions"));
    harness.click(Role::MenuItem, "Move Tile B").run();
    harness.run();
    assert!(harness.has_focus(Role::Button, "Move Tile B"));
    harness.press_with(Modifiers::SHIFT, Key::F10).run();
    harness.click(Role::MenuItem, "Remove Tile B").run();
    harness.run();
    assert_eq!(harness.state().removed, vec!["b".to_owned()]);
    assert_eq!(
        harness.state().items,
        Some(vec!["a".to_owned(), "c".to_owned()])
    );
    assert!(!harness.shows_label("Tile B"));
    assert_eq!(messages(&harness), vec!["Tile B removed".to_owned()]);
    let body = harness.rect_of(Role::Group, "Tile A");
    right_click(&mut harness, body.left_bottom() + egui::vec2(40.0, -8.0));
    harness.click(Role::MenuItem, "Pin").run();
    assert_eq!(
        harness.state().actions,
        vec![
            ("move".to_owned(), "b".to_owned()),
            ("remove".to_owned(), "b".to_owned()),
            ("pin".to_owned(), "a".to_owned())
        ]
    );
    harness.state_mut().editing = false;
    harness.run();
    right_click(&mut harness, body.left_bottom() + egui::vec2(40.0, -8.0));
    assert!(!harness.shows_label("Remove Tile A"));
    harness.get_by_label("Pin");
}

#[test]
fn the_empty_space_menu_reports_its_cell() {
    // RC-DASHBOARD-GRID-5.2
    let mut harness = grid(desk());
    harness.run();
    let b = harness.rect_of(Role::Group, "Tile B");
    let a = harness.rect_of(Role::Group, "Tile A");
    let grid = harness.rect_of(Role::Group, "Overview");
    // The gap between tiles A and B, on the first row.
    let gap = egui::pos2(f32::midpoint(a.right(), b.left()), a.center().y);
    assert!(grid.contains(gap));
    right_click(&mut harness, gap);
    assert!(harness.shows(Role::Menu, "Empty space actions"));
    harness.click_label("Add a tile here").run();
    assert_eq!(
        harness.state().space,
        vec![DashboardSpaceAction {
            action: "add".to_owned(),
            x: 1,
            y: 0
        }]
    );
}

#[test]
fn named_items_drop_unnamed_tiles_and_place_new_ones_below() {
    // RC-DASHBOARD-GRID-1.2
    let mut harness = grid(Desk {
        items: Some(vec!["a".to_owned(), "c".to_owned(), "d".to_owned()]),
        ..desk()
    });
    harness.run();
    assert!(!harness.shows_label("Tile B"));
    let c = harness.rect_of(Role::Group, "Tile C");
    let d = harness.rect_of(Role::Group, "Tile D");
    assert!(d.top() > c.bottom());
}

// RC-FOCUS-3.1, 3.2
#[test]
fn only_the_primary_button_moves_a_tile() {
    super::drags::assert_only_the_primary_button_drags(
        "dashboard grid",
        || grid(desk()),
        |harness| {
            let rect = |role, label| harness.rect_of(role, label);
            let column = rect(Role::Group, "Tile B").left() - rect(Role::Group, "Tile A").left();
            let from = rect(Role::Button, "Move Tile A").center();
            (from, from + egui::vec2(column, 0.0))
        },
        |harness| format!("{:?}", places(harness)),
    );
}

// RC-DASHBOARD-GRID-2.7: a tile removed while it is dragged ends the drag, so the arrow keys still
// move the other tiles.
#[test]
fn keys_work_after_a_tile_went_during_its_drag() {
    let mut harness = grid(desk());
    harness.run();
    let at = harness.rect_of(Role::Button, "Move Tile A").center();
    harness.event(Event::PointerMoved(at));
    harness.event(button_event(at, PointerButton::Primary, true));
    harness.run();
    harness.event(Event::PointerMoved(at + egui::vec2(30.0, 0.0)));
    harness.run();
    harness.state_mut().layout.remove(0);
    harness.run();
    harness.event(button_event(
        at + egui::vec2(30.0, 0.0),
        PointerButton::Primary,
        false,
    ));
    harness.run();
    harness.focus(Role::Button, "Move Tile B").run();
    let before = places(&harness);
    harness.press(egui::Key::ArrowLeft).run();
    assert_ne!(places(&harness), before);
}

#[test]
fn stored_rows_past_the_limit_are_held_to_it() {
    // RC-DASHBOARD-GRID-1.2: a stored layout with rows near the largest number, and a tile a
    // million rows tall in edit mode, draw.
    for layout in [
        vec![item("a", 0, u32::MAX, 1, 1), item("b", 0, 0, 1, 1)],
        vec![item("a", 0, 0, 1, u32::MAX), item("b", 0, 1, 1, 1)],
        vec![item("a", 0, 0, 1, 1_000_000), item("b", 1, 0, 1, 1)],
    ] {
        let mut harness = grid(Desk { layout, ..desk() });
        harness.run();
        harness.get_by_role_and_label(Role::Group, "Tile A");
        harness.get_by_role_and_label(Role::Group, "Tile B");
        assert!(harness.output().shapes.len() < 2_000);
    }
}

#[test]
fn a_step_never_grows_a_tile_it_shrinks() {
    // RC-DASHBOARD-GRID-2.3: C asks for two columns and is stored one wide.
    let mut harness = grid(Desk {
        layout: vec![item("c", 0, 0, 1, 2), item("a", 0, 2, 2, 1)],
        ..desk()
    });
    harness.run();
    harness.focus(Role::Button, "Resize Tile C").run();
    harness.press(Key::ArrowLeft).run();
    assert_eq!(harness.state().changes, 0);
    // Changing the height leaves the width as it is stored.
    harness.press(Key::ArrowUp).run();
    assert_eq!(places(&harness)[0], place("c", 0, 0, 1, 1));
    harness.press(Key::ArrowRight).run();
    assert_eq!(places(&harness)[0], place("c", 0, 0, 2, 1));
}

#[test]
fn an_empty_grid_in_edit_mode_keeps_room_for_its_menu() {
    // RC-DASHBOARD-GRID-1.1, 5.2
    let mut harness = grid(Desk {
        layout: Vec::new(),
        ..desk()
    });
    harness.run();
    let rect = harness.rect_of(Role::Group, "Overview");
    right_click(&mut harness, rect.left_top() + egui::vec2(110.0, 60.0));
    harness.click(Role::MenuItem, "Add a tile here").run();
    assert_eq!(
        harness.state().space,
        [DashboardSpaceAction {
            action: "add".to_owned(),
            x: 1,
            y: 1
        }]
    );
    harness.state_mut().editing = false;
    harness.run();
    assert!(harness.rect_of(Role::Group, "Overview").height() < 1.0);
}

/// The tile's lift this frame: its shadow's alpha and its surface's alpha against the theme's.
fn lift(harness: &Harness<'_, Vec<DashboardItem>>, tile: egui::Rect) -> (f32, f32) {
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let mut shadow = 0.0;
    let mut surface = 0.0;
    for clipped in &harness.output().shapes {
        if let egui::Shape::Rect(rect) = &clipped.shape {
            if rect.blur_width > 0.0 && rect.rect.intersects(tile) {
                shadow = f32::from(rect.fill.a());
            } else if rect.rect == tile && rect.blur_width == 0.0 && rect.brush.is_none() {
                surface = f32::from(rect.fill.a()) / f32::from(theme.surface().a());
            }
        }
    }
    (shadow, surface)
}

// RC-DASHBOARD-GRID-2.8: a tile lifts (its shadow and 92% opacity) as a move starts and settles
// as it ends, over the theme's duration.
#[test]
fn a_moving_tile_lifts_and_settles() {
    let dt = 0.02;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(500.0, 400.0))
        .with_step_dt(dt)
        .build_ui_state(
            |ui, layout: &mut Vec<DashboardItem>| {
                ui.set_width(400.0);
                let _ = DashboardGrid::new("Overview", layout)
                    .columns(4)
                    .row_height(40.0)
                    .min_column_width(80.0)
                    .editing(true)
                    .tile(|item| DashboardTile::new(format!("Tile {}", item.id.to_uppercase())))
                    .show(ui, |ui, item| {
                        ui.label(format!("Body {}", item.id));
                    });
            },
            vec![item("a", 0, 0, 2, 1), item("b", 2, 0, 2, 1)],
        );
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    harness
        .ctx
        .all_styles_mut(|style| style.animation_time = theme.tokens.duration_fast);
    harness.run();
    let tile = harness.rect_of(Role::Group, "Tile A");
    assert_eq!(
        lift(&harness, tile),
        (0.0, 1.0),
        "at rest: no shadow, opaque"
    );
    let handle = harness.rect_of(Role::Button, "Move Tile A").center();
    harness.event(Event::PointerMoved(handle));
    harness.step();
    harness.event(primary(handle, true));
    harness.step();
    harness.event(Event::PointerMoved(handle + egui::vec2(12.0, 0.0)));
    let frames = (theme.tokens.duration / dt).ceil() as usize + 2;
    let mut rising = Vec::new();
    for _ in 0..frames {
        harness.step();
        rising.push(lift(&harness, tile));
    }
    let (shadow, surface) = rising.last().copied().unwrap_or_default();
    assert!(shadow > 0.0, "lifted: {rising:?}");
    assert!((surface - 0.92).abs() < 0.01, "92% opacity: {rising:?}");
    assert!(
        rising.iter().any(|(_, s)| *s < 0.999 && *s > 0.921),
        "eases there: {rising:?}"
    );
    harness.event(primary(handle + egui::vec2(12.0, 0.0), false));
    let mut settling = Vec::new();
    for _ in 0..frames {
        harness.step();
        settling.push(lift(&harness, tile));
    }
    assert_eq!(
        settling.last().copied(),
        Some((0.0, 1.0)),
        "settled: {settling:?}"
    );
    assert!(
        settling.iter().any(|(_, s)| *s < 0.999 && *s > 0.921),
        "eases back: {settling:?}"
    );
}

// RC-DASHBOARD-GRID-2.8: a tile lifts while it is resized, as it does while it moves.
#[test]
fn a_resized_tile_lifts_too() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(500.0, 400.0))
        .build_ui_state(
            |ui, layout: &mut Vec<DashboardItem>| {
                ui.set_width(400.0);
                let _ = DashboardGrid::new("Overview", layout)
                    .columns(4)
                    .row_height(40.0)
                    .min_column_width(80.0)
                    .editing(true)
                    .tile(|item| DashboardTile::new(format!("Tile {}", item.id.to_uppercase())))
                    .show(ui, |ui, item| {
                        ui.label(format!("Body {}", item.id));
                    });
            },
            vec![item("a", 0, 0, 2, 1), item("b", 2, 0, 2, 1)],
        );
    harness.run();
    let tile = harness.rect_of(Role::Group, "Tile A");
    assert_eq!(lift(&harness, tile), (0.0, 1.0), "at rest");
    let handle = harness.rect_of(Role::Button, "Resize Tile A").center();
    harness.event(Event::PointerMoved(handle));
    harness.run();
    harness.event(primary(handle, true));
    harness.run();
    harness.event(Event::PointerMoved(handle + egui::vec2(12.0, 0.0)));
    harness.run_steps(4);
    let (shadow, surface) = lift(&harness, harness.rect_of(Role::Group, "Tile A"));
    assert!(shadow > 0.0, "a shadow under it");
    assert!((surface - 0.92).abs() < 0.01, "92% opacity: {surface}");
    harness.event(primary(handle + egui::vec2(12.0, 0.0), false));
    harness.run();
}
