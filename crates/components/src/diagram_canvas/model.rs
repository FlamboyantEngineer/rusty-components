//! The diagram's data and the pure rules over it: node boxes, bounds, the grid, parallel edge
//! offsets, connected nodes by direction, link descriptions and the view that fits
//! (`diagram-model.ts`, `diagram-links.ts`, `canvas-viewport.ts`).

use std::collections::HashMap;

use egui::{Pos2, Rect, Vec2, pos2, vec2};

use super::route::{DiagramPortSide, PortPlace};
use super::{MAX_ZOOM, MIN_ZOOM};

use crate::common::setters;

/// The default node width (`defaultNodeWidth`).
pub const DEFAULT_NODE_WIDTH: f32 = 160.0;
/// The default node height (`defaultNodeHeight`).
pub const DEFAULT_NODE_HEIGHT: f32 = 48.0;
/// How far apart parallel edges spread (`parallelSpacing`).
const PARALLEL_SPACING: f32 = 24.0;

/// The middle of a node's side.
const MIDDLE: f32 = 0.5;

/// `value`, or `other` for a NaN or an infinity a stored diagram may hold.
fn finite_or(value: f32, other: f32) -> f32 {
    if value.is_finite() { value } else { other }
}

/// A connection point on a node's side (`DiagramPort`).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct DiagramPort {
    /// Unique within its node.
    pub id: String,
    /// The side it sits on.
    pub side: DiagramPortSide,
    /// Names the port, after its node's label.
    pub label: String,
    /// Its place along the side, from 0 (top or left) to 1; 0.5 by default.
    pub position: f32,
}

impl DiagramPort {
    /// A port in the middle of `side`.
    pub fn new(id: impl Into<String>, side: DiagramPortSide, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            side,
            label: label.into(),
            position: MIDDLE,
        }
    }

    /// Its place along the side.
    #[must_use]
    pub fn position(mut self, position: f32) -> Self {
        self.position = finite_or(position, MIDDLE).clamp(0.0, 1.0);
        self
    }

    /// Where it sits on its node's box; a stored place that is no number counts as the middle.
    pub(super) fn place(&self) -> PortPlace {
        PortPlace {
            side: self.side,
            position: finite_or(self.position, MIDDLE),
        }
    }
}

/// A node: a box at a position in diagram points whose content the owner draws (`DiagramNode`).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct DiagramNode {
    /// Unique among the nodes and edges.
    pub id: String,
    /// The left edge.
    pub x: f32,
    /// The top edge.
    pub y: f32,
    /// The width, 160 by default.
    pub width: Option<f32>,
    /// The height, 48 by default.
    pub height: Option<f32>,
    /// The node's accessible name.
    pub label: String,
    /// Extra text read after the name, such as its status.
    pub description: Option<String>,
    /// Where edges can start and end on the node.
    pub ports: Vec<DiagramPort>,
}

impl DiagramNode {
    /// A node named `label` with its top left corner at `x`, `y`.
    pub fn new(id: impl Into<String>, label: impl Into<String>, x: f32, y: f32) -> Self {
        Self {
            id: id.into(),
            x,
            y,
            width: None,
            height: None,
            label: label.into(),
            description: None,
            ports: Vec::new(),
        }
    }

    /// Its size.
    #[must_use]
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.width = Some(width);
        self.height = Some(height);
        self
    }

    setters! {
        /// Text read after its name.
        #[must_use]
        description(description: impl Into<String>) = Some(description.into());
        /// Its ports.
        #[must_use]
        ports(ports: Vec<DiagramPort>) = ports;
    }

    /// The node's box, with the default size where it has none (`resolveNodeRect`). A position
    /// that is not finite counts as 0, and a size that is not finite and above 0 as none.
    pub fn rect(&self) -> Rect {
        let length = |length: Option<f32>, default: f32| {
            length
                .filter(|length| length.is_finite() && *length > 0.0)
                .unwrap_or(default)
        };
        Rect::from_min_size(
            pos2(finite_or(self.x, 0.0), finite_or(self.y, 0.0)),
            vec2(
                length(self.width, DEFAULT_NODE_WIDTH),
                length(self.height, DEFAULT_NODE_HEIGHT),
            ),
        )
    }
}

/// A directed edge from one node (or one of its ports) to another (`DiagramEdge`).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct DiagramEdge {
    /// Unique among the nodes and edges.
    pub id: String,
    /// The node it leaves.
    pub source: String,
    /// The node it reaches.
    pub target: String,
    /// The port it leaves from.
    pub source_port: Option<String>,
    /// The port it reaches.
    pub target_port: Option<String>,
    /// Text drawn at its middle.
    pub label: Option<String>,
}

impl DiagramEdge {
    /// An edge from `source` to `target`.
    pub fn new(
        id: impl Into<String>,
        source: impl Into<String>,
        target: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            source: source.into(),
            target: target.into(),
            source_port: None,
            target_port: None,
            label: None,
        }
    }

    /// The ports it uses.
    #[must_use]
    pub fn ports(mut self, source: Option<&str>, target: Option<&str>) -> Self {
        self.source_port = source.map(str::to_owned);
        self.target_port = target.map(str::to_owned);
        self
    }

    /// Its label.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }
}

/// The part of the diagram in view: the pan offset in screen points and the zoom in percent
/// (`DiagramViewport`).
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct DiagramViewport {
    /// The pan across.
    pub x: f32,
    /// The pan down.
    pub y: f32,
    /// 100 draws one diagram point per screen point.
    pub zoom: f32,
}

impl Default for DiagramViewport {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            zoom: 100.0,
        }
    }
}

impl DiagramViewport {
    /// The view the canvas can draw: a pan that is not finite as 0, a zoom that is not finite as
    /// 100, and the zoom between its limits.
    pub(super) fn cleaned(self) -> Self {
        Self {
            x: finite_or(self.x, 0.0),
            y: finite_or(self.y, 0.0),
            zoom: finite_or(self.zoom, 100.0).clamp(MIN_ZOOM, MAX_ZOOM),
        }
    }

    /// The diagram point under a point of the viewport, from its top left (`toCanvasPoint`).
    pub fn to_diagram(self, point: Pos2) -> Pos2 {
        let factor = self.zoom / 100.0;
        pos2((point.x - self.x) / factor, (point.y - self.y) / factor)
    }

    /// The viewport point of a diagram point.
    pub fn to_view(self, point: Pos2) -> Pos2 {
        let factor = self.zoom / 100.0;
        pos2(point.x * factor + self.x, point.y * factor + self.y)
    }

    /// The view at `zoom` that keeps the diagram point under the view point `at` in place
    /// (`zoomCanvasViewport`).
    #[must_use]
    pub fn zoomed(self, zoom: f32, at: Pos2) -> Self {
        let ratio = zoom / self.zoom;
        Self {
            x: at.x - (at.x - self.x) * ratio,
            y: at.y - (at.y - self.y) * ratio,
            zoom,
        }
    }

    /// The view that shows all of `bounds` centred in a view of `size`, zoomed as far as fits
    /// between the limits (`fitCanvasViewport`); of limits the wrong way round the lower one holds.
    pub fn fit(bounds: Rect, size: Vec2, min_zoom: f32, max_zoom: f32) -> Self {
        let scale = (size.x / bounds.width().max(1.0)).min(size.y / bounds.height().max(1.0));
        // Whole percents, rounded down so the nodes still fit: the zoom control shows the value
        // unrounded.
        let zoom = (scale * 100.0).floor().min(max_zoom).max(min_zoom);
        let factor = zoom / 100.0;
        Self {
            x: (size.x - bounds.width() * factor) / 2.0 - bounds.left() * factor,
            y: (size.y - bounds.height() * factor) / 2.0 - bounds.top() * factor,
            zoom,
        }
    }
}

/// The smallest box around `rects`, grown by `padding`, or `None` without boxes
/// (`findDiagramBounds`).
pub fn diagram_bounds(rects: impl IntoIterator<Item = Rect>, padding: f32) -> Option<Rect> {
    rects
        .into_iter()
        .reduce(Rect::union)
        .map(|rect| rect.expand(padding))
}

/// `value` rounded to the nearest multiple of `grid`, a half up as `Math.round` does, or unchanged
/// without a grid (`snapToGrid`, RC-DIAGRAM-CANVAS-4.3).
pub fn snap_to_grid(value: f32, grid: f32) -> f32 {
    if grid > 0.0 {
        (value / grid + 0.5).floor() * grid
    } else {
        value
    }
}

/// A direction to look for a connected node in (`DiagramDirection`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagramDirection {
    /// Up the screen.
    Up,
    /// Down the screen.
    Down,
    /// To the left.
    Left,
    /// To the right.
    Right,
}

/// How far `point` lies from `origin` in `direction`, or `None` outside the 45° cone around it.
fn score_direction(origin: Pos2, point: Pos2, direction: DiagramDirection) -> Option<f32> {
    let vertical = matches!(direction, DiagramDirection::Up | DiagramDirection::Down);
    let sign = if matches!(direction, DiagramDirection::Up | DiagramDirection::Left) {
        -1.0
    } else {
        1.0
    };
    let delta = point - origin;
    let (ahead, aside) = if vertical {
        (sign * delta.y, delta.x.abs())
    } else {
        (sign * delta.x, delta.y.abs())
    };
    (ahead > 0.0 && ahead >= aside).then_some(ahead + aside * 2.0)
}

/// The node connected to `id` (by an edge either way) that lies closest in `direction`: within
/// 45° of it, weighing sideways distance double (`findConnectedNode`).
pub fn find_connected_node<'a>(
    id: &str,
    direction: DiagramDirection,
    nodes: &'a [DiagramNode],
    edges: &[DiagramEdge],
) -> Option<&'a str> {
    let by_id: HashMap<&str, &DiagramNode> =
        nodes.iter().map(|node| (node.id.as_str(), node)).collect();
    let from = by_id.get(id)?.rect().center();
    let mut best: Option<(&'a str, f32)> = None;
    for edge in edges {
        if edge.source == edge.target {
            continue;
        }
        let other = if edge.source == id {
            &edge.target
        } else if edge.target == id {
            &edge.source
        } else {
            continue;
        };
        let Some(node) = by_id.get(other.as_str()) else {
            continue;
        };
        if let Some(score) = score_direction(from, node.rect().center(), direction)
            && best.is_none_or(|(_, best)| score < best)
        {
            best = Some((node.id.as_str(), score));
        }
    }
    best.map(|(id, _)| id)
}

/// Sideways offsets that keep edges between the same two nodes apart, by edge id
/// (`spreadParallelEdges`): spread evenly around the line between the nodes, in each edge's own
/// direction of travel; loops on one node get 0, then one more spacing each.
pub fn spread_parallel_edges(edges: &[DiagramEdge]) -> HashMap<String, f32> {
    let mut groups: HashMap<(&str, &str), Vec<&DiagramEdge>> = HashMap::new();
    let mut order: Vec<(&str, &str)> = Vec::new();
    for edge in edges {
        let key = if edge.source <= edge.target {
            (edge.source.as_str(), edge.target.as_str())
        } else {
            (edge.target.as_str(), edge.source.as_str())
        };
        let group = groups.entry(key).or_insert_with(|| {
            order.push(key);
            Vec::new()
        });
        group.push(edge);
    }
    let mut offsets = HashMap::new();
    for key in order {
        let Some(group) = groups.get(&key) else {
            continue;
        };
        let (first, second) = key;
        let count = group.len() as f32;
        for (index, edge) in group.iter().enumerate() {
            if first == second {
                offsets.insert(edge.id.clone(), index as f32 * PARALLEL_SPACING);
                continue;
            }
            let spread = (index as f32 - (count - 1.0) / 2.0) * PARALLEL_SPACING;
            let offset = if edge.source == first {
                spread
            } else {
                -spread
            };
            offsets.insert(edge.id.clone(), offset);
        }
    }
    offsets
}

/// One connection a node has, for its description and the outline (`diagram-links.ts`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagramLink {
    /// The edge.
    pub edge: String,
    /// The node at the other end.
    pub node: String,
    /// What the reader hears: the other node's label, then the edge's label in parentheses.
    pub text: String,
}

/// The nodes a node leads to and comes from, in edge order, with parallel edges and self-links;
/// connections whose other node is missing are left out.
pub fn node_links(
    id: &str,
    nodes: &[DiagramNode],
    edges: &[DiagramEdge],
) -> (Vec<DiagramLink>, Vec<DiagramLink>) {
    DiagramLinks::of(nodes, edges).of_node(id)
}

/// The labels and edges of a diagram's nodes, gathered once for callers that list every node
/// ([`node_links`]).
pub(crate) struct DiagramLinks<'d> {
    labels: HashMap<&'d str, &'d str>,
    /// The edges that touch a node, in edge order; a loop once.
    edges: HashMap<&'d str, Vec<&'d DiagramEdge>>,
}

impl<'d> DiagramLinks<'d> {
    pub(crate) fn of(nodes: &'d [DiagramNode], edges: &'d [DiagramEdge]) -> Self {
        let mut touching: HashMap<&str, Vec<&DiagramEdge>> = HashMap::new();
        for edge in edges {
            touching.entry(&edge.source).or_default().push(edge);
            if edge.target != edge.source {
                touching.entry(&edge.target).or_default().push(edge);
            }
        }
        Self {
            labels: nodes
                .iter()
                .map(|node| (node.id.as_str(), node.label.as_str()))
                .collect(),
            edges: touching,
        }
    }

    /// The nodes `id` leads to and comes from.
    pub(crate) fn of_node(&self, id: &str) -> (Vec<DiagramLink>, Vec<DiagramLink>) {
        let link = |edge: &DiagramEdge, other: &str| {
            self.labels.get(other).map(|label| DiagramLink {
                edge: edge.id.clone(),
                node: other.to_owned(),
                text: match &edge.label {
                    Some(text) => format!("{label} ({text})"),
                    None => (*label).to_owned(),
                },
            })
        };
        let edges = self.edges.get(id).map(Vec::as_slice).unwrap_or_default();
        let outgoing = edges
            .iter()
            .filter(|edge| edge.source == id)
            .filter_map(|edge| link(edge, &edge.target))
            .collect();
        let incoming = edges
            .iter()
            .filter(|edge| edge.target == id)
            .filter_map(|edge| link(edge, &edge.source))
            .collect();
        (outgoing, incoming)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-DIAGRAM-CANVAS-6.1: a node is described from its own edges, not from every edge.
    #[test]
    fn links_hold_each_nodes_own_edges() {
        let ids = ["a", "b", "c", "d"];
        let nodes = ids.map(|id| DiagramNode::new(id, id.to_uppercase(), 0.0, 0.0));
        let edges = [("a", "b"), ("b", "b"), ("b", "c"), ("d", "gone")]
            .map(|(from, to)| DiagramEdge::new(format!("{from}{to}"), from, to));
        let links = DiagramLinks::of(&nodes, &edges);
        let held = ids.map(|id| links.edges.get(id).map_or(0, Vec::len));
        assert_eq!(held, [1, 3, 1, 1]);
        let texts = |links: Vec<DiagramLink>| -> Vec<String> {
            links.into_iter().map(|link| link.text).collect()
        };
        let (outgoing, incoming) = links.of_node("b");
        assert_eq!(texts(outgoing), ["B", "C"]);
        assert_eq!(texts(incoming), ["A", "B"]);
        assert_eq!(links.of_node("d"), (Vec::new(), Vec::new()));
    }

    // RC-DIAGRAM-CANVAS-4.3: a half snaps up, as `Math.round` does, on either side of 0.
    #[test]
    fn halves_snap_up() {
        let snapped = [-30.0, -10.0, 10.0, 14.0, -16.0].map(|value| snap_to_grid(value, 20.0));
        assert_eq!(snapped, [-20.0, 0.0, 20.0, 20.0, -20.0]);
        assert!((snap_to_grid(-7.5, 0.0) + 7.5).abs() < f32::EPSILON);
    }
}
