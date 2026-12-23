//! Only the primary button drags, and nothing the other buttons do disturbs it (specs/FOCUS.md).

use std::collections::BTreeSet;

use egui::{Event, Modifiers, PointerButton, Pos2, Role, Ui, pos2, vec2};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{
    Carousel, ColorField, DockPane, DockPanel, DragTrigger, ListView, ListViewItem, Orientation,
    Pane, ResizeHandle, SplitView, Tabs, ZoomControl,
};

/// Which buttons drag.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hand {
    Only(PointerButton),
    /// The primary one, with a press and a release of the secondary one on the way.
    Interrupted,
}

fn send<S>(harness: &mut Harness<'_, S>, event: Event) {
    harness.input_mut().events.push(event);
    harness.step();
}

fn button<S>(harness: &mut Harness<'_, S>, pos: Pos2, button: PointerButton, pressed: bool) {
    let event = Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    };
    send(harness, event);
}

fn drag<S>(harness: &mut Harness<'_, S>, from: Pos2, to: Pos2, hand: Hand) {
    let main = match hand {
        Hand::Only(button) => button,
        Hand::Interrupted => PointerButton::Primary,
    };
    send(harness, Event::PointerMoved(from));
    button(harness, from, main, true);
    for step in 1..=6 {
        let at = from + (to - from) * (step as f32 / 6.0);
        send(harness, Event::PointerMoved(at));
        if hand == Hand::Interrupted && step == 3 {
            button(harness, at, PointerButton::Secondary, true);
        }
        if hand == Hand::Interrupted && step == 4 {
            button(harness, at, PointerButton::Secondary, false);
        }
    }
    button(harness, to, main, false);
    harness.run_steps(2);
}

/// Drags on fresh harnesses of `make` between the `spots`: the primary button changes what `read`
/// reports, the others leave it, and a second button in mid-drag makes no difference.
#[track_caller]
pub(super) fn assert_only_the_primary_button_drags<S>(
    name: &str,
    make: impl Fn() -> Harness<'static, S>,
    spots: impl Fn(&Harness<'static, S>) -> (Pos2, Pos2),
    read: impl Fn(&Harness<'static, S>) -> String,
) {
    let after = |hand: Option<Hand>| {
        let mut harness = make();
        harness.run_steps(4);
        if let Some(hand) = hand {
            let (from, to) = spots(&harness);
            drag(&mut harness, from, to, hand);
        }
        read(&harness)
    };
    let before = after(None);
    let dragged = after(Some(Hand::Only(PointerButton::Primary)));
    assert_ne!(dragged, before, "{name}: the primary button drags");
    for other in [PointerButton::Secondary, PointerButton::Middle] {
        let left = after(Some(Hand::Only(other)));
        assert_eq!(left, before, "{name}: {other:?} drags nothing");
    }
    let interrupted = after(Some(Hand::Interrupted));
    assert_eq!(interrupted, dragged, "{name}: a second button in mid-drag");
}

/// Runs a pass of the application in which the harness's page is not drawn.
fn away<S>(harness: &Harness<'_, S>, events: Vec<Event>) {
    let input = egui::RawInput {
        events,
        ..harness.input().clone()
    };
    let output = harness.ctx.run_ui(input, |_| {});
    assert_eq!(output.platform_output.commands, [], "an empty page");
}

/// Drags between the `spots` on a harness of `make` and lets go while its page is not drawn: when
/// it draws again, and after a click where the pointer is, `read` reports what it does without the
/// drag (RC-FOCUS-3.3).
#[track_caller]
pub(super) fn assert_a_drag_let_go_unseen_is_over<S>(
    name: &str,
    make: impl Fn() -> Harness<'static, S>,
    spots: impl Fn(&Harness<'static, S>) -> (Pos2, Pos2),
    read: impl Fn(&Harness<'static, S>) -> String,
) {
    let primary = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let reads = |dragged: bool| {
        let mut harness = make();
        harness.run_steps(4);
        let (from, to) = spots(&harness);
        if dragged {
            send(&mut harness, Event::PointerMoved(from));
            button(&mut harness, from, PointerButton::Primary, true);
            for step in 1..=6 {
                let at = from + (to - from) * (step as f32 / 6.0);
                send(&mut harness, Event::PointerMoved(at));
            }
            away(&harness, vec![primary(to, false)]);
        } else {
            send(&mut harness, Event::PointerMoved(to));
        }
        away(&harness, Vec::new());
        harness.run_steps(3);
        let back = read(&harness);
        button(&mut harness, to, PointerButton::Primary, true);
        button(&mut harness, to, PointerButton::Primary, false);
        harness.run_steps(2);
        (back, read(&harness))
    };
    let (dragged, still) = (reads(true), reads(false));
    assert_eq!(dragged.0, still.0, "{name}: once it draws again");
    assert_eq!(dragged.1, still.1, "{name}: after a click");
}

fn page<S: 'static>(state: S, show: fn(&mut Ui, &mut S)) -> Harness<'static, S> {
    Harness::builder()
        .with_size(vec2(800.0, 500.0))
        .build_ui_state(show, state)
}

fn center<S>(harness: &Harness<'_, S>, role: Role, label: &str) -> Pos2 {
    harness.get_by_role_and_label(role, label).rect().center()
}

// RC-FOCUS-3.1, 3.2
#[test]
fn only_the_primary_button_moves_a_tab() {
    assert_only_the_primary_button_drags(
        "tabs",
        || {
            page(Vec::<String>::new(), |ui, moves| {
                let mut current = "a";
                let tabs = [("a", "First"), ("b", "Second"), ("c", "Third")];
                let out = Tabs::new(&mut current, tabs.to_vec())
                    .reorder(true)
                    .show(ui);
                moves.extend(out.moved.map(|moved| format!("{moved:?}")));
            })
        },
        |harness| {
            let to = harness.get_by_role_and_label(Role::Tab, "Third").rect();
            let to = pos2(to.right() - 4.0, to.center().y);
            (center(harness, Role::Tab, "First"), to)
        },
        |harness| harness.state().join(" "),
    );
}

// RC-FOCUS-3.1, 3.2
#[test]
fn only_the_primary_button_moves_a_row() {
    assert_only_the_primary_button_drags(
        "list view",
        || {
            page(Vec::<String>::new(), |ui, moves| {
                let entries =
                    ["First", "Second", "Third"].map(|name| ListViewItem::new(name, name).into());
                let out = ListView::new("list").reorder(Some(DragTrigger::Row)).show(
                    ui,
                    &entries,
                    &mut BTreeSet::new(),
                    |_, _| (),
                );
                moves.extend(out.moved.map(|moved| format!("{moved:?}")));
            })
        },
        |harness| {
            let to = harness.get_by_role_and_label(Role::Row, "First").rect();
            let to = pos2(to.center().x, to.top() + 2.0);
            (center(harness, Role::Row, "Third"), to)
        },
        |harness| harness.state().join(" "),
    );
}

// RC-FOCUS-3.1, 3.2
#[test]
fn only_the_primary_button_moves_a_separator() {
    assert_only_the_primary_button_drags(
        "resize handle",
        || {
            page(200.0_f32, |ui, value| {
                ui.add(ResizeHandle::new(value, Orientation::Horizontal).range(100.0..=600.0));
            })
        },
        |harness| {
            let from = center(harness, Role::Splitter, "Resize");
            (from, from + vec2(80.0, 0.0))
        },
        |harness| format!("{:.1}", harness.state()),
    );
    assert_only_the_primary_button_drags(
        "split view",
        || {
            page(String::new(), |ui, sizes| {
                let state = SplitView::new("drags")
                    .pane(Pane::percent("nav"))
                    .pane(Pane::percent("main"))
                    .show(ui, |ui, pane| {
                        ui.label(pane);
                    })
                    .state;
                *sizes = format!("{:.1?}", state.size_of("nav"));
            })
        },
        |harness| {
            let from = center(harness, Role::Splitter, "Resize nav and main");
            (from, from + vec2(80.0, 0.0))
        },
        |harness| harness.state().clone(),
    );
    assert_only_the_primary_button_drags(
        "dock panel",
        || {
            page(String::new(), |ui, size| {
                let out = DockPanel::new("drags", "Details")
                    .pane(DockPane::new("properties", "Properties"))
                    .show(ui, |_| ());
                *size = format!("{:.1}", out.state.size);
            })
        },
        |harness| {
            let from = center(harness, Role::Splitter, "Resize Details");
            (from, from + vec2(40.0, 0.0))
        },
        |harness| harness.state().clone(),
    );
}

// RC-FOCUS-3.1, 3.2
#[test]
fn only_the_primary_button_sets_a_slider() {
    assert_only_the_primary_button_drags(
        "zoom control",
        || {
            page(100.0, |ui, zoom| {
                ZoomControl::new(zoom).show(ui);
            })
        },
        |harness| {
            let slider = harness
                .get_by_role_and_label(Role::Slider, "Zoom level")
                .rect();
            let to = pos2(slider.right() - 2.0, slider.center().y);
            (slider.center(), to)
        },
        |harness| format!("{:.1}", harness.state()),
    );
    assert_only_the_primary_button_drags(
        "color",
        || {
            let mut harness = page(Some("#4d79ff".to_owned()), |ui, color| {
                ColorField::new("Accent", color).show(ui);
            });
            harness.run();
            harness
                .get_by_role_and_label(Role::Button, "Accent")
                .click();
            harness.run();
            harness
        },
        |harness| {
            let from = center(harness, Role::Slider, "Hue");
            (from, from + vec2(40.0, 0.0))
        },
        |harness| format!("{:?}", harness.state()),
    );
}

// RC-FOCUS-3.1, 3.2
#[test]
fn only_the_primary_button_turns_a_carousel() {
    assert_only_the_primary_button_drags(
        "carousel",
        || {
            page(0_usize, |ui, index| {
                Carousel::new("carousel", "Pictures", 3)
                    .index(index)
                    .swiping(true)
                    .show(ui, |ui, index| {
                        ui.label(format!("Slide {index}"));
                        ui.allocate_space(vec2(100.0, 100.0));
                    });
            })
        },
        |harness| {
            let slide = harness.get_by_label("Slide 0").rect();
            let from = slide.left_top() + vec2(300.0, 60.0);
            (from, from - vec2(120.0, 0.0))
        },
        |harness| harness.state().to_string(),
    );
}

// RC-CAROUSEL-2.3: a swipe whose pointer leaves the window stays where it was, and letting go out
// there turns the page as it does inside.
#[test]
fn a_swipe_let_go_outside_the_window_turns_the_page() {
    let mut harness = page(0_usize, |ui, index| {
        Carousel::new("carousel", "Pictures", 3)
            .index(index)
            .swiping(true)
            .show(ui, |ui, index| {
                ui.label(format!("Slide {index}"));
                ui.allocate_space(vec2(100.0, 100.0));
            });
    });
    harness.run_steps(4);
    let at_rest = harness.get_by_label("Slide 0").rect().left();
    let from = harness.get_by_label("Slide 0").rect().left_top() + vec2(300.0, 60.0);
    send(&mut harness, Event::PointerMoved(from));
    button(&mut harness, from, PointerButton::Primary, true);
    let to = from - vec2(200.0, 0.0);
    for at in [from.lerp(to, 0.5), to] {
        send(&mut harness, Event::PointerMoved(at));
    }
    send(&mut harness, Event::PointerGone);
    harness.run_steps(2);
    let held = harness.get_by_label("Slide 0").rect().left();
    assert!((held - (at_rest - 200.0)).abs() < 1.0, "held at {held}");
    button(&mut harness, to, PointerButton::Primary, false);
    harness.run_steps(2);
    assert_eq!(*harness.state(), 1);
}
