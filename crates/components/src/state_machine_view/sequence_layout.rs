//! The sequence's geometry: states in one row in caller order, transitions in lanes above
//! (forward) and below (reverse) it (`layoutSequence`, `layoutSequenceRoutes`,
//! `drawSequenceRoute`; RC-STATE-MACHINE-VIEW-4.1, 4.2).

use std::cmp::Ordering;
use std::collections::HashMap;

use egui::{Pos2, Vec2, pos2};

use super::StateMachineTransition;

/// A sequence's state size, `xs` to `xl` (`size`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SequenceSize {
    /// Extra small.
    Xs,
    /// Small.
    Sm,
    /// Medium, the default.
    #[default]
    Md,
    /// Large.
    Lg,
    /// Extra large.
    Xl,
}

impl SequenceSize {
    /// Every size, smallest first.
    pub const ALL: [Self; 5] = [Self::Xs, Self::Sm, Self::Md, Self::Lg, Self::Xl];

    /// The size's name, as labs print it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Xs => "xs",
            Self::Sm => "sm",
            Self::Md => "md",
            Self::Lg => "lg",
            Self::Xl => "xl",
        }
    }

    /// The smallest state, before its content asks for more (RC-STATE-MACHINE-VIEW-4.6).
    pub(crate) fn minimum(self, density: SequenceDensity) -> Vec2 {
        let compact = density == SequenceDensity::Compact;
        let (default, small) = match self {
            Self::Xs => ((112.0, 28.0), (80.0, 24.0)),
            Self::Sm => ((128.0, 36.0), (96.0, 28.0)),
            Self::Md => ((144.0, 44.0), (112.0, 32.0)),
            Self::Lg => ((160.0, 52.0), (128.0, 36.0)),
            Self::Xl => ((176.0, 60.0), (144.0, 40.0)),
        };
        let (width, height) = if compact { small } else { default };
        Vec2::new(width, height)
    }
}

/// How tight a sequence's states are (`density`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SequenceDensity {
    /// The default.
    #[default]
    Default,
    /// Smaller states.
    Compact,
}

/// Optional sequence distances, in points (`sequenceGeometry`); a value that is not finite or
/// is negative falls back to its default.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SequenceGeometry {
    /// The least distance between lanes (26).
    pub lane_pitch: f32,
    /// The distance between states (0).
    pub state_gap: f32,
    /// The clearance between the row and the nearest label (15).
    pub row_spacer: f32,
    /// The radius at both bends of a route, capped by its room (10).
    pub corner_radius: f32,
}

impl Default for SequenceGeometry {
    fn default() -> Self {
        Self {
            lane_pitch: 26.0,
            state_gap: 0.0,
            row_spacer: 15.0,
            corner_radius: 10.0,
        }
    }
}

fn distance(value: f32, fallback: f32) -> f32 {
    if value.is_finite() && value >= 0.0 {
        value
    } else {
        fallback
    }
}

/// What the layout is measured from: the viewport's width and each state's and named
/// transition label's size, by id.
#[derive(Clone, Debug, Default)]
pub(crate) struct Measured {
    pub viewport_width: f32,
    pub states: HashMap<String, Vec2>,
    pub labels: HashMap<String, Vec2>,
}

/// A state's place in the row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PlacedState {
    pub x: f32,
    pub width: f32,
}

/// A transition's route: which way it runs, its ends, lane, label box and drawn path.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Route {
    /// Index of the transition in the caller's list.
    pub transition: usize,
    pub forward: bool,
    pub source_x: f32,
    pub target_x: f32,
    pub label_x: f32,
    pub label_size: Vec2,
    pub span: usize,
    pub lane: usize,
    pub y: f32,
    pub label_y: f32,
    /// The connector as a polyline (bends flattened).
    pub points: Vec<Pos2>,
    /// The open arrowhead: a side, the tip, the other side.
    pub arrow: [Pos2; 3],
    pub radius: f32,
}

/// The whole sequence's geometry, in content points.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SequenceLayout {
    pub states: Vec<PlacedState>,
    pub routes: Vec<Route>,
    pub width: f32,
    pub height: f32,
    pub row_y: f32,
    pub row_height: f32,
}

/// The ids of the states in order and their transitions, as the layout reads them.
pub(crate) struct LayoutInput<'a> {
    pub states: &'a [String],
    pub transitions: &'a [StateMachineTransition],
    pub size: SequenceSize,
    pub density: SequenceDensity,
    pub geometry: SequenceGeometry,
    pub measured: &'a Measured,
}

#[expect(clippy::cast_precision_loss, reason = "state counts are small")]
fn place_states(input: &LayoutInput<'_>, gap: f32) -> (Vec<PlacedState>, f32) {
    let minimum = input.size.minimum(input.density);
    let count = input.states.len();
    let sizes: Vec<Vec2> = input
        .states
        .iter()
        .map(|id| input.measured.states.get(id).copied().unwrap_or(Vec2::ZERO))
        .collect();
    // Equal widths that fill the viewport when it is wider than the states need.
    let fill = (input.measured.viewport_width - 16.0 - gap * count.saturating_sub(1) as f32)
        / count.max(1) as f32;
    let width = sizes
        .iter()
        .map(|size| size.x)
        .fold(minimum.x.max(fill), f32::max);
    let height = sizes.iter().map(|size| size.y).fold(minimum.y, f32::max);
    let states = (0..count)
        .map(|index| PlacedState {
            x: 8.0 + index as f32 * (width + gap),
            width,
        })
        .collect();
    (states, height)
}

/// Sorts by span, then by id, so packing does not depend on the caller's order.
fn compare(a: &Route, b: &Route, transitions: &[StateMachineTransition]) -> Ordering {
    let id = |route: &Route| {
        transitions
            .get(route.transition)
            .map(|transition| &transition.id)
    };
    a.span.cmp(&b.span).then_with(|| id(a).cmp(&id(b)))
}

#[expect(clippy::cast_precision_loss, reason = "attachment counts are small")]
fn attach_routes(
    routes: &mut [Route],
    boxes: &[PlacedState],
    index_of: &HashMap<&str, usize>,
    transitions: &[StateMachineTransition],
) {
    // Source and target attachments take separate halves of a state, and parallel attachments
    // fan out inside them.
    let mut order: Vec<(String, Vec<(usize, bool)>)> = Vec::new();
    let mut groups: HashMap<String, usize> = HashMap::new();
    for (at, route) in routes.iter().enumerate() {
        let Some(transition) = transitions.get(route.transition) else {
            continue;
        };
        for source in [true, false] {
            let id = if source {
                &transition.from
            } else {
                &transition.to
            };
            let key = format!("{id}:{}:{source}", route.forward);
            let slot = *groups.entry(key.clone()).or_insert_with(|| {
                order.push((key, Vec::new()));
                order.len() - 1
            });
            if let Some((_, ports)) = order.get_mut(slot) {
                ports.push((at, source));
            }
        }
    }
    for (_, group) in &order {
        let Some(&(first, first_source)) = group.first() else {
            continue;
        };
        let right = routes
            .get(first)
            .is_some_and(|route| first_source == route.forward);
        let (loops, mut spans): (Vec<Port>, Vec<Port>) = group
            .iter()
            .partition(|(at, _)| routes.get(*at).is_some_and(|route| route.span == 0));
        // Outer routes wrap around inner ones; loops stay between incoming and outgoing ports.
        let ordered: Vec<Port> = if right {
            spans.reverse();
            loops.into_iter().chain(spans).collect()
        } else {
            spans.into_iter().chain(loops.into_iter().rev()).collect()
        };
        let total = group.len() as f32 + 1.0;
        for (index, (at, source)) in ordered.into_iter().enumerate() {
            let Some(route) = routes.get_mut(at) else {
                continue;
            };
            let Some(transition) = transitions.get(route.transition) else {
                continue;
            };
            let id = if source {
                &transition.from
            } else {
                &transition.to
            };
            let Some(place) = index_of.get(id.as_str()).and_then(|&i| boxes.get(i)) else {
                continue;
            };
            let base = if right { 0.55 } else { 0.2 };
            let x = place.x + place.width * (base + 0.25 * (index as f32 + 1.0) / total);
            if source {
                route.source_x = x;
            } else {
                route.target_x = x;
            }
        }
    }
    for route in routes.iter_mut() {
        route.label_x = ((route.source_x + route.target_x - route.label_size.x) / 2.0).max(0.0);
    }
}

/// Only routes of the same span share a lane, and only where their strokes and labels leave
/// room.
fn pack_routes(routes: &mut [&mut Route]) {
    let mut previous_span = usize::MAX;
    let mut group_start = 0;
    let mut lanes: Vec<Vec<(f32, f32)>> = Vec::new();
    for route in routes.iter_mut() {
        if route.span != previous_span {
            group_start = lanes.len();
            previous_span = route.span;
        }
        let start = route.source_x.min(route.target_x).min(route.label_x) - 8.0;
        let end = route
            .source_x
            .max(route.target_x)
            .max(route.label_x + route.label_size.x)
            + 8.0;
        let mut lane = group_start;
        while lanes
            .get(lane)
            .is_some_and(|taken| taken.iter().any(|&(a, b)| start < b && end > a))
        {
            lane += 1;
        }
        if lanes.len() <= lane {
            lanes.resize(lane + 1, Vec::new());
        }
        if let Some(taken) = lanes.get_mut(lane) {
            taken.push((start, end));
        }
        route.lane = lane;
    }
}

/// A route at a state's port: its index and whether the state is its source.
type Port = (usize, bool);

/// Flattens a quadratic bend from `a` through control `c` to `b`.
fn bend(points: &mut Vec<Pos2>, from: Pos2, control: Pos2, to: Pos2) {
    const STEPS: usize = 6;
    for step in 1..=STEPS {
        #[expect(clippy::cast_precision_loss, reason = "a handful of steps")]
        let along = step as f32 / STEPS as f32;
        let rest = 1.0 - along;
        let point = from.to_vec2() * (rest * rest)
            + control.to_vec2() * (2.0 * rest * along)
            + to.to_vec2() * (along * along);
        points.push(point.to_pos2());
    }
}

/// `Math.sign`: zero stays zero.
fn sign(value: f32) -> f32 {
    if value.abs() < f32::EPSILON {
        0.0
    } else {
        value.signum()
    }
}

/// A U-shaped route with the same radius at both bends, and its open arrowhead
/// (`drawSequenceRoute`).
pub(crate) fn draw_route(
    source_x: f32,
    target_x: f32,
    attachment_y: f32,
    lane_y: f32,
    corner_radius: f32,
) -> (Vec<Pos2>, [Pos2; 3], f32) {
    let dx = sign(target_x - source_x);
    let dy = sign(lane_y - attachment_y);
    let radius = corner_radius
        .min((target_x - source_x).abs() / 2.0)
        .min((lane_y - attachment_y).abs() / 2.0);
    let mut points = vec![
        pos2(source_x, attachment_y),
        pos2(source_x, lane_y - dy * radius),
    ];
    bend(
        &mut points,
        pos2(source_x, lane_y - dy * radius),
        pos2(source_x, lane_y),
        pos2(source_x + dx * radius, lane_y),
    );
    points.push(pos2(target_x - dx * radius, lane_y));
    bend(
        &mut points,
        pos2(target_x - dx * radius, lane_y),
        pos2(target_x, lane_y),
        pos2(target_x, lane_y - dy * radius),
    );
    points.push(pos2(target_x, attachment_y));
    let tip = pos2(target_x, attachment_y);
    let arrow = [
        pos2(target_x - 4.0, attachment_y + dy * 6.0),
        tip,
        pos2(target_x + 4.0, attachment_y + dy * 6.0),
    ];
    (points, arrow, radius)
}

fn lane_count(routes: &[Route], forward: bool) -> usize {
    routes
        .iter()
        .filter(|route| route.forward == forward)
        .map(|route| route.lane + 1)
        .max()
        .unwrap_or(0)
}

/// Lays the sequence out (`layoutSequence`).
#[expect(clippy::cast_precision_loss, reason = "lane counts are small")]
pub(crate) fn layout_sequence(input: &LayoutInput<'_>) -> SequenceLayout {
    let defaults = SequenceGeometry::default();
    let state_gap = distance(input.geometry.state_gap, defaults.state_gap);
    let row_spacer = distance(input.geometry.row_spacer, defaults.row_spacer);
    let corner_radius = distance(input.geometry.corner_radius, defaults.corner_radius);
    let (states, row_height) = place_states(input, state_gap);
    let index_of: HashMap<&str, usize> = input
        .states
        .iter()
        .enumerate()
        .map(|(index, id)| (id.as_str(), index))
        .collect();
    let mut routes: Vec<Route> = input
        .transitions
        .iter()
        .enumerate()
        .filter_map(|(at, transition)| {
            let from = *index_of.get(transition.from.as_str())?;
            let to = *index_of.get(transition.to.as_str())?;
            let named = transition
                .label
                .as_deref()
                .is_some_and(|label| !label.trim().is_empty());
            let label_size = if named {
                input
                    .measured
                    .labels
                    .get(&transition.id)
                    .copied()
                    .unwrap_or(Vec2::new(0.0, 22.0))
            } else {
                Vec2::ZERO
            };
            Some(Route {
                transition: at,
                forward: to >= from,
                source_x: states.get(from)?.x,
                target_x: states.get(to)?.x,
                label_x: 0.0,
                label_size,
                span: from.abs_diff(to),
                lane: 0,
                y: 0.0,
                label_y: 0.0,
                points: Vec::new(),
                arrow: [Pos2::ZERO; 3],
                radius: 0.0,
            })
        })
        .collect();
    routes.sort_by(|a, b| compare(a, b, input.transitions));
    attach_routes(&mut routes, &states, &index_of, input.transitions);
    for forward in [true, false] {
        let mut side: Vec<&mut Route> = routes
            .iter_mut()
            .filter(|route| route.forward == forward)
            .collect();
        pack_routes(&mut side);
    }
    let label_height = routes
        .iter()
        .map(|route| route.label_size.y)
        .fold(12.0, f32::max);
    let lane_pitch =
        distance(input.geometry.lane_pitch, defaults.lane_pitch).max(label_height + 4.0);
    let above = lane_count(&routes, true);
    let below = lane_count(&routes, false);
    let extent = |count: usize| {
        if count == 0 {
            0.0
        } else {
            row_spacer + label_height + (count - 1) as f32 * lane_pitch
        }
    };
    let row_y = 8.0 + extent(above);
    for route in &mut routes {
        let offset = row_spacer + label_height / 2.0 + route.lane as f32 * lane_pitch;
        let (y, attachment) = if route.forward {
            (row_y - offset, row_y)
        } else {
            (row_y + row_height + offset, row_y + row_height)
        };
        route.y = y;
        route.label_y = y - route.label_size.y / 2.0;
        let (points, arrow, radius) =
            draw_route(route.source_x, route.target_x, attachment, y, corner_radius);
        route.points = points;
        route.arrow = arrow;
        route.radius = radius;
    }
    let end = states.last().map_or(16.0, |last| last.x + last.width + 8.0);
    let width = routes
        .iter()
        .map(|route| route.label_x + route.label_size.x + 8.0)
        .fold(input.measured.viewport_width.max(end), f32::max);
    let height = row_y + if states.is_empty() { 0.0 } else { row_height } + extent(below) + 8.0;
    SequenceLayout {
        states,
        routes,
        width,
        height,
        row_y,
        row_height,
    }
}

#[cfg(test)]
#[expect(
    clippy::float_cmp,
    reason = "the reference vectors are exact pixel values"
)]
mod tests {
    //! The layout vectors of ui-components' `sequence-layout.test.ts`.

    use super::*;

    fn ids(count: usize) -> Vec<String> {
        (0..count).map(|id| id.to_string()).collect()
    }

    fn link(id: &str, from: usize, to: usize) -> StateMachineTransition {
        StateMachineTransition::new(id, from.to_string(), to.to_string()).label(id)
    }

    fn run(
        states: &[String],
        transitions: &[StateMachineTransition],
        measured: &Measured,
        size: SequenceSize,
        density: SequenceDensity,
        geometry: SequenceGeometry,
    ) -> SequenceLayout {
        layout_sequence(&LayoutInput {
            states,
            transitions,
            size,
            density,
            geometry,
            measured,
        })
    }

    fn plain(transitions: &[StateMachineTransition]) -> SequenceLayout {
        run(
            &ids(6),
            transitions,
            &Measured::default(),
            SequenceSize::Md,
            SequenceDensity::Default,
            SequenceGeometry::default(),
        )
    }

    fn route<'a>(
        layout: &'a SequenceLayout,
        transitions: &[StateMachineTransition],
        id: &str,
    ) -> &'a Route {
        layout
            .routes
            .iter()
            .find(|route| transitions[route.transition].id == id)
            .expect("the route is laid out")
    }

    #[test]
    fn rc_state_machine_view_4_6_sizes_independently_of_density() {
        let table = [
            (SequenceSize::Xs, [112.0, 28.0], [80.0, 24.0]),
            (SequenceSize::Sm, [128.0, 36.0], [96.0, 28.0]),
            (SequenceSize::Md, [144.0, 44.0], [112.0, 32.0]),
            (SequenceSize::Lg, [160.0, 52.0], [128.0, 36.0]),
            (SequenceSize::Xl, [176.0, 60.0], [144.0, 40.0]),
        ];
        let links = [link("forward", 0, 1), link("reverse", 1, 0)];
        for (size, normal, compact) in table {
            for density in [SequenceDensity::Default, SequenceDensity::Compact] {
                let [width, height] = if density == SequenceDensity::Compact {
                    compact
                } else {
                    normal
                };
                let layout = run(
                    &ids(6),
                    &links,
                    &Measured::default(),
                    size,
                    density,
                    SequenceGeometry::default(),
                );
                assert!(layout.states.iter().all(|state| state.width == width));
                assert_eq!(layout.row_height, height);
                for route in &layout.routes {
                    let edge = layout.row_y + if route.forward { 0.0 } else { height };
                    assert_eq!(route.points.last(), Some(&pos2(route.target_x, edge)));
                }
                let mut measured = Measured::default();
                measured.states.insert("0".into(), Vec2::new(360.0, 80.0));
                let layout = run(
                    &ids(6),
                    &[],
                    &measured,
                    size,
                    density,
                    SequenceGeometry::default(),
                );
                assert!(layout.states.iter().all(|state| state.width == 360.0));
                assert_eq!(layout.row_height, 80.0);
            }
        }
    }

    #[test]
    fn rc_state_machine_view_4_1_fixes_caller_order() {
        let empty = plain(&[]);
        let cyclic = plain(&[
            link("long", 0, 5),
            link("reverse", 5, 0),
            link("loop", 2, 2),
        ]);
        let xs: Vec<f32> = cyclic.states.iter().map(|state| state.x).collect();
        assert_eq!(xs, [8.0, 152.0, 296.0, 440.0, 584.0, 728.0]);
        assert_eq!(
            xs,
            empty.states.iter().map(|state| state.x).collect::<Vec<_>>()
        );
    }

    #[test]
    fn rc_state_machine_view_4_1_empty_single_compact_measured_and_filled() {
        let none = run(
            &[],
            &[],
            &Measured::default(),
            SequenceSize::Md,
            SequenceDensity::Default,
            SequenceGeometry::default(),
        );
        assert_eq!((none.width, none.height), (16.0, 16.0));
        let one = run(
            &ids(1),
            &[],
            &Measured::default(),
            SequenceSize::Md,
            SequenceDensity::Default,
            SequenceGeometry::default(),
        );
        assert_eq!((one.width, one.row_height), (160.0, 44.0));
        let compact = run(
            &ids(6),
            &[],
            &Measured::default(),
            SequenceSize::Md,
            SequenceDensity::Compact,
            SequenceGeometry::default(),
        );
        assert_eq!(compact.row_height, 32.0);
        let wide = Measured {
            viewport_width: 1216.0,
            ..Measured::default()
        };
        let filled = run(
            &ids(6),
            &[],
            &wide,
            SequenceSize::Md,
            SequenceDensity::Default,
            SequenceGeometry::default(),
        );
        assert_eq!(filled.states[0].width, 200.0);
    }

    #[test]
    fn rc_state_machine_view_4_2_short_spans_nearer_and_reverse_below() {
        let links = [
            link("long", 0, 5),
            link("short", 0, 1),
            link("back", 4, 0),
            link("loop", 2, 2),
        ];
        let layout = plain(&links);
        let at = |id| route(&layout, &links, id);
        assert!(at("loop").forward);
        assert!(at("loop").lane < at("short").lane);
        assert!(at("short").lane < at("long").lane);
        assert!(at("long").y < layout.row_y);
        assert!(at("back").y > layout.row_y + layout.row_height);
        assert!((at("loop").source_x - at("loop").target_x).abs() > 1.0);
    }

    #[test]
    fn rc_state_machine_view_4_2_shares_lanes_only_where_labels_fit() {
        let links = [link("a", 0, 1), link("b", 2, 3), link("c", 4, 5)];
        let normal = plain(&links);
        assert!(normal.routes.iter().all(|route| route.lane == 0));
        let mut measured = Measured::default();
        measured.labels.insert("a".into(), Vec2::new(800.0, 22.0));
        let wide = run(
            &ids(6),
            &links,
            &measured,
            SequenceSize::Md,
            SequenceDensity::Default,
            SequenceGeometry::default(),
        );
        assert_eq!(route(&wide, &links, "b").lane, 1);
        assert_eq!(route(&wide, &links, "c").lane, 1);
        let a = route(&wide, &links, "a");
        assert!(a.label_x >= 0.0);
        assert!(wide.width >= a.label_x + 800.0);
    }

    #[test]
    fn rc_state_machine_view_4_2_fans_parallel_routes_whatever_their_order() {
        let links = [
            link("x", 0, 1),
            link("y", 0, 1),
            link("reverse", 1, 0),
            StateMachineTransition::new("missing", "0", "unknown"),
        ];
        let layout = plain(&links);
        assert_eq!(layout.routes.len(), 3);
        let (x, y) = (route(&layout, &links, "x"), route(&layout, &links, "y"));
        assert_ne!(x.lane, y.lane);
        assert!((x.source_x - y.source_x).abs() > 1.0);
        assert!((x.target_x - y.target_x).abs() > 1.0);
        assert!(x.source_x < layout.states[0].x + layout.states[0].width);
        assert!(x.target_x > layout.states[1].x);
        assert!(!route(&layout, &links, "reverse").forward);
        let mut reversed = links.clone();
        reversed.reverse();
        let again = plain(&reversed);
        for id in ["x", "y", "reverse"] {
            let (first, second) = (route(&layout, &links, id), route(&again, &reversed, id));
            assert_eq!(
                (first.lane, first.source_x, first.target_x),
                (second.lane, second.source_x, second.target_x)
            );
        }
    }

    #[test]
    fn rc_state_machine_view_4_2_honors_geometry_and_equal_bends() {
        let links = [link("a", 0, 1), link("b", 0, 1)];
        let layout = plain(&links);
        let (a, b) = (route(&layout, &links, "a"), route(&layout, &links, "b"));
        assert_eq!((a.y - b.y).abs(), 26.0);
        assert_eq!(layout.row_y - (a.label_y + a.label_size.y), 15.0);
        assert!(layout.routes.iter().all(|route| route.radius == 10.0));
        let flat_links = [link("short", 0, 0)];
        let flat = run(
            &ids(6),
            &flat_links,
            &Measured::default(),
            SequenceSize::Md,
            SequenceDensity::Default,
            SequenceGeometry {
                lane_pitch: 0.0,
                row_spacer: 0.0,
                corner_radius: 1000.0,
                state_gap: 5.0,
            },
        );
        let short = route(&flat, &flat_links, "short");
        assert!(short.radius <= (short.source_x - short.target_x).abs() / 2.0);
        assert!(short.radius <= (short.y - flat.row_y).abs() / 2.0);
        assert_eq!(
            flat.states[1].x - flat.states[0].x - flat.states[0].width,
            5.0
        );
        let odd = run(
            &ids(6),
            &links,
            &Measured::default(),
            SequenceSize::Md,
            SequenceDensity::Default,
            SequenceGeometry {
                lane_pitch: f32::NAN,
                row_spacer: -1.0,
                corner_radius: 10.0,
                state_gap: f32::INFINITY,
            },
        );
        let (a, b) = (route(&odd, &links, "a"), route(&odd, &links, "b"));
        assert_eq!((a.y - b.y).abs(), 26.0);
        assert_eq!(odd.row_y - (a.label_y + a.label_size.y), 15.0);
        assert_eq!(odd.states[1].x, 152.0);
    }

    #[test]
    fn rc_state_machine_view_4_2_breaks_ties_by_code_point() {
        let links = [link("a", 0, 1), link("\u{e4}", 0, 1), link("B", 0, 1)];
        let layout = plain(&links);
        let order: Vec<(&str, usize)> = layout
            .routes
            .iter()
            .map(|route| (links[route.transition].id.as_str(), route.lane))
            .collect();
        assert_eq!(order, [("B", 0), ("a", 1), ("\u{e4}", 2)]);
    }

    #[test]
    fn rc_state_machine_view_4_4_meets_boundaries_with_open_arrows() {
        let links = [
            link("forward", 0, 1),
            link("reverse", 1, 0),
            link("loop", 2, 2),
        ];
        for density in [SequenceDensity::Default, SequenceDensity::Compact] {
            let layout = run(
                &ids(6),
                &links,
                &Measured::default(),
                SequenceSize::Md,
                density,
                SequenceGeometry::default(),
            );
            for route in &layout.routes {
                let (edge, tip) = if route.forward {
                    (layout.row_y, -6.0)
                } else {
                    (layout.row_y + layout.row_height, 6.0)
                };
                assert_eq!(route.points.first(), Some(&pos2(route.source_x, edge)));
                assert_eq!(route.points.last(), Some(&pos2(route.target_x, edge)));
                assert_eq!(
                    route.arrow,
                    [
                        pos2(route.target_x - 4.0, edge + tip),
                        pos2(route.target_x, edge),
                        pos2(route.target_x + 4.0, edge + tip),
                    ]
                );
            }
        }
    }

    #[test]
    fn rc_state_machine_view_4_2_nests_shared_attachments() {
        let links = [
            link("inner", 0, 1),
            link("outer", 0, 1),
            link("long", 0, 5),
            link("return-inner", 5, 0),
            link("return-outer", 5, 0),
            link("loop-inner", 0, 0),
            link("loop-outer", 0, 0),
        ];
        let layout = plain(&links);
        let at = |id| route(&layout, &links, id);
        assert!(at("inner").source_x > at("outer").source_x);
        assert!(at("inner").target_x < at("outer").target_x);
        assert!(at("outer").source_x > at("long").source_x);
        assert!(at("loop-inner").source_x < at("loop-outer").source_x);
        assert!(at("loop-inner").target_x > at("loop-outer").target_x);
        assert!(at("loop-outer").source_x < at("long").source_x);
        assert!(at("return-inner").source_x < at("return-outer").source_x);
        assert!(at("return-inner").target_x > at("return-outer").target_x);
    }

    #[test]
    fn rc_state_machine_view_4_2_grows_lanes_for_tall_labels() {
        let links = [link("a", 0, 1), link("b", 0, 1), link("reverse", 4, 0)];
        let mut measured = Measured::default();
        measured.labels.insert("a".into(), Vec2::new(200.0, 80.0));
        let layout = run(
            &ids(6),
            &links,
            &measured,
            SequenceSize::Md,
            SequenceDensity::Default,
            SequenceGeometry::default(),
        );
        let (a, b) = (route(&layout, &links, "a"), route(&layout, &links, "b"));
        assert_eq!((a.y - b.y).abs(), 84.0);
        assert!(layout.routes.iter().all(|route| route.label_y >= 0.0));
        assert!(
            layout
                .routes
                .iter()
                .all(|route| route.label_y + route.label_size.y < layout.height)
        );
    }
}
