//! A layered (Sugiyama-style) graph layout: break cycles, assign layers by longest path, order
//! each layer by the barycentre of its neighbours, then place the layers side by side
//! (`layoutLayeredGraph`, `specs/STATE-MACHINE-VIEW.md` RC-STATE-MACHINE-VIEW-2.1).

use std::collections::HashMap;

use crate::Orientation;
use crate::common::sort::OrderOnce as _;

/// A node to place: its id and size.
#[derive(Clone, Debug, PartialEq)]
pub struct LayeredNode {
    /// Unique among the nodes.
    pub id: String,
    /// Its width.
    pub width: f32,
    /// Its height.
    pub height: f32,
}

/// A directed edge; edges to unknown nodes and from a node to itself are ignored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayeredEdge {
    /// The node it leaves.
    pub source: String,
    /// The node it reaches.
    pub target: String,
}

/// A node's place: its top left corner and its layer, from `0`.
#[derive(Clone, Debug, PartialEq)]
pub struct LayeredPosition {
    /// The node's id.
    pub id: String,
    /// Its left edge.
    pub x: f32,
    /// Its top edge.
    pub y: f32,
    /// The layer it is in.
    pub layer: usize,
}

/// The default space between layers.
pub const DEFAULT_LAYER_GAP: f32 = 80.0;
/// The default space between the nodes of a layer.
pub const DEFAULT_NODE_GAP: f32 = 32.0;
const SWEEPS: usize = 4;

/// Successors of each node by index, in edge order, without duplicates.
type Graph = Vec<Vec<usize>>;

fn push_unique(list: &mut Vec<usize>, value: usize) {
    if !list.contains(&value) {
        list.push(value);
    }
}

#[expect(
    clippy::indexing_slicing,
    reason = "node positions come from the index of the listed nodes, below the graph's length"
)]
fn build_graph(nodes: &[LayeredNode], edges: &[LayeredEdge]) -> Graph {
    let mut index: HashMap<&str, usize> = HashMap::with_capacity(nodes.len());
    for (position, node) in nodes.iter().enumerate() {
        // A repeated id names its last node, as a JavaScript `Map` built from the list does.
        index.insert(node.id.as_str(), position);
    }
    let mut next: Graph = vec![Vec::new(); nodes.len()];
    for edge in edges {
        let (Some(&from), Some(&to)) = (
            index.get(edge.source.as_str()),
            index.get(edge.target.as_str()),
        ) else {
            continue;
        };
        if from != to {
            push_unique(&mut next[from], to);
        }
    }
    next
}

/// The graph with every edge that closes a cycle (found depth first, in node order) reversed.
#[expect(
    clippy::indexing_slicing,
    reason = "every node index is below the graph's length: build_graph keeps only edges between listed nodes, and each per-node list here is sized to the graph"
)]
fn break_cycles(graph: &Graph) -> Graph {
    #[derive(Clone, Copy, PartialEq)]
    enum Mark {
        New,
        Open,
        Done,
    }
    let mut state = vec![Mark::New; graph.len()];
    let mut next: Graph = vec![Vec::new(); graph.len()];
    for start in 0..graph.len() {
        if state[start] != Mark::New {
            continue;
        }
        let mut stack: Vec<(usize, usize)> = vec![(start, 0)];
        state[start] = Mark::Open;
        while let Some(frame) = stack.last_mut() {
            let node = frame.0;
            let Some(&to) = graph[node].get(frame.1) else {
                state[node] = Mark::Done;
                stack.pop();
                continue;
            };
            frame.1 += 1;
            if state[to] == Mark::Open {
                push_unique(&mut next[to], node);
            } else {
                push_unique(&mut next[node], to);
                if state[to] == Mark::New {
                    state[to] = Mark::Open;
                    stack.push((to, 0));
                }
            }
        }
    }
    next
}

/// Each node's layer: one more than the deepest layer that leads to it.
#[expect(
    clippy::indexing_slicing,
    reason = "every node index is below the graph's length: build_graph keeps only edges between listed nodes, and each per-node list here is sized to the graph"
)]
fn assign_layers(graph: &Graph) -> Vec<usize> {
    let mut incoming = vec![0_usize; graph.len()];
    for targets in graph {
        for &to in targets {
            incoming[to] += 1;
        }
    }
    let mut layers = vec![0_usize; graph.len()];
    let mut ready: Vec<usize> = (0..graph.len())
        .filter(|&node| incoming[node] == 0)
        .collect();
    let mut head = 0;
    while let Some(&node) = ready.get(head) {
        head += 1;
        for &to in &graph[node] {
            layers[to] = layers[to].max(layers[node] + 1);
            incoming[to] -= 1;
            if incoming[to] == 0 {
                ready.push(to);
            }
        }
    }
    layers
}

/// Reorders one layer by the average position of each node's neighbours in `positions`; a node
/// without neighbours keeps its own index as its centre. The sort is stable, as JavaScript's is.
#[expect(
    clippy::cast_precision_loss,
    reason = "positions and counts are small whole numbers"
)]
#[expect(
    clippy::indexing_slicing,
    reason = "every node index is below the graph's length: build_graph keeps only edges between listed nodes, and each per-node list here is sized to the graph; centres holds every node of the layer"
)]
fn sort_by_barycentre(layer: &mut [usize], neighbours: &Graph, positions: &mut [usize]) {
    let centres: HashMap<usize, f64> = layer
        .iter()
        .enumerate()
        .map(|(index, &node)| {
            let around = &neighbours[node];
            let centre = if around.is_empty() {
                index as f64
            } else {
                around
                    .iter()
                    .map(|&other| positions[other] as f64)
                    .sum::<f64>()
                    / around.len() as f64
            };
            (node, centre)
        })
        .collect();
    layer.order_by(|a, b| centres[a].total_cmp(&centres[b]));
    for (index, &node) in layer.iter().enumerate() {
        positions[node] = index;
    }
}

/// The nodes of each layer, ordered to reduce crossings.
#[expect(
    clippy::indexing_slicing,
    reason = "every node index is below the graph's length: build_graph keeps only edges between listed nodes, and each per-node list here is sized to the graph; rows has a row for every layer up to the deepest"
)]
fn order_layers(graph: &Graph, layers: &[usize]) -> Vec<Vec<usize>> {
    let count = layers.iter().max().map_or(0, |deepest| deepest + 1);
    let mut rows: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (node, &layer) in layers.iter().enumerate() {
        rows[layer].push(node);
    }
    let mut previous: Graph = vec![Vec::new(); graph.len()];
    for (node, targets) in graph.iter().enumerate() {
        for &to in targets {
            previous[to].push(node);
        }
    }
    let mut positions = vec![0_usize; graph.len()];
    for row in &rows {
        for (index, &node) in row.iter().enumerate() {
            positions[node] = index;
        }
    }
    for _ in 0..SWEEPS {
        for row in rows.iter_mut().skip(1) {
            sort_by_barycentre(row, &previous, &mut positions);
        }
        for row in rows.iter_mut().rev().skip(1) {
            sort_by_barycentre(row, graph, &mut positions);
        }
    }
    rows
}

/// Places a directed graph in layers (`layoutLayeredGraph`): every edge points to a later layer
/// except those that close a cycle, nodes within a layer are ordered to reduce crossings, and
/// each layer is centred across the widest one. `Horizontal` places the layers left to right,
/// `Vertical` top to bottom. Returns the positions in the order of `nodes`.
#[expect(
    clippy::indexing_slicing,
    reason = "every node index is below the graph's length: build_graph keeps only edges between listed nodes, and each per-node list here is sized to the graph; extents has an entry for every row"
)]
pub fn layout_layered_graph(
    nodes: &[LayeredNode],
    edges: &[LayeredEdge],
    orientation: Orientation,
    layer_gap: f32,
    node_gap: f32,
) -> Vec<LayeredPosition> {
    let graph = break_cycles(&build_graph(nodes, edges));
    let layers = assign_layers(&graph);
    let rows = order_layers(&graph, &layers);
    let horizontal = orientation == Orientation::Horizontal;
    let depth = |node: &LayeredNode| if horizontal { node.width } else { node.height };
    let breadth = |node: &LayeredNode| if horizontal { node.height } else { node.width };
    let extents: Vec<f32> = rows
        .iter()
        .map(|row| {
            row.iter()
                .enumerate()
                .map(|(index, &node)| {
                    breadth(&nodes[node]) + if index > 0 { node_gap } else { 0.0 }
                })
                .sum()
        })
        .collect();
    let widest = extents.iter().copied().fold(0.0_f32, f32::max);
    let mut places = vec![(0.0_f32, 0.0_f32); nodes.len()];
    let mut along = 0.0;
    for (layer, row) in rows.iter().enumerate() {
        let mut across = (widest - extents[layer]) / 2.0;
        for &node in row {
            places[node] = (along, across);
            across += breadth(&nodes[node]) + node_gap;
        }
        along += row
            .iter()
            .map(|&node| depth(&nodes[node]))
            .fold(0.0_f32, f32::max)
            + layer_gap;
    }
    nodes
        .iter()
        .enumerate()
        .map(|(index, node)| {
            let (along, across) = places[index];
            let (x, y) = if horizontal {
                (along, across)
            } else {
                (across, along)
            };
            LayeredPosition {
                id: node.id.clone(),
                x,
                y,
                layer: layers[index],
            }
        })
        .collect()
}
