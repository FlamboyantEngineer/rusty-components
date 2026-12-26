//! Behaviour of the step list editor, driven through its accessibility tree.

use egui::{Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Announcer, EditorStep, Politeness, StepColumn, StepListEditor, StepMove, is_step_list_dirty,
    move_step, resolve_step_drop, resolve_step_move,
};

use super::support::{Drive as _, primary};

const ANNOUNCER: &str = "step test announcer";

fn columns() -> Vec<StepColumn> {
    vec![
        StepColumn::new("action", "Action").placeholder("What to do"),
        StepColumn::new("expected", "Expected result"),
    ]
}

fn steps() -> Vec<EditorStep> {
    ["a", "b", "c"]
        .into_iter()
        .map(|id| {
            EditorStep::new(id)
                .value("action", format!("Do {id}"))
                .value("expected", format!("See {id}"))
        })
        .collect()
}

#[derive(Default)]
struct Lab {
    steps: Vec<EditorStep>,
    committed: Option<Vec<EditorStep>>,
    read_only: bool,
    dirty: bool,
}

fn harness(lab: Lab) -> Harness<'static, Lab> {
    let columns = columns();
    Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .build_ui_state(
            move |ui, lab: &mut Lab| {
                let announcer = Announcer::new(ANNOUNCER);
                let mut editor = StepListEditor::new("steps", &columns)
                    .read_only(lab.read_only)
                    .announcer(announcer);
                if let Some(committed) = &lab.committed {
                    editor = editor.committed(committed);
                }
                lab.dirty = editor.show(ui, &mut lab.steps).dirty;
                announcer.show(ui);
            },
            lab,
        )
}

fn ids(harness: &Harness<'_, Lab>) -> Vec<String> {
    harness
        .state()
        .steps
        .iter()
        .map(|step| step.id.clone())
        .collect()
}

/// The second step's "Expected result" field.
fn second_expected<'h>(harness: &'h Harness<'_, Lab>) -> egui_kittest::Node<'h> {
    harness
        .query_all_by_role_and_label(Role::MultilineTextInput, "Expected result")
        .nth(1)
        .expect("the second step's field")
}

fn open_menu(harness: &mut Harness<'_, Lab>, number: usize) {
    harness
        .click(Role::Button, &format!("Actions for step {number}"))
        .run();
}

// RC-STEP-LIST-EDITOR-1.1, RC-STEP-LIST-EDITOR-4.1: a named group of numbered steps, each a group
// of fields named by their columns.
#[test]
fn steps_are_groups_of_named_fields() {
    let mut harness = harness(Lab {
        steps: steps(),
        ..Lab::default()
    });
    harness.run();
    harness.get_by_role_and_label(Role::Group, "Steps");
    harness.get_by_role_and_label(Role::Group, "Step 3");
    assert_eq!(
        harness
            .query_all_by_role_and_label(Role::MultilineTextInput, "Action")
            .count(),
        3
    );
    harness.get_by_role_and_label(Role::Button, "Move step 2");
}

// RC-STEP-LIST-EDITOR-1.2, RC-STEP-LIST-EDITOR-2.1: no steps reads the empty state; Add step
// appends an empty step.
#[test]
fn empty_then_add() {
    let mut harness = harness(Lab::default());
    harness.run();
    harness.get_by_label("No steps yet.");
    harness.click(Role::Button, "Add step").run();
    assert_eq!(harness.state().steps.len(), 1);
    harness.get_by_role_and_label(Role::Group, "Step 1");
}

// RC-STEP-LIST-EDITOR-1.3: typing replaces that column's text in its step.
#[test]
fn typing_edits_the_step() {
    let mut harness = harness(Lab {
        steps: steps(),
        ..Lab::default()
    });
    harness.run();
    second_expected(&harness).focus();
    harness.run();
    second_expected(&harness).type_text("!");
    harness.run();
    assert_eq!(harness.state().steps[1].text("expected"), "See b!");
    assert_eq!(harness.state().steps[0].text("expected"), "See a");
}

// RC-STEP-LIST-EDITOR-2.1: the menu inserts, duplicates and deletes; new steps get new ids.
#[test]
fn menu_inserts_duplicates_and_deletes() {
    let mut harness = harness(Lab {
        steps: steps(),
        ..Lab::default()
    });
    harness.run();
    open_menu(&mut harness, 2);
    harness.click(Role::MenuItem, "Insert step above").run();
    let after_insert = ids(&harness);
    assert_eq!(after_insert.len(), 4);
    assert_eq!(after_insert[2], "b");
    assert!(!["a", "b", "c"].contains(&after_insert[1].as_str()));
    open_menu(&mut harness, 3);
    harness.click(Role::MenuItem, "Duplicate").run();
    let after_duplicate = ids(&harness);
    assert_eq!(after_duplicate.len(), 5);
    assert_eq!(harness.state().steps[3].text("action"), "Do b");
    assert_ne!(after_duplicate[3], "b");
    open_menu(&mut harness, 1);
    harness.click(Role::MenuItem, "Delete").run();
    assert_eq!(ids(&harness)[0], after_duplicate[1]);
}

// RC-STEP-LIST-EDITOR-2.2: move up and down from the menu, disabled at the ends.
#[test]
fn menu_moves_steps() {
    let mut harness = harness(Lab {
        steps: steps(),
        ..Lab::default()
    });
    harness.run();
    open_menu(&mut harness, 1);
    assert!(harness.is_disabled(Role::MenuItem, "Move up"));
    harness.click(Role::MenuItem, "Move down").run();
    assert_eq!(ids(&harness), ["b", "a", "c"]);
}

// RC-STEP-LIST-EDITOR-2.3: Alt+Arrow on a step's handle moves the step and announces it.
#[test]
fn alt_arrows_move_and_announce() {
    let mut harness = harness(Lab {
        steps: steps(),
        ..Lab::default()
    });
    harness.run();
    harness.focus(Role::Button, "Move step 3").run();
    harness.press_with(Modifiers::ALT, Key::ArrowUp).run();
    assert_eq!(ids(&harness), ["a", "c", "b"]);
    let ctx = harness.ctx.clone();
    assert_eq!(
        Announcer::new(ANNOUNCER).messages(&ctx, Politeness::Polite),
        ["Step moved to position 2 of 3"]
    );
    harness.press(Key::ArrowUp).run();
    assert_eq!(ids(&harness), ["a", "c", "b"]);
}

// RC-STEP-LIST-EDITOR-3.1: a list that differs from the committed steps is dirty.
#[test]
fn dirty_against_committed() {
    let mut harness = harness(Lab {
        steps: steps(),
        committed: Some(steps()),
        ..Lab::default()
    });
    harness.run();
    assert!(!harness.state().dirty);
    open_menu(&mut harness, 1);
    harness.click(Role::MenuItem, "Move down").run();
    assert!(harness.state().dirty);
}

// RC-STEP-LIST-EDITOR-3.2: read-only draws no handles, menus or add button.
#[test]
fn read_only_has_no_controls() {
    let mut harness = harness(Lab {
        steps: steps(),
        read_only: true,
        ..Lab::default()
    });
    harness.run();
    assert!(!harness.shows_label("Move step 1"));
    assert!(!harness.shows_label("Actions for step 1"));
    assert!(!harness.shows_label("Add step"));
}

// RC-STEP-LIST-EDITOR-2.2, RC-STEP-LIST-EDITOR-2.4: the pure moves.
#[test]
fn pure_moves() {
    let list = steps();
    let down = resolve_step_move(&list, "a", true).expect("a moves down");
    assert_eq!(
        down,
        StepMove {
            key: "a".to_owned(),
            target: "b".to_owned(),
            after: true
        }
    );
    assert!(resolve_step_move(&list, "a", false).is_none());
    let drop = resolve_step_drop(&list, "c", "a").expect("c drops on a");
    let moved: Vec<String> = move_step(&list, &drop)
        .into_iter()
        .map(|step| step.id)
        .collect();
    assert_eq!(moved, ["c", "a", "b"]);
    assert!(resolve_step_drop(&list, "a", "a").is_none());
    assert!(is_step_list_dirty(
        &move_step(&list, &drop),
        &list,
        &columns()
    ));
    assert!(!is_step_list_dirty(&list, &list, &columns()));
}

// RC-STEP-LIST-EDITOR-1.3: a new step never takes the id of a step that was deleted: not of a
// committed one, nor of one the editor showed before.
#[test]
fn a_new_step_never_takes_a_deleted_steps_id() {
    let saved = |id: &str| EditorStep::new(id).value("action", format!("Do {id}"));
    let mut harness = harness(Lab {
        steps: vec![saved("step-1")],
        committed: Some(vec![saved("step-1"), saved("step-2")]),
        ..Lab::default()
    });
    harness.run();
    let add = |harness: &mut Harness<'_, Lab>| {
        harness.click(Role::Button, "Add step").run();
    };
    add(&mut harness);
    assert_eq!(ids(&harness), ["step-1", "step-3"]);
    harness.state_mut().steps.push(saved("step-4"));
    harness.run();
    harness.state_mut().steps.pop();
    harness.run();
    add(&mut harness);
    assert_eq!(ids(&harness), ["step-1", "step-3", "step-5"]);
}

// RC-STEP-LIST-EDITOR-2.4: a step removed while its handle is dragged ends the drag.
#[test]
fn a_step_removed_during_its_drag_ends_it() {
    let mut harness = harness(Lab {
        steps: steps(),
        ..Lab::default()
    });
    harness.run();
    let handle = harness.rect_of(Role::Button, "Move step 2").center();
    let button = |pressed| {
        primary(
            handle + egui::vec2(0.0, if pressed { 0.0 } else { 20.0 }),
            pressed,
        )
    };
    harness.event(egui::Event::PointerMoved(handle));
    harness.event(button(true));
    harness.step();
    harness.event(egui::Event::PointerMoved(handle + egui::vec2(0.0, 20.0)));
    harness.step();
    harness.state_mut().steps.remove(1);
    harness.step();
    harness.event(button(false));
    assert!(harness.try_run().is_ok(), "the editor keeps repainting");
    assert_eq!(ids(&harness), ["a", "c"]);
}

// RC-STEP-LIST-EDITOR-1.4: column ids are any unique strings: spaces, punctuation, other
// scripts, and one id the start of another.
#[test]
fn column_ids_are_any_unique_strings() {
    let columns = vec![
        StepColumn::new("do/this now", "Action"),
        StepColumn::new("do", "Short"),
        StepColumn::new("résultat attendu ✓", "Expected result"),
    ];
    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .build_ui_state(
            move |ui, steps: &mut Vec<EditorStep>| {
                let _ = StepListEditor::new("odd ids", &columns).show(ui, steps);
            },
            vec![EditorStep::new("one").value("do", "kept")],
        );
    harness.run();
    for (label, text) in [("Action", "Press"), ("Expected result", "Done")] {
        harness.focus(Role::MultilineTextInput, label).run();
        harness.type_in(Role::MultilineTextInput, label, text).run();
    }
    let step = harness.state().first().cloned().expect("one step");
    assert_eq!(
        step.values.get("do/this now").map(String::as_str),
        Some("Press")
    );
    assert_eq!(
        step.values.get("do").map(String::as_str),
        Some("kept"),
        "a prefix stays apart"
    );
    assert_eq!(
        step.values.get("résultat attendu ✓").map(String::as_str),
        Some("Done")
    );
    assert_eq!(
        harness
            .value_of(Role::MultilineTextInput, "Short")
            .as_deref(),
        Some("kept")
    );
}

// RC-STEP-LIST-EDITOR-2.2: a step the host refuses, or one with no field to focus, asks for no
// more passes, and takes no focus should its id turn up later.
#[test]
fn a_refused_step_leaves_the_editor_at_rest() {
    for count in [0, 2] {
        let columns: Vec<StepColumn> = columns().into_iter().take(count).collect();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(700.0, 400.0))
            .build_ui_state(
                move |ui, (limit, steps): &mut (usize, Vec<EditorStep>)| {
                    let _ = StepListEditor::new("steps", &columns).show(ui, steps);
                    steps.truncate(*limit);
                },
                (3, steps()),
            );
        harness.run();
        harness.click(Role::Button, "Add step").run_steps(30);
        assert!(!harness.ctx.has_requested_repaint(), "{count} columns");
        assert_eq!(harness.state().1.len(), 3);
        harness.state_mut().0 = 4;
        for id in ["step-1", "step-2", "step-3", "step-4"] {
            harness.state_mut().1.truncate(3);
            harness.state_mut().1.push(EditorStep::new(id));
            harness.run_steps(5);
            let field = harness
                .query_by(|node| node.is_focused() && node.role() == Role::MultilineTextInput);
            assert!(field.is_none(), "{id} took the focus");
        }
    }
}

// RC-STEP-LIST-EDITOR-4.2: a step the application removes hands its focus on as a deletion from
// its menu does; one removed elsewhere, or after the reader left, moves no focus.
#[test]
fn a_step_the_application_removes_hands_its_focus_on() {
    let mut harness = harness(Lab {
        steps: steps(),
        ..Lab::default()
    });
    harness.run();
    second_expected(&harness).focus();
    harness.run();
    // Another step goes: the focus stays.
    harness.state_mut().steps.remove(0);
    harness.run();
    let focused = |harness: &Harness<'_, Lab>| {
        let node = harness.query_by(|node| node.is_focused() && node.label().is_some())?;
        Some((node.accesskit_node().label()?, node.value()?))
    };
    let at = |label: &str, value: &str| Some((label.to_owned(), value.to_owned()));
    assert_eq!(focused(&harness), at("Expected result", "See b"));
    harness.state_mut().steps.remove(0);
    harness.run();
    assert_eq!(focused(&harness), at("Action", "Do c"));
    harness.state_mut().steps.clear();
    harness.run();
    assert!(harness.has_focus(Role::Button, "Add step"));
    harness.state_mut().steps = steps();
    harness.run();
    assert!(harness.has_focus(Role::Button, "Add step"));
    harness.state_mut().steps.remove(1);
    harness.run();
    assert!(harness.has_focus(Role::Button, "Add step"));
}
