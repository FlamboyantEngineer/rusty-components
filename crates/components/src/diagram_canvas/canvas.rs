//! The canvas view: the viewport with its edges, nodes, ports, marquee and minimap, and the
//! palette above it (RC-DIAGRAM-CANVAS-1 to 5).

use crate::common::access;
use std::{
    cell::OnceCell,
    collections::{BTreeSet, HashMap},
};

use egui::{
    Align2, CursorIcon, Id, Key, Modifiers, Painter, Pos2, Rangef, Rect, Role, Sense, Shape,
    Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};
use rusty_theme::{Theme, Weight};

use super::model::{
    DiagramDirection, DiagramLinks, diagram_bounds, find_connected_node, snap_to_grid,
    spread_parallel_edges,
};
use super::route::{port_point, route_diagram_edge};
use super::{
    Connecting, DiagramConnection, DiagramEdge, DiagramEdgeEnd, DiagramEdgeRouting, DiagramLink,
    DiagramNode, DiagramNodeAddRequest, DiagramNodeState, DiagramPaletteItem, DiagramPort,
    DiagramViewport, MAX_ZOOM, MIN_ZOOM, Memory, Moving, effective_selection, node_id, select,
};
use crate::{
    SelectionMode,
    common::{
        drag, drag_abandoned, focus_visible,
        layer::{in_layer, pointer_over},
        paint_focus_halo,
    },
    strings,
    zoom_control::{DEFAULT_ZOOM_LEVELS, find_next_zoom_level},
};

/// `.ui-diagram-canvas__viewport { background-size: 20px 20px }`.
const DOT_SPACING: f32 = 20.0;
/// `.ui-diagram-canvas__node { padding: 4px 12px }`.
const NODE_PADDING: Vec2 = vec2(12.0, 4.0);
/// `button.ui-diagram-canvas__port { width: 14px; height: 14px }`.
const PORT_BUTTON: f32 = 14.0;
/// `.ui-diagram-canvas__port { width: 10px; height: 10px }`.
const PORT_MARK: f32 = 10.0;
/// `.ui-diagram-canvas__edge-hit { stroke-width: 12 }`, half on each side.
const EDGE_HIT: f32 = 6.0;
/// `.ui-diagram-canvas__edge-label { padding: 0 6px }`.
const LABEL_PADDING: f32 = 6.0;
/// `.ui-diagram-canvas__edge-label { line-height: 1.125rem }`.
const LABEL_LINE: f32 = 18.0;
/// `.ui-diagram-canvas__minimap { width: 160px; height: 100px; inset-inline-end: 8px; bottom: 8px }`.
const MINIMAP: Vec2 = vec2(160.0, 100.0);
/// See [`MINIMAP`].
const MINIMAP_INSET: f32 = 8.0;
/// How far inside the viewport a focused node is brought.
const REVEAL_MARGIN: f32 = 16.0;
/// Points per arrow-key pan of the view: unused by nodes, kept for the edge flattening.
const CURVE_STEPS: usize = 16;

pub(super) type ContentFn<'p> = dyn FnMut(&mut Ui, &DiagramNode, DiagramNodeState) + 'p;

/// Everything one pass of the canvas shares between its parts.
pub(super) struct Pass<'p> {
    pub id: Id,
    pub theme: &'p Theme,
    pub editing: bool,
    pub grid: f32,
    pub routing: DiagramEdgeRouting,
    pub mode: SelectionMode,
    pub minimap: bool,
    pub bare: bool,
    pub height: f32,
    pub label: &'p str,
    pub selection: &'p mut BTreeSet<String>,
    pub viewport: &'p mut DiagramViewport,
    pub memory: &'p mut Memory,
    pub announcements: &'p mut Vec<String>,
    pub nodes_changed: bool,
    pub edges_changed: bool,
    pub connected: Option<DiagramConnection>,
    pub node_add: Option<DiagramNodeAddRequest>,
    pub content: Option<&'p mut ContentFn<'p>>,
}

/// Fits every node in view with 24 points around them, never above 100% (RC-DIAGRAM-CANVAS-3.3).
pub(super) fn fit(state: &mut Pass<'_>, nodes: &[DiagramNode]) {
    let (Some(bounds), Some(size)) = (
        diagram_bounds(nodes.iter().map(DiagramNode::rect), super::FIT_PADDING),
        state.memory.size,
    ) else {
        return;
    };
    *state.viewport = DiagramViewport::fit(bounds, size, MIN_ZOOM, 100.0);
}

/// The palette: a named group of buttons that add a node at the middle of the view, or where one
/// is dragged onto the viewport (RC-DIAGRAM-CANVAS-5.3).
pub(super) fn palette(ui: &mut Ui, state: &mut Pass<'_>, items: &[DiagramPaletteItem]) {
    let group = UiBuilder::new()
        .id_salt("diagram-palette")
        .accessibility_role(Role::Group)
        .accessibility_label(strings::DIAGRAM_PALETTE);
    ui.scope_builder(group, |ui| {
        ui.horizontal_wrapped(|ui| {
            // `.ui-diagram-canvas__palette { gap: 6px }`.
            ui.spacing_mut().item_spacing.x = 6.0;
            for item in items {
                let mut button = crate::Button::new(item.label.clone())
                    .size(crate::Size::Sm)
                    .enabled(state.editing);
                if let Some(icon) = item.icon {
                    button = button.start_glyph(icon);
                }
                let response = ui.add(button);
                let dragged = drag::primary(response.interact(Sense::DRAG));
                if !state.editing {
                    continue;
                }
                if response.clicked() {
                    let size = state.memory.size.unwrap_or(Vec2::ZERO);
                    let at = state.viewport.to_diagram((size / 2.0).to_pos2());
                    state.node_add = Some(add_request(&item.kind, at, state.grid));
                }
                if dragged.drag_started() {
                    state.memory.palette_drag = Some(item.kind.clone());
                }
                if state.memory.palette_drag.as_deref() == Some(item.kind.as_str())
                    && let Some(pointer) = ui.ctx().pointer_latest_pos()
                {
                    // The item follows the pointer while dragged.
                    let painter = ui.ctx().layer_painter(egui::LayerId::new(
                        egui::Order::Tooltip,
                        state.id.with("palette-ghost"),
                    ));
                    let font = state
                        .theme
                        .font(state.theme.tokens.font_size_md, Weight::Regular);
                    let galley =
                        painter.layout_no_wrap(item.label.clone(), font, state.theme.text());
                    let rect = Rect::from_min_size(pointer + vec2(12.0, 12.0), galley.size())
                        .expand2(vec2(10.0, 3.0));
                    painter.rect(
                        rect,
                        rusty_theme::radius(state.theme.tokens.radius),
                        state.theme.raised(),
                        Stroke::new(1.0, state.theme.border()),
                        StrokeKind::Inside,
                    );
                    painter.galley(rect.min + vec2(10.0, 3.0), galley, state.theme.text());
                }
            }
        });
    });
}

fn add_request(kind: &str, at: Pos2, grid: f32) -> DiagramNodeAddRequest {
    DiagramNodeAddRequest {
        kind: kind.to_owned(),
        x: snap_to_grid(at.x, grid),
        y: snap_to_grid(at.y, grid),
    }
}

/// Where the dots of the viewport `whole` stand along one axis, those that reach into `shown`.
fn dot_places(whole: Rangef, shown: Rangef) -> impl Iterator<Item = f32> {
    let first = whole.min + DOT_SPACING / 2.0;
    let index = |at: f32| ((at - first) / DOT_SPACING).ceil().max(0.0);
    let from = index(shown.min - 1.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "whole and not negative"
    )]
    let count = (index((shown.max + 1.0).min(whole.max)) - from).max(0.0) as u16;
    (0..count).map(move |step| first + (from + f32::from(step)) * DOT_SPACING)
}

/// One edge as drawn this pass, for hit testing.
struct DrawnEdge {
    id: String,
    points: Vec<Pos2>,
    label: Option<Rect>,
}

/// The nodes a node leads to and comes from, by its id.
type LinksOf<'a> = dyn Fn(&str) -> (Vec<DiagramLink>, Vec<DiagramLink>) + 'a;

/// One port as drawn this pass, for dropping a connection on it.
struct DrawnPort {
    node: String,
    port: String,
    rect: Rect,
}

/// What a key on a focused node asked for.
#[derive(Clone, Copy)]
enum NodeKey {
    Move(Vec2),
    Focus(DiagramDirection),
    Remove,
    Toggle(bool),
    Finish,
    Cancel,
    Zoom(bool),
}

pub(super) fn show(
    ui: &mut Ui,
    state: &mut Pass<'_>,
    nodes: &mut Vec<DiagramNode>,
    edges: &mut Vec<DiagramEdge>,
    held: Option<DiagramViewport>,
) {
    let width = ui.available_width().max(1.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, state.height), Sense::hover());
    let first_pass = state.memory.size.is_none();
    state.memory.size = Some(rect.size());
    if held.is_none() && first_pass {
        fit(state, nodes);
    }
    let viewport_id = state.id.with("viewport");
    // Only the primary button pans, draws a marquee, moves and connects (RC-FOCUS-3.1).
    let background = drag::primary(ui.interact(rect, viewport_id, Sense::CLICK | Sense::DRAG))
        .on_hover_cursor(CursorIcon::Grab);
    let painter = ui.painter_at(rect);
    paint_dots(ui, &painter, state.theme, rect);
    wheel(ui, state, rect);
    let modifiers = ui.input(|input| input.modifiers);
    let view = View {
        painter,
        rect,
        viewport: *state.viewport,
        scale: state.viewport.zoom / 100.0,
        preview: preview(state),
        shown: effective_selection(state.selection, state.mode, nodes, edges),
        toggles: modifiers.shift || modifiers.command || modifiers.ctrl,
        abandoned: drag_abandoned(ui.ctx()),
    };

    // Edges, under the nodes (RC-DIAGRAM-CANVAS-2).
    let drawn_edges = draw_edges(state, &view, nodes, edges);

    // A press on the background or an edge (RC-DIAGRAM-CANVAS-4.1, 4.2, 5.2).
    let mut found = Found::default();
    if state.memory.focus_inside && ui.input(|input| input.key_pressed(Key::Escape)) {
        cancel_connection(state.memory, &mut found.announce);
    }
    if background.clicked() {
        press_background(ui, state, &view, (&background, &drawn_edges), &mut found);
    }
    drag_background(state, &view, &background, nodes, modifiers.shift);

    // Nodes (RC-DIAGRAM-CANVAS-1.2, 4, 6).
    refocus_removed(ui, state, &view, nodes);
    let refocus = state.memory.refocus.take();
    // Gathered only for a screen reader, by the first node it describes.
    let links = OnceCell::new();
    let links_of = |id: &str| {
        links
            .get_or_init(|| DiagramLinks::of(nodes, edges))
            .of_node(id)
    };
    for node in nodes.iter() {
        draw_node(
            ui,
            state,
            &view,
            (node, nodes, &links_of),
            refocus.as_deref(),
            &mut found,
        );
    }
    state.memory.focus_node = found.focus_node.take();
    state.memory.focus_inside = found.focus_inside;
    if let Some(at) = found.port_release {
        release_connection(state, &view, nodes, at, &mut found);
    }
    paint_overlays(ui, state, &view, nodes);
    finish(ui, state, &view, (nodes, edges), found);
}

/// Where a pass draws: the viewport's rect and view, where nodes are drawn and what is selected.
struct View {
    painter: Painter,
    rect: Rect,
    viewport: DiagramViewport,
    scale: f32,
    /// Where nodes are drawn: a move under way shows where they would go.
    preview: HashMap<String, Pos2>,
    /// The selection as shown.
    shown: BTreeSet<String>,
    /// A press toggles its item in the selection (Shift, Ctrl or Command held).
    toggles: bool,
    /// Escape ends the drag under way without its effect (RC-FOCUS-3.2); read before a focused
    /// node takes the key.
    abandoned: bool,
}

impl View {
    /// Where a node is drawn, in diagram coordinates.
    fn rect_of(&self, node: &DiagramNode) -> Rect {
        let box_ = node.rect();
        self.preview
            .get(&node.id)
            .map_or(box_, |at| Rect::from_min_size(*at, box_.size()))
    }

    fn to_screen(&self, point: Pos2) -> Pos2 {
        self.rect.min + self.viewport.to_view(point).to_vec2()
    }

    fn screen_rect(&self, box_: Rect) -> Rect {
        Rect::from_min_max(self.to_screen(box_.min), self.to_screen(box_.max))
    }

    /// A point on screen, in diagram coordinates.
    fn to_diagram(&self, at: Pos2) -> Pos2 {
        self.viewport.to_diagram(at - self.rect.min.to_vec2())
    }
}

/// What the parts of a pass found, for the pass to finish.
#[derive(Default)]
struct Found {
    announce: Vec<String>,
    focus_inside: bool,
    focus_node: Option<(String, Pos2)>,
    keyed: Option<(String, NodeKey)>,
    /// The node being moved was let go.
    drag_end: bool,
    /// The node, and port, a connection ends on.
    finish: Option<(String, Option<String>)>,
    ports: Vec<DrawnPort>,
    /// Where a drag from a port was let go.
    port_release: Option<Pos2>,
}

/// Where the nodes being moved would go.
fn preview(state: &Pass<'_>) -> HashMap<String, Pos2> {
    state
        .memory
        .moving
        .as_ref()
        .map(|moving| {
            shift_origins(&moving.origins, &moving.node, moving.delta, state.grid)
                .into_iter()
                .collect()
        })
        .unwrap_or_default()
}

/// The viewport's fill and its dots: `radial-gradient(var(--ref-border) 1px, transparent 1px)`
/// every 20px. Only the dots in view: a host may make the viewport far taller than its window.
fn paint_dots(ui: &Ui, painter: &Painter, theme: &Theme, rect: Rect) {
    painter.rect_filled(
        rect,
        rusty_theme::radius(theme.tokens.radius),
        theme.canvas(),
    );
    let shown_rect = rect.intersect(ui.clip_rect());
    for y in dot_places(rect.y_range(), shown_rect.y_range()) {
        for x in dot_places(rect.x_range(), shown_rect.x_range()) {
            painter.circle_filled(pos2(x, y), 1.0, theme.border());
        }
    }
}

/// The wheel pans, and zooms around the pointer with Ctrl or Command (RC-DIAGRAM-CANVAS-3.1,
/// 3.2).
fn wheel(ui: &Ui, state: &mut Pass<'_>, rect: Rect) {
    if !pointer_over(ui, rect) {
        return;
    }
    let (zoom_delta, scroll, hover) = ui.input(|input| {
        (
            input.zoom_delta(),
            input.smooth_scroll_delta,
            input.pointer.hover_pos(),
        )
    });
    let hover = hover.map(|at| in_layer(ui.ctx(), ui.layer_id(), at));
    if (zoom_delta - 1.0).abs() > f32::EPSILON
        && let Some(at) = hover
    {
        let zoom = (state.viewport.zoom * zoom_delta).clamp(MIN_ZOOM, MAX_ZOOM);
        *state.viewport = state.viewport.zoomed(zoom, at - rect.min.to_vec2());
    } else if scroll != Vec2::ZERO {
        state.viewport.x += scroll.x;
        state.viewport.y += scroll.y;
        ui.input_mut(|input| input.smooth_scroll_delta = Vec2::ZERO);
    }
}

/// Draws every edge whose ends exist, and returns them as drawn for hit testing.
fn draw_edges(
    state: &Pass<'_>,
    view: &View,
    nodes: &[DiagramNode],
    edges: &[DiagramEdge],
) -> Vec<DrawnEdge> {
    let theme = state.theme;
    let by_id: HashMap<&str, &DiagramNode> =
        nodes.iter().map(|node| (node.id.as_str(), node)).collect();
    let offsets = spread_parallel_edges(edges);
    let end_of = |node: &DiagramNode, port: Option<&String>| {
        let place = port.and_then(|port| {
            node.ports
                .iter()
                .find(|candidate| &candidate.id == port)
                .map(DiagramPort::place)
        });
        DiagramEdgeEnd {
            rect: view.rect_of(node),
            port: place,
        }
    };
    let label_font = theme.font(theme.tokens.font_size_sm * view.scale, Weight::Regular);
    let clip = view.painter.clip_rect();
    let mut drawn_edges = Vec::new();
    for edge in edges {
        let (Some(source), Some(target)) = (
            by_id.get(edge.source.as_str()),
            by_id.get(edge.target.as_str()),
        ) else {
            continue;
        };
        let route = route_diagram_edge(
            &end_of(source, edge.source_port.as_ref()),
            &end_of(target, edge.target_port.as_ref()),
            state.routing,
            offsets.get(&edge.id).copied().unwrap_or(0.0),
        );
        let selected = view.shown.contains(&edge.id);
        let color = if selected {
            theme.accent()
        } else {
            theme.border_strong()
        };
        let on_screen = |points: &[Pos2]| -> Vec<Pos2> {
            points.iter().map(|point| view.to_screen(*point)).collect()
        };
        let mut points = on_screen(&route.points(CURVE_STEPS));
        let arrow = on_screen(&route.arrow);
        // A line or a label out of view is neither drawn nor pressed; the press reaches farther
        // than the line is wide.
        let bounds = Rect::from_points(&points).union(Rect::from_points(&arrow));
        if bounds.expand(EDGE_HIT * view.scale).intersects(clip) {
            let width = if selected { 2.5 } else { 1.5 } * view.scale;
            view.painter
                .add(Shape::line(points.clone(), Stroke::new(width, color)));
            view.painter
                .add(Shape::convex_polygon(arrow, color, Stroke::NONE));
        } else {
            points.clear();
        }
        let at = view.to_screen(route.label);
        let line = Rangef::point(at.y).expand(LABEL_LINE * view.scale);
        let label = edge
            .label
            .as_ref()
            .filter(|_| line.intersects(clip.y_range()))
            .map(|text| paint_edge_label(view, theme, (text, &label_font), (at, selected)));
        if !points.is_empty() || label.is_some() {
            drawn_edges.push(DrawnEdge {
                id: edge.id.clone(),
                points,
                label,
            });
        }
    }
    drawn_edges
}

/// An edge's label on the canvas fill, centred on `at`; returns where it is drawn.
fn paint_edge_label(
    view: &View,
    theme: &Theme,
    (text, font): (&str, &egui::FontId),
    (at, selected): (Pos2, bool),
) -> Rect {
    let ink = if selected {
        theme.accent_ink()
    } else {
        theme.muted()
    };
    let galley = view
        .painter
        .layout_no_wrap(text.to_owned(), font.clone(), ink);
    let size = vec2(
        galley.size().x + LABEL_PADDING * 2.0 * view.scale,
        LABEL_LINE * view.scale,
    );
    let rect = Rect::from_center_size(at, size);
    if !rect.intersects(view.painter.clip_rect()) {
        return rect;
    }
    view.painter.rect_filled(
        rect,
        rusty_theme::radius(theme.tokens.radius_sm * view.scale),
        theme.canvas(),
    );
    view.painter
        .galley(rect.center() - galley.size() / 2.0, galley, ink);
    rect
}

/// A press on the background selects the edge under it, else clears the selection and any
/// connection under way, and takes focus off the canvas.
fn press_background(
    ui: &Ui,
    state: &mut Pass<'_>,
    view: &View,
    (background, drawn_edges): (&egui::Response, &[DrawnEdge]),
    found: &mut Found,
) {
    state.memory.viewport_active = true;
    let at = background.interact_pointer_pos();
    let hit = at.and_then(|at| {
        drawn_edges.iter().rev().find(|edge| {
            edge.label.is_some_and(|label| label.contains(at))
                || edge.points.array_windows().any(|&[first, second]| {
                    distance_to_segment(at, first, second) <= EDGE_HIT * view.scale
                })
        })
    });
    if let Some(edge) = hit {
        select(
            state.selection,
            &view.shown,
            state.mode,
            &edge.id,
            view.toggles,
        );
    } else {
        cancel_connection(state.memory, &mut found.announce);
        state.selection.clear();
    }
    ui.ctx().memory_mut(|memory| {
        if let Some(focused) = memory.focused() {
            memory.surrender_focus(focused);
        }
    });
}

/// A drag on the background pans the view, or with Shift draws a marquee that selects the nodes
/// it touches.
fn drag_background(
    state: &mut Pass<'_>,
    view: &View,
    background: &egui::Response,
    nodes: &[DiagramNode],
    shift: bool,
) {
    let rect = view.rect;
    if background.drag_started() && shift && state.mode == SelectionMode::Multiple {
        let start = drag::origin(background).unwrap_or(rect.min) - rect.min.to_vec2();
        state.memory.marquee = Some((start, start));
    }
    if background.dragged() {
        if let Some((_, end)) = state.memory.marquee.as_mut() {
            if let Some(pointer) = background.interact_pointer_pos() {
                *end = pointer - rect.min.to_vec2();
            }
        } else {
            let delta = background.drag_delta();
            state.viewport.x += delta.x;
            state.viewport.y += delta.y;
        }
    }
    if background.drag_stopped()
        && let Some((start, end)) = state.memory.marquee.take()
        && !view.abandoned
    {
        let area = Rect::from_two_pos(
            view.viewport.to_diagram(start),
            view.viewport.to_diagram(end),
        );
        *state.selection = nodes
            .iter()
            .filter(|node| view.rect_of(node).intersects(area))
            .map(|node| node.id.clone())
            .collect();
    }
}

/// When the host removed the node holding focus, focus moves to the one drawn nearest.
fn refocus_removed(ui: &Ui, state: &mut Pass<'_>, view: &View, nodes: &[DiagramNode]) {
    let focused = ui.ctx().memory(egui::Memory::focused);
    if let Some((key, at)) = state.memory.focus_node.clone()
        && focused.is_none_or(|id| id == node_id(state.id, &key))
        && !nodes.iter().any(|node| node.id == key)
    {
        let nearest = nodes.iter().min_by(|a, b| {
            let da = (view.screen_rect(view.rect_of(a)).center() - at).length();
            let db = (view.screen_rect(view.rect_of(b)).center() - at).length();
            da.total_cmp(&db)
        });
        state.memory.refocus = nearest.map(|node| node.id.clone());
    }
}

/// One node: its box, its content, its focus and keys, its move and its ports.
fn draw_node(
    ui: &mut Ui,
    state: &mut Pass<'_>,
    view: &View,
    (node, nodes, links_of): (&DiagramNode, &[DiagramNode], &LinksOf<'_>),
    refocus: Option<&str>,
    found: &mut Found,
) {
    let box_ = view.rect_of(node);
    let screen = view.screen_rect(box_);
    let id = node_id(state.id, &node.id);
    let selected = view.shown.contains(&node.id);
    let corner = rusty_theme::radius(state.theme.tokens.radius * view.scale);
    // Out of view a node keeps its response and its content, for Tab and screen readers.
    // `box-shadow: 0 0 0 1px` lies outside the box, and so does the shadow of a node that moves.
    let reach = screen.expand(1.0) + rusty_theme::shadow(state.theme).margin();
    if view.painter.clip_rect().intersects(reach) {
        paint_node_box(state, view, node, (screen, corner), selected);
    }
    let response = node_content(ui, state, view, node, (id, screen), selected);
    describe_node(ui.ctx(), id, node, links_of, selected);
    if focus_visible(&response) {
        paint_focus_halo(&view.painter, screen, corner, state.theme);
    }
    if refocus == Some(node.id.as_str()) {
        response.request_focus();
    }
    if response.has_focus() {
        found.focus_inside = true;
        found.focus_node = Some((node.id.clone(), screen.center()));
        state.memory.viewport_active = false;
        if response.gained_focus() {
            reveal(state.viewport, screen, view.rect);
        }
        if found.keyed.is_none() {
            found.keyed = node_key(ui, state.editing).map(|key| (node.id.clone(), key));
        }
    }
    follow_node_pointer(state, view, (node, nodes), &response, found);

    // Ports: buttons in edit mode, marks otherwise (RC-DIAGRAM-CANVAS-1.3, 5.1, 5.2).
    for port in &node.ports {
        draw_port(ui, state, view, (node, port, box_, id), found);
    }
}

/// A node's box: raised, outlined in the accent when selected, dashed while a connection starts
/// from it, lifted while it moves.
fn paint_node_box(
    state: &Pass<'_>,
    view: &View,
    node: &DiagramNode,
    (screen, corner): (Rect, egui::CornerRadius),
    selected: bool,
) {
    let theme = state.theme;
    let painter = &view.painter;
    let source = state
        .memory
        .connecting
        .as_ref()
        .is_some_and(|connecting| connecting.node == node.id);
    if view.preview.contains_key(&node.id) {
        painter.add(rusty_theme::shadow(theme).as_shape(screen, corner));
    }
    let border = if selected {
        theme.accent()
    } else {
        theme.border_strong()
    };
    if !state.bare {
        painter.rect_filled(screen, corner, theme.raised());
    }
    if source {
        let mut shapes = Vec::new();
        crate::field::dashed_frame(&mut shapes, screen, Stroke::new(1.0, border));
        painter.extend(shapes);
    } else if !state.bare {
        painter.rect_stroke(screen, corner, Stroke::new(1.0, border), StrokeKind::Inside);
    }
    if selected && !state.bare {
        // `box-shadow: 0 0 0 1px var(--ref-accent)`.
        painter.rect_stroke(
            screen,
            corner,
            Stroke::new(1.0, border),
            StrokeKind::Outside,
        );
    }
}

/// A node's group, holding the host's content or its label; returns the group's response.
fn node_content(
    ui: &mut Ui,
    state: &mut Pass<'_>,
    view: &View,
    node: &DiagramNode,
    (id, screen): (Id, Rect),
    selected: bool,
) -> egui::Response {
    let theme = state.theme;
    let mut child = ui.new_child(
        UiBuilder::new()
            .scope_id(id)
            .max_rect(screen)
            .sense(Sense::FOCUSABLE | Sense::CLICK | Sense::DRAG)
            .accessibility_role(Role::Group)
            .accessibility_label(node.label.clone()),
    );
    child.set_clip_rect(screen.intersect(view.rect).intersect(ui.clip_rect()));
    child.expand_to_include_rect(screen);
    let inner = screen.shrink2(NODE_PADDING * view.scale);
    let node_state = DiagramNodeState {
        selected,
        editing: state.editing,
        scale: view.scale,
        rect: screen,
        viewport: view.rect.intersect(ui.clip_rect()),
    };
    if let Some(content) = state.content.as_deref_mut() {
        child.scope_builder(
            UiBuilder::new()
                .max_rect(inner)
                .layout(egui::Layout::top_down(egui::Align::Min)),
            |ui| content(ui, node, node_state),
        );
    } else if child.is_rect_visible(screen) {
        let node_font = theme.font(theme.tokens.font_size_md * view.scale, Weight::Regular);
        let mut job =
            egui::text::LayoutJob::simple_singleline(node.label.clone(), node_font, theme.text());
        job.wrap = egui::text::TextWrapping::truncate_at_width(inner.width().max(1.0));
        let galley = child.fonts_mut(|fonts| fonts.layout_job(job));
        let at = pos2(inner.left(), inner.center().y - galley.size().y / 2.0);
        child.painter().galley(at, galley, theme.text());
    }
    let response = drag::primary(child.response());
    // Gives the group node its bounds in the accessibility tree.
    access::widget_info(&response, &|| {
        WidgetInfo::labeled(Role::Group, true, &node.label)
    });
    response
}

/// A node's description names every link, so it is built only when a screen reader asks (egui
/// runs this closure only then).
fn describe_node(
    ctx: &egui::Context,
    id: Id,
    node: &DiagramNode,
    links_of: &LinksOf<'_>,
    selected: bool,
) {
    access::accesskit_node(ctx, id, &mut |builder| {
        builder.set_role_description(strings::DIAGRAM_NODE);
        let (outgoing, incoming) = links_of(&node.id);
        let mut description: Vec<String> = Vec::new();
        if let Some(text) = &node.description {
            description.push(text.clone());
        }
        if selected {
            description.push(strings::DIAGRAM_SELECTED.to_owned());
        }
        let list = |links: &[DiagramLink]| {
            links
                .iter()
                .map(|link| link.text.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        if !outgoing.is_empty() {
            description.push(strings::diagram_outgoing(&list(&outgoing)));
        }
        if !incoming.is_empty() {
            description.push(strings::diagram_incoming(&list(&incoming)));
        }
        if !description.is_empty() {
            builder.set_description(description.join(" "));
        }
    });
}

/// A press on a node selects it or ends a connection on it; a drag moves it with the selection.
fn follow_node_pointer(
    state: &mut Pass<'_>,
    view: &View,
    (node, nodes): (&DiagramNode, &[DiagramNode]),
    response: &egui::Response,
    found: &mut Found,
) {
    if response.clicked() {
        if state.editing && state.memory.connecting.is_some() {
            found.finish = Some((node.id.clone(), None));
        } else {
            select(
                state.selection,
                &view.shown,
                state.mode,
                &node.id,
                view.toggles,
            );
        }
    }
    if state.editing && response.drag_started() && state.memory.connecting.is_none() {
        start_move(state, &view.shown, node, nodes);
    }
    if response.dragged()
        && let Some(moving) = state.memory.moving.as_mut()
        && moving.node == node.id
    {
        moving.delta += response.drag_delta() / view.scale;
    }
    if response.drag_stopped()
        && state
            .memory
            .moving
            .as_ref()
            .is_some_and(|moving| moving.node == node.id)
    {
        if view.abandoned {
            state.memory.moving = None;
        } else {
            found.drag_end = true;
        }
    }
}

/// Starts moving a node, with the rest of the selection when it is selected.
fn start_move(
    state: &mut Pass<'_>,
    shown: &BTreeSet<String>,
    node: &DiagramNode,
    nodes: &[DiagramNode],
) {
    if !shown.contains(&node.id) {
        select(state.selection, shown, state.mode, &node.id, false);
    }
    state.memory.moving = Some(Moving {
        node: node.id.clone(),
        origins: move_origins(nodes, shown, &node.id),
        delta: Vec2::ZERO,
    });
}

/// Where the nodes that move with the node `key` are: the selection when it is selected.
fn move_origins(nodes: &[DiagramNode], shown: &BTreeSet<String>, key: &str) -> Vec<(String, Pos2)> {
    let together = shown.contains(key);
    nodes
        .iter()
        .filter(|node| node.id == key || (together && shown.contains(&node.id)))
        .map(|node| (node.id.clone(), node.rect().min))
        .collect()
}

/// One port: a mark, or in edit mode a button that starts, ends or cancels a connection.
fn draw_port(
    ui: &Ui,
    state: &mut Pass<'_>,
    view: &View,
    (node, port, box_, id): (&DiagramNode, &DiagramPort, Rect, Id),
    found: &mut Found,
) {
    let theme = state.theme;
    let at = view.to_screen(port_point(box_, port.place()));
    if !state.editing {
        paint_port(
            &view.painter,
            theme,
            at,
            PORT_MARK * view.scale,
            false,
            false,
        );
        return;
    }
    let is_source = state
        .memory
        .connecting
        .as_ref()
        .is_some_and(|c| c.node == node.id && c.port == port.id);
    let port_rect = Rect::from_center_size(at, Vec2::splat(PORT_BUTTON * view.scale));
    let response = ui
        .interact(
            port_rect,
            id.with(("port", &port.id)),
            Sense::FOCUSABLE | Sense::CLICK | Sense::DRAG,
        )
        .on_hover_cursor(CursorIcon::Crosshair);
    let response = drag::primary(response);
    let name = strings::diagram_port_label(&node.label, &port.label);
    access::widget_info(&response, &|| {
        WidgetInfo::labeled(Role::Button, true, &name)
    });
    paint_port(
        &view.painter,
        theme,
        at,
        PORT_BUTTON * view.scale,
        is_source,
        response.hovered(),
    );
    if focus_visible(&response) {
        paint_focus_halo(
            &view.painter,
            port_rect,
            rusty_theme::radius(PORT_BUTTON),
            theme,
        );
    }
    found.ports.push(DrawnPort {
        node: node.id.clone(),
        port: port.id.clone(),
        rect: port_rect,
    });
    found.focus_inside |= response.has_focus();
    if response.clicked() {
        press_port(state, (node, port), &name, found);
    }
    if response.drag_started() {
        state.memory.connecting = Some(Connecting {
            node: node.id.clone(),
            port: port.id.clone(),
            pointer: response
                .interact_pointer_pos()
                .map(|pointer| view.to_diagram(pointer)),
        });
    }
    if response.dragged()
        && let Some(connecting) = state.memory.connecting.as_mut()
        && let Some(pointer) = response.interact_pointer_pos()
    {
        connecting.pointer = Some(view.to_diagram(pointer));
    }
    if response.drag_stopped() {
        if view.abandoned {
            cancel_connection(state.memory, &mut found.announce);
        } else {
            found.port_release = response
                .interact_pointer_pos()
                .or_else(|| ui.ctx().pointer_latest_pos());
        }
    }
}

/// A press on a port starts a connection, ends one on it, or cancels the one it started.
fn press_port(
    state: &mut Pass<'_>,
    (node, port): (&DiagramNode, &DiagramPort),
    name: &str,
    found: &mut Found,
) {
    match state.memory.connecting.clone() {
        Some(connecting) if connecting.node == node.id && connecting.port == port.id => {
            cancel_connection(state.memory, &mut found.announce);
        }
        Some(_) => found.finish = Some((node.id.clone(), Some(port.id.clone()))),
        None => {
            state.memory.connecting = Some(Connecting {
                node: node.id.clone(),
                port: port.id.clone(),
                pointer: None,
            });
            found.announce.push(strings::diagram_connecting(name));
        }
    }
}

/// A connection dragged from a port ends on the port or node under the pointer.
fn release_connection(
    state: &mut Pass<'_>,
    view: &View,
    nodes: &[DiagramNode],
    at: Pos2,
    found: &mut Found,
) {
    let on_port = found.ports.iter().rev().find(|port| port.rect.contains(at));
    let on_node = nodes
        .iter()
        .rev()
        .find(|node| view.screen_rect(view.rect_of(node)).contains(at));
    let on_source =
        |port: &DrawnPort| {
            state.memory.connecting.as_ref().is_some_and(|connecting| {
                connecting.node == port.node && connecting.port == port.port
            })
        };
    let finish = match (on_port, on_node) {
        // Back on the port it started from, as pressing that port twice.
        (Some(port), _) if on_source(port) => None,
        (Some(port), _) => Some((port.node.clone(), Some(port.port.clone()))),
        (None, Some(node)) => Some((node.id.clone(), None)),
        (None, None) => None,
    };
    if finish.is_some() {
        found.finish = finish;
    } else {
        cancel_connection(state.memory, &mut found.announce);
    }
}

/// Gives up the connection under way, if any, and announces it.
pub(super) fn cancel_connection(memory: &mut Memory, announce: &mut Vec<String>) {
    if memory.connecting.take().is_some() {
        announce.push(strings::DIAGRAM_CONNECT_CANCELLED.to_owned());
    }
}

/// Ends the connection under way, if any, on a node or one of its ports.
fn connect(
    state: &mut Pass<'_>,
    nodes: &[DiagramNode],
    (target, target_port): (String, Option<String>),
    announce: &mut Vec<String>,
) {
    let Some(connecting) = state.memory.connecting.take() else {
        return;
    };
    let label = |key: &str| {
        nodes
            .iter()
            .find(|node| node.id == key)
            .map_or_else(|| key.to_owned(), |node| node.label.clone())
    };
    announce.push(strings::diagram_connected(
        &label(&connecting.node),
        &label(&target),
    ));
    state.connected = Some(DiagramConnection {
        source: connecting.node,
        source_port: Some(connecting.port),
        target,
        target_port,
    });
}

/// What lies over the nodes: a connection being dragged, the marquee, the empty message, the
/// minimap, a palette item about to drop, and the viewport's border.
fn paint_overlays(ui: &Ui, state: &mut Pass<'_>, view: &View, nodes: &[DiagramNode]) {
    let theme = state.theme;
    let rect = view.rect;
    let painter = &view.painter;
    // The preview of a connection being dragged.
    if let Some(connecting) = &state.memory.connecting
        && let Some(pointer) = connecting.pointer
        && let Some(node) = nodes.iter().find(|node| node.id == connecting.node)
        && let Some(port) = node.ports.iter().find(|port| port.id == connecting.port)
    {
        let from = view.to_screen(port_point(view.rect_of(node), port.place()));
        painter.extend(Shape::dashed_line(
            &[from, view.to_screen(pointer)],
            Stroke::new(1.5, theme.accent()),
            4.0,
            3.0,
        ));
    }
    // The marquee.
    if let Some((start, end)) = state.memory.marquee {
        let area = Rect::from_two_pos(rect.min + start.to_vec2(), rect.min + end.to_vec2());
        painter.rect(
            area,
            0.0,
            theme.selected(),
            Stroke::new(1.0, theme.accent()),
            StrokeKind::Inside,
        );
    }
    if nodes.is_empty() {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            strings::DIAGRAM_EMPTY,
            theme.font(theme.tokens.font_size_md, Weight::Regular),
            theme.muted(),
        );
    }
    if state.minimap && !nodes.is_empty() {
        minimap(ui, state, nodes, &view.shown, rect);
    }
    palette_drop(ui, state, view);
    painter.rect_stroke(
        rect,
        rusty_theme::radius(theme.tokens.radius),
        Stroke::new(1.0, theme.border()),
        StrokeKind::Inside,
    );
}

/// The palette drop: released over the viewport adds a node there.
fn palette_drop(ui: &Ui, state: &mut Pass<'_>, view: &View) {
    let Some(kind) = state.memory.palette_drag.clone() else {
        return;
    };
    let theme = state.theme;
    let latest = ui.ctx().pointer_latest_pos();
    let over = latest.is_some_and(|at| view.rect.contains(at));
    if over {
        view.painter.rect_stroke(
            view.rect.shrink(3.0),
            rusty_theme::radius(theme.tokens.radius),
            Stroke::new(2.0, theme.accent()),
            StrokeKind::Inside,
        );
    }
    if view.abandoned || ui.input(|input| input.pointer.primary_released()) {
        if over
            && !view.abandoned
            && let Some(at) = latest
        {
            state.node_add = Some(add_request(&kind, view.to_diagram(at), state.grid));
        }
        state.memory.palette_drag = None;
    }
}

/// Finishes what the pass asked for: connections, moves, keys.
fn finish(
    ui: &Ui,
    state: &mut Pass<'_>,
    view: &View,
    (nodes, edges): (&mut Vec<DiagramNode>, &mut Vec<DiagramEdge>),
    mut found: Found,
) {
    if let Some(target) = found.finish.take() {
        connect(state, nodes, target, &mut found.announce);
    }
    if found.drag_end
        && let Some(moving) = state.memory.moving.take()
        && moving.delta != Vec2::ZERO
    {
        let moved = shift_origins(&moving.origins, &moving.node, moving.delta, state.grid);
        // A drag that ends where it began is no move.
        if moved != moving.origins {
            apply_moves(state, nodes, &moved, &mut found.announce);
            reveal_moved(state, nodes, &moving.node);
        }
    }
    if let Some((key, action)) = found.keyed.take() {
        node_action(
            ui,
            state,
            nodes,
            edges,
            &view.shown,
            &key,
            action,
            &mut found.announce,
        );
    }
    if state.memory.viewport_active
        && ui.ctx().memory(egui::Memory::focused).is_none()
        && state.editing
        && ui.input_mut(|input| {
            input.consume_key(Modifiers::NONE, Key::Delete)
                || input.consume_key(Modifiers::NONE, Key::Backspace)
        })
    {
        remove(state, nodes, edges, &view.shown, None, &mut found.announce);
    }
    state.announcements.extend(found.announce);
}

/// Every origin moved by the shift that takes the `anchor` node to its snapped place `delta` away:
/// only the anchor snaps, so nodes moved together keep their distances (`shiftOrigins`).
fn shift_origins(
    origins: &[(String, Pos2)],
    anchor: &str,
    delta: Vec2,
    grid: f32,
) -> Vec<(String, Pos2)> {
    let shift = origins
        .iter()
        .find(|(key, _)| key == anchor)
        .map_or(delta, |(_, origin)| {
            let to = *origin + delta;
            pos2(snap_to_grid(to.x, grid), snap_to_grid(to.y, grid)) - *origin
        });
    origins
        .iter()
        .map(|(key, origin)| (key.clone(), *origin + shift))
        .collect()
}

/// Writes moved nodes back and reads the move.
fn apply_moves(
    state: &mut Pass<'_>,
    nodes: &mut [DiagramNode],
    moved: &[(String, Pos2)],
    announce: &mut Vec<String>,
) {
    let mut label = String::new();
    for node in nodes.iter_mut() {
        if let Some((_, at)) = moved.iter().find(|(key, _)| *key == node.id) {
            node.x = at.x;
            node.y = at.y;
            label.clone_from(&node.label);
        }
    }
    state.nodes_changed = true;
    announce.push(strings::diagram_moved(moved.len(), &label));
}

/// The key a focused node received, if one of its keys.
fn node_key(ui: &Ui, editing: bool) -> Option<NodeKey> {
    ui.input_mut(|input| {
        let shift = input.modifiers.shift;
        let alt = input.modifiers.alt;
        for (key, direction, step) in [
            (Key::ArrowUp, DiagramDirection::Up, vec2(0.0, -1.0)),
            (Key::ArrowDown, DiagramDirection::Down, vec2(0.0, 1.0)),
            (Key::ArrowLeft, DiagramDirection::Left, vec2(-1.0, 0.0)),
            (Key::ArrowRight, DiagramDirection::Right, vec2(1.0, 0.0)),
        ] {
            if input.consume_key(input.modifiers, key) {
                return Some(if editing && !alt {
                    NodeKey::Move(step * if shift { 5.0 } else { 1.0 })
                } else {
                    NodeKey::Focus(direction)
                });
            }
        }
        if editing
            && (input.consume_key(Modifiers::NONE, Key::Delete)
                || input.consume_key(Modifiers::NONE, Key::Backspace))
        {
            return Some(NodeKey::Remove);
        }
        let toggle = input.modifiers.shift || input.modifiers.command;
        if input.consume_key(input.modifiers, Key::Space) {
            return Some(NodeKey::Toggle(toggle));
        }
        if input.consume_key(Modifiers::NONE, Key::Enter) {
            return Some(NodeKey::Finish);
        }
        if input.consume_key(Modifiers::NONE, Key::Escape) {
            return Some(NodeKey::Cancel);
        }
        if input.consume_key(Modifiers::NONE, Key::Plus)
            || input.consume_key(Modifiers::NONE, Key::Equals)
            || input.consume_key(Modifiers::SHIFT, Key::Equals)
        {
            return Some(NodeKey::Zoom(true));
        }
        if input.consume_key(Modifiers::NONE, Key::Minus) {
            return Some(NodeKey::Zoom(false));
        }
        None
    })
}

#[expect(clippy::too_many_arguments, reason = "a key acts on the whole pass")]
fn node_action(
    ui: &Ui,
    state: &mut Pass<'_>,
    nodes: &mut Vec<DiagramNode>,
    edges: &mut Vec<DiagramEdge>,
    shown: &BTreeSet<String>,
    key: &str,
    action: NodeKey,
    announce: &mut Vec<String>,
) {
    let ctx = ui.ctx();
    match action {
        NodeKey::Move(step) => {
            let grid = if state.grid > 0.0 { state.grid } else { 1.0 };
            let origins = move_origins(nodes, shown, key);
            let moved = shift_origins(&origins, key, step * grid, state.grid);
            apply_moves(state, nodes, &moved, announce);
            reveal_moved(state, nodes, key);
            ctx.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
        }
        NodeKey::Focus(direction) => {
            if let Some(target) = find_connected_node(key, direction, nodes, edges) {
                ctx.memory_mut(|memory| {
                    memory.request_focus(node_id(state.id, target));
                    memory.move_focus(egui::FocusDirection::None);
                });
            } else {
                ctx.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
            }
        }
        NodeKey::Remove => remove(state, nodes, edges, shown, Some(key), announce),
        NodeKey::Toggle(toggle) => select(state.selection, shown, state.mode, key, toggle),
        NodeKey::Finish => connect(state, nodes, (key.to_owned(), None), announce),
        NodeKey::Cancel => cancel_connection(state.memory, announce),
        NodeKey::Zoom(up) => {
            let next =
                find_next_zoom_level(&DEFAULT_ZOOM_LEVELS, f64::from(state.viewport.zoom), up);
            if let Some(zoom) = next {
                zoom_about_centre(state, zoom);
            }
        }
    }
}

/// Zooms to `zoom` percent around the middle of the view.
pub(super) fn zoom_about_centre(state: &mut Pass<'_>, zoom: f64) {
    let centre = state.memory.size.unwrap_or(Vec2::ZERO) / 2.0;
    *state.viewport = state
        .viewport
        .zoomed((zoom as f32).clamp(MIN_ZOOM, MAX_ZOOM), centre.to_pos2());
}

/// Removes the focused node, or the selection holding it (edges included), with every edge that
/// touches a removed node; focus moves to the next node left (RC-DIAGRAM-CANVAS-4.5).
fn remove(
    state: &mut Pass<'_>,
    nodes: &mut Vec<DiagramNode>,
    edges: &mut Vec<DiagramEdge>,
    shown: &BTreeSet<String>,
    focused: Option<&str>,
    announce: &mut Vec<String>,
) {
    let doomed: BTreeSet<String> = match focused {
        Some(key) if !shown.contains(key) => BTreeSet::from([key.to_owned()]),
        _ => shown.clone(),
    };
    if doomed.is_empty() {
        return;
    }
    let first = nodes.iter().position(|node| doomed.contains(&node.id));
    let before_nodes = nodes.len();
    let before_edges = edges.len();
    nodes.retain(|node| !doomed.contains(&node.id));
    edges.retain(|edge| {
        !doomed.contains(&edge.id)
            && !doomed.contains(&edge.source)
            && !doomed.contains(&edge.target)
    });
    let count = before_nodes - nodes.len() + before_edges - edges.len();
    if count == 0 {
        return;
    }
    state.nodes_changed |= nodes.len() != before_nodes;
    state.edges_changed |= edges.len() != before_edges;
    state.selection.retain(|key| !doomed.contains(key));
    announce.push(strings::diagram_removed(count));
    if focused.is_some() {
        let next = first.and_then(|index| {
            nodes
                .get(index)
                .or_else(|| index.checked_sub(1).and_then(|i| nodes.get(i)))
        });
        state.memory.refocus = next.map(|node| node.id.clone());
        state.memory.focus_node = None;
        if next.is_none() {
            state.memory.viewport_active = true;
        }
    }
}

/// A port: a round mark on the node's edge, filled with the accent while a connection starts
/// there.
fn paint_port(
    painter: &egui::Painter,
    theme: &Theme,
    at: Pos2,
    size: f32,
    source: bool,
    hovered: bool,
) {
    let fill = if source {
        theme.accent()
    } else {
        theme.raised()
    };
    let ring = if source || hovered {
        theme.accent()
    } else {
        theme.border_strong()
    };
    painter.circle(at, size / 2.0 - 1.0, fill, Stroke::new(2.0, ring));
}

/// Keeps the node just moved in view, as one that gains focus is (RC-DIAGRAM-CANVAS-3.4).
fn reveal_moved(state: &mut Pass<'_>, nodes: &[DiagramNode], key: &str) {
    if let Some(node) = nodes.iter().find(|node| node.id == key)
        && let Some(size) = state.memory.size
    {
        let place = node.rect();
        let drawn = Rect::from_min_max(
            state.viewport.to_view(place.min),
            state.viewport.to_view(place.max),
        );
        reveal(state.viewport, drawn, Rect::from_min_size(Pos2::ZERO, size));
    }
}

/// Pans the least that brings `node` 16 points inside the viewport (RC-DIAGRAM-CANVAS-3.4).
fn reveal(viewport: &mut DiagramViewport, node: Rect, view: Rect) {
    let inner = view.shrink(REVEAL_MARGIN);
    let shift = |low: f32, high: f32, min: f32, max: f32| {
        if low < min {
            min - low
        } else if high > max {
            (max - high).max(min - low)
        } else {
            0.0
        }
    };
    viewport.x += shift(node.left(), node.right(), inner.left(), inner.right());
    viewport.y += shift(node.top(), node.bottom(), inner.top(), inner.bottom());
}

fn distance_to_segment(point: Pos2, a: Pos2, b: Pos2) -> f32 {
    let along = b - a;
    let length = along.length_sq();
    if length == 0.0 {
        return (point - a).length();
    }
    let t = ((point - a).dot(along) / length).clamp(0.0, 1.0);
    (point - (a + along * t)).length()
}

/// The overview of every node and the part in view; a press or drag centres the view there
/// (RC-DIAGRAM-CANVAS-3.5).
fn minimap(
    ui: &Ui,
    state: &mut Pass<'_>,
    nodes: &[DiagramNode],
    shown: &BTreeSet<String>,
    view: Rect,
) {
    let theme = state.theme;
    let area = Rect::from_min_size(view.max - MINIMAP - Vec2::splat(MINIMAP_INSET), MINIMAP);
    let viewport = *state.viewport;
    let visible = Rect::from_two_pos(
        viewport.to_diagram(Pos2::ZERO),
        viewport.to_diagram(view.size().to_pos2()),
    );
    let Some(bounds) = diagram_bounds(nodes.iter().map(DiagramNode::rect).chain([visible]), 0.0)
    else {
        return;
    };
    let fit = (MINIMAP.x / bounds.width().max(1.0)).min(MINIMAP.y / bounds.height().max(1.0));
    let offset = area.center() - bounds.center().to_vec2() * fit;
    let to_map = |point: Pos2| offset + point.to_vec2() * fit;
    let painter = ui.painter_at(area);
    let corner = rusty_theme::radius(theme.tokens.radius_sm);
    painter.rect(
        area,
        corner,
        theme.surface(),
        Stroke::new(1.0, theme.border()),
        StrokeKind::Inside,
    );
    for node in nodes {
        let box_ = node.rect();
        let color = if shown.contains(&node.id) {
            theme.accent()
        } else {
            theme.border_strong()
        };
        painter.rect_filled(
            Rect::from_min_max(to_map(box_.min), to_map(box_.max)),
            0.0,
            color,
        );
    }
    painter.rect_stroke(
        Rect::from_min_max(to_map(visible.min), to_map(visible.max)),
        0.0,
        Stroke::new(2.0, theme.accent()),
        StrokeKind::Middle,
    );
    let response = ui
        .interact(area, state.id.with("minimap"), Sense::CLICK | Sense::DRAG)
        .on_hover_cursor(CursorIcon::PointingHand);
    // The map fits itself to the view it moves, so a pointer held still asks for nothing more.
    let moved =
        ui.input(|input| input.pointer.primary_pressed() || input.pointer.delta() != Vec2::ZERO);
    if let Some(pointer) = drag::held(&response).filter(|_| moved) {
        let point = offset_inverse(pointer, offset, fit);
        let factor = viewport.zoom / 100.0;
        state.viewport.x = view.width() / 2.0 - point.x * factor;
        state.viewport.y = view.height() / 2.0 - point.y * factor;
    }
}

fn offset_inverse(point: Pos2, offset: Pos2, fit: f32) -> Pos2 {
    ((point - offset) / fit).to_pos2()
}
