//! The context menu of a whole surface, which keeps what it was opened for (`specs/MENU.md`,
//! RC-MENU-6).

use egui::{Key, Modifiers, Rect, Role, Sense, pos2, vec2};
use egui_kittest::Harness;
use rusty_components::{Button, ContextMenu, ContextMenuRequest, Size};

use super::menus::{PASSES, focus, press, settle, sized};
use super::support::{Drive as _, focused_label, primary, right_click};

/// A canvas of two halves, `left` and `right`, and what its menu did.
#[derive(Default)]
struct Canvas {
    selected: Option<&'static str>,
    /// Where the keys open the menu, from the canvas' corner.
    anchor: Option<Rect>,
    asked: Vec<ContextMenuRequest>,
    removed: Vec<String>,
    open_for: Option<String>,
    gone: bool,
}

fn canvas(state: Canvas) -> Harness<'static, Canvas> {
    let mut harness = sized(vec2(600.0, 400.0), state, |ui, state: &mut Canvas| {
        let (rect, surface) = ui.allocate_exact_size(vec2(400.0, 200.0), Sense::click());
        egui::Response::widget_info(&surface, || {
            egui::WidgetInfo::labeled(Role::Canvas, true, "Drawing")
        });
        let mut menu = ContextMenu::new(egui::Id::unique("shapes"))
            .label("Shape actions")
            .size(Size::Sm);
        if let Some(anchor) = state.anchor {
            menu = menu.anchor(anchor.translate(rect.min.to_vec2()));
        }
        let Canvas {
            selected,
            asked,
            removed,
            ..
        } = state;
        let chosen = menu.show(
            &surface,
            |request| {
                asked.push(request);
                if request.keyboard {
                    return selected.map(str::to_owned);
                }
                let at = request.position - rect.min;
                (at.y < 150.0).then(|| if at.x < 200.0 { "left" } else { "right" }.to_owned())
            },
            |menu, shape| {
                let _ = menu.item(format!("Name of {shape}"));
                menu.item("Remove").clicked().then(|| shape.clone())
            },
        );
        removed.extend(chosen.flatten());
        if state.gone {
            menu.close(ui.ctx());
        }
        state.open_for = menu.target(ui.ctx());
        let _ = ui.add(Button::new("Beside"));
    });
    settle(&mut harness);
    harness
}

fn asked(harness: &mut Harness<'_, Canvas>, x: f32, y: f32) {
    let corner = harness.rect_of(Role::Canvas, "Drawing").min;
    right_click(harness, corner + vec2(x, y));
    harness.run_steps(PASSES);
}

// RC-MENU-6.1, RC-MENU-6.3: the pointer's menu keeps its target and its place while the pointer
// goes elsewhere and what is selected changes, and forgets the target once it closed.
#[test]
fn a_surface_menu_keeps_what_it_was_opened_for() {
    let mut harness = canvas(Canvas::default());
    asked(&mut harness, 60.0, 40.0);
    assert!(harness.shows(Role::Menu, "Shape actions"));
    let place = harness.rect_of(Role::MenuItem, "Remove");
    let corner = harness.rect_of(Role::Canvas, "Drawing").min;
    assert!((place.left() - corner.x - 60.0).abs() < 12.0, "{place:?}");
    assert_eq!(harness.state().open_for.as_deref(), Some("left"));
    harness.event(egui::Event::PointerMoved(corner + vec2(380.0, 140.0)));
    harness.state_mut().selected = Some("right");
    harness.run_steps(PASSES);
    assert_eq!(harness.rect_of(Role::MenuItem, "Remove"), place);
    assert!(harness.shows(Role::MenuItem, "Name of left"));
    harness.click(Role::MenuItem, "Remove").run_steps(PASSES);
    assert_eq!(harness.state().removed, ["left"]);
    assert_eq!(harness.state().asked.len(), 1, "asked once");
    assert!(!harness.shows(Role::Menu, "Shape actions"));
    assert_eq!(harness.state().open_for, None);
}

// RC-MENU-6.1: another secondary click opens it for what lies there, and one where there is nothing
// opens none; a press elsewhere closes it.
#[test]
fn a_second_click_asks_again() {
    let mut harness = canvas(Canvas::default());
    asked(&mut harness, 60.0, 20.0);
    asked(&mut harness, 330.0, 20.0);
    assert!(harness.shows(Role::MenuItem, "Name of right"));
    asked(&mut harness, 20.0, 180.0);
    assert!(!harness.shows(Role::Menu, "Shape actions"));
    asked(&mut harness, 60.0, 20.0);
    let beside = harness.rect_of(Role::Button, "Beside").center();
    for pressed in [true, false] {
        harness.event(primary(beside, pressed));
        harness.run();
    }
    harness.run_steps(PASSES);
    assert!(!harness.shows(Role::Menu, "Shape actions"));
}

// RC-MENU-6.2: Shift+F10 and the Menu key open it below its anchor, in the middle of the surface
// without one, on its first row, and give the focus back to the surface.
#[test]
fn keys_open_a_surface_menu_at_its_anchor() {
    let thing = Rect::from_min_size(pos2(250.0, 20.0), vec2(40.0, 30.0));
    for (anchor, at) in [(Some(thing), pos2(250.0, 50.0)), (None, pos2(200.0, 100.0))] {
        for (modifiers, key) in [(Modifiers::SHIFT, Key::F10), (Modifiers::NONE, Key::Menu)] {
            let mut harness = canvas(Canvas {
                selected: Some("right"),
                anchor,
                ..Canvas::default()
            });
            harness.press_with(modifiers, key).run_steps(PASSES);
            assert!(harness.state().asked.is_empty(), "it has no focus yet");
            focus(&mut harness, "Drawing");
            harness.press_with(modifiers, key).run_steps(PASSES);
            assert_eq!(focused_label(&harness).as_deref(), Some("Name of right"));
            let corner = harness.rect_of(Role::Canvas, "Drawing").min;
            let menu = harness.rect_of(Role::MenuItem, "Name of right");
            let off = menu.min - (corner + at.to_vec2());
            assert!(
                off.x.abs() < 12.0 && (0.0..12.0).contains(&off.y),
                "{off:?}"
            );
            press(&mut harness, Key::Escape);
            assert!(!harness.shows(Role::Menu, "Shape actions"));
            assert_eq!(focused_label(&harness).as_deref(), Some("Drawing"));
        }
    }
}

// RC-MENU-6.2: keys with nothing to act on open nothing.
#[test]
fn keys_without_a_target_open_nothing() {
    let mut harness = canvas(Canvas::default());
    focus(&mut harness, "Drawing");
    harness
        .press_with(Modifiers::SHIFT, Key::F10)
        .run_steps(PASSES);
    assert_eq!(harness.state().asked.len(), 1);
    assert!(!harness.shows(Role::Menu, "Shape actions"));
}

// RC-MENU-6.3: the owner closes it when its target is gone.
#[test]
fn the_owner_closes_a_surface_menu() {
    let mut harness = canvas(Canvas::default());
    asked(&mut harness, 60.0, 40.0);
    harness.state_mut().gone = true;
    harness.run_steps(PASSES);
    assert!(!harness.shows(Role::Menu, "Shape actions"));
    assert_eq!(harness.state().open_for, None);
}

// RC-MENU-6.3, RC-MENU-6.5: a caller that opens it itself, as from a button, gives it a target of
// any type.
#[test]
fn a_button_opens_a_surface_menu() {
    let mut harness = sized(
        vec2(600.0, 400.0),
        Vec::new(),
        |ui, chosen: &mut Vec<u8>| {
            let (_, surface) = ui.allocate_exact_size(vec2(400.0, 100.0), Sense::click());
            let button = ui.add(Button::new("More"));
            let menu = ContextMenu::new(egui::Id::unique("bytes"));
            if button.clicked() {
                menu.open(&surface, ContextMenuRequest::below(button.rect), 7_u8);
            }
            let picked = menu.show_open(&surface, |menu, byte: &u8| {
                menu.item("Take").clicked().then_some(*byte)
            });
            chosen.extend(picked.flatten());
        },
    );
    harness.click_label("More").run_steps(PASSES);
    assert_eq!(focused_label(&harness).as_deref(), Some("Take"));
    press(&mut harness, Key::Enter);
    assert_eq!(*harness.state(), [7]);
}

// RC-MENU-6.4: with parts, a secondary click on any of them and the keys while any has the focus
// open the surface's menu, the keys below that part.
#[test]
fn a_surface_menu_answers_for_its_parts() {
    let mut harness = sized(vec2(600.0, 400.0), (), |ui, ()| {
        let group = ui.scope(|ui| {
            let _ = ui.add(Button::new("Cut"));
            let _ = ui.add(Button::new("Fold"));
        });
        let _ = ui.add(Button::new("Outside"));
        let _ = ContextMenu::new(egui::Id::unique("group"))
            .with_parts(true)
            .show(
                &group.response,
                |_| Some(()),
                |menu, ()| {
                    let _ = menu.item("Tidy");
                },
            );
    });
    let fold = harness.rect_of(Role::Button, "Fold");
    right_click(&mut harness, fold.center());
    harness.run_steps(PASSES);
    assert!(harness.shows(Role::MenuItem, "Tidy"));
    press(&mut harness, Key::Escape);
    let outside = harness.rect_of(Role::Button, "Outside").center();
    right_click(&mut harness, outside);
    harness.run_steps(PASSES);
    assert!(!harness.shows(Role::MenuItem, "Tidy"));
    focus(&mut harness, "Outside");
    harness.press(Key::Menu).run_steps(PASSES);
    assert!(!harness.shows(Role::MenuItem, "Tidy"));
    focus(&mut harness, "Fold");
    harness.press(Key::Menu).run_steps(PASSES);
    let tidy = harness.rect_of(Role::MenuItem, "Tidy");
    assert!(tidy.top() >= fold.bottom() && tidy.top() < fold.bottom() + 12.0);
    press(&mut harness, Key::Escape);
    assert_eq!(focused_label(&harness).as_deref(), Some("Fold"));
}
