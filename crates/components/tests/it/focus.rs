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

#[cfg(feature = "conversation")]
/// A page whose last field, far below the edge, takes focus as it is first drawn. The state is
/// whether it is drawn and how often it still asks for focus.
fn page_with_a_focused_end(asks_after: bool) -> Harness<'static, (bool, u8)> {
    Harness::builder()
        .with_size(vec2(400.0, 300.0))
        .build_ui_state(
            move |ui, (drawn, asks): &mut (bool, u8)| {
                egui::ScrollArea::vertical()
                    .max_height(280.0)
                    .show(ui, |ui| {
                        if ui.add(Button::new("Add")).clicked() {
                            *drawn = true;
                        }
                        ui.add_space(900.0);
                        if !*drawn {
                            return;
                        }
                        let id = egui::Id::unique("end");
                        // More than once: a clicked button takes focus back as its click ends.
                        let ask = *asks > 0;
                        *asks = asks.saturating_sub(1);
                        if ask && !asks_after {
                            ui.memory_mut(|memory| memory.request_focus(id));
                        }
                        rusty_components::MessageComposer::new("end-composer")
                            .label("End")
                            .input_id(id)
                            .show(ui);
                        if ask && asks_after {
                            ui.memory_mut(|memory| memory.request_focus(id));
                        }
                    });
            },
            (false, 3),
        )
}

// RC-FOCUS-1.3: a field that takes focus by itself as the page opens leaves the page at its top,
// whether it asks before or after it draws; Tab then scrolls as ever.
#[cfg(feature = "conversation")]
#[test]
fn a_page_stays_at_its_top_when_a_field_takes_focus_as_it_opens() {
    for asks_after in [false, true] {
        for steps_before in [0, 5] {
            let mut harness = page_with_a_focused_end(asks_after);
            harness.run_steps(steps_before);
            harness.state_mut().0 = true;
            harness.run_steps(12);
            let field = harness.get_by_role_and_label(Role::MultilineTextInput, "End");
            assert!(field.is_focused());
            assert!(field.rect().top() > 800.0, "{:?}", field.rect());
            harness.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
            harness.run();
            harness.key_press(Key::Tab);
            harness.run();
            let field = harness.get_by_role_and_label(Role::MultilineTextInput, "End");
            assert!(field.is_focused());
            assert!(field.rect().bottom() <= 300.0, "{:?}", field.rect());
        }
    }
}

// RC-FOCUS-1.3: a field that a press adds and focuses scrolls into view.
#[cfg(feature = "conversation")]
#[test]
fn a_field_added_by_a_press_scrolls_into_view() {
    for asks_after in [false, true] {
        let mut harness = page_with_a_focused_end(asks_after);
        harness.run();
        harness.get_by_label("Add").click();
        harness.run();
        let field = harness.get_by_role_and_label(Role::MultilineTextInput, "End");
        assert!(field.is_focused());
        assert!(field.rect().bottom() <= 300.0, "{:?}", field.rect());
    }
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
