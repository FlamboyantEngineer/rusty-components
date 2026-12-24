//! The graph presentation: states as diagram nodes placed by the layered layout, transitions as
//! labelled edges (RC-STATE-MACHINE-VIEW-1 to 3).

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use egui::{Pos2, Rect, Response, Stroke, StrokeKind, Ui, pos2, vec2};
use rusty_theme::{Theme, Weight};

use super::{
    StateMachineState, StateMachineTransition, StateMachineTransitionRequest, describe_state,
};
use crate::common::sort::OrderOnce as _;
use crate::{
    DiagramCanvas, DiagramEdge, DiagramNode, DiagramNodeState, DiagramPort, DiagramPortSide,
    DiagramView, LayeredEdge, LayeredNode, Orientation, layout_layered_graph, strings,
};

/// `stateWidth`, `stateHeight`: every state's box.
const STATE_WIDTH: f32 = 144.0;
const STATE_HEIGHT: f32 = 44.0;
/// Room between layers for a transition's label (`layerGap = 112`).
const LAYER_GAP: f32 = 112.0;
/// `.ui-state-machine-view__state { padding: 0 12px }`.
const STATE_PADDING: f32 = 12.0;
/// `.ui-state-machine-view__state[data-final] { outline-offset: 3px }`.
const FINAL_OFFSET: f32 = 3.0;
/// `.ui-state-machine-view__initial-marker { width: 10px; margin-inline-end: 10px }`.
const MARKER_SIZE: f32 = 10.0;
const MARKER_GAP: f32 = 10.0;

// States and transitions share one diagram id space, so each id is namespaced by its kind: a
// transition `a` never collides with a state `a` (RC-STATE-MACHINE-VIEW-3.3).
fn state_node_id(key: &str) -> String {
    format!("{STATE_PREFIX}{key}")
}

/// What [`state_node_id`] puts before a state's key.
const STATE_PREFIX: &str = "state:";

fn transition_edge_id(key: &str) -> String {
    format!("transition:{key}")
}

/// What a state machine graph reports.
#[derive(Debug)]
pub struct StateMachineGraphResponse {
    /// The canvas group.
    pub response: Response,
    /// States moved (every state now carries the position it is drawn at) or were removed.
    pub states_changed: bool,
    /// Transitions were removed.
    pub transitions_changed: bool,
    /// The reader connected one state to another: the owner adds the transition.
    pub transition_add: Option<StateMachineTransitionRequest>,
    /// The reader switched between the diagram and the outline.
    pub view_changed: bool,
}

/// A state machine drawn as a diagram (`StateMachineGraph`, RC-STATE-MACHINE-VIEW-1): states laid
/// out in layers from the initial state, joined by labelled transitions, with initial and final
/// markers and the current state highlighted. Read only unless `editing(true)`, which lets the
/// reader move and remove states and add and remove transitions; the owner's `Vec`s take moves
/// and removals, and a new transition is reported for the owner to add.
#[must_use = "show it with `.show(ui)`"]
pub struct StateMachineGraph<'a> {
    label: String,
    states: &'a mut Vec<StateMachineState>,
    transitions: &'a mut Vec<StateMachineTransition>,
    initial: Option<String>,
    current: Option<String>,
    orientation: Orientation,
    editing: bool,
    view: Option<&'a mut DiagramView>,
    default_view: DiagramView,
    height: Option<f32>,
}

impl<'a> StateMachineGraph<'a> {
    /// A graph of the owner's `states` and `transitions`, named "State machine".
    pub fn new(
        states: &'a mut Vec<StateMachineState>,
        transitions: &'a mut Vec<StateMachineTransition>,
    ) -> Self {
        Self {
            label: strings::STATE_MACHINE.to_owned(),
            states,
            transitions,
            initial: None,
            current: None,
            orientation: Orientation::Horizontal,
            editing: false,
            view: None,
            default_view: DiagramView::Canvas,
            height: None,
        }
    }

    /// Names the graph (`aria-label`).
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// The state the machine starts in (`initialKey`); the first state by default.
    pub fn initial(mut self, key: impl Into<String>) -> Self {
        self.initial = Some(key.into());
        self
    }

    /// The state the machine is in, highlighted (`currentKey`).
    pub fn current(mut self, key: Option<&str>) -> Self {
        self.current = key.map(str::to_owned);
        self
    }

    /// Lays the layers out left to right (the default) or top to bottom (`orientation`).
    pub fn orientation(mut self, orientation: Orientation) -> Self {
        self.orientation = orientation;
        self
    }

    /// Lets the reader move and remove states and add and remove transitions (`isEditing`).
    pub fn editing(mut self, editing: bool) -> Self {
        self.editing = editing;
        self
    }

    /// The view, owned by the caller (`view`).
    pub fn view(mut self, view: &'a mut DiagramView) -> Self {
        self.view = Some(view);
        self
    }

    /// The view shown at first while the graph holds it (`defaultView`).
    pub fn default_view(mut self, view: DiagramView) -> Self {
        self.default_view = view;
        self
    }

    /// The viewport's height (360 points by default).
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    /// Shows the graph.
    pub fn show(self, ui: &mut Ui) -> StateMachineGraphResponse {
        let initial = self
            .initial
            .clone()
            .or_else(|| self.states.first().map(|state| state.id.clone()));
        let places = placed(
            ui,
            &self.label,
            self.states,
            self.transitions,
            self.orientation,
            initial.as_deref(),
        );
        let mut nodes: Vec<DiagramNode> = self
            .states
            .iter()
            .map(|state| {
                let id = state_node_id(&state.id);
                let at = state
                    .position
                    .or_else(|| places.get(&id).map(|place| (place.x, place.y)))
                    .unwrap_or_default();
                let mut node =
                    DiagramNode::new(&id, &state.label, at.0, at.1).size(STATE_WIDTH, STATE_HEIGHT);
                let description =
                    describe_state(state, initial.as_deref(), self.current.as_deref(), false);
                if !description.is_empty() {
                    node = node.description(description);
                }
                if self.editing {
                    let side = match self.orientation {
                        Orientation::Horizontal => DiagramPortSide::Right,
                        Orientation::Vertical => DiagramPortSide::Bottom,
                    };
                    node = node.ports(vec![DiagramPort::new(
                        "next",
                        side,
                        strings::STATE_MACHINE_ADD_TRANSITION,
                    )]);
                }
                node
            })
            .collect();
        let mut edges: Vec<DiagramEdge> = self
            .transitions
            .iter()
            .map(|transition| {
                let edge = DiagramEdge::new(
                    transition_edge_id(&transition.id),
                    state_node_id(&transition.from),
                    state_node_id(&transition.to),
                );
                match &transition.label {
                    Some(label) => edge.label(label),
                    None => edge,
                }
            })
            .collect();

        let roles: HashMap<&str, (bool, bool, bool)> = self
            .states
            .iter()
            .map(|state| {
                (
                    state.id.as_str(),
                    (
                        Some(state.id.as_str()) == initial.as_deref(),
                        Some(state.id.as_str()) == self.current.as_deref(),
                        state.is_final,
                    ),
                )
            })
            .collect();
        let orientation = self.orientation;
        let theme = Theme::of(ui);
        let mut canvas = DiagramCanvas::new(&self.label, &mut nodes, &mut edges)
            .editing(self.editing)
            .minimap(false)
            .bare_nodes(true)
            .default_view(self.default_view)
            .node_content(|ui, node, node_state| {
                let (is_initial, is_current, is_final) = node
                    .id
                    .strip_prefix(STATE_PREFIX)
                    .and_then(|key| roles.get(key))
                    .copied()
                    .unwrap_or_default();
                paint_state(
                    ui,
                    &theme,
                    node,
                    node_state,
                    StateMarks {
                        initial: is_initial,
                        current: is_current,
                        last: is_final,
                    },
                    orientation,
                );
            });
        if let Some(view) = self.view {
            canvas = canvas.view(view);
        }
        if let Some(height) = self.height {
            canvas = canvas.height(height);
        }
        let shown = canvas.show(ui);

        // Moves and removals come back as nodes and edges: map them to the owner's own data
        // (RC-STATE-MACHINE-VIEW-3.2).
        if shown.nodes_changed {
            let drawn: HashMap<&str, Pos2> = nodes
                .iter()
                .map(|node| (node.id.as_str(), pos2(node.x, node.y)))
                .collect();
            self.states
                .retain(|state| drawn.contains_key(state_node_id(&state.id).as_str()));
            for state in self.states.iter_mut() {
                if let Some(at) = drawn.get(state_node_id(&state.id).as_str()) {
                    state.position = Some((at.x, at.y));
                }
            }
        }
        if shown.edges_changed {
            let kept: Vec<&str> = edges.iter().map(|edge| edge.id.as_str()).collect();
            self.transitions
                .retain(|transition| kept.contains(&transition_edge_id(&transition.id).as_str()));
        }
        let state_of = |node: &str| {
            self.states
                .iter()
                .find(|state| state_node_id(&state.id) == node)
                .map(|state| state.id.clone())
        };
        let transition_add = shown.connected.as_ref().and_then(|connection| {
            Some(StateMachineTransitionRequest {
                from: state_of(&connection.source)?,
                to: state_of(&connection.target)?,
            })
        });
        StateMachineGraphResponse {
            response: shown.response,
            states_changed: shown.nodes_changed,
            transitions_changed: shown.edges_changed,
            transition_add,
            view_changed: shown.view_changed,
        }
    }
}

/// The layered places of the states, kept while the states, transitions, orientation and
/// initial state stay the same (RC-STATE-MACHINE-VIEW-2.2).
fn placed(
    ui: &Ui,
    label: &str,
    states: &[StateMachineState],
    transitions: &[StateMachineTransition],
    orientation: Orientation,
    initial: Option<&str>,
) -> Arc<HashMap<String, Pos2>> {
    let mut hasher = DefaultHasher::new();
    for state in states {
        state.id.hash(&mut hasher);
    }
    for transition in transitions {
        (&transition.from, &transition.to).hash(&mut hasher);
    }
    (orientation, initial).hash(&mut hasher);
    let key = hasher.finish();
    let id = ui.make_persistent_id(("state-machine-layout", label));
    if let Some((held, places)) =
        ui.data(|data| data.get_temp::<(u64, Arc<HashMap<String, Pos2>>)>(id))
        && held == key
    {
        return places;
    }
    // The initial state leads, so the layout starts from it.
    let mut ordered: Vec<&StateMachineState> = states.iter().collect();
    ordered.order_by_key(|state| Some(state.id.as_str()) != initial);
    let layout = layout_layered_graph(
        &ordered
            .iter()
            .map(|state| LayeredNode {
                id: state_node_id(&state.id),
                width: STATE_WIDTH,
                height: STATE_HEIGHT,
            })
            .collect::<Vec<_>>(),
        &transitions
            .iter()
            .map(|transition| LayeredEdge {
                source: state_node_id(&transition.from),
                target: state_node_id(&transition.to),
            })
            .collect::<Vec<_>>(),
        orientation,
        LAYER_GAP,
        crate::DEFAULT_NODE_GAP,
    );
    let places: Arc<HashMap<String, Pos2>> = Arc::new(
        layout
            .into_iter()
            .map(|place| (place.id, pos2(place.x, place.y)))
            .collect(),
    );
    ui.data_mut(|data| data.insert_temp(id, (key, Arc::clone(&places))));
    places
}

/// What a state's box shows.
#[derive(Clone, Copy)]
struct StateMarks {
    initial: bool,
    current: bool,
    last: bool,
}

/// A state's box (`.ui-state-machine-view__state`): a pill with its label, filled with the
/// accent while current, washed with it while selected, framed twice when final, with a dot
/// before it when initial (RC-STATE-MACHINE-VIEW-1.2).
fn paint_state(
    ui: &Ui,
    theme: &Theme,
    node: &DiagramNode,
    state: DiagramNodeState,
    marks: StateMarks,
    orientation: Orientation,
) {
    let scale = state.scale;
    let rect = state.rect;
    let painter = ui
        .ctx()
        .layer_painter(ui.layer_id())
        .with_clip_rect(state.viewport);
    let round = rusty_theme::radius(theme.tokens.radius_full);
    let (fill, border, ink) = if marks.current {
        (theme.accent(), theme.accent(), theme.on_fill())
    } else if state.selected {
        // `color-mix(in srgb, var(--ref-accent) var(--ref-tint), var(--ref-raised))`.
        (
            Theme::mix(theme.raised(), theme.accent(), theme.tokens.tint),
            theme.border_strong(),
            theme.text(),
        )
    } else {
        (theme.raised(), theme.border_strong(), theme.text())
    };
    painter.rect_filled(rect, round, fill);
    painter.rect_stroke(rect, round, Stroke::new(1.0, border), StrokeKind::Inside);
    if marks.last {
        painter.rect_stroke(
            rect.expand(FINAL_OFFSET * scale),
            round,
            Stroke::new(1.0, theme.border_strong()),
            StrokeKind::Outside,
        );
    }
    if marks.initial {
        let size = MARKER_SIZE * scale;
        let gap = MARKER_GAP * scale;
        let centre = match orientation {
            Orientation::Horizontal => pos2(rect.left() - gap - size / 2.0, rect.center().y),
            Orientation::Vertical => pos2(rect.center().x, rect.top() - gap - size / 2.0),
        };
        painter.circle_filled(centre, size / 2.0, theme.text());
    }
    let inner = rect.shrink2(vec2(STATE_PADDING * scale, 0.0));
    let mut job = egui::text::LayoutJob::simple_singleline(
        node.label.clone(),
        theme.font(theme.tokens.font_size_md * scale, Weight::Regular),
        ink,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(inner.width().max(1.0));
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let at = Rect::from_center_size(inner.center(), galley.size()).min;
    painter.with_clip_rect(rect).galley(at, galley, ink);
}
