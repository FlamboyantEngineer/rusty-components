//! Behaviour of the floating toolbar, driven by role and label as a user would.

use egui::{Key, Rect, Role, pos2, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{Button, FloatingToolbar, Glyph, Input, ToggleButton};

struct Host {
    text: String,
    open: bool,
    bold: bool,
    /// The target's top, moved by the test as a scroll would.
    top: f32,
    closes: u32,
    entered: u32,
    left: u32,
}

fn host() -> Host {
    Host {
        text: String::new(),
        open: true,
        bold: false,
        top: 200.0,
        closes: 0,
        entered: 0,
        left: 0,
    }
}

fn harness() -> Harness<'static, Host> {
    Harness::builder()
        .with_size(vec2(600.0, 500.0))
        .build_ui_state(
            |ui, host: &mut Host| {
                ui.add(Input::new(&mut host.text).label("Notes").id_salt("notes"));
                // The visible part of a scroller holding the target, from y 100 to 400.
                let clip = Rect::from_min_max(pos2(0.0, 100.0), pos2(600.0, 400.0));
                let target = Rect::from_min_size(pos2(120.0, host.top), vec2(80.0, 18.0));
                let response = FloatingToolbar::new("format", "Format")
                    .open(host.open)
                    .target(Some(target))
                    .clip(clip)
                    .show(ui, |ui| {
                        ui.add(ToggleButton::icon(&mut host.bold, Glyph::Bold, "Bold"));
                    });
                if response.close {
                    host.open = false;
                    host.closes += 1;
                }
                host.entered += u32::from(response.focus_entered);
                host.left += u32::from(response.focus_left);
            },
            host(),
        )
}

fn toolbar_shown(harness: &Harness<'_, Host>) -> bool {
    harness
        .query_by_role_and_label(Role::Toolbar, "Format")
        .is_some()
}

// RC-FLOATING-TOOLBAR-1.1, RC-FLOATING-TOOLBAR-1.2: a toolbar named by its label floats over the
// target without taking focus from the control beneath it.
#[test]
fn it_floats_without_taking_focus() {
    let mut harness = harness();
    harness.run();
    harness.get_by_label("Notes").focus();
    harness.run();
    assert!(toolbar_shown(&harness));
    let bold = harness.get_by_role_and_label(Role::Button, "Bold");
    let bounds = bold.accesskit_node().bounding_box().expect("bounds");
    // `top start`: above the target, its start edge on the target's.
    assert!(bounds.y1 <= 200.0);
    assert!((bounds.x0 - 120.0).abs() < 12.0);
    assert!(harness.get_by_label("Notes").accesskit_node().is_focused());
    harness.state_mut().open = false;
    harness.run();
    assert!(!toolbar_shown(&harness));
    assert!(harness.get_by_label("Notes").accesskit_node().is_focused());
}

// RC-FLOATING-TOOLBAR-1.1: out of the scroller's view the toolbar hides, unless focus is in it.
#[test]
fn it_hides_with_its_target_unless_focused() {
    let mut harness = harness();
    harness.run();
    harness.state_mut().top = 40.0;
    harness.run();
    assert!(!toolbar_shown(&harness));
    harness.state_mut().top = 200.0;
    harness.run();
    assert!(toolbar_shown(&harness));
    harness.get_by_role_and_label(Role::Button, "Bold").focus();
    harness.run();
    assert_eq!(harness.state().entered, 1);
    harness.state_mut().top = 40.0;
    harness.run();
    assert!(toolbar_shown(&harness));
    harness.get_by_label("Notes").focus();
    harness.run();
    harness.run();
    assert_eq!(harness.state().left, 1);
    assert!(!toolbar_shown(&harness));
}

// RC-FLOATING-TOOLBAR-1.2: Escape inside the toolbar asks the caller to close it; Escape elsewhere
// is not the toolbar's.
#[test]
fn escape_inside_closes() {
    let mut harness = harness();
    harness.run();
    harness.get_by_label("Notes").focus();
    harness.run();
    harness.key_press(Key::Escape);
    harness.run();
    assert_eq!(harness.state().closes, 0);
    assert!(toolbar_shown(&harness));
    harness.get_by_role_and_label(Role::Button, "Bold").focus();
    harness.run();
    harness.key_press(Key::Escape);
    harness.run();
    assert_eq!(harness.state().closes, 1);
    assert!(!toolbar_shown(&harness));
}

// RC-FLOATING-TOOLBAR-1.2, RC-FOCUS-1.6: the toolbar is one Tab stop; the arrows walk its
// controls.
#[test]
fn a_floating_toolbar_is_one_tab_stop() {
    let mut harness = Harness::builder()
        .with_size(vec2(600.0, 500.0))
        .build_ui(|ui| {
            ui.add(Button::new("Before"));
            let target = Rect::from_min_size(pos2(120.0, 200.0), vec2(80.0, 18.0));
            FloatingToolbar::new("format", "Format")
                .open(true)
                .target(Some(target))
                .show(ui, |ui| {
                    for name in ["Bold", "Italic", "Code"] {
                        ui.add(Button::new(name));
                    }
                });
        });
    harness.run();
    let mut focus_after = |key| {
        harness.key_press(key);
        harness.run();
        let focused = harness.get_by(|node| node.is_focused() && node.label().is_some());
        focused.accesskit_node().label().unwrap_or_default()
    };
    let keys = [
        Key::Tab,
        Key::Tab,
        Key::ArrowRight,
        Key::ArrowRight,
        Key::Tab,
        Key::Tab,
    ];
    assert_eq!(
        keys.map(&mut focus_after),
        ["Before", "Bold", "Italic", "Code", "Before", "Code"]
    );
}
