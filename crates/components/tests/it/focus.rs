//! What takes focus shows, in every scrolling place (specs/FOCUS.md).

use egui::{Key, Modifiers, Rect, Role, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Button, Dialog, NumberField, PinInput, ScrollRegion, SearchField, TextField,
};

fn focused(harness: &Harness<'_, impl Sized>) -> Option<(String, Rect)> {
    harness
        .query_by(|node| node.is_focused() && node.label().is_some())
        .map(|node| {
            let label = node.accesskit_node().label().unwrap_or_default();
            (label, node.rect())
        })
}

// RC-FOCUS-1.3: Tab through a dialog taller than the window keeps the focused field on screen.
#[test]
fn a_dialog_scrolls_to_the_field_that_takes_focus() {
    let mut harness = Harness::builder()
        .with_size(vec2(600.0, 400.0))
        .build_ui_state(
            |ui, values: &mut Vec<String>| {
                let mut open = true;
                Dialog::new("d")
                    .title("Record")
                    .show(ui.ctx(), &mut open, |ui, _| {
                        for (index, value) in values.iter_mut().enumerate() {
                            TextField::new(format!("f{index}"), value).show(ui);
                        }
                    });
            },
            vec![String::new(); 14],
        );
    harness.run();
    let mut seen = Vec::new();
    for _ in 0..16 {
        harness.key_press(Key::Tab);
        harness.run();
        if let Some((label, rect)) = focused(&harness)
            && label.starts_with('f')
        {
            assert!(
                rect.top() >= 0.0 && rect.bottom() <= 400.0,
                "{label} has focus out of view, at {rect:?}"
            );
            seen.push(label);
        }
    }
    assert!(seen.contains(&"f13".to_owned()), "{seen:?}");
}

// RC-FOCUS-1.3: the same in a scroll region, in both directions, for each kind of control.
#[test]
fn a_scroll_region_scrolls_to_what_takes_focus() {
    let mut harness = Harness::builder()
        .with_size(vec2(400.0, 300.0))
        .build_ui_state(
            |ui, (text, search, pin, number): &mut (String, String, String, _)| {
                ScrollRegion::new("Page").max_height(280.0).show(ui, |ui| {
                    for index in 0..9 {
                        ui.add(Button::new(format!("b{index}")));
                    }
                    TextField::new("Text", text).show(ui);
                    for index in 10..19 {
                        ui.add(Button::new(format!("b{index}")));
                    }
                    SearchField::new("Search", search).show(ui);
                    for index in 20..29 {
                        ui.add(Button::new(format!("b{index}")));
                    }
                    PinInput::new("Pin", pin, 4).show(ui);
                    for index in 30..39 {
                        ui.add(Button::new(format!("b{index}")));
                    }
                    NumberField::new("Number", number).show(ui);
                });
            },
            (String::new(), String::new(), String::new(), None),
        );
    harness.run();
    let mut count = 0;
    for (modifiers, steps) in [(Modifiers::NONE, 44), (Modifiers::SHIFT, 40)] {
        for _ in 0..steps {
            harness.key_press_modifiers(modifiers, Key::Tab);
            harness.run();
            if let Some((label, rect)) = focused(&harness)
                && label != "Page"
            {
                assert!(
                    rect.top() >= -0.5 && rect.bottom() <= 300.0,
                    "{label} has focus out of view, at {rect:?}"
                );
                count += 1;
            }
        }
    }
    assert!(count > 70, "{count}");
}

// RC-FOCUS-1.3: a press focuses a control that is partly out of view without moving it.
#[test]
fn a_press_does_not_move_the_control_it_focuses() {
    let mut harness = Harness::builder()
        .with_size(vec2(400.0, 300.0))
        .build_ui_state(
            |ui, text: &mut String| {
                egui::ScrollArea::vertical()
                    .max_height(100.0)
                    .show(ui, |ui| {
                        ui.add_space(55.0);
                        TextField::new("Text", text).show(ui);
                        ui.add_space(200.0);
                    });
            },
            String::new(),
        );
    harness.run();
    let before = harness
        .get_by_role_and_label(Role::TextInput, "Text")
        .rect();
    let at = egui::pos2(before.center().x, before.top() + 4.0);
    assert!(
        before.bottom() > 108.0 && before.top() < 104.0,
        "{before:?}"
    );
    harness.hover_at(at);
    harness.drag_at(at);
    harness.run();
    harness.drop_at(at);
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::TextInput, "Text")
            .is_focused()
    );
    assert_eq!(
        harness
            .get_by_role_and_label(Role::TextInput, "Text")
            .rect(),
        before
    );
}
