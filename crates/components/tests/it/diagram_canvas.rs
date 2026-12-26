//! Behaviour of the diagram canvas: edge routes as ui-components draws them, and the canvas
//! driven through the accessibility tree by role and label, with keys and pointer presses as a
//! user would. The harness state owns the nodes, edges and selection, as an owner does.

use std::collections::BTreeSet;

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Role, pos2, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    DiagramCanvas, DiagramConnection, DiagramDirection, DiagramEdge, DiagramEdgeEnd,
    DiagramEdgeRouting, DiagramNode, DiagramNodeAddRequest, DiagramPaletteItem, DiagramPort,
    DiagramPortSide, DiagramView, DiagramViewport, PortPlace, RouteSegment, find_connected_node,
    node_links, port_point, route_diagram_edge, spread_parallel_edges,
};

use super::support::{Drive as _, primary};

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(width, height))
}

/// An edge's path and arrowhead as the SVG path data ui-components writes, and its label's place.
fn route(
    source: &DiagramEdgeEnd,
    target: &DiagramEdgeEnd,
    routing: DiagramEdgeRouting,
    offset: f32,
) -> (String, String, Pos2) {
    let route = route_diagram_edge(source, target, routing, offset);
    let mut path = format!("M {}", point(route.start));
    for segment in &route.segments {
        match segment {
            RouteSegment::Line(to) => path = format!("{path} L {}", point(*to)),
            RouteSegment::Cubic(a, b, to) => {
                path = format!("{path} C {} {} {}", point(*a), point(*b), point(*to));
            }
        }
    }
    let [tip, a, b] = route.arrow.map(point);
    (path, format!("M {tip} L {a} L {b} Z"), route.label)
}

/// A point as ui-components writes it in SVG path data, to a hundredth.
fn point(at: Pos2) -> String {
    let round = |value: f32| (value * 100.0).round() / 100.0;
    format!("{} {}", round(at.x), round(at.y))
}

fn port(rect: Rect, side: DiagramPortSide) -> DiagramEdgeEnd {
    DiagramEdgeEnd::port(rect, side, 0.5)
}

const LEFT: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 40.0));
const RIGHT: Rect = Rect::from_min_max(pos2(200.0, 0.0), pos2(300.0, 40.0));

#[test]
fn rc_diagram_canvas_2_1_routes_straight_bezier_and_orthogonal_edges() {
    use DiagramEdgeRouting::{Bezier, Orthogonal, Straight};
    let (path, arrow, label) = route(
        &DiagramEdgeEnd::of(LEFT),
        &DiagramEdgeEnd::of(RIGHT),
        Straight,
        0.0,
    );
    assert_eq!(path, "M 100 20 L 200 20");
    assert_eq!(arrow, "M 200 20 L 192 24 L 192 16 Z");
    assert_eq!(label, pos2(150.0, 20.0));
    let diagonal = route(
        &DiagramEdgeEnd::of(rect(0.0, 0.0, 40.0, 40.0)),
        &DiagramEdgeEnd::of(rect(100.0, 100.0, 40.0, 40.0)),
        Straight,
        0.0,
    );
    assert_eq!(diagonal.0, "M 40 40 L 100 100");

    let curve = route(
        &DiagramEdgeEnd::of(LEFT),
        &DiagramEdgeEnd::of(RIGHT),
        Bezier,
        0.0,
    );
    assert_eq!(curve.0, "M 100 20 C 140 20 160 20 200 20");
    let down = route(
        &DiagramEdgeEnd::of(LEFT),
        &DiagramEdgeEnd::of(rect(0.0, 200.0, 100.0, 40.0)),
        Bezier,
        0.0,
    );
    assert_eq!(down.0, "M 50 40 C 50 104 50 136 50 200");

    let mid = route(
        &DiagramEdgeEnd::of(LEFT),
        &DiagramEdgeEnd::of(rect(200.0, 60.0, 100.0, 40.0)),
        Orthogonal,
        0.0,
    );
    assert_eq!(mid.0, "M 100 20 L 150 20 L 150 80 L 200 80");
    assert_eq!(mid.1, "M 200 80 L 192 84 L 192 76 Z");
    assert_eq!(mid.2, pos2(150.0, 50.0));
    let vertical = route(
        &DiagramEdgeEnd::of(LEFT),
        &DiagramEdgeEnd::of(rect(60.0, 200.0, 100.0, 40.0)),
        Orthogonal,
        0.0,
    );
    assert_eq!(vertical.0, "M 50 40 L 50 120 L 110 120 L 110 200");
    let around = route(
        &port(LEFT, DiagramPortSide::Right),
        &port(rect(200.0, 100.0, 100.0, 40.0), DiagramPortSide::Right),
        Orthogonal,
        0.0,
    );
    assert_eq!(
        around.0,
        "M 100 20 L 120 20 L 120 70 L 320 70 L 320 120 L 300 120"
    );
    let corner = route(
        &port(LEFT, DiagramPortSide::Right),
        &port(rect(200.0, 200.0, 100.0, 40.0), DiagramPortSide::Top),
        Orthogonal,
        0.0,
    );
    assert_eq!(corner.0, "M 100 20 L 250 20 L 250 200");
    assert_eq!(corner.1, "M 250 200 L 246 192 L 254 192 Z");
    let preview = route(
        &port(LEFT, DiagramPortSide::Right),
        &DiagramEdgeEnd::of(rect(180.0, 20.0, 0.0, 0.0)),
        Straight,
        0.0,
    );
    assert_eq!(preview.0, "M 100 20 L 180 20");
}

#[test]
fn rc_diagram_canvas_2_1_orthogonal_detours_clear_both_boxes() {
    let a = rect(0.0, 0.0, 100.0, 50.0);
    let b = rect(200.0, 0.0, 100.0, 50.0);
    let same = route(
        &port(a, DiagramPortSide::Right),
        &port(b, DiagramPortSide::Right),
        DiagramEdgeRouting::Orthogonal,
        0.0,
    );
    assert_eq!(
        same.0,
        "M 100 25 L 120 25 L 120 -20 L 320 -20 L 320 25 L 300 25"
    );
    assert_eq!(same.1, "M 300 25 L 308 21 L 308 29 Z");
    assert_eq!(same.2, pos2(220.0, -20.0));
    let top = rect(0.0, 0.0, 50.0, 100.0);
    let bottom = rect(0.0, 200.0, 50.0, 100.0);
    let under = route(
        &port(top, DiagramPortSide::Bottom),
        &port(bottom, DiagramPortSide::Bottom),
        DiagramEdgeRouting::Orthogonal,
        0.0,
    );
    assert_eq!(
        under.0,
        "M 25 100 L 25 120 L -20 120 L -20 320 L 25 320 L 25 300"
    );
    let back = route(
        &port(a, DiagramPortSide::Right),
        &DiagramEdgeEnd::of(rect(-80.0, 25.0, 0.0, 0.0)),
        DiagramEdgeRouting::Orthogonal,
        0.0,
    );
    assert_eq!(
        back.0,
        "M 100 25 L 120 25 L 120 -20 L -60 -20 L -60 25 L -80 25"
    );
}

#[test]
fn rc_diagram_canvas_2_2_ports_are_ends_that_leave_along_their_side() {
    let place = |side, position| PortPlace { side, position };
    assert_eq!(
        port_point(LEFT, place(DiagramPortSide::Top, 0.25)),
        pos2(25.0, 0.0)
    );
    assert_eq!(
        port_point(LEFT, place(DiagramPortSide::Bottom, 0.5)),
        pos2(50.0, 40.0)
    );
    assert_eq!(
        port_point(LEFT, place(DiagramPortSide::Left, 0.5)),
        pos2(0.0, 20.0)
    );
    assert_eq!(
        port_point(LEFT, place(DiagramPortSide::Right, 1.0)),
        pos2(100.0, 40.0)
    );
    let curve = route(
        &port(LEFT, DiagramPortSide::Bottom),
        &port(RIGHT, DiagramPortSide::Top),
        DiagramEdgeRouting::Bezier,
        0.0,
    );
    assert_eq!(curve.0, "M 50 40 C 50 121.58 250 -81.58 250 0");
}

#[test]
fn rc_diagram_canvas_2_3_parallel_edges_and_loops_stay_apart() {
    let of = DiagramEdgeEnd::of;
    let forward = route(&of(LEFT), &of(RIGHT), DiagramEdgeRouting::Bezier, 6.0);
    let back = route(&of(RIGHT), &of(LEFT), DiagramEdgeRouting::Bezier, 6.0);
    assert_eq!(forward.0, "M 100 26 C 140 26 160 26 200 26");
    assert_eq!(back.0, "M 200 14 C 160 14 140 14 100 14");
    let a = rect(0.0, 0.0, 100.0, 48.0);
    let b = rect(300.0, 0.0, 100.0, 48.0);
    let [inside, outside] = [-12.0, 12.0].map(|offset| {
        route(
            &port(a, DiagramPortSide::Right),
            &port(rect(300.0, 200.0, 100.0, 48.0), DiagramPortSide::Top),
            DiagramEdgeRouting::Orthogonal,
            offset,
        )
        .0
    });
    assert_eq!(inside, "M 100 24 L 338 24 L 338 36 L 350 36 L 350 200");
    assert_eq!(outside, "M 100 24 L 362 24 L 362 36 L 350 36 L 350 200");
    let [first, second] = [-12.0, 12.0].map(|offset| {
        route(
            &port(a, DiagramPortSide::Right),
            &port(b, DiagramPortSide::Left),
            DiagramEdgeRouting::Straight,
            offset,
        )
    });
    assert_eq!(first.0, "M 100 24 L 300 24");
    assert_eq!(second.0, first.0);
    assert_eq!((first.2, second.2), (pos2(200.0, 12.0), pos2(200.0, 36.0)));
    let loops: Vec<_> = [0.0, 24.0, 48.0]
        .map(|offset| route(&of(a), &of(a), DiagramEdgeRouting::Bezier, offset))
        .into_iter()
        .collect();
    assert_eq!(loops[0].0, "M 34 0 C 10 -48 90 -48 66 0");
    assert_eq!(
        loops.iter().map(|one| one.2.y).collect::<Vec<_>>(),
        vec![-36.0, -54.0, -72.0]
    );
    let spread = spread_parallel_edges(&[
        DiagramEdge::new("forward", "a", "b"),
        DiagramEdge::new("back", "b", "a"),
        DiagramEdge::new("lone", "a", "c"),
        DiagramEdge::new("loop", "a", "a"),
        DiagramEdge::new("second-loop", "a", "a"),
        DiagramEdge::new("third-loop", "a", "a"),
    ]);
    assert_eq!(
        [
            "forward",
            "back",
            "lone",
            "loop",
            "second-loop",
            "third-loop"
        ]
        .map(|id| spread.get(id).copied().unwrap_or(f32::NAN).to_string()),
        ["-12", "-12", "0", "0", "24", "48"]
    );
}

fn flow() -> (Vec<DiagramNode>, Vec<DiagramEdge>) {
    let nodes = vec![
        DiagramNode::new("a", "Inlet", 0.0, 0.0)
            .size(120.0, 40.0)
            .ports(vec![DiagramPort::new("out", DiagramPortSide::Right, "out")]),
        DiagramNode::new("b", "Filter", 200.0, 80.0)
            .size(120.0, 40.0)
            .description("Takes out the grit.")
            .ports(vec![DiagramPort::new("in", DiagramPortSide::Left, "in")]),
        DiagramNode::new("c", "Outlet", 200.0, -60.0).size(120.0, 40.0),
    ];
    let edges = vec![
        DiagramEdge::new("ab", "a", "b")
            .ports(Some("out"), Some("in"))
            .label("feed"),
        DiagramEdge::new("ac", "a", "c"),
    ];
    (nodes, edges)
}

#[test]
fn rc_diagram_canvas_6_3_finds_the_connected_node_in_a_direction() {
    let (nodes, edges) = flow();
    // The filter and the outlet both lie right of the inlet; the outlet is nearer that way.
    assert_eq!(
        find_connected_node("a", DiagramDirection::Right, &nodes, &edges),
        Some("c")
    );
    assert_eq!(
        find_connected_node("a", DiagramDirection::Down, &nodes, &edges),
        None,
        "the filter is more than 45 degrees off straight down"
    );
    assert_eq!(
        find_connected_node("a", DiagramDirection::Left, &nodes, &edges),
        None
    );
    assert_eq!(
        find_connected_node("b", DiagramDirection::Left, &nodes, &edges),
        Some("a")
    );
    let (outgoing, incoming) = node_links("a", &nodes, &edges);
    let texts: Vec<&str> = outgoing.iter().map(|link| link.text.as_str()).collect();
    assert_eq!(texts, ["Filter (feed)", "Outlet"]);
    assert!(incoming.is_empty(), "nothing leads into the inlet");
}

struct Owner {
    nodes: Vec<DiagramNode>,
    edges: Vec<DiagramEdge>,
    selection: BTreeSet<String>,
    editing: bool,
    view: DiagramView,
    viewport: DiagramViewport,
    connected: Option<DiagramConnection>,
    added: Option<DiagramNodeAddRequest>,
}

fn canvas(editing: bool) -> Harness<'static, Owner> {
    let (nodes, edges) = flow();
    Harness::builder()
        .with_size(vec2(700.0, 520.0))
        .build_ui_state(
            |ui, owner: &mut Owner| {
                let response = DiagramCanvas::new("Plant", &mut owner.nodes, &mut owner.edges)
                    .editing(owner.editing)
                    .selection(&mut owner.selection)
                    .view(&mut owner.view)
                    .viewport(&mut owner.viewport)
                    .minimap(false)
                    .palette(vec![DiagramPaletteItem::new("tank", "Tank")])
                    .show(ui);
                if let Some(connection) = response.connected {
                    owner.connected = Some(connection);
                }
                if let Some(request) = response.node_add {
                    owner.added = Some(request);
                }
            },
            Owner {
                nodes,
                edges,
                selection: BTreeSet::new(),
                editing,
                view: DiagramView::Canvas,
                viewport: DiagramViewport {
                    x: 100.0,
                    y: 120.0,
                    zoom: 100.0,
                },
                connected: None,
                added: None,
            },
        )
}

fn focus_node(harness: &mut Harness<'_, Owner>, label: &str) {
    harness.focus(Role::Group, label).run();
}

fn press_key(harness: &mut Harness<'_, Owner>, key: Key, modifiers: Modifiers) {
    harness.press_with(modifiers, key).run();
}

fn click(harness: &mut Harness<'_, Owner>, at: Pos2, modifiers: Modifiers) {
    harness.event(Event::ModifiersChanged(modifiers));
    harness.event(Event::PointerMoved(at));
    harness.run();
    for pressed in [true, false] {
        harness.event(Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers,
        });
    }
    harness.run();
    harness.event(Event::ModifiersChanged(Modifiers::NONE));
}

#[test]
fn rc_diagram_canvas_6_1_nodes_are_named_groups_described_by_their_links() {
    let mut harness = canvas(false);
    harness.run();
    harness.get_by_role_and_label(Role::Group, "Plant");
    let filter = harness.get_by_role_and_label(Role::Group, "Filter");
    let node = filter.accesskit_node();
    let description = node.description().unwrap_or_default();
    assert!(description.contains("Takes out the grit."), "{description}");
    assert!(
        description.contains("Comes from Inlet (feed)."),
        "{description}"
    );
    assert_eq!(node.data().role_description(), Some("node"));
}

#[test]
fn rc_diagram_canvas_4_1_a_press_selects_a_node_and_shift_adds() {
    let mut harness = canvas(false);
    harness.run();
    let inlet = harness.rect_of(Role::Group, "Inlet").center();
    let outlet = harness.rect_of(Role::Group, "Outlet").center();
    click(&mut harness, inlet, Modifiers::NONE);
    assert_eq!(harness.state().selection, BTreeSet::from(["a".to_owned()]));
    click(&mut harness, outlet, Modifiers::SHIFT);
    assert_eq!(
        harness.state().selection,
        BTreeSet::from(["a".to_owned(), "c".to_owned()])
    );
    let empty = harness.rect_of(Role::Group, "Inlet").left_bottom() + vec2(-30.0, 60.0);
    click(&mut harness, empty, Modifiers::NONE);
    assert!(
        harness.state().selection.is_empty(),
        "the background clears it"
    );
}

#[test]
fn rc_diagram_canvas_4_4_arrow_keys_move_a_node_one_grid_step_in_edit_mode() {
    let mut harness = canvas(true);
    harness.run();
    focus_node(&mut harness, "Filter");
    press_key(&mut harness, Key::ArrowRight, Modifiers::NONE);
    press_key(&mut harness, Key::ArrowDown, Modifiers::SHIFT);
    let filter = &harness.state().nodes[1];
    assert_eq!(pos2(filter.x, filter.y), pos2(210.0, 130.0));
    assert!(harness.has_focus(Role::Group, "Filter"));
}

#[test]
fn rc_diagram_canvas_6_3_arrow_keys_move_focus_to_connected_nodes_outside_edit_mode() {
    let mut harness = canvas(false);
    harness.run();
    focus_node(&mut harness, "Filter");
    press_key(&mut harness, Key::ArrowLeft, Modifiers::NONE);
    assert!(harness.has_focus(Role::Group, "Inlet"));
    press_key(&mut harness, Key::ArrowRight, Modifiers::NONE);
    assert!(harness.has_focus(Role::Group, "Outlet"));
    press_key(&mut harness, Key::ArrowUp, Modifiers::NONE);
    assert!(
        harness.has_focus(Role::Group, "Outlet"),
        "no connected node lies above the outlet"
    );
    let inlet = &harness.state().nodes[0];
    assert_eq!(pos2(inlet.x, inlet.y), Pos2::ZERO, "nothing moved");
}

#[test]
fn rc_diagram_canvas_4_5_delete_removes_a_node_with_its_edges_and_moves_focus() {
    let mut harness = canvas(true);
    harness.run();
    focus_node(&mut harness, "Inlet");
    press_key(&mut harness, Key::Delete, Modifiers::NONE);
    let owner = harness.state();
    assert_eq!(
        owner
            .nodes
            .iter()
            .map(|node| node.id.as_str())
            .collect::<Vec<_>>(),
        ["b", "c"]
    );
    assert!(owner.edges.is_empty(), "both edges touched the inlet");
    harness.run();
    assert!(harness.has_focus(Role::Group, "Filter"));
}

#[test]
fn rc_diagram_canvas_5_2_a_pressed_port_connects_to_the_node_enter_ends_on() {
    let mut harness = canvas(true);
    harness.run();
    harness.click_label("Inlet, out").run();
    focus_node(&mut harness, "Outlet");
    press_key(&mut harness, Key::Enter, Modifiers::NONE);
    assert_eq!(
        harness.state().connected,
        Some(DiagramConnection {
            source: "a".to_owned(),
            source_port: Some("out".to_owned()),
            target: "c".to_owned(),
            target_port: None,
        })
    );
}

#[test]
fn rc_diagram_canvas_5_2_escape_gives_up_a_started_connection() {
    let mut harness = canvas(true);
    harness.run();
    harness.click_label("Inlet, out").run();
    focus_node(&mut harness, "Outlet");
    press_key(&mut harness, Key::Escape, Modifiers::NONE);
    assert!(
        harness
            .query_by_label_contains("Connection cancelled")
            .is_some(),
        "assistive technology hears it"
    );
    focus_node(&mut harness, "Outlet");
    press_key(&mut harness, Key::Enter, Modifiers::NONE);
    assert_eq!(harness.state().connected, None);
}

#[test]
fn rc_diagram_canvas_3_2_the_zoom_stays_between_its_limits() {
    let mut harness = canvas(false);
    harness.run();
    for _ in 0..12 {
        harness.click_label("Zoom in").run();
    }
    let zoom = harness.state().viewport.zoom;
    assert!(
        (zoom - 400.0).abs() < 1e-3,
        "the zoom stops at 400%: {zoom}"
    );
    harness.click_label("Fit to view").run();
    let zoom = harness.state().viewport.zoom;
    assert!(
        (25.0..=100.0).contains(&zoom),
        "fit zooms no higher than 100%: {zoom}"
    );
}

#[test]
fn rc_diagram_canvas_6_4_the_outline_lists_nodes_with_links_that_focus_entries() {
    let mut harness = canvas(true);
    harness.run();
    harness.click_label("Outline").run();
    assert_eq!(harness.state().view, DiagramView::Outline);
    harness.get_by_role_and_label(Role::List, "Outline");
    harness.click_label("Filter (feed)").run();
    assert!(harness.has_focus(Role::ListItem, "Filter"));
    harness
        .click_label("Remove connection from Inlet to Outlet")
        .run();
    assert_eq!(
        harness
            .state()
            .edges
            .iter()
            .map(|edge| edge.id.as_str())
            .collect::<Vec<_>>(),
        ["ab"]
    );
}

#[test]
fn rc_diagram_canvas_4_3_dragging_a_node_moves_it_snapped_to_the_grid() {
    let mut harness = canvas(true);
    harness.run();
    let from = harness.rect_of(Role::Group, "Outlet").center();
    harness.event(Event::PointerMoved(from));
    harness.run();
    harness.event(primary(from, true));
    harness.run();
    for step in 1..=3 {
        harness.event(Event::PointerMoved(from + vec2(11.0, 6.0) * step as f32));
        harness.run();
    }
    harness.event(primary(from + vec2(33.0, 18.0), false));
    harness.run();
    let outlet = &harness.state().nodes[2];
    assert_eq!(pos2(outlet.x, outlet.y), pos2(230.0, -40.0));
}

#[test]
fn rc_diagram_canvas_5_3_a_pressed_palette_item_asks_for_a_node_mid_view() {
    let mut harness = canvas(false);
    harness.run();
    harness.click_label("Tank").run();
    assert_eq!(harness.state().added, None, "only in edit mode");
    harness.state_mut().editing = true;
    harness.run();
    harness.click_label("Tank").run();
    let added = harness.state().added.clone().expect("a node was asked for");
    assert_eq!(added.kind, "tank");
    assert_eq!(
        (added.x % 10.0, added.y % 10.0),
        (0.0, 0.0),
        "snapped: {added:?}"
    );
}

/// Presses at `from`, moves through `steps` (from there) and releases at the last.
fn drag(harness: &mut Harness<'_, Owner>, from: Pos2, steps: &[egui::Vec2]) {
    harness.event(Event::PointerMoved(from));
    harness.event(primary(from, true));
    harness.run();
    let mut at = from;
    for step in steps {
        at = from + *step;
        harness.event(Event::PointerMoved(at));
        harness.run();
    }
    harness.event(primary(at, false));
    harness.run();
}

fn origins(harness: &Harness<'_, Owner>) -> Vec<Pos2> {
    let nodes = &harness.state().nodes;
    nodes.iter().map(|node| pos2(node.x, node.y)).collect()
}

/// Three nodes off the grid, all selected.
fn off_grid() -> Harness<'static, Owner> {
    let mut harness = canvas(true);
    let owner = harness.state_mut();
    for (node, (x, y)) in owner
        .nodes
        .iter_mut()
        .zip([(0.0, 0.0), (153.0, 47.0), (306.0, 94.0)])
    {
        (node.x, node.y) = (x, y);
    }
    owner.selection = ["a", "b", "c"].map(str::to_owned).into();
    harness.run();
    harness
}

#[test]
fn rc_diagram_canvas_4_3_nodes_moved_together_keep_their_distances() {
    let mut harness = off_grid();
    let inlet = harness.rect_of(Role::Group, "Inlet");
    drag(
        &mut harness,
        inlet.center(),
        &[vec2(12.0, 6.0), vec2(33.0, 18.0)],
    );
    // The dragged node snaps; the others follow it by as much.
    assert_eq!(
        origins(&harness),
        [pos2(30.0, 20.0), pos2(183.0, 67.0), pos2(336.0, 114.0)]
    );
}

#[test]
fn rc_diagram_canvas_3_4_a_node_dragged_partly_out_of_view_comes_back_in() {
    let mut harness = canvas(true);
    harness.run();
    let inlet = harness.rect_of(Role::Group, "Inlet");
    // The node's middle ends just inside the canvas' right edge.
    let across = 690.0 - inlet.center().x;
    drag(&mut harness, inlet.center(), &[vec2(across, 0.0)]);
    let moved = harness.rect_of(Role::Group, "Inlet");
    assert!(harness.state().nodes[0].x > 400.0);
    assert!(moved.right() <= 700.0 - 15.0, "{moved:?}");
}

#[test]
fn rc_diagram_canvas_4_3_a_drag_that_snaps_back_changes_nothing() {
    let mut harness = off_grid();
    let inlet = harness.rect_of(Role::Group, "Inlet");
    drag(
        &mut harness,
        inlet.center(),
        &[vec2(20.0, 0.0), vec2(3.0, 2.0)],
    );
    assert_eq!(
        origins(&harness),
        [pos2(0.0, 0.0), pos2(153.0, 47.0), pos2(306.0, 94.0)]
    );
    assert!(!harness.shows_label("3 nodes moved"));
}

#[test]
fn rc_diagram_canvas_4_4_the_selection_moves_by_the_focused_nodes_step() {
    let mut harness = off_grid();
    focus_node(&mut harness, "Filter");
    press_key(&mut harness, Key::ArrowRight, Modifiers::NONE);
    // The focused node snaps to (160, 50); the others follow it by as much.
    assert_eq!(
        origins(&harness),
        [pos2(7.0, 3.0), pos2(160.0, 50.0), pos2(313.0, 97.0)]
    );
}

#[test]
fn rc_diagram_canvas_5_1_a_connection_dropped_on_its_own_port_is_given_up() {
    let mut harness = canvas(true);
    harness.run();
    let port = harness.rect_of_label("Inlet, out").center();
    drag(&mut harness, port, &[vec2(60.0, 0.0), vec2(1.0, 1.0)]);
    assert_eq!(harness.state().connected, None);
    // No connection is left under way: Enter on a node connects nothing.
    focus_node(&mut harness, "Outlet");
    press_key(&mut harness, Key::Enter, Modifiers::NONE);
    assert_eq!(harness.state().connected, None);
}

#[test]
fn rc_diagram_canvas_3_1_an_unusable_stored_view_is_cleaned_before_it_is_drawn() {
    let view = |x, y, zoom| DiagramViewport { x, y, zoom };
    for (stored, used) in [
        (view(10.0, 20.0, 0.0), view(10.0, 20.0, 25.0)),
        (view(10.0, 20.0, -50.0), view(10.0, 20.0, 25.0)),
        (view(10.0, 20.0, 9000.0), view(10.0, 20.0, 400.0)),
        (view(10.0, 20.0, f32::NAN), view(10.0, 20.0, 100.0)),
        (view(10.0, 20.0, f32::INFINITY), view(10.0, 20.0, 100.0)),
        (view(f32::NAN, f32::INFINITY, 50.0), view(0.0, 0.0, 50.0)),
    ] {
        let mut harness = canvas(true);
        harness.state_mut().viewport = stored;
        harness.run();
        assert_eq!(harness.state().viewport, used, "{stored:?}");
        harness.get_by_role_and_label(Role::Group, "Inlet");
    }
}

#[test]
fn rc_diagram_canvas_1_2_a_node_without_usable_numbers_is_drawn_and_can_be_moved() {
    let mut harness = canvas(true);
    let node = &mut harness.state_mut().nodes[0];
    (node.x, node.y) = (f32::NAN, f32::INFINITY);
    (node.width, node.height) = (Some(f32::NAN), Some(-20.0));
    node.ports[0].position = f32::NAN;
    assert_eq!(node.rect(), rect(0.0, 0.0, 160.0, 48.0));
    focus_node(&mut harness, "Inlet");
    harness.run();
    let drawn = harness.rect_of(Role::Group, "Inlet");
    let port = harness.rect_of_label("Inlet, out");
    assert!(
        port.center().distance(drawn.right_center()) < 1.0,
        "{port:?} on {drawn:?}"
    );
    press_key(&mut harness, Key::ArrowRight, Modifiers::NONE);
    assert_eq!(origins(&harness)[0], pos2(10.0, 0.0));
}

#[test]
fn rc_diagram_canvas_1_4_and_3_3_builders_take_any_number() {
    let port = DiagramPort::new("out", DiagramPortSide::Right, "out");
    for (given, kept) in [(f32::NAN, "0.5"), (-1.0, "0"), (7.0, "1")] {
        assert_eq!(port.clone().position(given).position.to_string(), kept);
    }
    let bounds = rect(0.0, 0.0, 100.0, 100.0);
    let fitted = DiagramViewport::fit(bounds, vec2(50.0, 50.0), 100.0, 25.0);
    assert_eq!(fitted.zoom.to_string(), "100", "the lower limit wins");
}

#[test]
fn rc_diagram_canvas_3_4_a_node_moved_from_the_keyboard_stays_in_view() {
    let mut harness = canvas(true);
    harness.run();
    focus_node(&mut harness, "Filter");
    for _ in 0..14 {
        press_key(&mut harness, Key::ArrowRight, Modifiers::SHIFT);
        let node = harness.rect_of(Role::Group, "Filter");
        // The harness is 700 wide with a margin of 8, and the view keeps 16 more free.
        assert!(node.right() < 676.5, "the node ends at {}", node.right());
    }
    assert_eq!(origins(&harness)[1], pos2(900.0, 80.0));
}

// RC-FOCUS-2.2.
#[test]
fn rc_diagram_canvas_6_4_an_outline_entry_says_where_it_is() {
    let mut harness = canvas(true);
    harness.run();
    harness.click_label("Outline").run();
    let rect = harness.rect_of(Role::ListItem, "Filter");
    assert!(rect.is_finite() && rect.is_positive(), "{rect:?}");
    // The corner is the entry's own: its links lie further in.
    click(
        &mut harness,
        rect.min + egui::Vec2::splat(4.0),
        Modifiers::NONE,
    );
    assert_eq!(
        harness
            .state()
            .selection
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["b"]
    );
}

/// The number of dots, circles of radius 1, painted in the last frame.
fn dots(harness: &Harness<'_, impl Sized>) -> usize {
    fn count(shape: &egui::Shape) -> usize {
        if let egui::Shape::Circle(circle) = shape {
            usize::from(circle.radius <= 1.0)
        } else if let egui::Shape::Vec(shapes) = shape {
            shapes.iter().map(count).sum()
        } else {
            0
        }
    }
    let shapes = &harness.output().shapes;
    shapes.iter().map(|clipped| count(&clipped.shape)).sum()
}

#[test]
fn rc_diagram_canvas_1_1_draws_only_the_dots_that_show() {
    // A height that is not finite keeps the default, and a tall canvas costs no more than a
    // short one.
    for (height, tall) in [
        (1e6, true),
        (f32::INFINITY, false),
        (f32::NEG_INFINITY, false),
        (f32::NAN, false),
    ] {
        let mut harness = Harness::builder()
            .with_size(vec2(400.0, 600.0))
            .build_ui_state(
                move |ui, taken: &mut f32| {
                    let start = ui.cursor().min.y;
                    let _ = DiagramCanvas::new("Tall", &mut Vec::new(), &mut Vec::new())
                        .height(height)
                        .show(ui);
                    *taken = ui.cursor().min.y - start;
                },
                0.0,
            );
        harness.run_steps(2);
        let taken = *harness.state();
        assert_eq!(taken > 500.0, tall, "{height}: {taken}");
        let dots = dots(&harness);
        assert!((100..=20 * 31).contains(&dots), "{height}: {dots} dots");
    }
}

// RC-FOCUS-3.1, 3.2
#[test]
fn only_the_primary_button_drags_on_the_canvas() {
    let center = |harness: &Harness<'static, Owner>, role, label: &str| {
        harness.rect_of(role, label).center()
    };
    let drags =
        |name: &str, editing: bool, spots: &dyn Fn(&Harness<'static, Owner>) -> (Pos2, Pos2)| {
            super::drags::assert_only_the_primary_button_drags(
                name,
                || canvas(editing),
                spots,
                |harness| {
                    let owner = harness.state();
                    format!(
                        "{:?} {:?} {:?} {:?}",
                        owner.viewport,
                        owner.nodes.iter().map(|n| (n.x, n.y)).collect::<Vec<_>>(),
                        owner.connected,
                        owner.added
                    )
                },
            );
        };
    drags("background", false, &|_| {
        (pos2(500.0, 400.0), pos2(540.0, 370.0))
    });
    drags("node", true, &|harness| {
        let from = center(harness, Role::Group, "Outlet");
        (from, from + vec2(60.0, 40.0))
    });
    drags("port", true, &|harness| {
        let port = harness
            .get_all_by_role(Role::Button)
            .find(|node| {
                let label = node.accesskit_node().label().unwrap_or_default();
                label.starts_with("Inlet")
            })
            .expect("a port of the inlet");
        (
            port.rect().center(),
            center(harness, Role::Group, "Outlet") + vec2(20.0, 12.0),
        )
    });
    drags("palette", true, &|harness| {
        (center(harness, Role::Button, "Tank"), pos2(500.0, 400.0))
    });
}

// RC-FOCUS-3.1: the minimap follows the primary button alone, from its press on.
#[test]
fn only_the_primary_button_moves_the_minimap() {
    super::drags::assert_only_the_primary_button_drags(
        "minimap",
        || {
            Harness::builder()
                .with_size(vec2(700.0, 520.0))
                .build_ui_state(
                    |ui, (viewport, bottom): &mut (DiagramViewport, f32)| {
                        let (mut nodes, mut edges) = flow();
                        let shown = DiagramCanvas::new("Plant", &mut nodes, &mut edges)
                            .viewport(viewport)
                            .show(ui);
                        drop(shown);
                        *bottom = ui.cursor().min.y;
                    },
                    (
                        DiagramViewport {
                            x: 100.0,
                            y: 120.0,
                            zoom: 100.0,
                        },
                        0.0,
                    ),
                )
        },
        |harness| {
            // The map stands in the canvas's bottom right corner.
            let at = pos2(692.0 - 60.0, harness.state().1 - 40.0);
            (at, at - vec2(30.0, 20.0))
        },
        |harness| format!("{:?}", harness.state().0),
    );
}

#[test]
fn rc_diagram_canvas_6_2_moves_removals_and_connections_are_announced() {
    let said =
        |harness: &Harness<'_, Owner>, text: &str| harness.query_all_by_label(text).count() > 0;
    let mut harness = canvas(true);
    harness.run();
    focus_node(&mut harness, "Filter");
    press_key(&mut harness, Key::ArrowRight, Modifiers::NONE);
    assert!(said(&harness, "Filter moved"));
    harness.click_label("Inlet, out").run();
    focus_node(&mut harness, "Outlet");
    press_key(&mut harness, Key::Enter, Modifiers::NONE);
    assert!(said(&harness, "Connected Inlet to Outlet"));
    focus_node(&mut harness, "Outlet");
    press_key(&mut harness, Key::Delete, Modifiers::NONE);
    // The outlet goes with the edge from the inlet; the owner never added the new connection.
    let removed: Vec<String> = harness
        .query_all_by_label_contains("removed")
        .filter_map(|node| node.accesskit_node().label())
        .collect();
    assert!(said(&harness, "2 items removed"), "{removed:?}");
}

#[test]
fn rc_diagram_canvas_6_2_a_given_announcer_reads_the_canvas() {
    let announcer = rusty_components::Announcer::new("plant-news");
    let (nodes, edges) = flow();
    let mut harness = Harness::builder()
        .with_size(vec2(700.0, 520.0))
        .build_ui_state(
            move |ui, (nodes, edges): &mut (Vec<DiagramNode>, Vec<DiagramEdge>)| {
                let _ = DiagramCanvas::new("Plant", nodes, edges)
                    .editing(true)
                    .minimap(false)
                    .announcer(announcer)
                    .show(ui);
            },
            (nodes, edges),
        );
    harness.run();
    harness.focus(Role::Group, "Filter").run();
    harness.press(Key::ArrowRight).run();
    assert_eq!(
        announcer.messages(&harness.ctx, rusty_components::Politeness::Polite),
        ["Filter moved"]
    );
}

#[test]
fn rc_diagram_canvas_3_3_fit_centres_the_nodes_in_whole_percents() {
    // The flow's top and right nodes span -60..120 down and 0..320 across; 24 points around them
    // make the bounds the canvas fits.
    let fitted = DiagramViewport::fit(
        rect(-24.0, -84.0, 368.0, 228.0),
        vec2(300.0, 400.0),
        25.0,
        100.0,
    );
    assert_eq!(
        fitted.zoom.to_string(),
        "81",
        "300 / 368 is 81.5%, rounded down"
    );
    let left = fitted.x + -24.0 * 0.81;
    let right = fitted.x + 344.0 * 0.81;
    assert!(
        (left - (300.0 - right)).abs() < 1e-3,
        "centred across: {left} {right}"
    );
    let roomy = DiagramViewport::fit(
        rect(0.0, 0.0, 100.0, 100.0),
        vec2(800.0, 800.0),
        25.0,
        100.0,
    );
    assert_eq!(roomy.zoom.to_string(), "100", "never above 100%");

    let mut harness = canvas(false);
    harness.run();
    harness.click_label("Fit to view").run();
    let zoom = harness.state().viewport.zoom;
    assert!(zoom.fract() == 0.0 && zoom <= 100.0, "{zoom}");
    let screen = harness.ctx.content_rect();
    for label in ["Inlet", "Filter", "Outlet"] {
        let node = harness.rect_of(Role::Group, label);
        assert!(
            screen.contains_rect(node),
            "{label} {node:?} is out of view"
        );
    }

    let mut empty = Harness::new_ui_state(
        |ui, (nodes, edges): &mut (Vec<DiagramNode>, Vec<DiagramEdge>)| {
            let _ = DiagramCanvas::new("Plant", nodes, edges).show(ui);
        },
        (Vec::new(), Vec::new()),
    );
    empty.run();
    assert!(
        empty
            .get_by_label("Fit to view")
            .accesskit_node()
            .is_disabled()
    );
}

#[test]
fn rc_diagram_canvas_4_2_a_shift_drag_on_the_background_selects_what_it_touches() {
    let mut harness = canvas(false);
    harness.run();
    let inlet = harness.rect_of(Role::Group, "Inlet");
    let outlet = harness.rect_of(Role::Group, "Outlet");
    let from = pos2(inlet.left() - 10.0, outlet.top() - 10.0);
    let to = pos2(outlet.left() + 10.0, inlet.bottom() + 5.0);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::SHIFT,
    };
    harness.event(Event::ModifiersChanged(Modifiers::SHIFT));
    harness.event(Event::PointerMoved(from));
    harness.event(button(from, true));
    harness.run();
    for step in 1..=4 {
        harness.event(Event::PointerMoved(
            from + (to - from) * (step as f32 / 4.0),
        ));
        harness.run();
    }
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let marquee = harness.output().shapes.iter().any(|clipped| {
        if let egui::Shape::Rect(shape) = &clipped.shape {
            shape.fill == theme.selected() && shape.stroke.color == theme.accent()
        } else {
            false
        }
    });
    assert!(marquee, "no marquee drawn while dragging");
    harness.event(button(to, false));
    harness.event(Event::ModifiersChanged(Modifiers::NONE));
    harness.run();
    assert_eq!(
        harness.state().selection,
        BTreeSet::from(["a".to_owned(), "c".to_owned()])
    );
}

#[derive(Default)]
struct Bare {
    plain: bool,
    minimap: bool,
    states: Vec<(String, Rect, Rect)>,
    selection: BTreeSet<String>,
    viewport: Option<DiagramViewport>,
}

fn held(bare: bool, minimap: bool, default_view: DiagramView) -> Harness<'static, Bare> {
    let (nodes, edges) = flow();
    let mut harness = Harness::builder()
        .with_size(vec2(700.0, 520.0))
        .build_ui_state(
            move |ui, owner: &mut Bare| {
                let (mut nodes, mut edges) = (nodes.clone(), edges.clone());
                let mut states = Vec::new();
                let mut viewport = owner.viewport.unwrap_or(DiagramViewport {
                    x: 100.0,
                    y: 120.0,
                    zoom: 100.0,
                });
                let _ = DiagramCanvas::new("Plant", &mut nodes, &mut edges)
                    .bare_nodes(owner.plain)
                    .minimap(owner.minimap)
                    .default_view(default_view)
                    .selection(&mut owner.selection)
                    .viewport(&mut viewport)
                    .node_content(|ui, node, state| {
                        states.push((node.label.clone(), state.rect, state.viewport));
                        ui.label(&node.label);
                    })
                    .show(ui);
                owner.viewport = Some(viewport);
                owner.states = states;
            },
            Bare {
                plain: bare,
                minimap,
                ..Bare::default()
            },
        );
    harness.run();
    harness
}

/// The raised boxes of `size` the canvas painted.
fn node_boxes(harness: &Harness<'_, Bare>, size: egui::Vec2) -> usize {
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    harness
        .output()
        .shapes
        .iter()
        .filter(|clipped| {
            matches!(&clipped.shape, egui::Shape::Rect(rect)
                if rect.fill == theme.raised() && (rect.rect.size() - size).length() < 0.5)
        })
        .count()
}

// RC-DIAGRAM-CANVAS-1.3: `bare_nodes` leaves the boxes to `node_content`, which gets each node's
// screen box and the visible viewport; `default_view` chooses the first view while the canvas
// holds it.
#[test]
fn rc_diagram_canvas_1_3_bare_nodes_leave_the_box_to_the_content() {
    let boxed = held(false, false, DiagramView::Canvas);
    assert_eq!(node_boxes(&boxed, vec2(120.0, 40.0)), 3, "boxes by default");
    let bare = held(true, false, DiagramView::Canvas);
    assert_eq!(
        node_boxes(&bare, vec2(120.0, 40.0)),
        0,
        "no boxes when bare"
    );
    let states = &bare.state().states;
    assert_eq!(states.len(), 3);
    for (label, rect, viewport) in states {
        let node = bare.rect_of(Role::Group, label);
        assert!(
            (rect.min - node.min).length() < 0.5
                && (rect.size() - vec2(120.0, 40.0)).length() < 0.5,
            "{label}: {rect:?} {node:?}"
        );
        assert!(
            viewport.width() > 600.0 && (viewport.height() - 360.0).abs() < 1.0,
            "{viewport:?}"
        );
    }
    let outline = held(false, false, DiagramView::Outline);
    assert!(outline.shows(Role::List, "Outline"), "the outline first");
    assert_eq!(outline.state().states.len(), 0, "no canvas drawn");
}

// RC-DIAGRAM-CANVAS-3.5: the minimap in the viewport's bottom right on the surface draws every
// node (selected ones in the accent) and the part in view; a press centres the view there.
#[test]
fn rc_diagram_canvas_3_5_the_minimap_shows_and_moves_the_view() {
    let mut harness = held(false, true, DiagramView::Canvas);
    harness.state_mut().selection.insert("b".to_owned());
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let rects: Vec<egui::epaint::RectShape> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Rect(rect) = &clipped.shape {
                Some(rect.clone())
            } else {
                None
            }
        })
        .collect();
    let map = rects
        .iter()
        .find(|rect| {
            rect.fill == theme.surface() && (rect.rect.size() - vec2(160.0, 100.0)).length() < 0.5
        })
        .expect("a 160 by 100 map on the surface")
        .rect;
    let (_, _, viewport) = harness.state().states.first().cloned().expect("drawn");
    assert!(
        (viewport.max - map.max - vec2(8.0, 8.0)).length() < 0.5,
        "{map:?} {viewport:?}"
    );
    let inside: Vec<&egui::epaint::RectShape> = rects
        .iter()
        .filter(|rect| map.contains_rect(rect.rect) && rect.rect != map && rect.stroke.width == 0.0)
        .collect();
    let accent = inside
        .iter()
        .filter(|rect| rect.fill == theme.accent())
        .count();
    let plain = inside
        .iter()
        .filter(|rect| rect.fill == theme.border_strong())
        .count();
    assert_eq!(
        (accent, plain),
        (1, 2),
        "every node, the selected one in the accent"
    );
    let view_frame = rects.iter().find(|rect| {
        map.contains_rect(rect.rect)
            && (rect.stroke.width - 2.0).abs() < 0.01
            && rect.stroke.color == theme.accent()
    });
    assert!(view_frame.is_some(), "the part in view");
    // Press the outlet's place on the map: the view centres on it.
    let outlet = inside
        .iter()
        .filter(|rect| rect.fill == theme.border_strong())
        .map(|rect| rect.rect)
        .min_by(|a, b| a.top().total_cmp(&b.top()))
        .expect("the outlet, highest on the map");
    harness.event(Event::PointerMoved(outlet.center()));
    harness.run();
    for pressed in [true, false] {
        harness.event(primary(outlet.center(), pressed));
        harness.run();
    }
    harness.run();
    let node = harness.rect_of(Role::Group, "Outlet");
    assert!(
        (node.center() - viewport.center()).length() < 4.0,
        "{node:?} {viewport:?}"
    );
}

// RC-FOCUS-3.3: a node, a connection or a palette item let go while the canvas is not drawn: the
// node is drawn where it is, and no later click connects or adds.
#[test]
fn a_drag_let_go_unseen_changes_no_diagram() {
    let center = |harness: &Harness<'static, Owner>, role, label: &str| {
        harness.rect_of(role, label).center()
    };
    let over = |name: &str, spots: &dyn Fn(&Harness<'static, Owner>) -> (Pos2, Pos2)| {
        super::drags::assert_a_drag_let_go_unseen_is_over(
            name,
            || canvas(true),
            spots,
            |harness| {
                let owner = harness.state();
                format!(
                    "{:?} {:?} {:?} {:?}",
                    center(harness, Role::Group, "Outlet"),
                    owner.nodes.iter().map(|n| (n.x, n.y)).collect::<Vec<_>>(),
                    owner.connected,
                    owner.added
                )
            },
        );
    };
    over("node", &|harness| {
        let from = center(harness, Role::Group, "Outlet");
        (from, from + vec2(60.0, 40.0))
    });
    over("port", &|harness| {
        let port = harness
            .get_all_by_role(Role::Button)
            .find(|node| {
                let label = node.accesskit_node().label().unwrap_or_default();
                label.starts_with("Inlet")
            })
            .expect("a port of the inlet");
        (
            port.rect().center(),
            center(harness, Role::Group, "Outlet") + vec2(20.0, 12.0),
        )
    });
    over("palette", &|harness| {
        (center(harness, Role::Button, "Tank"), pos2(500.0, 400.0))
    });
}

// RC-DIAGRAM-CANVAS-6.1: nodes and edges out of view draw nothing and still have their names.
#[test]
fn nodes_and_edges_out_of_view_draw_nothing() {
    let shapes = |count: usize, away: f32| {
        let mut nodes: Vec<DiagramNode> = (0..count)
            .map(|at| {
                let label = format!("Node {at}");
                DiagramNode::new(at.to_string(), label, away, 60.0 * at as f32)
            })
            .collect();
        let mut edges: Vec<DiagramEdge> = (1..count)
            .map(|at| {
                let from = (at - 1).to_string();
                DiagramEdge::new(format!("edge {at}"), from, at.to_string()).label("next")
            })
            .collect();
        let mut selection = BTreeSet::new();
        let mut harness = Harness::builder()
            .with_size(vec2(600.0, 500.0))
            .build_ui(move |ui| {
                let _ = DiagramCanvas::new("Plan", &mut nodes, &mut edges)
                    .selection(&mut selection)
                    .default_viewport(DiagramViewport::default())
                    // The map shows every node.
                    .minimap(false)
                    .show(ui);
            });
        harness.run();
        assert_eq!(
            harness
                .query_all_by_role(Role::Group)
                .filter(|node| {
                    node.accesskit_node()
                        .label()
                        .is_some_and(|label| label.starts_with("Node "))
                })
                .count(),
            count
        );
        let shapes = harness.output().shapes.iter();
        shapes
            .filter(|clipped| !matches!(clipped.shape, egui::Shape::Noop))
            .count()
    };
    assert_eq!(shapes(40, 5000.0), shapes(2, 5000.0), "out of view");
    assert!(shapes(5, 20.0) >= shapes(2, 20.0) + 6, "in view");
}

// RC-DIAGRAM-CANVAS-1: the fit button is as small as the toolbar's other buttons.
#[test]
fn the_fit_button_is_small() {
    let mut harness = canvas(false);
    harness.run();
    let height = harness.get_by_label("Fit to view").rect().height();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let small = rusty_components::Size::Sm.control_height(theme.tokens);
    assert!((height - small).abs() < 0.1, "{height} instead of {small}");
}

// RC-DIAGRAM-CANVAS-1: at any zoom a node lies on whole steps of the layout.
#[test]
fn a_node_lies_on_the_layouts_grid_at_any_zoom() {
    use egui::emath::GuiRounding as _;
    let mut harness = canvas(false);
    harness.state_mut().viewport.zoom = 83.0;
    harness.run();
    let node = harness.get_by_role_and_label(Role::Group, "Inlet").rect();
    assert_eq!(node, node.round_ui());
}

// RC-DIAGRAM-CANVAS-6.4: an entry's links wrap inside the outline at every width.
#[test]
fn the_outlines_links_wrap_inside_its_frame() {
    for (width, editing) in [(240.0, false), (240.0, true), (300.0, true), (460.0, false)] {
        let mut nodes = vec![
            DiagramNode::new("cold", "Cold", 0.0, 0.0),
            DiagramNode::new("heating", "Heating", 200.0, 0.0),
            DiagramNode::new("done", "Done", 400.0, 0.0),
        ];
        let mut edges = vec![
            DiagramEdge::new("1", "cold", "heating").label("switched on"),
            DiagramEdge::new("2", "heating", "done").label("warm enough"),
            DiagramEdge::new("3", "heating", "cold").label("switched off"),
            DiagramEdge::new("4", "done", "cold").label("cooled"),
        ];
        let mut selection = BTreeSet::new();
        let mut harness = Harness::builder()
            .with_size(vec2(width + 16.0, 700.0))
            .build_ui(move |ui| {
                let mut view = DiagramView::Outline;
                let _ = DiagramCanvas::new("Oven", &mut nodes, &mut edges)
                    .selection(&mut selection)
                    .view(&mut view)
                    .editing(editing)
                    .show(ui);
            });
        harness.run();
        // The frame is as wide as the window but for its margin and its own edge.
        let right = width + 8.0;
        for entry in ["Cold", "Heating", "Done"] {
            let entry = harness.get_by_role_and_label(Role::ListItem, entry);
            assert!(
                (entry.rect().right() - right).abs() < 2.0,
                "{width}: {:?}",
                entry.rect()
            );
            for button in entry.query_all_by_role(Role::Button) {
                assert!(
                    entry.rect().expand(0.5).contains_rect(button.rect()),
                    "{width}: {:?} in {:?}",
                    button.rect(),
                    entry.rect()
                );
            }
        }
    }
}

#[test]
fn rc_diagram_canvas_4_1_space_selects_the_focused_node() {
    let mut harness = canvas(true);
    harness.run();
    focus_node(&mut harness, "Outlet");
    press_key(&mut harness, Key::Space, Modifiers::NONE);
    assert_eq!(harness.state().selection.len(), 1);
    let chosen = harness.state().selection.clone();
    focus_node(&mut harness, "Inlet");
    press_key(&mut harness, Key::Space, Modifiers::SHIFT);
    assert_eq!(harness.state().selection.len(), 2, "Shift adds");
    assert!(harness.state().selection.is_superset(&chosen));
}
