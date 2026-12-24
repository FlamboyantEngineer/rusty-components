//! Behaviour of the state machine view's ordered sequence, driven through the accessibility tree
//! by role and label. The harness state owns the states, the transitions and the selections, as
//! an owner does, and logs what the sequence reports.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Role, accesskit::Toggled, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    SequenceMenuTarget, StateMachineSequence, StateMachineState, StateMachineTransition, Tone,
};

struct Owner {
    states: Vec<StateMachineState>,
    transitions: Vec<StateMachineTransition>,
    /// `None` leaves the selections to the sequence.
    owned: bool,
    selected: Option<String>,
    selected_transition: Option<String>,
    declines: bool,
    log: Vec<String>,
}

fn link(id: &str, from: &str, to: &str) -> StateMachineTransition {
    StateMachineTransition::new(id, from, to).label(id)
}

fn owner() -> Owner {
    Owner {
        states: vec![
            StateMachineState::new("draft", "Draft"),
            StateMachineState::new("review", "Review"),
            StateMachineState::new("ready", "Ready"),
            StateMachineState::new("done", "Done").final_state(),
        ],
        transitions: vec![
            link("submit", "draft", "review"),
            link("approve", "review", "ready"),
            link("ship", "ready", "done"),
            link("rework", "review", "draft"),
            StateMachineTransition::new("unnamed", "ready", "draft"),
        ],
        owned: true,
        selected: None,
        selected_transition: None,
        declines: false,
        log: Vec::new(),
    }
}

fn sequence(owner: Owner) -> Harness<'static, Owner> {
    Harness::builder()
        .with_size(vec2(800.0, 300.0))
        .build_ui_state(
            |ui, owner: &mut Owner| {
                let kept = owner.selected.clone();
                let mut sequence = StateMachineSequence::new(&owner.states, &owner.transitions)
                    .label("Flow")
                    .current(Some("review"))
                    .default_selection("ready")
                    .state_hint(|state| (state.id == "ready").then(|| String::from("Checked.")))
                    .empty("Flow states", Some("Add states to begin."));
                if owner.owned {
                    sequence = sequence
                        .selection(&mut owner.selected)
                        .transition_selection(&mut owner.selected_transition);
                }
                let response = sequence.show(ui);
                if response.selection_changed {
                    owner.log.push(format!("select {:?}", owner.selected));
                    if owner.declines {
                        owner.selected = kept;
                    }
                }
                if response.transition_selection_changed {
                    owner
                        .log
                        .push(format!("select transition {:?}", owner.selected_transition));
                }
                if let Some(key) = response.state_action {
                    owner.log.push(format!("activate {key}"));
                }
                if let Some(key) = response.transition_action {
                    owner.log.push(format!("activate transition {key}"));
                }
                if let Some(menu) = response.context_menu {
                    let target = match menu.target {
                        SequenceMenuTarget::State(key) => key,
                        SequenceMenuTarget::Transition(key) => format!("transition {key}"),
                        SequenceMenuTarget::Background => String::from("background"),
                    };
                    owner.log.push(format!("menu {target} {}", menu.keyboard));
                }
            },
            owner,
        )
}

fn toggled(harness: &Harness<'_, Owner>, label: &str) -> bool {
    harness
        .get_by_role_and_label(Role::Button, label)
        .accesskit_node()
        .toggled()
        == Some(Toggled::True)
}

fn focused(harness: &Harness<'_, Owner>, label: &str) -> bool {
    harness
        .get_by_role_and_label(Role::Button, label)
        .accesskit_node()
        .is_focused()
}

fn take_log(harness: &mut Harness<'_, Owner>) -> Vec<String> {
    std::mem::take(&mut harness.state_mut().log)
}

fn right_click(harness: &mut Harness<'_, Owner>, at: Pos2) {
    harness.event(Event::PointerMoved(at));
    harness.run();
    for pressed in [true, false] {
        harness.event(Event::PointerButton {
            pos: at,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        harness.run();
    }
    harness.run();
}

#[test]
fn rc_state_machine_view_4_1_places_states_in_caller_order_on_one_row() {
    let mut harness = sequence(owner());
    harness.run();
    harness.get_by_role_and_label(Role::Group, "Flow");
    let rects: Vec<egui::Rect> = ["Draft", "Review", "Ready", "Done"]
        .iter()
        .map(|label| harness.get_by_role_and_label(Role::Button, label).rect())
        .collect();
    for pair in rects.windows(2) {
        assert!((pair[0].top() - pair[1].top()).abs() < 0.5, "one row");
        assert!(pair[0].left() < pair[1].left(), "caller order");
    }
}

#[test]
fn rc_state_machine_view_4_3_named_transitions_alone_are_buttons() {
    let mut harness = sequence(owner());
    harness.run();
    for label in ["submit", "approve", "ship", "rework"] {
        harness.get_by_role_and_label(Role::Button, label);
    }
    assert!(harness.query_by_label("unnamed").is_none());
}

#[test]
fn rc_state_machine_view_5_1_activates_on_every_press_and_selects_apart() {
    let mut harness = sequence(owner());
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Draft").click();
    harness.run();
    assert_eq!(
        take_log(&mut harness),
        ["select Some(\"draft\")", "activate draft"]
    );
    assert!(toggled(&harness, "Draft"));
    harness.get_by_role_and_label(Role::Button, "Draft").click();
    harness.run();
    assert_eq!(
        take_log(&mut harness),
        ["activate draft"],
        "already selected"
    );
    harness
        .get_by_role_and_label(Role::Button, "submit")
        .click();
    harness.run();
    assert_eq!(
        take_log(&mut harness),
        [
            "select transition Some(\"submit\")",
            "activate transition submit"
        ]
    );
    assert!(toggled(&harness, "submit"));
    assert!(toggled(&harness, "Draft"), "two key spaces");
    // Enter and Space on the focused state activate it too.
    let mut harness = sequence(owner());
    harness.run();
    harness.key_press(Key::Tab);
    harness.run();
    assert_eq!(
        take_log(&mut harness),
        Vec::<String>::new(),
        "focus never selects"
    );
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(
        take_log(&mut harness),
        ["select Some(\"review\")", "activate review"]
    );
    harness.key_press(Key::Space);
    harness.run();
    assert_eq!(take_log(&mut harness), ["activate review"]);
}

#[test]
fn rc_state_machine_view_5_1_highlights_follow_the_owner_which_may_decline() {
    let mut start = owner();
    start.declines = true;
    start.selected = Some(String::from("review"));
    let mut harness = sequence(start);
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Draft").click();
    harness.run();
    harness.run();
    assert_eq!(
        take_log(&mut harness),
        ["select Some(\"draft\")", "activate draft"]
    );
    assert!(toggled(&harness, "Review"), "the owner kept its selection");
    assert!(!toggled(&harness, "Draft"));
}

#[test]
fn rc_state_machine_view_5_1_holds_its_own_selection_from_the_default() {
    let mut start = owner();
    start.owned = false;
    let mut harness = sequence(start);
    harness.run();
    assert!(toggled(&harness, "Ready"), "the default selection");
    harness.get_by_role_and_label(Role::Button, "Draft").click();
    harness.run();
    harness.run();
    assert!(toggled(&harness, "Draft"));
    assert!(!toggled(&harness, "Ready"));
    assert!(take_log(&mut harness).contains(&String::from("select None")));
}

#[test]
fn rc_state_machine_view_5_2_one_tab_stop_moved_by_arrows_home_and_end() {
    let mut start = owner();
    start.states[2].disabled = true;
    let mut harness = sequence(start);
    harness.run();
    // No focus yet and no selection: the current state holds the tab stop.
    harness.key_press(Key::Tab);
    harness.run();
    assert!(focused(&harness, "Review"));
    harness.key_press(Key::ArrowRight);
    harness.run();
    harness.run();
    assert!(focused(&harness, "Done"), "the disabled state is skipped");
    harness.key_press(Key::ArrowRight);
    harness.run();
    harness.run();
    assert!(focused(&harness, "Done"), "no wrapping");
    harness.key_press(Key::Home);
    harness.run();
    harness.run();
    assert!(focused(&harness, "Draft"));
    harness.key_press(Key::End);
    harness.run();
    harness.run();
    assert!(focused(&harness, "Done"));
    assert_eq!(
        take_log(&mut harness),
        Vec::<String>::new(),
        "focus never selects"
    );
    // The next Tab leaves the row for the first transition label.
    harness.key_press(Key::Tab);
    harness.run();
    assert!(!focused(&harness, "Draft") && !focused(&harness, "Review"));
}

#[test]
fn rc_state_machine_view_5_2_focus_recovers_when_the_focused_state_goes() {
    let mut harness = sequence(owner());
    harness.run();
    harness.key_press(Key::Tab);
    harness.run();
    assert!(focused(&harness, "Review"));
    harness.state_mut().states.remove(1);
    harness.run();
    harness.run();
    assert!(focused(&harness, "Ready"), "the next neighbour");
    harness.state_mut().states.clear();
    harness.run();
    harness.run();
    let note = harness.get_by_role_and_label(Role::Note, "Flow states");
    assert!(note.accesskit_node().is_focused());
}

#[test]
fn rc_state_machine_view_5_3_releases_a_removed_selection_once() {
    let mut start = owner();
    start.selected = Some(String::from("ready"));
    start.selected_transition = Some(String::from("ship"));
    let mut harness = sequence(start);
    harness.run();
    harness
        .state_mut()
        .states
        .retain(|state| state.id != "ready");
    harness.run();
    harness.run();
    let log = take_log(&mut harness);
    assert_eq!(log, ["select None", "select transition None"]);
    assert_eq!(harness.state().selected, None);
}

#[test]
fn rc_state_machine_view_5_3_leaves_a_selection_ahead_of_its_data_alone() {
    let mut start = owner();
    start.selected = Some(String::from("later"));
    let mut harness = sequence(start);
    harness.run();
    harness.run();
    assert_eq!(harness.state().selected.as_deref(), Some("later"));
    harness
        .state_mut()
        .states
        .push(StateMachineState::new("later", "Later"));
    harness.run();
    assert!(toggled(&harness, "Later"));
    assert_eq!(take_log(&mut harness), Vec::<String>::new());
}

#[test]
fn rc_state_machine_view_5_4_context_menus_by_pointer_and_keyboard() {
    let mut harness = sequence(owner());
    harness.run();
    let draft = harness.get_by_role_and_label(Role::Button, "Draft").rect();
    right_click(&mut harness, draft.center());
    let label = harness.get_by_role_and_label(Role::Button, "rework").rect();
    right_click(&mut harness, label.center());
    let group = harness.get_by_role_and_label(Role::Group, "Flow").rect();
    right_click(
        &mut harness,
        egui::pos2(group.right() - 4.0, draft.bottom() + 4.0),
    );
    // The state holding the tab stop takes the keyboard request.
    harness.key_press(Key::Tab);
    harness.run();
    harness.key_press_modifiers(Modifiers::SHIFT, Key::F10);
    harness.run();
    let log = take_log(&mut harness);
    assert!(log.contains(&String::from("menu draft false")), "{log:?}");
    assert!(
        log.contains(&String::from("menu transition rework false")),
        "{log:?}"
    );
    assert!(
        log.contains(&String::from("menu background false")),
        "{log:?}"
    );
    assert!(log.contains(&String::from("menu review true")), "{log:?}");
    assert_eq!(
        log.iter()
            .filter(|entry| entry.starts_with("menu "))
            .count(),
        4,
        "a state's request never reaches the background: {log:?}"
    );
}

#[test]
fn rc_state_machine_view_6_1_6_2_6_3_descriptions_read_status_count_and_hint() {
    let mut start = owner();
    start.states = vec![
        StateMachineState::new("draft", "Draft")
            .status("complete", Tone::Success)
            .description("Complete.")
            .count(0),
        StateMachineState::new("review", "Review").notification_count(12),
        StateMachineState::new("ready", "Ready")
            .count(12)
            .notification_count(3)
            .count_label("12 outgoing transitions"),
        StateMachineState::new("done", "Done")
            .final_state()
            .notification_count(0),
    ];
    start.transitions = vec![link("submit", "draft", "review").description("Rule: complete.")];
    let mut harness = sequence(start);
    harness.run();
    let description = |label: &str| {
        harness
            .get_by_role_and_label(Role::Button, label)
            .accesskit_node()
            .description()
            .unwrap_or_default()
    };
    assert_eq!(description("Draft"), "Initial state. Complete. 0 items");
    assert_eq!(description("Review"), "Current state. 12 items");
    assert_eq!(description("Ready"), "12 outgoing transitions Checked.");
    assert_eq!(description("Done"), "Final state.");
    assert_eq!(description("submit"), "Rule: complete.");
}

#[test]
fn rc_state_machine_view_6_4_an_empty_sequence_shows_a_focusable_note() {
    let mut start = owner();
    start.states.clear();
    let mut harness = sequence(start);
    harness.run();
    let note = harness.get_by_role_and_label(Role::Note, "Flow states");
    assert_eq!(
        note.accesskit_node().description().as_deref(),
        Some("Add states to begin.")
    );
    note.focus();
    harness.run();
    harness.key_press_modifiers(Modifiers::SHIFT, Key::F10);
    harness.run();
    assert_eq!(take_log(&mut harness), ["menu background true"]);
    harness
        .state_mut()
        .states
        .push(StateMachineState::new("first", "First"));
    harness.run();
    assert!(harness.query_by_role(Role::Note).is_none());
    harness.get_by_role_and_label(Role::Button, "First");
}

// RC-STATE-MACHINE-VIEW-4.5: the layout is measured each pass from the states' text, so a longer
// label lays the row out again and keeps the selection and focus.
#[test]
fn rc_state_machine_view_4_5_a_longer_label_lays_the_row_out_again() {
    let mut harness = sequence(owner());
    harness.run();
    let rect = |harness: &Harness<'_, Owner>, label: &str| {
        harness.get_by_role_and_label(Role::Button, label).rect()
    };
    let review = rect(&harness, "Review");
    let done = rect(&harness, "Done");
    harness.get_by_role_and_label(Role::Button, "Draft").click();
    harness.run();
    assert!(toggled(&harness, "Draft"));
    assert!(focused(&harness, "Draft"));
    let long = "Review by everyone who signed up for it this week";
    if let Some(state) = harness.state_mut().states.get_mut(1) {
        state.label = long.to_owned();
    }
    harness.run();
    let wider = rect(&harness, long);
    assert!(
        wider.width() > review.width() + 40.0,
        "{review:?} {wider:?}"
    );
    let moved = rect(&harness, "Done");
    assert!(
        moved.left() > done.left() + 40.0,
        "later states move over: {done:?} {moved:?}"
    );
    assert!(toggled(&harness, "Draft"), "the selection stays");
    assert!(focused(&harness, "Draft"), "focus stays");
}

// RC-STATE-MACHINE-VIEW-4.4: the selected transition's label takes the selected fill; one leaving
// the selected state the accent frame.
#[test]
fn rc_state_machine_view_4_4_marks_the_selected_and_the_outgoing_labels() {
    let label = |state: Option<&str>, transition: Option<&str>| {
        let mut harness = sequence(Owner {
            selected: state.map(str::to_owned),
            selected_transition: transition.map(str::to_owned),
            ..owner()
        });
        harness.run();
        let theme = rusty_components::Theme::of_ctx(&harness.ctx);
        let place = harness
            .get_by_role_and_label(Role::Button, "submit")
            .rect()
            .center();
        let shapes = harness.output().shapes.iter();
        let marks = shapes.filter_map(|clipped| {
            if let egui::Shape::Rect(rect) = &clipped.shape
                && rect.stroke.width > 0.0
                && rect.rect.contains(place)
                && rect.rect.height() < 40.0
            {
                Some((
                    rect.fill == theme.selected(),
                    rect.stroke.color == theme.accent(),
                ))
            } else {
                None
            }
        });
        marks.collect::<Vec<_>>()
    };
    assert_eq!(label(None, None), [(false, false)]);
    assert_eq!(label(None, Some("submit")), [(true, false)]);
    assert_eq!(label(Some("draft"), None), [(false, true)]);
}

// RC-STATE-MACHINE-VIEW-5.4: the Context Menu key asks for the menu of what has focus, as
// Shift+F10 does.
#[test]
fn rc_state_machine_view_5_4_the_context_menu_key_asks_for_the_menu() {
    for (modifiers, key) in [(Modifiers::SHIFT, Key::F10), (Modifiers::NONE, Key::Menu)] {
        let mut harness = sequence(owner());
        harness.run();
        for (name, logged) in [
            ("Review", "menu review true"),
            ("rework", "menu transition rework true"),
        ] {
            harness.get_by_role_and_label(Role::Button, name).focus();
            harness.run();
            take_log(&mut harness);
            harness.key_press_modifiers(modifiers, key);
            harness.run();
            let log = take_log(&mut harness);
            assert!(log.contains(&logged.to_owned()), "{key:?} {name}: {log:?}");
        }
        let mut empty = owner();
        empty.states.clear();
        let mut harness = sequence(empty);
        harness.run();
        harness
            .get_by_role_and_label(Role::Note, "Flow states")
            .focus();
        harness.run();
        harness.key_press_modifiers(modifiers, key);
        harness.run();
        assert_eq!(take_log(&mut harness), ["menu background true"], "{key:?}");
    }
}

// RC-STATE-MACHINE-VIEW-5.4, 6.4: the Context Menu key asks for the menu as Shift+F10 does, on a
// state, on a transition and on the note of an empty sequence, and reports nothing besides.
#[test]
fn rc_state_machine_view_5_4_the_context_menu_key_asks_for_nothing_else() {
    let mut harness = sequence(owner());
    harness.run();
    for (label, asked) in [
        ("Review", "menu review true"),
        ("rework", "menu transition rework true"),
    ] {
        harness.get_by_role_and_label(Role::Button, label).focus();
        harness.run();
        harness.key_press(Key::Menu);
        harness.run();
        assert_eq!(take_log(&mut harness), [asked]);
    }
    let mut start = owner();
    start.states.clear();
    let mut harness = sequence(start);
    harness.run();
    harness
        .get_by_role_and_label(Role::Note, "Flow states")
        .focus();
    harness.run();
    harness.key_press(Key::Menu);
    harness.run();
    assert_eq!(take_log(&mut harness), ["menu background true"]);
}

// RC-STATE-MACHINE-VIEW-6.1: a pass asks for each state's adornment once, not to measure the
// state and again to paint it.
#[test]
fn a_pass_asks_for_each_adornment_once() {
    let asked = std::cell::Cell::new(0);
    let owner = owner();
    let mut harness = Harness::builder()
        .with_size(vec2(800.0, 300.0))
        .build_ui(|ui| {
            let _ = StateMachineSequence::new(&owner.states, &owner.transitions)
                .label("Flow")
                .adornment(|_| {
                    asked.set(asked.get() + 1);
                    Some(rusty_components::Glyph::Check)
                })
                .show(ui);
        });
    harness.run();
    asked.set(0);
    harness.step();
    assert_eq!(asked.get(), owner.states.len());
}
