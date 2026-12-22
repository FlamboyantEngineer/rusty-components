//! What the shell's widgets promise the keyboard, a finger and the application around them: tabs,
//! splits, docks, scroll regions, carousels and rails (`specs/CHOICE.md`, `specs/SPLIT.md`,
//! `specs/SPLIT-TABS.md`, `specs/DOCK-PANEL.md`, `specs/SCROLL-REGION.md`, `specs/CAROUSEL.md`).

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Role, Ui, pos2, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Button, DropPosition, Orientation, SplitTabs, SplitTabsNode, TabMove, Tabs,
};

/// A window of `width` by `height` around `draw`.
fn app<S: 'static>(
    width: f32,
    height: f32,
    state: S,
    draw: impl FnMut(&mut Ui, &mut S) + 'static,
) -> Harness<'static, S> {
    let mut harness = Harness::builder()
        .with_size(vec2(width, height))
        .with_max_steps(200)
        .build_ui_state(draw, state);
    harness.run_steps(3);
    harness
}

/// The focused widget's name, or its role in angle brackets when it has none.
fn focused<S>(harness: &Harness<'_, S>) -> Option<String> {
    harness
        .query_all_by(|node| node.is_focused())
        .map(|node| {
            let node = node.accesskit_node();
            node.label()
                .unwrap_or_else(|| format!("<{:?}>", node.role()))
        })
        .find(|name| name != "<Window>")
}

/// What `presses` of Tab (Shift+Tab with `back`) focus in turn.
fn tab_walk<S>(harness: &mut Harness<'_, S>, presses: usize, back: bool) -> Vec<String> {
    (0..presses)
        .map(|_| {
            let modifiers = if back {
                Modifiers::SHIFT
            } else {
                Modifiers::NONE
            };
            harness.key_press_modifiers(modifiers, Key::Tab);
            harness.run_steps(3);
            focused(harness).unwrap_or_else(|| "nothing".to_owned())
        })
        .collect()
}

fn button(at: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// Presses at the first point and moves through the others, still holding.
fn hold_along<S>(harness: &mut Harness<'_, S>, points: &[Pos2]) {
    harness.event(Event::PointerMoved(points[0]));
    harness.run_steps(1);
    harness.event(button(points[0], true));
    harness.run_steps(1);
    for pair in points.windows(2) {
        for step in 1..=8 {
            harness.event(Event::PointerMoved(
                pair[0].lerp(pair[1], step as f32 / 8.0),
            ));
            harness.run_steps(1);
        }
    }
}

/// Lifts a finger: the release and the pointer's leaving reach egui in one frame, as every
/// integration sends them on a touch screen.
fn lift_finger<S>(harness: &mut Harness<'_, S>, at: Pos2) {
    harness
        .input_mut()
        .events
        .extend([button(at, false), Event::PointerGone]);
    harness.run_steps(3);
}

// RC-TABS-3.1: the close mark is pressed with a pointer only; it is no Tab stop of its own and
// has no node for assistive technology.
#[test]
fn close_marks_are_no_tab_stops() {
    let mut harness = app(600.0, 300.0, 0_usize, |ui, current| {
        ui.add(Button::new("before"));
        Tabs::new(current, [(0, "One"), (1, "Two"), (2, "Three")])
            .closable(true)
            .show(ui);
        ui.add(Button::new("after"));
    });
    assert_eq!(harness.query_all_by_role(Role::Unknown).count(), 0);
    let walk = tab_walk(&mut harness, 6, false);
    assert!(
        walk.iter().all(|name| !name.starts_with('<')),
        "every stop has a name: {walk:?}"
    );
    assert!(walk.contains(&"after".to_owned()), "{walk:?}");
}

// RC-TABS-2.1: a finger drops a tab where it lifts, though the touch ends the pointer in the
// same frame.
#[test]
fn a_finger_drops_a_tab() {
    let mut harness = app(
        600.0,
        120.0,
        (0_usize, None),
        |ui, (current, moved): &mut (usize, Option<TabMove<usize>>)| {
            let out = Tabs::new(current, [(0, "One"), (1, "Two"), (2, "Three")])
                .reorder(true)
                .show(ui);
            if out.moved.is_some() {
                *moved = out.moved;
            }
        },
    );
    let from = harness.get_by_role_and_label(Role::Tab, "One").rect();
    let onto = harness.get_by_role_and_label(Role::Tab, "Three").rect();
    let end = pos2(onto.right() - 4.0, onto.center().y);
    hold_along(&mut harness, &[from.center(), end]);
    lift_finger(&mut harness, end);
    assert_eq!(
        harness.state().1,
        Some(TabMove {
            key: 0,
            target: 2,
            position: DropPosition::After,
        })
    );
}

// RC-SPLIT-TABS-2.1: a finger drops a tab on another view too.
#[test]
fn a_finger_drops_a_tab_in_another_view() {
    let layout = SplitTabsNode::split(
        "root",
        Orientation::Horizontal,
        vec![
            SplitTabsNode::group("left", vec!["A", "B"]),
            SplitTabsNode::group("right", vec!["C"]),
        ],
    );
    let mut harness = app(600.0, 300.0, layout, |ui, layout| {
        SplitTabs::new("views", layout).show(
            ui,
            |tab| (*tab).into(),
            |ui, tab| {
                ui.label(format!("panel {tab}"));
            },
        );
    });
    let from = harness.get_by_role_and_label(Role::Tab, "A").rect();
    let end = harness.get_by_label("panel C").rect().center() + vec2(100.0, 80.0);
    hold_along(&mut harness, &[from.center(), end]);
    lift_finger(&mut harness, end);
    let view = harness.state().group_of(&"A").map(|group| group.id.clone());
    assert_eq!(view.as_deref(), Some("right"));
}
