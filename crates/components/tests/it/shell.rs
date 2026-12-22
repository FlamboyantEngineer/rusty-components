//! What the shell's widgets promise the keyboard, a finger and the application around them: tabs,
//! splits, docks, scroll regions, carousels and rails (`specs/CHOICE.md`, `specs/SPLIT.md`,
//! `specs/SPLIT-TABS.md`, `specs/DOCK-PANEL.md`, `specs/SCROLL-REGION.md`, `specs/CAROUSEL.md`).

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Role, Ui, pos2, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Button, DockPane, DockPanel, DockPosition, DropPosition, EditorStep, FileUpload,
    FileUploadItem, FileUploadMove, Orientation, SplitTabs, SplitTabsNode, Step, StepColumn,
    StepListEditor, Steps, TabMove, Tabs, ZoomControl,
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

// RC-STEP-LIST-EDITOR-2.4: a finger drops a step where it lifts.
#[test]
fn a_finger_drops_a_step() {
    let steps: Vec<EditorStep> = ["a", "b", "c"].into_iter().map(EditorStep::new).collect();
    let columns = [StepColumn::new("action", "Action")];
    let mut harness = app(700.0, 600.0, steps, move |ui, steps| {
        StepListEditor::new("steps", &columns).show(ui, steps);
    });
    let from = harness.get_by_label("Move step 1").rect().center();
    let end = harness.get_by_label("Move step 3").rect().center();
    hold_along(&mut harness, &[from, end]);
    lift_finger(&mut harness, end);
    let ids: Vec<&str> = harness
        .state()
        .iter()
        .map(|step| step.id.as_str())
        .collect();
    assert_eq!(ids, ["b", "c", "a"]);
}

// RC-FILE-UPLOAD-3.10: a finger drops a listed file where it lifts.
#[test]
fn a_finger_drops_a_file() {
    let files: Vec<FileUploadItem> = ["one", "two", "three"]
        .into_iter()
        .map(|name| FileUploadItem::new(name, name))
        .collect();
    let mut harness = app(
        500.0,
        500.0,
        (files, Vec::new()),
        |ui, (files, moves): &mut (Vec<FileUploadItem>, Vec<FileUploadMove>)| {
            let shown = FileUpload::new("Files")
                .files(files)
                .reorderable(true)
                .show(ui);
            moves.extend(shown.moved);
        },
    );
    let from = harness.get_by_label("Move one").rect().center();
    let end = harness.get_by_label("Move three").rect().center();
    hold_along(&mut harness, &[from, end]);
    lift_finger(&mut harness, end);
    let moves = &harness.state().1;
    assert_eq!(moves.len(), 1);
    assert_eq!(moves[0].target_key, "three");
}

// RC-ZOOM-CONTROL-1.12: two zoom controls in one place are two controls; a key on one leaves the
// other alone.
#[test]
fn two_zoom_controls_are_apart() {
    let mut harness = app(600.0, 300.0, (100.0, 100.0), |ui, zoom: &mut (f64, f64)| {
        ZoomControl::new(&mut zoom.0).show(ui);
        ZoomControl::new(&mut zoom.1).show(ui);
    });
    let sliders: Vec<_> = harness.get_all_by_role(Role::Slider).collect();
    assert_eq!(sliders.len(), 2);
    sliders[0].focus();
    drop(sliders);
    harness.run_steps(3);
    harness.key_press(Key::ArrowRight);
    harness.run_steps(3);
    assert_eq!(*harness.state(), (125.0, 100.0));
}

// RC-STEPS-2.2: two lists of steps in one place are two lists, both in the Tab order.
#[test]
fn two_step_lists_are_apart() {
    let mut harness = app(600.0, 300.0, (), |ui, ()| {
        for list in ["A", "B"] {
            Steps::new(
                ["one", "two", "three"].map(|name| Step::new(name, format!("{list} {name}"))),
            )
            .current("three")
            .pressable(true)
            .show(ui);
        }
    });
    assert!(harness.query_by_label_contains("A one").is_some());
    let walk = tab_walk(&mut harness, 4, false);
    let starts: Vec<&str> = walk.iter().map(|name| &name[..5]).collect();
    assert_eq!(starts, ["A one", "A two", "B one", "B two"]);
}

/// A panel named "Files" with two panes at `position`, between buttons before and after it.
fn docked(position: DockPosition, expanded: bool) -> Harness<'static, ()> {
    app(800.0, 400.0, (), move |ui, ()| {
        ui.add(Button::new("before"));
        let dock = DockPanel::new("dock", "Files")
            .position(position)
            .default_expanded(expanded)
            .pane(DockPane::new("a", "Alpha"))
            .pane(DockPane::new("b", "Beta"))
            .show(ui, |pane| {
                pane.content(|ui| {
                    ui.add(Button::new("inside"));
                });
            });
        dock.main(ui, |ui| {
            ui.add(Button::new("main one"));
            ui.add(Button::new("main two"));
        });
    })
}

// RC-DOCK-PANEL-3.2: a collapsed panel's separator is no Tab stop, so Tab and Shift+Tab pass from
// the rail to the main content and back.
#[test]
fn tab_passes_a_collapsed_dock_panel() {
    for position in DockPosition::ALL {
        let mut harness = docked(position, false);
        let walk = tab_walk(&mut harness, 6, false);
        assert_eq!(
            walk,
            [
                "before",
                "Expand Files",
                "Alpha",
                "Beta",
                "main one",
                "main two"
            ],
            "{position:?}"
        );
        let back = tab_walk(&mut harness, 5, true);
        assert_eq!(
            back,
            ["main one", "Beta", "Alpha", "Expand Files", "before"],
            "{position:?}"
        );
    }
}
