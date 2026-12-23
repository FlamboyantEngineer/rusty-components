//! Diagram canvas: nodes joined by edges on a pannable, zoomable surface, with selection,
//! moving, connecting, adding and removing in edit mode, a minimap and an outline view
//! (`specs/DIAGRAM-CANVAS.md`).

mod canvas;
mod model;
mod outline;
mod route;

use std::collections::{BTreeSet, HashMap};

use egui::{Id, Pos2, Rect, Response, Sense, Ui, Vec2, vec2};
use rusty_theme::Theme;

pub use model::{
    DiagramDirection, DiagramEdge, DiagramLink, DiagramNode, DiagramPort, DiagramViewport,
    find_connected_node, node_links, snap_to_grid, spread_parallel_edges,
};
pub use route::{
    DiagramEdgeEnd, DiagramEdgeRouting, DiagramPortSide, DiagramRoute, PortPlace, RouteSegment,
    port_point, route_diagram_edge,
};

use crate::{
    Glyph, SelectionMode, ZoomControl,
    overlay::announcer::{Announcer, Politeness},
    strings,
};

/// The smallest zoom, in percent.
pub const MIN_ZOOM: f32 = 25.0;
/// The largest zoom, in percent.
pub const MAX_ZOOM: f32 = 400.0;
/// `.ui-diagram-canvas { gap: 8px }`.
const STACK_GAP: f32 = 8.0;
/// `.ui-diagram-canvas__viewport { height: 360px }`.
const VIEWPORT_HEIGHT: f32 = 360.0;
/// Space kept around the nodes when the view fits them.
const FIT_PADDING: f32 = 24.0;

/// Which view the canvas shows (`DiagramView`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DiagramView {
    /// The drawn diagram.
    #[default]
    Canvas,
    /// The diagram as a list of nodes and their links.
    Outline,
}

/// A connection the reader made, for the owner to add as an edge (`DiagramConnection`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagramConnection {
    /// The node it leaves.
    pub source: String,
    /// The port it leaves from.
    pub source_port: Option<String>,
    /// The node it reaches.
    pub target: String,
    /// The port it reaches; `None` on a node.
    pub target_port: Option<String>,
}

/// A request for a new node from the palette: its type and where, in diagram points
/// (`DiagramNodeAddRequest`).
#[derive(Clone, Debug, PartialEq)]
pub struct DiagramNodeAddRequest {
    /// The palette item's type.
    pub kind: String,
    /// The left edge.
    pub x: f32,
    /// The top edge.
    pub y: f32,
}

/// An item of the palette: a node type to add (`DiagramPaletteItem`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagramPaletteItem {
    /// The type it adds.
    pub kind: String,
    /// What it reads.
    pub label: String,
    /// Its glyph.
    pub icon: Option<Glyph>,
}

impl DiagramPaletteItem {
    /// An item adding nodes of `kind`.
    pub fn new(kind: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            label: label.into(),
            icon: None,
        }
    }

    /// Its glyph.
    #[must_use]
    pub fn icon(mut self, icon: Glyph) -> Self {
        self.icon = Some(icon);
        self
    }
}

/// What a node's content is told about it (`DiagramNodeRenderState`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiagramNodeState {
    /// The node is selected.
    pub selected: bool,
    /// The canvas is in edit mode.
    pub editing: bool,
    /// The scale the view draws at (zoom / 100): multiply sizes by it.
    pub scale: f32,
    /// The node's box on screen.
    pub rect: Rect,
    /// The visible part of the viewport: content may draw outside its node within it, such as
    /// a marker beside the box.
    pub viewport: Rect,
}

/// What a diagram canvas reports.
#[derive(Debug)]
pub struct DiagramCanvasResponse {
    /// The canvas as a whole.
    pub response: Response,
    /// The nodes changed: a move or a removal was written back (`onNodesChange`).
    pub nodes_changed: bool,
    /// The edges changed: a removal was written back (`onEdgesChange`).
    pub edges_changed: bool,
    /// A connection made this pass, for the owner to add (`onConnect`).
    pub connected: Option<DiagramConnection>,
    /// A palette request this pass, for the owner to add (`onNodeAdd`).
    pub node_add: Option<DiagramNodeAddRequest>,
    /// The selection changed (`onSelectionChange`).
    pub selection_changed: bool,
    /// The pan or zoom changed (`onViewportChange`).
    pub viewport_changed: bool,
    /// The view changed (`onViewChange`).
    pub view_changed: bool,
}

/// A connection under way.
#[derive(Clone, Debug, PartialEq)]
struct Connecting {
    node: String,
    port: String,
    /// The pointer in diagram points while a drag draws the preview.
    pointer: Option<Pos2>,
}

/// A pointer move of nodes under way.
#[derive(Clone, Debug, PartialEq)]
struct Moving {
    /// The node pressed.
    node: String,
    /// Every node moved, with where it started.
    origins: Vec<(String, Pos2)>,
    /// How far the pointer moved, in diagram points.
    delta: Vec2,
}

/// What the canvas keeps between passes.
#[derive(Clone, Debug, Default)]
struct Memory {
    viewport: Option<DiagramViewport>,
    view: Option<DiagramView>,
    selection: Option<BTreeSet<String>>,
    /// The viewport size last pass, for centring zoom steps and palette adds.
    size: Option<Vec2>,
    moving: Option<Moving>,
    connecting: Option<Connecting>,
    /// A shift drag on the background: its start and end in viewport points.
    marquee: Option<(Pos2, Pos2)>,
    /// A palette item dragged toward the viewport.
    palette_drag: Option<String>,
    /// The reader pressed the background or an edge: Delete acts on the selection.
    viewport_active: bool,
    /// The node holding focus last pass, and where it was drawn.
    focus_node: Option<(String, Pos2)>,
    /// A node to focus this pass.
    refocus: Option<String>,
    /// A node or port held focus last pass: Escape, which egui takes focus away with before the
    /// pass, still gives up a connection.
    focus_inside: bool,
    /// An outline link to focus this pass, by its edge.
    focus_link: Option<String>,
}

type NodeFn<'a> = Box<dyn FnMut(&mut Ui, &DiagramNode, DiagramNodeState) + 'a>;

/// Nodes joined by edges on a pannable, zoomable surface (`DiagramCanvas`,
/// RC-DIAGRAM-CANVAS-1).
///
/// The owner keeps the nodes and edges and passes them by `&mut`: a move or removal writes them
/// back; connections and palette adds are reported for the owner to apply.
#[must_use = "show it with `.show(ui)`"]
pub struct DiagramCanvas<'a> {
    label: String,
    nodes: &'a mut Vec<DiagramNode>,
    edges: &'a mut Vec<DiagramEdge>,
    routing: DiagramEdgeRouting,
    editing: bool,
    grid: f32,
    viewport: Option<&'a mut DiagramViewport>,
    default_viewport: Option<DiagramViewport>,
    view: Option<&'a mut DiagramView>,
    selection: Option<&'a mut BTreeSet<String>>,
    mode: SelectionMode,
    palette: Vec<DiagramPaletteItem>,
    minimap: bool,
    bare: bool,
    default_view: DiagramView,
    zoom_reset: bool,
    height: f32,
    announcer: Option<Announcer>,
    content: Option<NodeFn<'a>>,
}

impl<'a> DiagramCanvas<'a> {
    /// A canvas named `label` of the owner's `nodes` and `edges`.
    pub fn new(
        label: impl Into<String>,
        nodes: &'a mut Vec<DiagramNode>,
        edges: &'a mut Vec<DiagramEdge>,
    ) -> Self {
        Self {
            label: label.into(),
            nodes,
            edges,
            routing: DiagramEdgeRouting::Bezier,
            editing: false,
            grid: 10.0,
            viewport: None,
            default_viewport: None,
            view: None,
            selection: None,
            mode: SelectionMode::Multiple,
            palette: Vec::new(),
            minimap: true,
            bare: false,
            default_view: DiagramView::Canvas,
            zoom_reset: false,
            height: VIEWPORT_HEIGHT,
            announcer: None,
            content: None,
        }
    }

    /// How edges run between nodes (`routing`, curved by default).
    pub fn routing(mut self, routing: DiagramEdgeRouting) -> Self {
        self.routing = routing;
        self
    }

    /// Lets the reader move, connect, add and remove nodes (`isEditing`).
    pub fn editing(mut self, editing: bool) -> Self {
        self.editing = editing;
        self
    }

    /// Moved nodes snap to multiples of it; 0 turns snapping off (`gridSize`, 10 by default).
    pub fn grid_size(mut self, grid: f32) -> Self {
        if grid.is_finite() {
            self.grid = grid.max(0.0);
        }
        self
    }

    /// The pan and zoom, held by the owner (`viewport`).
    pub fn viewport(mut self, viewport: &'a mut DiagramViewport) -> Self {
        self.viewport = Some(viewport);
        self
    }

    /// The pan and zoom at first, while the canvas holds them (`defaultViewport`); without
    /// either, the view fits every node at first.
    pub fn default_viewport(mut self, viewport: DiagramViewport) -> Self {
        self.default_viewport = Some(viewport);
        self
    }

    /// The view shown, held by the owner (`view`).
    pub fn view(mut self, view: &'a mut DiagramView) -> Self {
        self.view = Some(view);
        self
    }

    /// The selected nodes and edges, held by the owner (`selectedKeys`).
    pub fn selection(mut self, selection: &'a mut BTreeSet<String>) -> Self {
        self.selection = Some(selection);
        self
    }

    /// How many items may be selected (`selectionMode`, multiple by default).
    pub fn selection_mode(mut self, mode: SelectionMode) -> Self {
        self.mode = mode;
        self
    }

    /// The palette of node types to add (`palette`).
    pub fn palette(mut self, items: Vec<DiagramPaletteItem>) -> Self {
        self.palette = items;
        self
    }

    /// Shows the overview of the whole diagram (`showMinimap`, on by default).
    pub fn minimap(mut self, shown: bool) -> Self {
        self.minimap = shown;
        self
    }

    /// The view shown at first while the canvas holds the view itself (`defaultView`).
    pub fn default_view(mut self, view: DiagramView) -> Self {
        self.default_view = view;
        self
    }

    /// Leaves node boxes undrawn: `node_content` draws each node's whole box (the focus halo,
    /// the moving shadow and a connection's dashed frame stay the canvas's).
    pub fn bare_nodes(mut self, bare: bool) -> Self {
        self.bare = bare;
        self
    }

    /// Adds a reset to 100% to the zoom control (`showZoomReset`).
    pub fn zoom_reset(mut self, shown: bool) -> Self {
        self.zoom_reset = shown;
        self
    }

    /// The viewport's height (360 by default, the reference sheet's); one that is not finite, as
    /// a container without a bounded height offers, keeps the default.
    pub fn height(mut self, height: f32) -> Self {
        if height.is_finite() {
            self.height = height.max(80.0);
        }
        self
    }

    /// The announcer that reads moves, removals and connections; unset, the canvas keeps one.
    pub fn announcer(mut self, announcer: Announcer) -> Self {
        self.announcer = Some(announcer);
        self
    }

    /// Draws a node's content inside its box (`renderNode`); its label by default.
    pub fn node_content(
        mut self,
        content: impl FnMut(&mut Ui, &DiagramNode, DiagramNodeState) + 'a,
    ) -> Self {
        self.content = Some(Box::new(content));
        self
    }

    /// Shows the canvas.
    pub fn show(self, ui: &mut Ui) -> DiagramCanvasResponse {
        crate::common::upright(ui, |ui| self.show_upright(ui))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(mut self, ui: &mut Ui) -> DiagramCanvasResponse {
        let id = ui.make_persistent_id(("diagram-canvas", &self.label));
        let mut memory: Memory = ui.data(|data| data.get_temp(id)).unwrap_or_default();
        let theme = Theme::of(ui);
        let own_announcer = self.announcer.is_none();
        let announcer = self
            .announcer
            .unwrap_or_else(|| Announcer::new(id.with("status")));

        let mut view = self
            .view
            .as_deref()
            .copied()
            .or(memory.view)
            .unwrap_or(self.default_view);
        let view_before = view;
        let mut selection = self
            .selection
            .as_deref()
            .cloned()
            .or_else(|| memory.selection.clone())
            .unwrap_or_default();
        let selection_before = selection.clone();
        let held_viewport = self
            .viewport
            .as_deref()
            .copied()
            .or(memory.viewport)
            .or(self.default_viewport);
        let viewport_before = held_viewport.unwrap_or_default();
        let mut viewport = viewport_before.cleaned();

        // Leaving edit mode or the canvas gives up moves and connections (RC-DIAGRAM-CANVAS-5.2).
        let mut announcements: Vec<String> = Vec::new();
        if (!self.editing || view != DiagramView::Canvas)
            && (memory.connecting.take().is_some() || memory.moving.take().is_some())
        {
            announcements.push(strings::DIAGRAM_CONNECT_CANCELLED.to_owned());
        }
        // A drag let go while no canvas drew is over; a connection a press began goes on
        // (RC-FOCUS-3.3).
        if crate::common::drag::over(ui.ctx()) {
            memory.moving = None;
            memory.palette_drag = None;
            memory
                .connecting
                .take_if(|connecting| connecting.pointer.is_some());
        }
        if let Some(connecting) = &memory.connecting {
            let drawn = self.nodes.iter().any(|node| {
                node.id == connecting.node
                    && node.ports.iter().any(|port| port.id == connecting.port)
            });
            if !drawn {
                memory.connecting = None;
                announcements.push(strings::DIAGRAM_CONNECT_CANCELLED.to_owned());
            }
        }
        if memory
            .moving
            .as_ref()
            .is_some_and(|moving| !self.nodes.iter().any(|node| node.id == moving.node))
        {
            memory.moving = None;
        }

        let top = ui.cursor().min;
        let mut state = canvas::Pass {
            id,
            theme: &theme,
            editing: self.editing,
            grid: self.grid,
            routing: self.routing,
            mode: self.mode,
            minimap: self.minimap,
            bare: self.bare,
            height: self.height,
            label: &self.label,
            selection: &mut selection,
            viewport: &mut viewport,
            memory: &mut memory,
            announcements: &mut announcements,
            nodes_changed: false,
            edges_changed: false,
            connected: None,
            node_add: None,
            content: self
                .content
                .as_deref_mut()
                .map(|f| -> &mut canvas::ContentFn<'_> { f }),
        };

        let group = ui
            .scope_builder(
                egui::UiBuilder::new()
                    .id_salt(("diagram-canvas-group", &self.label))
                    .layout(egui::Layout::top_down(egui::Align::Min))
                    .accessibility_role(egui::accesskit::Role::Group)
                    .accessibility_label(self.label.clone()),
                |ui| {
                    ui.spacing_mut().item_spacing.y = STACK_GAP;
                    toolbar(ui, &mut state, &mut view, self.nodes, self.zoom_reset);
                    if !self.palette.is_empty() {
                        canvas::palette(ui, &mut state, &self.palette);
                    }
                    match view {
                        DiagramView::Canvas => {
                            canvas::show(ui, &mut state, self.nodes, self.edges, held_viewport);
                        }
                        DiagramView::Outline => {
                            outline::show(ui, &mut state, self.nodes, self.edges);
                        }
                    }
                },
            )
            .response;

        let nodes_changed = state.nodes_changed;
        let edges_changed = state.edges_changed;
        let connected = state.connected.take();
        let node_add = state.node_add.take();
        for text in announcements {
            announcer.announce(ui.ctx(), text, Politeness::Polite);
        }
        if own_announcer {
            announcer.show(ui);
        }
        let response = group.union(ui.interact(
            Rect::from_min_size(top, vec2(1.0, 1.0)),
            id.with("anchor"),
            Sense::hover(),
        ));

        if let Some(held) = self.viewport {
            *held = viewport;
        } else {
            memory.viewport = Some(viewport);
        }
        if let Some(held) = self.view {
            *held = view;
        } else {
            memory.view = Some(view);
        }
        let selection_changed = selection != selection_before;
        if let Some(held) = self.selection {
            *held = selection;
        } else {
            memory.selection = Some(selection);
        }
        ui.data_mut(|data| data.insert_temp(id, memory));
        DiagramCanvasResponse {
            response,
            nodes_changed,
            edges_changed,
            connected,
            node_add,
            selection_changed,
            viewport_changed: viewport != viewport_before,
            view_changed: view != view_before,
        }
    }
}

/// The toolbar: the zoom control and fit button in the canvas view, then the view switch.
fn toolbar(
    ui: &mut Ui,
    state: &mut canvas::Pass<'_>,
    view: &mut DiagramView,
    nodes: &[DiagramNode],
    zoom_reset: bool,
) {
    ui.horizontal_wrapped(|ui| {
        if *view == DiagramView::Canvas {
            let mut zoom = f64::from(state.viewport.zoom);
            let mut control = ZoomControl::new(&mut zoom).label(format!("{} zoom", state.label));
            if zoom_reset {
                control = control.reset(100.0);
            }
            let zoomed = control.show(ui).requested;
            if let Some(zoom) = zoomed {
                let centre = state.memory.size.unwrap_or(Vec2::ZERO) / 2.0;
                *state.viewport = state
                    .viewport
                    .zoomed((zoom as f32).clamp(MIN_ZOOM, MAX_ZOOM), centre.to_pos2());
            }
            let fit = ui.add(
                crate::Button::icon(Glyph::ArrowsPointingIn, strings::DIAGRAM_FIT)
                    .variant(crate::Variant::Ghost)
                    .enabled(!nodes.is_empty()),
            );
            if fit.clicked() {
                canvas::fit(state, nodes);
            }
        }
        // The switch ends the row by last pass's width, and wraps below the zoom control where
        // the row is too narrow for both (`margin-inline-start: auto` on a wrapping row).
        let width_id = state.id.with("view-switch-width");
        let width: f32 = ui.data(|data| data.get_temp(width_id)).unwrap_or(0.0);
        // A wrapping row's available width is the whole row's: measure from the cursor.
        let spare = ui.max_rect().right() - ui.cursor().min.x - width - ui.spacing().item_spacing.x;
        if width > 0.0 && spare > 0.0 {
            ui.add_space(spare);
        }
        let drawn = ui
            .add(
                crate::SegmentedChoice::new(
                    view,
                    [
                        (DiagramView::Canvas, strings::DIAGRAM_CANVAS_VIEW),
                        (DiagramView::Outline, strings::DIAGRAM_OUTLINE_VIEW),
                    ],
                )
                .label(strings::DIAGRAM_VIEW)
                .size(crate::Size::Sm),
            )
            .rect
            .width();
        if (drawn - width).abs() > 0.5 {
            ui.data_mut(|data| data.insert_temp(width_id, drawn));
            ui.ctx().request_discard("diagram view switch width");
        }
    });
}

/// The selection the canvas shows and acts on: what the mode allows, of items that exist
/// (RC-DIAGRAM-CANVAS-4.1).
fn effective_selection(
    selection: &BTreeSet<String>,
    mode: SelectionMode,
    nodes: &[DiagramNode],
    edges: &[DiagramEdge],
) -> BTreeSet<String> {
    let exists = |key: &String| {
        nodes.iter().any(|node| &node.id == key) || edges.iter().any(|edge| &edge.id == key)
    };
    match mode {
        SelectionMode::None => BTreeSet::new(),
        SelectionMode::Single => {
            let order: HashMap<&str, usize> = nodes
                .iter()
                .map(|node| node.id.as_str())
                .chain(edges.iter().map(|edge| edge.id.as_str()))
                .enumerate()
                .map(|(index, key)| (key, index))
                .collect();
            selection
                .iter()
                .filter(|key| exists(key))
                .min_by_key(|key| order.get(key.as_str()).copied().unwrap_or(usize::MAX))
                .cloned()
                .into_iter()
                .collect()
        }
        SelectionMode::Multiple => selection
            .iter()
            .filter(|key| exists(key))
            .cloned()
            .collect(),
    }
}

/// A press on an item with the selection's modifiers: alone, or added and removed.
fn select(
    selection: &mut BTreeSet<String>,
    shown: &BTreeSet<String>,
    mode: SelectionMode,
    key: &str,
    toggle: bool,
) {
    match mode {
        SelectionMode::None => {}
        SelectionMode::Single => {
            *selection = if toggle && shown.contains(key) {
                BTreeSet::new()
            } else {
                BTreeSet::from([key.to_owned()])
            };
        }
        SelectionMode::Multiple => {
            let mut next = shown.clone();
            if toggle {
                if !next.remove(key) {
                    next.insert(key.to_owned());
                }
            } else {
                next = BTreeSet::from([key.to_owned()]);
            }
            *selection = next;
        }
    }
}

fn node_id(canvas: Id, key: &str) -> Id {
    canvas.with(("diagram-node", key))
}
