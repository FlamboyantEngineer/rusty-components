//! The canvas view: the viewport with its edges, nodes, ports, marquee and minimap, and the
//! palette above it (RC-DIAGRAM-CANVAS-1 to 5).

use crate::common::access;
use std::collections::{BTreeSet, HashMap};

use egui::{
    Align2, CursorIcon, Id, Key, Modifiers, Pos2, Rangef, Rect, Role, Sense, Shape, Stroke,
    StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};
use rusty_theme::{Theme, Weight};

use super::model::{
    DiagramDirection, diagram_bounds, find_connected_node, node_links, snap_to_grid,
    spread_parallel_edges,
};
use super::route::{port_point, route_diagram_edge};
use super::{
    Connecting, DiagramConnection, DiagramEdge, DiagramEdgeEnd, DiagramEdgeRouting, DiagramNode,
    DiagramNodeAddRequest, DiagramNodeState, DiagramPaletteItem, DiagramPort, DiagramViewport,
    MAX_ZOOM, MIN_ZOOM, Memory, Moving, effective_selection, node_id, select,
};
use crate::{
    SelectionMode,
    common::{drag, focus_visible, paint_focus_halo},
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

#[expect(
    clippy::too_many_lines,
    reason = "one pass over the viewport: wheel, edges, nodes, ports, marquee and minimap"
)]
pub(super) fn show(
    ui: &mut Ui,
    state: &mut Pass<'_>,
    nodes: &mut Vec<DiagramNode>,
    edges: &mut Vec<DiagramEdge>,
    held: Option<DiagramViewport>,
) {
    let theme = state.theme;
    let ctx = ui.ctx().clone();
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
    let radius = rusty_theme::radius(theme.tokens.radius);
    painter.rect_filled(rect, radius, theme.canvas());
    // `radial-gradient(var(--ref-border) 1px, transparent 1px)` every 20px.
    // Only the dots in view: a host may make the viewport far taller than its window.
    let shown_rect = rect.intersect(ui.clip_rect());
    for y in dot_places(rect.y_range(), shown_rect.y_range()) {
        for x in dot_places(rect.x_range(), shown_rect.x_range()) {
            painter.circle_filled(pos2(x, y), 1.0, theme.border());
        }
    }

    // The wheel pans, and zooms around the pointer with Ctrl or Command (RC-DIAGRAM-CANVAS-3.1,
    // 3.2).
    if ui.rect_contains_pointer(rect) {
        let (zoom_delta, scroll, hover) = ui.input(|input| {
            (
                input.zoom_delta(),
                input.smooth_scroll_delta,
                input.pointer.hover_pos(),
            )
        });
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

    let shown = effective_selection(state.selection, state.mode, nodes, edges);
    let modifiers = ui.input(|input| input.modifiers);
    let toggles = modifiers.shift || modifiers.command || modifiers.ctrl;

    // Where nodes are drawn: a move under way shows where they would go.
    let preview: HashMap<String, Pos2> = state
        .memory
        .moving
        .as_ref()
        .map(|moving| {
            shift_origins(&moving.origins, &moving.node, moving.delta, state.grid)
                .into_iter()
                .collect()
        })
        .unwrap_or_default();
    let rect_of = |node: &DiagramNode| {
        let mut box_ = node.rect();
        if let Some(at) = preview.get(&node.id) {
            box_ = Rect::from_min_size(*at, box_.size());
        }
        box_
    };
    let viewport = *state.viewport;
    let scale = viewport.zoom / 100.0;
    let to_screen = |point: Pos2| rect.min + viewport.to_view(point).to_vec2();
    let screen_rect = |box_: Rect| Rect::from_min_max(to_screen(box_.min), to_screen(box_.max));

    // Edges, under the nodes (RC-DIAGRAM-CANVAS-2).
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
            rect: rect_of(node),
            port: place,
        }
    };
    let mut drawn_edges = Vec::new();
    let label_font = theme.font(theme.tokens.font_size_sm * scale, Weight::Regular);
    for edge in edges.iter() {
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
        let selected = shown.contains(&edge.id);
        let color = if selected {
            theme.accent()
        } else {
            theme.border_strong()
        };
        let points: Vec<Pos2> = route
            .points(CURVE_STEPS)
            .into_iter()
            .map(to_screen)
            .collect();
        let width = if selected { 2.5 } else { 1.5 } * scale;
        painter.add(Shape::line(points.clone(), Stroke::new(width, color)));
        painter.add(Shape::convex_polygon(
            route.arrow.iter().map(|point| to_screen(*point)).collect(),
            color,
            Stroke::NONE,
        ));
        let label = edge.label.as_ref().map(|text| {
            let ink = if selected {
                theme.accent_ink()
            } else {
                theme.muted()
            };
            let galley = painter.layout_no_wrap(text.clone(), label_font.clone(), ink);
            let size = vec2(
                galley.size().x + LABEL_PADDING * 2.0 * scale,
                LABEL_LINE * scale,
            );
            let at = Rect::from_center_size(to_screen(route.label), size);
            painter.rect_filled(
                at,
                rusty_theme::radius(theme.tokens.radius_sm * scale),
                theme.canvas(),
            );
            painter.galley(at.center() - galley.size() / 2.0, galley, ink);
            at
        });
        drawn_edges.push(DrawnEdge {
            id: edge.id.clone(),
            points,
            label,
        });
    }

    // A press on the background or an edge (RC-DIAGRAM-CANVAS-4.1, 4.2, 5.2).
    let mut announce = Vec::new();
    if state.memory.focus_inside
        && ui.input(|input| input.key_pressed(Key::Escape))
        && state.memory.connecting.take().is_some()
    {
        announce.push(strings::DIAGRAM_CONNECT_CANCELLED.to_owned());
    }
    let mut focus_inside = false;
    if background.clicked() {
        state.memory.viewport_active = true;
        let at = background.interact_pointer_pos();
        let hit = at.and_then(|at| {
            drawn_edges.iter().rev().find(|edge| {
                edge.label.is_some_and(|label| label.contains(at))
                    || edge
                        .points
                        .windows(2)
                        .any(|pair| distance_to_segment(at, pair[0], pair[1]) <= EDGE_HIT * scale)
            })
        });
        if let Some(edge) = hit {
            select(state.selection, &shown, state.mode, &edge.id, toggles);
        } else {
            if state.memory.connecting.take().is_some() {
                announce.push(strings::DIAGRAM_CONNECT_CANCELLED.to_owned());
            }
            state.selection.clear();
        }
        ctx.memory_mut(|memory| {
            if let Some(focused) = memory.focused() {
                memory.surrender_focus(focused);
            }
        });
    }
    if background.drag_started() {
        let origin = drag::origin(&background);
        if modifiers.shift && state.mode == SelectionMode::Multiple {
            let start = origin.unwrap_or(rect.min) - rect.min.to_vec2();
            state.memory.marquee = Some((start, start));
        }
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
    {
        let area = Rect::from_two_pos(viewport.to_diagram(start), viewport.to_diagram(end));
        let touched: BTreeSet<String> = nodes
            .iter()
            .filter(|node| rect_of(node).intersects(area))
            .map(|node| node.id.clone())
            .collect();
        *state.selection = touched;
    }

    // Nodes (RC-DIAGRAM-CANVAS-1.2, 4, 6).
    let focused = ctx.memory(egui::Memory::focused);
    if let Some((key, at)) = state.memory.focus_node.clone()
        && focused.is_none_or(|id| id == node_id(state.id, &key))
        && !nodes.iter().any(|node| node.id == key)
    {
        // The host removed the node holding focus: focus the one drawn nearest.
        let nearest = nodes.iter().min_by(|a, b| {
            let da = (screen_rect(rect_of(a)).center() - at).length();
            let db = (screen_rect(rect_of(b)).center() - at).length();
            da.total_cmp(&db)
        });
        state.memory.refocus = nearest.map(|node| node.id.clone());
    }
    let refocus = state.memory.refocus.take();
    let mut focus_node = None;
    let mut keyed: Option<(String, NodeKey)> = None;
    let mut drag_end: Option<String> = None;
    let mut finish: Option<(String, Option<String>)> = None;
    let mut ports_drawn: Vec<DrawnPort> = Vec::new();
    let mut port_release: Option<Pos2> = None;
    let node_font = theme.font(theme.tokens.font_size_md * scale, Weight::Regular);
    for node in nodes.iter() {
        let box_ = rect_of(node);
        let screen = screen_rect(box_);
        let id = node_id(state.id, &node.id);
        let selected = shown.contains(&node.id);
        let moving = preview.contains_key(&node.id);
        let source = state
            .memory
            .connecting
            .as_ref()
            .is_some_and(|connecting| connecting.node == node.id);
        let corner = rusty_theme::radius(theme.tokens.radius * scale);
        if moving {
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

        let mut child = ui.new_child(
            UiBuilder::new()
                .scope_id(id)
                .max_rect(screen)
                .sense(Sense::FOCUSABLE | Sense::CLICK | Sense::DRAG)
                .accessibility_role(Role::Group)
                .accessibility_label(node.label.clone()),
        );
        child.set_clip_rect(screen.intersect(rect).intersect(ui.clip_rect()));
        child.expand_to_include_rect(screen);
        let inner = screen.shrink2(NODE_PADDING * scale);
        let node_state = DiagramNodeState {
            selected,
            editing: state.editing,
            scale,
            rect: screen,
            viewport: rect.intersect(ui.clip_rect()),
        };
        if let Some(content) = state.content.as_deref_mut() {
            child.scope_builder(
                UiBuilder::new()
                    .max_rect(inner)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
                |ui| content(ui, node, node_state),
            );
        } else {
            let mut job = egui::text::LayoutJob::simple_singleline(
                node.label.clone(),
                node_font.clone(),
                theme.text(),
            );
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
        // The description names every link, so it is built only when a screen reader asks
        // (egui runs this closure only then).
        access::accesskit_node(&ctx, id, &mut |builder| {
            builder.set_role_description(strings::DIAGRAM_NODE);
            let (outgoing, incoming) = node_links(&node.id, nodes, edges);
            let mut description: Vec<String> = Vec::new();
            if let Some(text) = &node.description {
                description.push(text.clone());
            }
            if selected {
                description.push(strings::DIAGRAM_SELECTED.to_owned());
            }
            let list = |links: &[super::DiagramLink]| {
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
        if focus_visible(&response) {
            paint_focus_halo(&painter, screen, corner, theme);
        }
        if refocus.as_deref() == Some(node.id.as_str()) {
            response.request_focus();
        }
        if response.has_focus() {
            focus_inside = true;
            focus_node = Some((node.id.clone(), screen.center()));
            state.memory.viewport_active = false;
            if response.gained_focus() {
                reveal(state.viewport, screen, rect);
            }
            if keyed.is_none() {
                keyed = node_key(ui, state.editing).map(|key| (node.id.clone(), key));
            }
        }
        if response.clicked() {
            if state.editing && state.memory.connecting.is_some() {
                finish = Some((node.id.clone(), None));
            } else {
                select(state.selection, &shown, state.mode, &node.id, toggles);
            }
        }
        if state.editing && response.drag_started() && state.memory.connecting.is_none() {
            if !shown.contains(&node.id) {
                select(state.selection, &shown, state.mode, &node.id, false);
            }
            let group: Vec<String> = if shown.contains(&node.id) {
                shown.iter().cloned().collect()
            } else {
                vec![node.id.clone()]
            };
            let origins = nodes
                .iter()
                .filter(|other| group.contains(&other.id))
                .map(|other| (other.id.clone(), other.rect().min))
                .collect();
            state.memory.moving = Some(Moving {
                node: node.id.clone(),
                origins,
                delta: Vec2::ZERO,
            });
        }
        if response.dragged()
            && let Some(moving) = state.memory.moving.as_mut()
            && moving.node == node.id
        {
            moving.delta += response.drag_delta() / scale;
        }
        if response.drag_stopped()
            && state
                .memory
                .moving
                .as_ref()
                .is_some_and(|moving| moving.node == node.id)
        {
            drag_end = Some(node.id.clone());
        }

        // Ports: buttons in edit mode, marks otherwise (RC-DIAGRAM-CANVAS-1.3, 5.1, 5.2).
        for port in &node.ports {
            let at = to_screen(port_point(box_, port.place()));
            let is_source = state
                .memory
                .connecting
                .as_ref()
                .is_some_and(|c| c.node == node.id && c.port == port.id);
            if !state.editing {
                paint_port(&painter, theme, at, PORT_MARK * scale, false, false);
                continue;
            }
            let port_rect = Rect::from_center_size(at, Vec2::splat(PORT_BUTTON * scale));
            let port_id = id.with(("port", &port.id));
            let response = ui
                .interact(
                    port_rect,
                    port_id,
                    Sense::FOCUSABLE | Sense::CLICK | Sense::DRAG,
                )
                .on_hover_cursor(CursorIcon::Crosshair);
            let response = drag::primary(response);
            let name = strings::diagram_port_label(&node.label, &port.label);
            access::widget_info(&response, &|| {
                WidgetInfo::labeled(Role::Button, true, &name)
            });
            paint_port(
                &painter,
                theme,
                at,
                PORT_BUTTON * scale,
                is_source,
                response.hovered(),
            );
            if focus_visible(&response) {
                paint_focus_halo(&painter, port_rect, rusty_theme::radius(PORT_BUTTON), theme);
            }
            ports_drawn.push(DrawnPort {
                node: node.id.clone(),
                port: port.id.clone(),
                rect: port_rect,
            });
            focus_inside |= response.has_focus();
            if response.clicked() {
                match state.memory.connecting.clone() {
                    Some(connecting)
                        if connecting.node == node.id && connecting.port == port.id =>
                    {
                        state.memory.connecting = None;
                        announce.push(strings::DIAGRAM_CONNECT_CANCELLED.to_owned());
                    }
                    Some(_) => finish = Some((node.id.clone(), Some(port.id.clone()))),
                    None => {
                        state.memory.connecting = Some(Connecting {
                            node: node.id.clone(),
                            port: port.id.clone(),
                            pointer: None,
                        });
                        announce.push(strings::diagram_connecting(&name));
                    }
                }
            }
            if response.drag_started() {
                state.memory.connecting = Some(Connecting {
                    node: node.id.clone(),
                    port: port.id.clone(),
                    pointer: response
                        .interact_pointer_pos()
                        .map(|p| viewport.to_diagram(p - rect.min.to_vec2())),
                });
            }
            if response.dragged()
                && let Some(connecting) = state.memory.connecting.as_mut()
                && let Some(pointer) = response.interact_pointer_pos()
            {
                connecting.pointer = Some(viewport.to_diagram(pointer - rect.min.to_vec2()));
            }
            if response.drag_stopped() {
                port_release = response
                    .interact_pointer_pos()
                    .or_else(|| ctx.pointer_latest_pos());
            }
        }
    }
    state.memory.focus_node = focus_node;
    state.memory.focus_inside = focus_inside;

    // A connection dragged from a port ends on the port or node under the pointer.
    if let Some(at) = port_release {
        let on_port = ports_drawn.iter().rev().find(|port| port.rect.contains(at));
        let on_node = nodes
            .iter()
            .rev()
            .find(|node| screen_rect(rect_of(node)).contains(at));
        let on_source = |port: &DrawnPort| {
            state.memory.connecting.as_ref().is_some_and(|connecting| {
                connecting.node == port.node && connecting.port == port.port
            })
        };
        match (on_port, on_node) {
            // Back on the port it started from, as pressing that port twice.
            (Some(port), _) if on_source(port) => {
                state.memory.connecting = None;
                announce.push(strings::DIAGRAM_CONNECT_CANCELLED.to_owned());
            }
            (Some(port), _) => finish = Some((port.node.clone(), Some(port.port.clone()))),
            (None, Some(node)) => finish = Some((node.id.clone(), None)),
            (None, None) => {
                state.memory.connecting = None;
                announce.push(strings::DIAGRAM_CONNECT_CANCELLED.to_owned());
            }
        }
    }

    // The preview of a connection being dragged.
    if let Some(connecting) = &state.memory.connecting
        && let Some(pointer) = connecting.pointer
        && let Some(node) = by_id.get(connecting.node.as_str())
        && let Some(port) = node.ports.iter().find(|port| port.id == connecting.port)
    {
        let from = to_screen(port_point(rect_of(node), port.place()));
        painter.extend(Shape::dashed_line(
            &[from, to_screen(pointer)],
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
        minimap(ui, state, nodes, &shown, rect);
    }

    // The palette drop: released over the viewport adds a node there.
    if let Some(kind) = state.memory.palette_drag.clone() {
        let latest = ctx.pointer_latest_pos();
        let over = latest.is_some_and(|at| rect.contains(at));
        if over {
            painter.rect_stroke(
                rect.shrink(3.0),
                radius,
                Stroke::new(2.0, theme.accent()),
                StrokeKind::Inside,
            );
        }
        if ui.input(|input| input.pointer.primary_released()) {
            if over && let Some(at) = latest {
                let point = viewport.to_diagram(at - rect.min.to_vec2());
                state.node_add = Some(add_request(&kind, point, state.grid));
            }
            state.memory.palette_drag = None;
        }
    }
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, theme.border()),
        StrokeKind::Inside,
    );

    // Finish what the pass asked for: connections, moves, keys.
    if let Some((target, target_port)) = finish
        && let Some(connecting) = state.memory.connecting.take()
    {
        let label = |key: &str| {
            by_id
                .get(key)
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
    drop(by_id);
    if let Some(_node) = drag_end
        && let Some(moving) = state.memory.moving.take()
        && moving.delta != Vec2::ZERO
    {
        let moved = shift_origins(&moving.origins, &moving.node, moving.delta, state.grid);
        // A drag that ends where it began is no move.
        if moved != moving.origins {
            apply_moves(state, nodes, &moved, &mut announce);
            reveal_moved(state, nodes, &moving.node);
        }
    }
    if let Some((key, action)) = keyed {
        node_action(ui, state, nodes, edges, &shown, &key, action, &mut announce);
    }
    if state.memory.viewport_active
        && ctx.memory(egui::Memory::focused).is_none()
        && state.editing
        && ui.input_mut(|input| {
            input.consume_key(Modifiers::NONE, Key::Delete)
                || input.consume_key(Modifiers::NONE, Key::Backspace)
        })
    {
        remove(state, nodes, edges, &shown, None, &mut announce);
    }
    state.announcements.extend(announce);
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
fn node_key(ui: &mut Ui, editing: bool) -> Option<NodeKey> {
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
            let group: Vec<&String> = if shown.contains(key) {
                shown.iter().collect()
            } else {
                Vec::new()
            };
            let origins: Vec<(String, Pos2)> = nodes
                .iter()
                .filter(|node| node.id == key || group.contains(&&node.id))
                .map(|node| (node.id.clone(), node.rect().min))
                .collect();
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
        NodeKey::Finish => {
            if let Some(connecting) = state.memory.connecting.take() {
                let label = |id: &str| {
                    nodes
                        .iter()
                        .find(|node| node.id == id)
                        .map_or_else(|| id.to_owned(), |node| node.label.clone())
                };
                announce.push(strings::diagram_connected(
                    &label(&connecting.node),
                    &label(key),
                ));
                state.connected = Some(DiagramConnection {
                    source: connecting.node,
                    source_port: Some(connecting.port),
                    target: key.to_owned(),
                    target_port: None,
                });
            }
        }
        NodeKey::Cancel => {
            if state.memory.connecting.take().is_some() {
                announce.push(strings::DIAGRAM_CONNECT_CANCELLED.to_owned());
            }
        }
        NodeKey::Zoom(up) => {
            let next =
                find_next_zoom_level(&DEFAULT_ZOOM_LEVELS, f64::from(state.viewport.zoom), up);
            if let Some(zoom) = next {
                let centre = state.memory.size.unwrap_or(Vec2::ZERO) / 2.0;
                *state.viewport = state
                    .viewport
                    .zoomed((zoom as f32).clamp(MIN_ZOOM, MAX_ZOOM), centre.to_pos2());
            }
        }
    }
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
    ui: &mut Ui,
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
