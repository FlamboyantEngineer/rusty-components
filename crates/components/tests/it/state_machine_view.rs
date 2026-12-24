//! Behaviour of the state machine view: the layered layout as ui-components computes it, and the
//! graph driven through the accessibility tree by role and label. The harness state owns the
//! states and transitions, as an owner does.

use egui::{Key, Modifiers, Role, pos2, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    DEFAULT_LAYER_GAP, DEFAULT_NODE_GAP, DiagramView, LayeredEdge, LayeredNode, Orientation,
    StateMachineGraph, StateMachineState, StateMachineTransition, StateMachineTransitionRequest,
    layout_layered_graph,
};

fn boxes(ids: &[&str]) -> Vec<LayeredNode> {
    ids.iter()
        .map(|id| LayeredNode {
            id: (*id).to_owned(),
            width: 100.0,
            height: 40.0,
        })
        .collect()
}

fn edges(pairs: &[(&str, &str)]) -> Vec<LayeredEdge> {
    pairs
        .iter()
        .map(|(source, target)| LayeredEdge {
            source: (*source).to_owned(),
            target: (*target).to_owned(),
        })
        .collect()
}

fn layout(
    nodes: &[LayeredNode],
    pairs: &[(&str, &str)],
    orientation: Orientation,
    layer_gap: f32,
    node_gap: f32,
) -> Vec<(String, egui::Pos2, usize)> {
    layout_layered_graph(nodes, &edges(pairs), orientation, layer_gap, node_gap)
        .into_iter()
        .map(|place| (place.id, pos2(place.x, place.y), place.layer))
        .collect()
}

#[test]
fn rc_state_machine_view_2_1_puts_each_node_a_layer_after_the_deepest_leading_to_it() {
    let placed = layout(
        &boxes(&["a", "b", "c", "d"]),
        &[("a", "b"), ("b", "c"), ("a", "c"), ("c", "d")],
        Orientation::Horizontal,
        DEFAULT_LAYER_GAP,
        DEFAULT_NODE_GAP,
    );
    assert_eq!(
        placed
            .iter()
            .map(|(_, at, layer)| (*at, *layer))
            .collect::<Vec<_>>(),
        [
            (pos2(0.0, 0.0), 0),
            (pos2(180.0, 0.0), 1),
            (pos2(360.0, 0.0), 2),
            (pos2(540.0, 0.0), 3)
        ]
    );
}

#[test]
fn rc_state_machine_view_2_1_breaks_cycles_and_ignores_loops_and_unknown_ends() {
    let placed = layout(
        &boxes(&["draft", "review", "done"]),
        &[
            ("draft", "review"),
            ("review", "draft"),
            ("review", "review"),
            ("review", "done"),
            ("review", "missing"),
        ],
        Orientation::Horizontal,
        DEFAULT_LAYER_GAP,
        DEFAULT_NODE_GAP,
    );
    assert_eq!(
        placed
            .iter()
            .map(|(_, _, layer)| *layer)
            .collect::<Vec<_>>(),
        [0, 1, 2]
    );
}

#[test]
fn rc_state_machine_view_2_1_centres_layers_and_orders_them_to_reduce_crossings() {
    let placed = layout(
        &boxes(&["a", "b", "x", "y"]),
        &[("a", "y"), ("b", "x")],
        Orientation::Horizontal,
        50.0,
        20.0,
    );
    let at = |id: &str| {
        placed
            .iter()
            .find(|(key, _, _)| key == id)
            .map(|(_, at, layer)| (*at, *layer))
    };
    assert_eq!(at("a"), Some((pos2(0.0, 0.0), 0)));
    assert_eq!(at("b"), Some((pos2(0.0, 60.0), 0)));
    assert_eq!(at("y"), Some((pos2(150.0, 0.0), 1)));
    assert_eq!(at("x"), Some((pos2(150.0, 60.0), 1)));
    let fan = layout(
        &boxes(&["root", "left", "right"]),
        &[("root", "left"), ("root", "right")],
        Orientation::Horizontal,
        DEFAULT_LAYER_GAP,
        DEFAULT_NODE_GAP,
    );
    assert_eq!(fan[0].1, pos2(0.0, 36.0));
}

#[test]
fn rc_state_machine_view_2_1_places_layers_top_to_bottom_when_vertical() {
    let mut nodes = boxes(&["a", "b", "c"]);
    nodes[1].width = 60.0;
    nodes[1].height = 80.0;
    let placed = layout(
        &nodes,
        &[("a", "b"), ("a", "c")],
        Orientation::Vertical,
        DEFAULT_LAYER_GAP,
        DEFAULT_NODE_GAP,
    );
    assert_eq!(
        placed.iter().map(|(_, at, _)| *at).collect::<Vec<_>>(),
        [pos2(46.0, 0.0), pos2(0.0, 120.0), pos2(92.0, 120.0)]
    );
    assert!(
        layout(&[], &[], Orientation::Horizontal, 80.0, 32.0).is_empty(),
        "an empty graph has no places"
    );
}

struct Owner {
    states: Vec<StateMachineState>,
    transitions: Vec<StateMachineTransition>,
    editing: bool,
    view: DiagramView,
    added: Option<StateMachineTransitionRequest>,
}

fn door() -> Owner {
    Owner {
        states: vec![
            StateMachineState::new("closed", "Closed"),
            StateMachineState::new("open", "Open").description("Air comes in."),
            StateMachineState::new("locked", "Locked").final_state(),
        ],
        // The `open` transition shares its id with the `open` state.
        transitions: vec![
            StateMachineTransition::new("open", "closed", "open").label("open"),
            StateMachineTransition::new("close", "open", "closed").label("close"),
            StateMachineTransition::new("lock", "closed", "locked").label("lock"),
        ],
        editing: false,
        view: DiagramView::Canvas,
        added: None,
    }
}

fn graph(owner: Owner) -> Harness<'static, Owner> {
    Harness::builder()
        .with_size(vec2(700.0, 520.0))
        .build_ui_state(
            |ui, owner: &mut Owner| {
                let response = StateMachineGraph::new(&mut owner.states, &mut owner.transitions)
                    .label("Door")
                    .current(Some("open"))
                    .editing(owner.editing)
                    .view(&mut owner.view)
                    .show(ui);
                if let Some(request) = response.transition_add {
                    owner.added = Some(request);
                }
            },
            owner,
        )
}

fn description(harness: &Harness<'_, Owner>, label: &str) -> String {
    harness
        .get_by_role_and_label(Role::Group, label)
        .accesskit_node()
        .description()
        .unwrap_or_default()
}

#[test]
fn rc_state_machine_view_1_2_states_read_whether_they_are_current_initial_or_final() {
    let mut harness = graph(door());
    harness.run();
    harness.get_by_role_and_label(Role::Group, "Door");
    let closed = description(&harness, "Closed");
    assert!(closed.starts_with("Initial state."), "{closed}");
    let open = description(&harness, "Open");
    assert!(open.starts_with("Current state. Air comes in."), "{open}");
    let locked = description(&harness, "Locked");
    assert!(locked.starts_with("Final state."), "{locked}");
    assert!(locked.contains("Comes from Closed (lock)."), "{locked}");
}

#[test]
fn rc_state_machine_view_2_2_places_states_in_layers_from_the_initial_state() {
    let mut harness = graph(door());
    harness.run();
    let rect = |label: &str| harness.get_by_role_and_label(Role::Group, label).rect();
    let (closed, open, locked) = (rect("Closed"), rect("Open"), rect("Locked"));
    assert!(closed.right() < open.left(), "the initial state leads");
    assert!(
        (open.left() - locked.left()).abs() < 0.5,
        "one layer for both"
    );
    assert!(open.left() - closed.right() > 100.0, "room for the labels");
}

#[test]
fn rc_state_machine_view_3_1_read_only_states_have_no_ports_and_do_not_move() {
    let mut harness = graph(door());
    harness.run();
    assert!(
        harness.query_by_label("Closed, new transition").is_none(),
        "no ports outside edit mode"
    );
    harness.get_by_role_and_label(Role::Group, "Closed").focus();
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert!(
        harness
            .state()
            .states
            .iter()
            .all(|state| state.position.is_none())
    );
}

#[test]
fn rc_state_machine_view_3_2_moves_and_removals_reach_the_owner_by_its_own_ids() {
    let mut owner = door();
    owner.editing = true;
    let mut harness = graph(owner);
    harness.run();
    harness.get_by_role_and_label(Role::Group, "Locked").focus();
    harness.run();
    harness.key_press_modifiers(Modifiers::NONE, Key::ArrowDown);
    harness.run();
    let positions: Vec<bool> = harness
        .state()
        .states
        .iter()
        .map(|state| state.position.is_some())
        .collect();
    assert_eq!(
        positions,
        [true, true, true],
        "every state carries its place"
    );
    harness.get_by_role_and_label(Role::Group, "Open").focus();
    harness.run();
    harness.key_press(Key::Delete);
    harness.run();
    let owner = harness.state();
    assert_eq!(
        owner
            .states
            .iter()
            .map(|state| state.id.as_str())
            .collect::<Vec<_>>(),
        ["closed", "locked"]
    );
    assert_eq!(
        owner
            .transitions
            .iter()
            .map(|transition| transition.id.as_str())
            .collect::<Vec<_>>(),
        ["lock"],
        "the transitions that touched Open went with it"
    );
}

#[test]
fn rc_state_machine_view_3_2_a_port_connected_to_a_state_asks_for_a_transition() {
    let mut owner = door();
    owner.editing = true;
    let mut harness = graph(owner);
    harness.run();
    harness.get_by_label("Locked, new transition").click();
    harness.run();
    harness.get_by_role_and_label(Role::Group, "Open").focus();
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(
        harness.state().added,
        Some(StateMachineTransitionRequest {
            from: "locked".to_owned(),
            to: "open".to_owned(),
        })
    );
    assert_eq!(harness.state().transitions.len(), 3, "the owner adds it");
}

#[test]
fn rc_state_machine_view_1_1_the_outline_lists_the_states() {
    let mut owner = door();
    owner.view = DiagramView::Outline;
    let mut harness = graph(owner);
    harness.run();
    harness.get_by_role_and_label(Role::List, "Outline");
    harness.get_by_role_and_label(Role::ListItem, "Open");
    harness.get_by_label("Locked (lock)");
}

// RC-STATE-MACHINE-VIEW-3.3: a state and a transition may share an id: removing or moving the
// state never touches the transition with its id, and reports use the owner's own ids.
#[test]
fn rc_state_machine_view_3_3_a_state_and_a_transition_may_share_an_id() {
    let mut owner = door();
    owner.editing = true;
    // `locked` names a state and, apart from it, the transition from Closed to Open.
    owner.transitions = vec![
        StateMachineTransition::new("locked", "closed", "open").label("open"),
        StateMachineTransition::new("lock", "closed", "locked").label("lock"),
    ];
    let mut harness = graph(owner);
    harness.run();
    harness.get_by_role_and_label(Role::Group, "Locked").focus();
    harness.run();
    harness.key_press(Key::ArrowDown);
    harness.run();
    let moved: Vec<(&str, bool)> = harness
        .state()
        .states
        .iter()
        .map(|state| (state.id.as_str(), state.position.is_some()))
        .collect();
    assert_eq!(moved, [("closed", true), ("open", true), ("locked", true)]);
    harness.get_by_role_and_label(Role::Group, "Locked").focus();
    harness.run();
    harness.key_press(Key::Delete);
    harness.run();
    let owner = harness.state();
    assert_eq!(
        owner
            .states
            .iter()
            .map(|state| state.id.as_str())
            .collect::<Vec<_>>(),
        ["closed", "open"]
    );
    assert_eq!(
        owner
            .transitions
            .iter()
            .map(|transition| transition.id.as_str())
            .collect::<Vec<_>>(),
        ["locked"],
        "the transition named like the state stays; the one into it went"
    );
}
