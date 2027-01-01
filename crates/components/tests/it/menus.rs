//! Behaviour of menus, driven through their accessibility tree as a user would: by role and
//! label, with clicks, the pointer and keys.

use egui::{Key, Modifiers, Pos2, Rect, Role, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{Button, DropdownMenu, MenuItem, Menubar, Select, context_menu};

use super::drawing::{fills_in, segments, texts};
use super::support::{Drive as _, focused_label, primary, window_of};

/// Passes a menu takes to open, close or settle at most.
pub(super) const PASSES: usize = 20;

fn harness<S>(state: S, app: impl FnMut(&mut egui::Ui, &mut S) + 'static) -> Harness<'static, S> {
    sized(vec2(600.0, 400.0), state, app)
}

pub(super) fn sized<S>(
    size: egui::Vec2,
    state: S,
    app: impl FnMut(&mut egui::Ui, &mut S) + 'static,
) -> Harness<'static, S> {
    let mut harness = window_of(size, state, app);
    settle(&mut harness);
    harness
}

/// Shows frames until nothing asks for another, [`PASSES`] at most.
pub(super) fn settle<S>(harness: &mut Harness<'_, S>) {
    // `run_ok` gives up after four.
    let _settled = (0..PASSES / 4).any(|_| harness.run_ok().is_some());
}

pub(super) fn press<S>(harness: &mut Harness<'_, S>, key: Key) {
    harness.press(key).run_steps(PASSES);
}

pub(super) fn click<S>(harness: &mut Harness<'_, S>, label: &str) {
    harness.click_label(label).run_steps(PASSES);
}

pub(super) fn focus<S>(harness: &mut Harness<'_, S>, label: &str) {
    harness.focus_label(label).run_steps(PASSES);
}

fn shown<S>(harness: &Harness<'_, S>, label: &str) -> bool {
    harness.shows_label(label)
}

fn row<S>(harness: &Harness<'_, S>, label: &str) -> Rect {
    harness.rect_of(Role::MenuItem, label)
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
        harness.focus_label("Two").run_steps(PASSES);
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
    harness.focus_label("More").run_steps(PASSES);
    press(&mut harness, Key::ArrowRight);
    assert_eq!(focused_label(&harness).as_deref(), Some("Three"));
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

// --- Reaching every row --------------------------------------------------------------------------

/// Whether the row `label` shows inside a window `height` px tall.
fn in_view<S>(harness: &Harness<'_, S>, role: Role, label: &str, height: f32) -> bool {
    let rect = harness.rect_of(role, label);
    rect.top() >= 0.0 && rect.bottom() <= height
}

// RC-MENU-3.6: the row a key moves to scrolls into view.
#[test]
fn the_row_a_key_moves_to_scrolls_into_view() {
    let mut harness = harness((), long_menu(0.0, 60));
    click(&mut harness, "Pick");
    press(&mut harness, Key::ArrowUp);
    assert_eq!(focused_label(&harness).as_deref(), Some("Row 59"));
    assert!(in_view(&harness, Role::MenuItem, "Row 59", 400.0));
    press(&mut harness, Key::ArrowDown);
    assert_eq!(focused_label(&harness).as_deref(), Some("Row 0"));
    assert!(in_view(&harness, Role::MenuItem, "Row 0", 400.0));
}

// RC-MENU-1.2, 4.1: a context menu taller than the window scrolls.
#[test]
fn a_long_context_menu_scrolls() {
    let mut harness = harness((), |ui, ()| {
        let target = ui.add(Button::new("Target"));
        context_menu(&target, |menu| {
            for index in 0..60 {
                let _ = menu.item(format!("Row {index}"));
            }
        });
    });
    harness.get_by_label("Target").click_secondary();
    harness.run_steps(PASSES);
    harness.get_by_label("Row 59").scroll_to_me();
    harness.run_steps(PASSES);
    assert!(in_view(&harness, Role::MenuItem, "Row 59", 400.0));
}

// RC-SELECT-1.3: a long list opens on the current option.
#[test]
fn a_select_opens_on_its_current_option() {
    let mut harness = harness(50_usize, |ui, value: &mut usize| {
        let _ = ui.add(Select::new(
            value,
            (0..60).map(|index| (index, format!("Option {index}"))),
        ));
    });
    harness.get_by_role(Role::ComboBox).click();
    harness.run_steps(PASSES);
    assert!(in_view(&harness, Role::ListBoxOption, "Option 50", 400.0));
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

// --- Keys ----------------------------------------------------------------------------------------

/// Three commands with a disabled one among them, and a submenu.
fn keyed(ui: &mut egui::Ui, (): &mut ()) {
    let _ = DropdownMenu::new("Pick").show(ui, |menu| {
        let _ = menu.add(MenuItem::new("Away").enabled(false));
        let _ = menu.item("Bold");
        let _ = menu.item("Copy");
        let _ = menu.submenu(MenuItem::new("More"), |menu| {
            let _ = menu.item("Inner one");
            let _ = menu.item("Inner two");
        });
        let _ = menu.item("Copy path");
    });
}

// RC-MENU-3.7: Enter, Space and Arrow Down on the trigger open the menu on its first row, Arrow
// Up on its last.
#[test]
fn keys_on_the_trigger_open_the_menu_on_a_row() {
    for (key, row) in [
        (Key::Enter, "Bold"),
        (Key::Space, "Bold"),
        (Key::ArrowDown, "Bold"),
        (Key::ArrowUp, "Copy path"),
    ] {
        let mut harness = harness((), keyed);
        focus(&mut harness, "Pick");
        press(&mut harness, key);
        assert_eq!(focused_label(&harness).as_deref(), Some(row), "{key:?}");
    }
}

// RC-MENU-3.6: Home and End move to the first and last enabled row; in a submenu, to its own.
#[test]
fn home_and_end_move_to_the_ends_of_a_menu() {
    let mut harness = harness((), keyed);
    focus(&mut harness, "Pick");
    press(&mut harness, Key::Enter);
    press(&mut harness, Key::End);
    assert_eq!(focused_label(&harness).as_deref(), Some("Copy path"));
    press(&mut harness, Key::Home);
    assert_eq!(focused_label(&harness).as_deref(), Some("Bold"));
    focus(&mut harness, "More");
    press(&mut harness, Key::ArrowRight);
    press(&mut harness, Key::End);
    assert_eq!(focused_label(&harness).as_deref(), Some("Inner two"));
}

// RC-MENU-3.6: typed text moves to the next enabled row whose label starts with it.
#[test]
fn typing_moves_to_the_row_that_starts_with_it() {
    let mut harness = harness((), keyed);
    click(&mut harness, "Pick");
    for (text, row) in [("c", "Copy"), ("opy p", "Copy path")] {
        harness.event(egui::Event::Text(text.to_owned()));
        harness.step();
        harness.step();
        assert_eq!(
            focused_label(&harness).as_deref(),
            Some(row),
            "typed {text}"
        );
    }
    let mut harness = self::harness((), keyed);
    click(&mut harness, "Pick");
    harness.event(egui::Event::Text("a".to_owned()));
    harness.run_steps(PASSES);
    assert_eq!(
        focused_label(&harness),
        None,
        "a disabled row is passed over"
    );
}

// RC-SELECT-1.3: opened by key, a select's list starts on the current option, and typing picks
// out another.
#[test]
fn a_select_is_driven_by_keys() {
    let mut harness = harness("pear", |ui, fruit: &mut &'static str| {
        let _ = ui.add(Select::new(
            fruit,
            [("apple", "Apple"), ("pear", "Pear"), ("quince", "Quince")],
        ));
    });
    harness.get_by_role(Role::ComboBox).focus();
    harness.run_steps(PASSES);
    press(&mut harness, Key::ArrowDown);
    let focus = |harness: &Harness<'_, &'static str>| {
        harness
            .query_by(|node| node.is_focused() && node.role() == Role::ListBoxOption)
            .and_then(|node| node.accesskit_node().label())
    };
    assert_eq!(focus(&harness).as_deref(), Some("Pear"));
    harness.event(egui::Event::Text("q".to_owned()));
    harness.run_steps(PASSES);
    assert_eq!(focus(&harness).as_deref(), Some("Quince"));
    press(&mut harness, Key::Enter);
    assert_eq!(*harness.state(), "quince");
}

// RC-MENU-5.2: Right and Left in an open menu of a bar open the next and
// previous title's menu, wrapping, on its first row; on a submenu row Right opens the submenu.
#[test]
fn arrows_move_between_the_menus_of_a_bar() {
    let mut harness = harness((), |ui, ()| {
        Menubar::new().show(ui, |bar| {
            for (title, row) in [("File", "New"), ("Edit", "Undo"), ("View", "Zoom")] {
                bar.menu(title, |menu| {
                    let _ = menu.item(row);
                    let _ = menu.submenu(MenuItem::new(format!("{title} more")), |menu| {
                        let _ = menu.item(format!("{title} inner"));
                    });
                });
            }
        });
    });
    focus(&mut harness, "File");
    press(&mut harness, Key::ArrowDown);
    assert_eq!(focused_label(&harness).as_deref(), Some("New"));
    press(&mut harness, Key::ArrowRight);
    assert_eq!(focused_label(&harness).as_deref(), Some("Undo"));
    assert!(!shown(&harness, "New"));
    press(&mut harness, Key::ArrowLeft);
    assert_eq!(focused_label(&harness).as_deref(), Some("New"));
    press(&mut harness, Key::ArrowLeft);
    assert_eq!(focused_label(&harness).as_deref(), Some("Zoom"));
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::ArrowRight);
    assert_eq!(focused_label(&harness).as_deref(), Some("View inner"));
}

/// Whether the frame drew `text` as one piece.
fn drew<S>(harness: &Harness<'_, S>, text: &str) -> bool {
    texts(&harness.output().shapes).any(|drawn| drawn.galley.text() == text)
}

// RC-MENU-2.2, RC-SHORTCUT-1.2: a row's shortcut reads as the platform writes it.
#[test]
fn a_rows_shortcut_follows_the_platform() {
    use egui::os::OperatingSystem;
    for os in [OperatingSystem::Mac, OperatingSystem::Windows] {
        let mut harness = harness((), move |ui, ()| {
            ui.ctx().set_os(os);
            let _ = DropdownMenu::new("Pick").show(ui, |menu| {
                let _ = menu.add(MenuItem::new("Undo").shortcut("Ctrl+Z"));
                let _ = menu.add(MenuItem::new("Rename").shortcut("F2"));
            });
        });
        click(&mut harness, "Pick");
        let undo = egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
        let undo = harness.ctx.format_shortcut(&undo);
        assert_eq!(undo.contains("Ctrl"), os == OperatingSystem::Windows);
        assert!(drew(&harness, &undo), "{undo}");
        assert!(drew(&harness, "F2"));
    }
}

// RC-MENU-5.4: a bar is one Tab stop, at the title that had focus last; Left and Right walk the
// titles, wrapping, and Home and End go to the first and last.
#[test]
fn a_menubar_is_one_tab_stop() {
    let mut harness = harness((), |ui, ()| {
        ui.add(Button::new("before"));
        Menubar::new().show(ui, |bar| {
            for title in ["File", "Edit", "View"] {
                bar.menu(title, |menu| {
                    let _ = menu.item("Row");
                });
            }
        });
        ui.add(Button::new("after"));
    });
    let mut walk = |keys: &[(Modifiers, Key)]| {
        let mut seen = Vec::new();
        for (modifiers, key) in keys {
            harness.press_with(*modifiers, *key).run_steps(PASSES);
            seen.push(focused_label(&harness).unwrap_or_default());
        }
        seen
    };
    let key = |key| (Modifiers::NONE, key);
    let back = (Modifiers::SHIFT, Key::Tab);
    assert_eq!(
        walk(&[key(Key::Tab), key(Key::Tab), key(Key::Tab), back]),
        ["before", "File", "after", "File"]
    );
    assert_eq!(
        walk(&[
            key(Key::ArrowLeft),
            key(Key::ArrowRight),
            key(Key::ArrowRight),
            key(Key::End),
            key(Key::Home),
        ]),
        ["View", "File", "Edit", "View", "File"]
    );
    assert_eq!(
        walk(&[
            key(Key::ArrowRight),
            key(Key::ArrowDown),
            key(Key::Escape),
            key(Key::Tab),
            back
        ]),
        ["Edit", "Row", "Edit", "after", "Edit"]
    );
}

/// The rows of a menu of four painted lit, by their height on the screen.
fn lit<S>(harness: &Harness<'_, S>) -> Vec<String> {
    let hover = rusty_components::Theme::of_ctx(&harness.ctx).hover();
    let filled = fills_in(harness, hover);
    (0..4)
        .map(|index| format!("Row {index}"))
        .filter(|label| filled.contains(&row(harness, label)))
        .collect()
}

// RC-MENU-2.10: once a key moved into the menu, the pointer moves the focus, so one row is lit
// and the keys go on from it.
#[test]
fn the_pointer_takes_the_highlight_along() {
    let mut harness = harness((), long_menu(0.0, 4));
    focus(&mut harness, "Pick");
    press(&mut harness, Key::Enter);
    press(&mut harness, Key::ArrowDown);
    assert_eq!(lit(&harness), ["Row 1"]);
    harness.get_by_label("Row 2").hover();
    harness.run_steps(PASSES);
    assert_eq!(lit(&harness), ["Row 2"]);
    assert_eq!(focused_label(&harness).as_deref(), Some("Row 2"));
    press(&mut harness, Key::ArrowDown);
    assert_eq!(lit(&harness), ["Row 3"]);
}

// RC-MENU-2.10: opened and pointed at with the mouse alone, the keys start at the row under the
// pointer.
#[test]
fn keys_go_on_from_the_row_under_the_pointer() {
    let mut harness = harness((), long_menu(0.0, 4));
    click(&mut harness, "Pick");
    harness.get_by_label("Row 1").hover();
    harness.run_steps(PASSES);
    press(&mut harness, Key::ArrowDown);
    assert_eq!(focused_label(&harness).as_deref(), Some("Row 2"));
    assert_eq!(lit(&harness), ["Row 2"]);
}

// --- Focus ---------------------------------------------------------------------------------------

// RC-MENU-3.8: a menu gives focus back to its trigger when it closes by Escape, a choice or a
// press outside, however it was opened.
#[test]
fn a_closed_menu_gives_focus_back_to_its_trigger() {
    for by_mouse in [true, false] {
        for end in ["escape", "choice", "outside"] {
            let mut harness = harness(Vec::new(), commands);
            if by_mouse {
                click(&mut harness, "Pick");
            } else {
                focus(&mut harness, "Pick");
                press(&mut harness, Key::Enter);
            }
            match end {
                "escape" => press(&mut harness, Key::Escape),
                "choice" => click(&mut harness, "One"),
                _ => {
                    harness.hover_at(Pos2::new(500.0, 350.0));
                    harness.drag_at(Pos2::new(500.0, 350.0));
                    harness.drop_at(Pos2::new(500.0, 350.0));
                    harness.run_steps(PASSES);
                }
            }
            assert!(!shown(&harness, "One"));
            assert_eq!(
                focused_label(&harness).as_deref(),
                Some("Pick"),
                "{end}, by mouse: {by_mouse}"
            );
        }
    }
}

// RC-MENU-3.8: a choice that moves focus keeps it where it went.
#[test]
fn a_choice_that_moves_focus_keeps_it() {
    let mut harness = harness(String::new(), |ui, text: &mut String| {
        let field = ui.add(rusty_components::Input::new(text).label("Name"));
        let _ = DropdownMenu::new("Pick").show(ui, |menu| {
            if menu.item("Rename").clicked() {
                field.request_focus();
            }
        });
    });
    focus(&mut harness, "Pick");
    press(&mut harness, Key::Enter);
    press(&mut harness, Key::Enter);
    assert_eq!(focused_label(&harness).as_deref(), Some("Name"));
}

// RC-SELECT-1.4, RC-MENU-4.3: the same for a select and a context menu.
#[test]
fn a_closed_select_or_context_menu_gives_focus_back() {
    let mut harness = harness(0, |ui, value: &mut i32| {
        let _ = ui.add(Select::new(value, [(0, "Zero"), (1, "One")]));
        let target = ui.add(Button::new("Target"));
        context_menu(&target, |menu| {
            let _ = menu.item("Cut");
        });
    });
    harness.get_by_role(Role::ComboBox).click();
    harness.run_steps(PASSES);
    press(&mut harness, Key::Escape);
    assert!(harness.get_by_role(Role::ComboBox).is_focused());
    harness.get_by_label("Target").click_secondary();
    harness.run_steps(PASSES);
    assert!(shown(&harness, "Cut"));
    press(&mut harness, Key::Escape);
    assert_eq!(focused_label(&harness).as_deref(), Some("Target"));
}

// --- Disabled triggers ---------------------------------------------------------------------------

#[derive(Default)]
struct Blocked {
    off: bool,
    region: bool,
    value: i32,
}

// RC-MENU-3.9: a menu, a context menu and a select close when their trigger is disabled, by
// itself, by the ui around it or by a region that starts to load, and stay closed after.
#[test]
fn a_menu_closes_when_its_trigger_is_disabled() {
    for region in [false, true] {
        for open in ["Pick", "Target", "Zero"] {
            let mut harness = harness(
                Blocked {
                    region,
                    ..Blocked::default()
                },
                |ui, state: &mut Blocked| {
                    let value = &mut state.value;
                    let page = |ui: &mut egui::Ui| {
                        let _ = DropdownMenu::new("Pick").show(ui, |menu| {
                            let _ = menu.item("Delete");
                        });
                        let target = ui.add(Button::new("Target"));
                        context_menu(&target, |menu| {
                            let _ = menu.item("Delete");
                        });
                        let _ = ui.add(Select::new(value, [(0, "Zero"), (1, "Delete")]));
                    };
                    if state.region {
                        rusty_components::LoadingRegion::new("region")
                            .loading(state.off)
                            .show(ui, page);
                    } else {
                        ui.add_enabled_ui(!state.off, page);
                    }
                },
            );
            match open {
                "Target" => harness.get_by_label("Target").click_secondary(),
                "Zero" => harness.get_by_role(Role::ComboBox).click(),
                label => harness.get_by_label(label).click(),
            }
            harness.run_steps(PASSES);
            assert!(shown(&harness, "Delete"), "{open} opens");
            harness.state_mut().off = true;
            harness.run_steps(PASSES);
            assert!(!shown(&harness, "Delete"), "{open} closes");
            harness.state_mut().off = false;
            harness.run_steps(PASSES);
            assert!(!shown(&harness, "Delete"), "{open} stays closed");
        }
    }
}

// RC-MENU-3.9: the button's own disabled state counts too.
#[test]
fn a_menu_closes_when_its_button_is_disabled() {
    let mut harness = harness(true, |ui, enabled: &mut bool| {
        let _ = DropdownMenu::from_button(Button::new("Pick").enabled(*enabled)).show(ui, |menu| {
            let _ = menu.item("Delete");
        });
    });
    click(&mut harness, "Pick");
    assert!(shown(&harness, "Delete"));
    *harness.state_mut() = false;
    harness.run_steps(PASSES);
    assert!(!shown(&harness, "Delete"));
}

// RC-MENU-4.2: Shift+F10 and the Context Menu key on the focused target open its menu on the
// first row.
#[test]
fn keys_open_a_context_menu() {
    for (modifiers, key) in [(Modifiers::SHIFT, Key::F10), (Modifiers::NONE, Key::Menu)] {
        let mut harness = harness((), |ui, ()| {
            let target = ui.add(Button::new("Target"));
            context_menu(&target, |menu| {
                let _ = menu.item("Cut");
                let _ = menu.item("Copy");
            });
        });
        harness.press_with(modifiers, key).run_steps(PASSES);
        assert!(!shown(&harness, "Cut"), "an unfocused target keeps still");
        focus(&mut harness, "Target");
        harness.press_with(modifiers, key).run_steps(PASSES);
        assert_eq!(focused_label(&harness).as_deref(), Some("Cut"), "{key:?}");
        assert!(harness.shows(Role::Menu, "Context menu"));
        press(&mut harness, Key::Escape);
        assert!(!shown(&harness, "Cut"));
        assert_eq!(focused_label(&harness).as_deref(), Some("Target"));
    }
}

// --- What assistive technology hears -------------------------------------------------------------

// RC-MENU-3.10, 5.3, RC-SELECT-1.5: a trigger says that it opens a menu and whether it is open,
// and is no pressed toggle; a select is named by its label and valued by its option.
#[test]
fn triggers_say_what_they_open() {
    let mut harness = harness(0, |ui, value: &mut i32| {
        let _ = DropdownMenu::new("Pick").show(ui, |menu| {
            let _ = menu.item("One");
        });
        Menubar::new().show(ui, |bar| {
            bar.menu("File", |menu| {
                let _ = menu.item("New");
            });
        });
        let _ = ui.add(Select::new(value, [(0, "Compact"), (1, "Roomy")]).label("Density"));
    });
    for (role, label) in [
        (Role::Button, "Pick"),
        (Role::MenuItem, "File"),
        (Role::ComboBox, "Density"),
    ] {
        for expanded in [false, true] {
            let trigger = harness.get_by_role_and_label(role, label);
            let node = trigger.accesskit_node();
            assert_eq!(node.data().is_expanded(), Some(expanded), "{label}");
            assert!(node.data().has_popup().is_some(), "{label}");
            assert_eq!(node.toggled(), None, "{label}");
            harness.click(role, label).run_steps(PASSES);
        }
    }
    let select = harness.get_by_role_and_label(Role::ComboBox, "Density");
    assert_eq!(
        select.accesskit_node().value().as_deref(),
        Some("Compact"),
        "the option is the value"
    );
}

/// Types `text` as a keyboard does: a space is a key as well as its text.
fn type_text<S>(harness: &mut Harness<'_, S>, text: &str) {
    for letter in text.chars() {
        if letter == ' ' {
            harness.key_down(Key::Space);
        }
        harness.event(egui::Event::Text(letter.to_string()));
        harness.step();
        if letter == ' ' {
            harness.key_up(Key::Space);
        }
        harness.step();
    }
}

// RC-MENU-3.6: a space typed during a search belongs to it, in a select and in a menu; with no
// search running it picks the focused row.
#[test]
fn a_space_in_a_search_picks_nothing() {
    let mut select = harness("oslo", |ui, city: &mut &'static str| {
        let _ = ui.add(Select::new(
            city,
            [
                ("oslo", "Oslo"),
                ("delhi", "New Delhi"),
                ("york", "New York"),
            ],
        ));
    });
    select.get_by_role(Role::ComboBox).focus();
    select.run_steps(PASSES);
    press(&mut select, Key::ArrowDown);
    type_text(&mut select, "New Y");
    assert_eq!(*select.state(), "oslo");
    assert_eq!(focused_label(&select).as_deref(), Some("New York"));
    press(&mut select, Key::Enter);
    assert_eq!(*select.state(), "york");

    let mut menu = harness(Vec::new(), |ui, chosen: &mut Vec<&'static str>| {
        let _ = DropdownMenu::new("File").show(ui, |menu| {
            for label in ["Open", "New file", "New window"] {
                if menu.item(label).clicked() {
                    chosen.push(label);
                }
            }
        });
    });
    focus(&mut menu, "File");
    press(&mut menu, Key::ArrowDown);
    type_text(&mut menu, "New w");
    assert_eq!(menu.state(), &Vec::<&str>::new());
    assert_eq!(focused_label(&menu).as_deref(), Some("New window"));
    // Past the pause no search runs, so a space is the row's own key.
    menu.run_steps(100);
    press(&mut menu, Key::Space);
    assert_eq!(menu.state(), &["New window"]);
}

/// A menu of the given size holding rows to measure.
fn sized_menu(size: rusty_components::Size) -> impl FnMut(&mut egui::Ui, &mut Vec<&'static str>) {
    move |ui, chosen| {
        let _ = DropdownMenu::new("Pick").size(size).show(ui, |menu| {
            if menu.item("One").clicked() {
                chosen.push("One");
            }
            menu.separator();
            menu.section("Later");
            if menu.item("Two").clicked() {
                chosen.push("Two");
            }
        });
    }
}

// RC-MENU-2.1: a row is as tall as a control of the menu's size, with 8 px side padding (6 at sm,
// 10 at lg), washed with the hover color while hovered and the pressed color while pressed.
#[test]
fn rc_menu_2_1_rows_take_the_menus_size_and_wash_under_the_pointer() {
    use rusty_components::Size;
    for (size, padding) in [(Size::Sm, 6.0), (Size::Md, 8.0), (Size::Lg, 10.0)] {
        let mut harness = harness(Vec::new(), sized_menu(size));
        click(&mut harness, "Pick");
        let theme = rusty_components::Theme::of_ctx(&harness.ctx);
        let one = row(&harness, "One");
        assert!(
            (one.height() - size.control_height(theme.tokens)).abs() < 0.5,
            "{size:?}: {one:?}"
        );
        let label = crate::drawing::painted_text(&harness, "One").rect;
        assert!(
            (label.left() - one.left() - padding).abs() < 0.5,
            "{size:?}: {padding} px in: {one:?} {label:?}"
        );
        if size == Size::Md {
            harness.hover_at(one.center());
            harness.run_steps(PASSES);
            assert!(
                fills_in(&harness, theme.hover())
                    .iter()
                    .any(|wash| wash.contains_rect(one.shrink(1.0))),
                "hovered"
            );
            harness.event(primary(one.center(), true));
            harness.run_steps(2);
            assert!(
                fills_in(&harness, theme.pressed())
                    .iter()
                    .any(|wash| wash.contains_rect(one.shrink(1.0))),
                "pressed"
            );
        }
    }
}

// RC-MENU-2.3: section headers are muted, strong and extra small; a separator is a border line
// with 4 px above and below.
#[test]
fn rc_menu_2_3_headers_and_separators() {
    let mut harness = harness(Vec::new(), sized_menu(rusty_components::Size::Md));
    click(&mut harness, "Pick");
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let header = crate::drawing::painted_text(&harness, "Later");
    assert_eq!(header.color, theme.muted());
    assert_eq!(
        header.format.font_id,
        theme.font(theme.tokens.font_size_xs, rusty_theme::Weight::Strong)
    );
    let one = row(&harness, "One");
    let line = segments(&harness.output().shapes)
        .find(|(points, stroke)| {
            stroke.color == theme.border()
                && points[0].y > one.bottom()
                && points[0].y < header.rect.top()
        })
        .map(|(points, _)| points[0].y)
        .expect("a separator between the rows");
    // `.ui-menu { gap: 1px }` between items, then `.ui-menu-separator { margin: 4px 0 }`, then
    // the middle of the 1 px line.
    assert!(
        (line - one.bottom() - 5.5).abs() < 0.01,
        "4 px above: {line} {one:?}"
    );
}

// RC-MENU-2.4: a checkable row with a glyph keeps both: the check in the lead column, then the
// glyph, then the label.
#[test]
fn rc_menu_2_4_a_checked_row_with_a_glyph_keeps_both() {
    let mut harness = harness((), |ui, ()| {
        let _ = DropdownMenu::new("View").show(ui, |menu| {
            let _ = menu.add(
                MenuItem::new("Grid")
                    .glyph(rusty_components::Glyph::Plus)
                    .checked(true),
            );
        });
    });
    click(&mut harness, "View");
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let grid = harness.rect_of(Role::MenuItemCheckBox, "Grid");
    let inside: Vec<egui::epaint::ClippedShape> = harness
        .output()
        .shapes
        .iter()
        .filter(|clipped| grid.contains_rect(clipped.shape.visual_bounding_rect()))
        .cloned()
        .collect();
    let check = crate::drawing::outline(&inside, theme.accent_ink());
    crate::drawing::assert_draws_glyph(
        &check,
        rusty_components::Glyph::Check,
        16.0,
        theme.accent_ink(),
        "the check",
    );
    let label = crate::drawing::painted_text(&harness, "Grid").rect;
    // The check's column, then the glyph's, each 16 px and 8 px after.
    assert!(
        (label.left() - grid.left() - 8.0 - 48.0).abs() < 0.5,
        "{grid:?} {label:?}"
    );
    let text = crate::drawing::painted_text(&harness, "Grid").color;
    let glyph = crate::drawing::outline(&inside, text);
    let left = glyph
        .iter()
        .fold(f32::INFINITY, |left, point| left.min(point.x));
    assert!(!glyph.is_empty() && left.is_finite(), "the glyph draws");
}

// RC-MENU-2.6: `focusable_when_disabled` keeps a disabled row reachable by keys, its description
// read, and it still refuses presses.
#[test]
fn rc_menu_2_6_a_disabled_row_can_stay_reachable() {
    let menu = |focusable: bool| {
        move |ui: &mut egui::Ui, chosen: &mut Vec<&'static str>| {
            let _ = DropdownMenu::new("Pick").show(ui, |menu| {
                if menu.item("One").clicked() {
                    chosen.push("One");
                }
                let archive = MenuItem::new("Archive")
                    .enabled(false)
                    .focusable_when_disabled(focusable)
                    .description("Ask an owner to archive");
                if menu.add(archive).clicked() {
                    chosen.push("Archive");
                }
                if menu.item("Three").clicked() {
                    chosen.push("Three");
                }
            });
        }
    };
    let mut skipping = harness(Vec::new(), menu(false));
    focus(&mut skipping, "Pick");
    press(&mut skipping, Key::ArrowDown);
    press(&mut skipping, Key::ArrowDown);
    assert_eq!(focused_label(&skipping).as_deref(), Some("Three"));
    let mut reachable = harness(Vec::new(), menu(true));
    focus(&mut reachable, "Pick");
    press(&mut reachable, Key::ArrowDown);
    press(&mut reachable, Key::ArrowDown);
    assert_eq!(focused_label(&reachable).as_deref(), Some("Archive"));
    let archive = reachable.get_by_role_and_label(Role::MenuItem, "Archive");
    assert!(archive.accesskit_node().is_disabled());
    assert_eq!(
        archive.accesskit_node().description().as_deref(),
        Some("Ask an owner to archive")
    );
    press(&mut reachable, Key::Enter);
    click(&mut reachable, "Archive");
    assert_eq!(reachable.state(), &Vec::<&str>::new(), "refuses presses");
}

// RC-MENU-3.5: the trigger's chevron turns half a turn while the menu is open, over the fast
// duration.
#[test]
fn rc_menu_3_5_the_chevron_turns_while_open() {
    let mut harness = Harness::builder()
        .with_size(vec2(600.0, 400.0))
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(sized_menu(rusty_components::Size::Md), Vec::new());
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    harness
        .ctx
        .all_styles_mut(|style| style.animation_time = theme.tokens.duration_fast);
    harness.run_steps(PASSES);
    let chevron = |harness: &Harness<'_, Vec<&'static str>>| {
        let trigger = harness.rect_of(Role::Button, "Pick");
        let color = crate::drawing::painted_text(harness, "Pick").color;
        let inside: Vec<egui::epaint::ClippedShape> = harness
            .output()
            .shapes
            .iter()
            .filter(|clipped| trigger.contains_rect(clipped.shape.visual_bounding_rect()))
            .cloned()
            .collect();
        (crate::drawing::outline(&inside, color), color)
    };
    let icon = rusty_components::Size::Md.icon_size(theme.tokens);
    let (closed, color) = chevron(&harness);
    crate::drawing::assert_draws_turned_glyph(
        &closed,
        (rusty_components::Glyph::ChevronDown, 0.0),
        icon,
        color,
        "closed",
    );
    harness.click_label("Pick").run_steps(3);
    let (moving, _) = chevron(&harness);
    let half =
        crate::drawing::glyph_outline(rusty_components::Glyph::ChevronDown, icon, color, 0.5);
    assert!(
        moving != closed && moving != half,
        "turning over the duration"
    );
    harness.run_steps(PASSES);
    let (open, _) = chevron(&harness);
    crate::drawing::assert_draws_turned_glyph(
        &open,
        (rusty_components::Glyph::ChevronDown, 0.5),
        icon,
        color,
        "open",
    );
}

// RC-MENU-5.1: menu titles are small ghost buttons in a row; while one menu is open, hovering
// another title opens that menu instead.
#[test]
fn rc_menu_5_1_hovering_another_title_switches_menus() {
    let mut harness = harness((), |ui, ()| {
        Menubar::new().show(ui, |bar| {
            for (title, row) in [("File", "New"), ("Edit", "Undo")] {
                bar.menu(title, |menu| {
                    let _ = menu.item(row);
                });
            }
        });
    });
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let file = harness.rect_of(Role::MenuItem, "File");
    let edit = harness.rect_of(Role::MenuItem, "Edit");
    assert!(
        (file.center().y - edit.center().y).abs() < 0.5 && edit.left() > file.right(),
        "a row"
    );
    assert!(
        (file.height() - rusty_components::Size::Sm.control_height(theme.tokens)).abs() < 0.5,
        "small: {file:?}"
    );
    assert_eq!(
        fills_in(&harness, theme.surface())
            .iter()
            .filter(|wash| wash.contains_rect(file.shrink(1.0)))
            .count(),
        0,
        "ghost: no fill at rest"
    );
    harness.hover_at(edit.center());
    harness.run_steps(PASSES);
    assert!(!shown(&harness, "Undo"), "hovering alone opens nothing");
    click(&mut harness, "File");
    assert!(shown(&harness, "New"));
    harness.hover_at(edit.center());
    harness.run_steps(PASSES);
    assert!(
        shown(&harness, "Undo") && !shown(&harness, "New"),
        "the hovered title's menu opens"
    );
}

// RC-SELECT-1.2, RC-MENU-5.1: a select's list is a list box of options, named like the select, and
// a bar of menus is a menu bar.
#[test]
fn a_select_is_a_list_and_a_bar_a_menu_bar() {
    let mut harness = harness("pear", |ui, fruit: &mut &'static str| {
        Menubar::new().show(ui, |bar| {
            bar.menu("File", |menu| {
                let _ = menu.item("New");
            });
        });
        let select = Select::new(fruit, [("apple", "Apple"), ("pear", "Pear")]);
        let _ = ui.add(select.label("Fruit"));
    });
    assert_eq!(harness.query_all_by_role(Role::MenuBar).count(), 1);
    assert!(harness.shows(Role::MenuItem, "File"));
    harness.click(Role::ComboBox, "Fruit").run_steps(PASSES);
    assert!(harness.shows(Role::ListBox, "Fruit"));
    let selected = ["Apple", "Pear"].map(|label| {
        let option = harness.get_by_role_and_label(Role::ListBoxOption, label);
        option.accesskit_node().is_selected()
    });
    assert_eq!(selected, [Some(false), Some(true)]);
    assert_eq!(harness.query_all_by_role(Role::Menu).count(), 0);
}

// RC-MENU-3.1, RC-TOOLTIP-1.1: an icon trigger shows its name as a tooltip on keyboard focus, and an
// arrow opens its menu in the same frame: the two are popups of their own.
#[test]
fn an_arrow_opens_the_menu_of_an_icon_button_over_its_tooltip() {
    for keys in [
        [Key::ArrowDown, Key::Escape, Key::ArrowDown],
        [Key::ArrowUp, Key::Escape, Key::ArrowUp],
        [Key::Enter, Key::Escape, Key::ArrowDown],
    ] {
        let mut harness = harness((), |ui, ()| {
            DropdownMenu::from_button(Button::icon(rusty_components::Glyph::Plus, "Add")).show(
                ui,
                |menu| {
                    menu.item("Row");
                    menu.item("Column");
                },
            );
        });
        harness.key_press(Key::Tab);
        harness.run_steps(PASSES);
        for key in keys {
            harness.key_press(key);
            harness.run_steps(PASSES);
        }
        let focused = focused_label(&harness);
        let last = if keys.contains(&Key::ArrowUp) {
            "Column"
        } else {
            "Row"
        };
        assert_eq!(focused.as_deref(), Some(last), "{keys:?}");
    }
}

// RC-MENU-2.11: once one row has a check or a glyph, the labels of all rows start at one edge; a
// menu without any keeps its labels at the padding.
#[test]
fn rc_menu_2_11_labels_start_at_one_edge() {
    for marked in [false, true] {
        let mut harness = harness((), move |ui, ()| {
            let _ = DropdownMenu::new("View").show(ui, |menu| {
                let _ = menu.item("Plain");
                let item = MenuItem::new("Marked");
                let _ = menu.add(if marked { item.checked(true) } else { item });
                let _ = menu.item("Last");
            });
        });
        click(&mut harness, "View");
        let left = |name| crate::drawing::painted_text(&harness, name).rect.left();
        assert!((left("Plain") - left("Marked")).abs() < 0.5, "{marked}");
        assert!((left("Last") - left("Marked")).abs() < 0.5, "{marked}");
        let inset = left("Plain") - row(&harness, "Plain").left();
        assert_eq!(inset > 20.0, marked, "{inset}");
    }
}

// RC-MENU-1.2: a menu that scrolls shows a bar while the pointer is elsewhere.
#[test]
fn a_menu_that_scrolls_shows_a_bar() {
    let bars = |rows: usize| {
        let mut harness = sized(vec2(600.0, 200.0), (), long_menu(0.0, rows));
        click(&mut harness, "Pick");
        let edge = harness.rect_of(Role::MenuItem, "Row 0").right();
        crate::drawing::rects(&harness.output().shapes)
            .filter(|bar| {
                let rect = bar.rect;
                (2.0..=6.0).contains(&rect.width())
                    && rect.height() > 12.0
                    && rect.left() > edge - 12.0
                    && bar.fill != egui::Color32::TRANSPARENT
            })
            .count()
    };
    assert_eq!(bars(3), 0);
    assert!(bars(40) > 0);
}
