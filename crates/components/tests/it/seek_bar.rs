//! Behaviour of the progress bar a reader moves (`RC-PROGRESS-3`), by role and label.

use egui::{Key, Modifiers, Rect, Role, Ui, pos2, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{Button, Glyph, ProgressBar, Size, TooltipExt as _};

use super::drawing::{assert_painted, circles, painted_texts};
use super::support::{Drive as _, press_at, window_of};

/// A frame among 11, and how often the bar said it changed.
#[derive(Default)]
struct Frames {
    frame: usize,
    changes: usize,
}

fn frames(frame: usize) -> Harness<'static, Frames> {
    let state = Frames { frame, changes: 0 };
    let mut harness = window_of(vec2(400.0, 200.0), state, |ui, state: &mut Frames| {
        let bar = ProgressBar::steps(&mut state.frame, 11)
            .label("Frame")
            .width(214.0);
        if ui.add(bar).tooltip("Drag or use the arrow keys").changed() {
            state.changes += 1;
        }
    });
    harness.run();
    harness
}

/// Where step `step` of [`frames`] lies: 20 px apart, from half a thumb inside the bar.
fn place(bar: Rect, step: u8) -> egui::Pos2 {
    pos2(bar.min.x + 8.0 + 19.8 * f32::from(step), bar.center().y)
}

// RC-PROGRESS-3.1: a click takes the nearest step and a drag follows the pointer, past the end too.
#[test]
fn a_click_and_a_drag_choose_a_step() {
    let mut harness = frames(0);
    let bar = harness.rect_of(Role::Slider, "Frame");
    press_at(&mut harness, place(bar, 4) + vec2(5.0, 9.0), true);
    harness.run();
    assert_eq!(harness.state().frame, 4, "the press moves it");
    harness.hover_at(place(bar, 7));
    harness.run();
    assert_eq!(harness.state().frame, 7);
    harness.hover_at(pos2(bar.max.x + 60.0, bar.max.y + 40.0));
    harness.run();
    assert_eq!(harness.state().frame, 10);
    press_at(
        &mut harness,
        pos2(bar.max.x + 60.0, bar.max.y + 40.0),
        false,
    );
    harness.run();
    harness.hover_at(place(bar, 2));
    harness.run();
    assert_eq!(harness.state().frame, 10, "the lift lets go");
    assert_eq!(harness.state().changes, 3);
    assert!(harness.has_focus(Role::Slider, "Frame"));
}

// RC-PROGRESS-3.2: the arrows, Page keys, Home and End move the focused bar and stop at its ends; a
// modifier leaves it alone.
#[test]
fn the_keys_move_a_focused_bar() {
    let mut harness = frames(5);
    harness.focus(Role::Slider, "Frame").run();
    for (key, frame) in [
        (Key::ArrowRight, 6),
        (Key::ArrowUp, 7),
        (Key::ArrowLeft, 6),
        (Key::ArrowDown, 5),
        (Key::PageUp, 6),
        (Key::PageDown, 5),
        (Key::Home, 0),
        (Key::ArrowLeft, 0),
        (Key::End, 10),
        (Key::ArrowRight, 10),
    ] {
        harness.press(key).run();
        assert_eq!(harness.state().frame, frame, "{key:?}");
    }
    assert_eq!(harness.state().changes, 8, "the ends change nothing");
    harness.press_with(Modifiers::CTRL, Key::ArrowLeft).run();
    assert_eq!(harness.state().frame, 10);
    assert!(harness.has_focus(Role::Slider, "Frame"));
}

fn seconds(ui: &mut Ui, position: &mut f64) {
    let clock = |at: f64| format!("{at:.0} s");
    let bar = ProgressBar::seek(position, 10.0..=60.0)
        .label("Time")
        .show_value(true)
        .key_step(5.0)
        .format_position(clock);
    ui.add(bar);
}

// RC-PROGRESS-3.1, RC-PROGRESS-3.2: a range steps by `key_step`, shows a position outside it at the
// nearest end and writes only what the reader chose.
#[test]
fn a_range_moves_by_its_key_step() {
    let mut harness = window_of(vec2(300.0, 200.0), 90.0, seconds);
    harness.run();
    assert_eq!(
        harness.value_of(Role::Slider, "Time").as_deref(),
        Some("60 s")
    );
    assert!((*harness.state() - 90.0).abs() < 1e-9, "not written back");
    harness.focus(Role::Slider, "Time").run();
    harness.press(Key::ArrowLeft).run();
    assert!((*harness.state() - 55.0).abs() < 1e-9);
    harness.press(Key::PageDown).run();
    assert!((*harness.state() - 10.0).abs() < 1e-9);
    *harness.state_mut() = f64::NAN;
    harness.run();
    assert_eq!(
        harness.value_of(Role::Slider, "Time").as_deref(),
        Some("10 s")
    );
}

// RC-PROGRESS-3.3, RC-PROGRESS-3.5: the slider tells its position in numbers and words, and shows the
// words only when asked.
#[test]
fn a_seek_bar_tells_its_position() {
    let harness = frames(2);
    let slider = harness.get_by_role_and_label(Role::Slider, "Frame");
    let node = slider.accesskit_node();
    assert_eq!(node.numeric_value(), Some(2.0));
    assert_eq!(node.min_numeric_value(), Some(0.0));
    assert_eq!(node.max_numeric_value(), Some(10.0));
    assert_eq!(node.value().as_deref(), Some("3 of 11"));
    assert!(
        painted_texts(&harness)
            .iter()
            .all(|text| text.text != "3 of 11")
    );
    let mut harness = window_of(vec2(300.0, 200.0), 42.0, seconds);
    harness.run();
    assert_painted(&harness, "42 s");
}

// RC-PROGRESS-3.4: a narrow bar keeps its width and stays off its neighbours, wherever it stands.
#[test]
fn a_narrow_bar_stays_between_its_neighbours() {
    for step in [0, 9] {
        let mut harness = window_of(vec2(300.0, 100.0), step, |ui, step: &mut usize| {
            ui.horizontal(|ui| {
                ui.add(Button::icon(Glyph::Backward, "Back").size(Size::Sm));
                let bar = ProgressBar::steps(step, 10)
                    .label("Frame")
                    .show_label(false);
                ui.add(bar.size(Size::Sm).width(40.0));
                ui.add(Button::icon(Glyph::Forward, "On").size(Size::Sm));
            });
        });
        harness.run();
        let bar = harness.rect_of(Role::Slider, "Frame");
        assert!((bar.width() - 40.0).abs() < 0.01, "{bar:?}");
        let back = harness.rect_of(Role::Button, "Back");
        assert!(
            (bar.height() - back.height()).abs() < 0.01,
            "as tall as its buttons"
        );
        let on = harness.rect_of(Role::Button, "On");
        assert!(back.max.x < bar.min.x && bar.max.x < on.min.x);
        for circle in circles(&harness.output().shapes) {
            let thumb = Rect::from_center_size(circle.center, vec2(14.0, 14.0));
            assert!(bar.contains_rect(thumb), "{thumb:?} in {bar:?}");
        }
    }
}

// RC-PROGRESS-3.6: a bar with one place, or in a disabled scope, does not move.
#[test]
fn a_bar_without_a_way_to_go_is_disabled() {
    let mut harness = window_of(vec2(300.0, 200.0), (0_usize, 3_usize), |ui, (one, off)| {
        ui.add(ProgressBar::steps(one, 1).label("One"));
        ui.add_enabled(false, ProgressBar::steps(off, 9).label("Off"));
    });
    harness.run();
    for name in ["One", "Off"] {
        assert!(harness.is_disabled(Role::Slider, name), "{name}");
        let at = harness.rect_of(Role::Slider, name).center();
        press_at(&mut harness, at, true);
        press_at(&mut harness, at, false);
        harness.run();
    }
    assert_eq!(*harness.state(), (0, 3));
}

// RC-PROGRESS-3.1, RC-PROGRESS-3.6: finite ends whose difference overflows an f64 still make a
// bar that moves by keys and by the pointer.
#[test]
fn a_range_of_the_widest_finite_ends_moves() {
    let mut harness = window_of(vec2(400.0, 200.0), 0.0_f64, |ui, at: &mut f64| {
        ui.add(ProgressBar::seek(at, -f64::MAX..=f64::MAX).label("Wide"));
    });
    harness.run();
    assert!(!harness.is_disabled(Role::Slider, "Wide"));
    harness.focus(Role::Slider, "Wide").run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    let stepped = *harness.state();
    assert!(
        stepped.is_finite() && (stepped - f64::MAX / 50.0).abs() < f64::MAX / 1e6,
        "a hundredth of the way: {stepped}"
    );
    let bar = harness.rect_of(Role::Slider, "Wide");
    press_at(&mut harness, pos2(bar.max.x - 1.0, bar.center().y), true);
    harness.run();
    press_at(&mut harness, pos2(bar.max.x - 1.0, bar.center().y), false);
    harness.run();
    assert!(
        (*harness.state() - f64::MAX).abs() < f64::MAX / 1e6,
        "{}",
        harness.state()
    );
    harness.key_press(Key::Home);
    harness.run();
    assert!(
        (*harness.state() + f64::MAX).abs() < f64::MAX / 1e6,
        "{}",
        harness.state()
    );
}

// RC-PROGRESS-3.3: a bar of no steps says so instead of naming a step that is not there.
#[test]
fn a_bar_of_no_steps_reads_0_of_0() {
    let mut harness = window_of(vec2(300.0, 200.0), 0_usize, |ui, at: &mut usize| {
        ui.add(ProgressBar::steps(at, 0).label("None"));
    });
    harness.run();
    let value = harness
        .get_by_role_and_label(Role::Slider, "None")
        .accesskit_node()
        .value();
    assert_eq!(value.as_deref(), Some("0 of 0"));
}
