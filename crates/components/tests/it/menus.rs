//! Behaviour of menus, driven through their accessibility tree as a user would: by role and
//! label, with clicks, the pointer and keys.

use egui::{Key, Pos2, Rect, Role, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{Button, DropdownMenu, MenuItem, context_menu};

/// Passes a menu takes to open, close or settle at most.
const PASSES: usize = 20;

fn harness<S>(state: S, app: impl FnMut(&mut egui::Ui, &mut S) + 'static) -> Harness<'static, S> {
    sized(vec2(600.0, 400.0), state, app)
}

fn sized<S>(
    size: egui::Vec2,
    state: S,
    app: impl FnMut(&mut egui::Ui, &mut S) + 'static,
) -> Harness<'static, S> {
    let mut harness = Harness::builder()
        .with_size(size)
        .build_ui_state(app, state);
    harness.run_steps(PASSES);
    harness
}

fn press<S>(harness: &mut Harness<'_, S>, key: Key) {
    harness.key_press(key);
    harness.run_steps(PASSES);
}

fn click<S>(harness: &mut Harness<'_, S>, label: &str) {
    harness.get_by_label(label).click();
    harness.run_steps(PASSES);
}

fn focus<S>(harness: &mut Harness<'_, S>, label: &str) {
    harness.get_by_label(label).focus();
    harness.run_steps(PASSES);
}

fn shown<S>(harness: &Harness<'_, S>, label: &str) -> bool {
    harness.query_by_label(label).is_some()
}

/// The label of the node with keyboard focus.
fn focused<S>(harness: &Harness<'_, S>) -> Option<String> {
    harness
        .query_by(|node| node.is_focused() && node.label().is_some())
        .and_then(|node| node.accesskit_node().label())
}

fn row<S>(harness: &Harness<'_, S>, label: &str) -> Rect {
    harness.get_by_role_and_label(Role::MenuItem, label).rect()
}

// --- Choosing a row ------------------------------------------------------------------------------

/// A menu of two commands, and a submenu of one, that notes each choice.
fn commands(ui: &mut egui::Ui, chosen: &mut Vec<&'static str>) {
    let _ = DropdownMenu::new("Pick").show(ui, |menu| {
        for label in ["One", "Two"] {
            if menu.item(label).clicked() {
                chosen.push(label);
            }
        }
        let _ = menu.submenu(MenuItem::new("More"), |menu| {
            if menu.item("Three").clicked() {
                chosen.push("Three");
            }
        });
    });
}

// RC-MENU-3.2: Enter or Space on a row reports it once and closes the menu, as a click does.
#[test]
fn choosing_a_row_with_the_keyboard_closes_the_menu() {
    for key in [Key::Enter, Key::Space] {
        let mut harness = harness(Vec::new(), commands);
        focus(&mut harness, "Pick");
        press(&mut harness, Key::Enter);
        harness.get_by_label("Two").focus();
        harness.run_steps(PASSES);
        press(&mut harness, key);
        assert_eq!(*harness.state(), ["Two"]);
        assert!(!shown(&harness, "Two"), "{key:?} closes the menu");
    }
}

// RC-MENU-3.2, 3.3: a row of a submenu chosen by key closes the whole menu.
#[test]
fn choosing_a_submenu_row_with_the_keyboard_closes_every_menu() {
    let mut harness = harness(Vec::new(), commands);
    focus(&mut harness, "Pick");
    press(&mut harness, Key::Enter);
    harness.get_by_label("More").focus();
    harness.run_steps(PASSES);
    press(&mut harness, Key::ArrowRight);
    assert_eq!(focused(&harness).as_deref(), Some("Three"));
    press(&mut harness, Key::Enter);
    assert_eq!(*harness.state(), ["Three"]);
    assert!(!shown(&harness, "Three"));
    assert!(!shown(&harness, "One"));
}

// RC-MENU-3.2, 4.1: the same in a context menu.
#[test]
fn choosing_a_context_menu_row_with_the_keyboard_closes_it() {
    let mut harness = harness(0, |ui, cuts: &mut u32| {
        let target = ui.add(Button::new("Target"));
        context_menu(&target, |menu| {
            if menu.item("Cut").clicked() {
                *cuts += 1;
            }
        });
    });
    harness.get_by_label("Target").click_secondary();
    harness.run_steps(PASSES);
    focus(&mut harness, "Cut");
    press(&mut harness, Key::Enter);
    assert_eq!(*harness.state(), 1);
    assert!(!shown(&harness, "Cut"));
}

// RC-MENU-3.4: a menu of options stays open while rows of its submenu are chosen too.
#[test]
fn a_menu_kept_open_stays_open_for_its_submenu() {
    let mut harness = harness(0, |ui, picks: &mut u32| {
        let _ = DropdownMenu::new("Pick")
            .close_on_select(false)
            .show(ui, |menu| {
                let _ = menu.submenu(MenuItem::new("Sub"), |menu| {
                    if menu.item("Sub one").clicked() {
                        *picks += 1;
                    }
                });
            });
    });
    click(&mut harness, "Pick");
    harness.get_by_label("Sub").hover();
    harness.run_steps(PASSES);
    click(&mut harness, "Sub one");
    assert_eq!(*harness.state(), 1);
    assert!(shown(&harness, "Sub one"));
    press(&mut harness, Key::Escape);
    assert!(!shown(&harness, "Sub"));
}

// RC-MENU-3.2: a press on a disabled row, a heading or a separator does nothing.
#[test]
fn presses_that_choose_nothing_leave_the_menu_open() {
    let mut harness = harness((), |ui, ()| {
        let _ = DropdownMenu::new("Pick").show(ui, |menu| {
            menu.section("Group");
            let _ = menu.add(MenuItem::new("Dead").enabled(false));
            menu.separator();
            let _ = menu.item("Live");
        });
    });
    click(&mut harness, "Pick");
    click(&mut harness, "Dead");
    assert!(shown(&harness, "Live"), "a disabled row");
    click(&mut harness, "Group");
    assert!(shown(&harness, "Live"), "a heading");
    let line = Pos2::new(
        row(&harness, "Dead").center().x,
        f32::midpoint(row(&harness, "Dead").bottom(), row(&harness, "Live").top()),
    );
    harness.hover_at(line);
    harness.drag_at(line);
    harness.drop_at(line);
    harness.run_steps(PASSES);
    assert!(shown(&harness, "Live"), "a separator");
    click(&mut harness, "Live");
    assert!(!shown(&harness, "Live"));
}

// --- Placement -----------------------------------------------------------------------------------

/// A menu of `rows` rows named `Row n` under a button `top` px down the page.
fn long_menu(top: f32, rows: usize) -> impl FnMut(&mut egui::Ui, &mut ()) {
    move |ui, ()| {
        ui.add_space(top);
        let _ = DropdownMenu::new("Pick").show(ui, |menu| {
            for index in 0..rows {
                let _ = menu.item(format!("Row {index}"));
            }
        });
    }
}

// RC-MENU-1.2: a menu with too many rows for the room above or below its button rests at one
// place, on the side with more room, inside the window.
#[test]
fn a_menu_too_tall_for_either_side_keeps_its_place() {
    for (height, top, rows) in [
        (700.0, 640.0, 24),
        (700.0, 560.0, 40),
        (400.0, 340.0, 14),
        (700.0, 340.0, 500),
    ] {
        let mut harness = sized(vec2(900.0, height), (), long_menu(top, rows));
        click(&mut harness, "Pick");
        let first = row(&harness, "Row 0");
        for _ in 0..6 {
            harness.step();
            assert_eq!(row(&harness, "Row 0"), first, "{rows} rows at {top}");
        }
        assert!(first.top() >= 8.0, "{rows} rows at {top}: {first:?}");
    }
}

// RC-MENU-3.3: a disabled submenu row opens nothing.
#[test]
fn a_disabled_submenu_row_stays_closed() {
    let mut harness = harness((), |ui, ()| {
        let _ = DropdownMenu::new("Pick").show(ui, |menu| {
            let _ = menu.submenu(MenuItem::new("Dead").enabled(false), |menu| {
                let _ = menu.item("In dead");
            });
            let _ = menu.item("Live");
        });
    });
    click(&mut harness, "Pick");
    harness.get_by_label("Dead").hover();
    harness.run_steps(PASSES);
    assert!(!shown(&harness, "In dead"));
    click(&mut harness, "Dead");
    assert!(!shown(&harness, "In dead"));
}
