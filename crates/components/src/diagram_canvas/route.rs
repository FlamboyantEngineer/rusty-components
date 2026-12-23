//! Edge routes between node boxes: straight, orthogonal or curved, with an arrowhead at the target
//! and the middle of the path for the label (`edge-route.ts`, `edge-anchors.ts`,
//! `orthogonal-route.ts`; RC-DIAGRAM-CANVAS-2).

use egui::{Pos2, Rect, Vec2, pos2, vec2};

/// The side of a node a port sits on (`DiagramPortSide`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub enum DiagramPortSide {
    /// The top edge.
    Top,
    /// The right edge.
    Right,
    /// The bottom edge.
    Bottom,
    /// The left edge.
    Left,
}

impl DiagramPortSide {
    /// The side's name: `top`, `right`, `bottom` or `left` (`data-side`).
    pub fn name(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Right => "right",
            Self::Bottom => "bottom",
            Self::Left => "left",
        }
    }

    /// The outward direction of the side.
    fn normal(self) -> Vec2 {
        match self {
            Self::Top => vec2(0.0, -1.0),
            Self::Right => vec2(1.0, 0.0),
            Self::Bottom => vec2(0.0, 1.0),
            Self::Left => vec2(-1.0, 0.0),
        }
    }
}

/// How an edge runs between its ends (`DiagramEdgeRouting`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DiagramEdgeRouting {
    /// A straight line between the boxes.
    Straight,
    /// Horizontal and vertical runs.
    Orthogonal,
    /// A curve out of each side.
    #[default]
    Bezier,
}

impl DiagramEdgeRouting {
    /// The routing's name: `straight`, `orthogonal` or `bezier` (`data-routing`).
    pub fn name(self) -> &'static str {
        match self {
            Self::Straight => "straight",
            Self::Orthogonal => "orthogonal",
            Self::Bezier => "bezier",
        }
    }
}

/// A port's side and its place along it, from 0 (top or left) to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PortPlace {
    /// The side.
    pub side: DiagramPortSide,
    /// The place along the side.
    pub position: f32,
}

/// One end of an edge: the box it leaves or reaches, and the port it uses there, if any
/// (`DiagramEdgeEnd`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiagramEdgeEnd {
    /// The node's box, in diagram points.
    pub rect: Rect,
    /// The port, if the edge uses one.
    pub port: Option<PortPlace>,
}

impl DiagramEdgeEnd {
    /// An end on the box itself.
    pub fn of(rect: Rect) -> Self {
        Self { rect, port: None }
    }

    /// The end, with a box that has no finite place counted as an empty one at the origin.
    fn placed(self) -> Self {
        let rect = if self.rect.is_finite() {
            self.rect
        } else {
            Rect::from_min_max(Pos2::ZERO, Pos2::ZERO)
        };
        Self { rect, ..self }
    }

    /// An end on a port of the box.
    pub fn port(rect: Rect, side: DiagramPortSide, position: f32) -> Self {
        Self {
            rect,
            port: Some(PortPlace { side, position }),
        }
    }
}

/// One step of a path after its start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RouteSegment {
    /// A line to the point.
    Line(Pos2),
    /// A cubic curve through two control points to the last.
    Cubic(Pos2, Pos2, Pos2),
}

/// An edge's geometry (`DiagramRoute`).
#[derive(Clone, Debug, PartialEq)]
pub struct DiagramRoute {
    /// Where the path starts.
    pub start: Pos2,
    /// The path's steps.
    pub segments: Vec<RouteSegment>,
    /// A closed arrowhead whose tip (the first point) is the target end.
    pub arrow: [Pos2; 3],
    /// Where the edge's label goes: the middle of the path.
    pub label: Pos2,
}

fn round(value: f32) -> f32 {
    (value * 100.0).round() / 100.0
}

fn format_point(point: Pos2) -> String {
    format!("{} {}", round(point.x), round(point.y))
}

impl DiagramRoute {
    /// The path as SVG path data, as ui-components writes it.
    pub fn svg_path(&self) -> String {
        let mut path = format!("M {}", format_point(self.start));
        for segment in &self.segments {
            match segment {
                RouteSegment::Line(to) => {
                    path.push_str(" L ");
                    path.push_str(&format_point(*to));
                }
                RouteSegment::Cubic(a, b, to) => {
                    for point in [a, b, to] {
                        path.push_str(if point == a { " C " } else { " " });
                        path.push_str(&format_point(*point));
                    }
                }
            }
        }
        path
    }

    /// The arrowhead as SVG path data.
    pub fn svg_arrow(&self) -> String {
        let [tip, a, b] = self.arrow;
        format!(
            "M {} L {} L {} Z",
            format_point(tip),
            format_point(a),
            format_point(b)
        )
    }

    /// The path as a polyline, each curve flattened into `steps` lines.
    pub fn points(&self, steps: usize) -> Vec<Pos2> {
        let mut points = vec![self.start];
        let mut at = self.start;
        for segment in &self.segments {
            match *segment {
                RouteSegment::Line(to) => {
                    points.push(to);
                    at = to;
                }
                RouteSegment::Cubic(a, b, to) => {
                    for index in 1..=steps.max(1) {
                        let t = index as f32 / steps.max(1) as f32;
                        let u = 1.0 - t;
                        let point = at.to_vec2() * (u * u * u)
                            + a.to_vec2() * (3.0 * u * u * t)
                            + b.to_vec2() * (3.0 * u * t * t)
                            + to.to_vec2() * (t * t * t);
                        points.push(point.to_pos2());
                    }
                    at = to;
                }
            }
        }
        points
    }

    /// The last point of the path, the target end.
    pub fn end(&self) -> Pos2 {
        match self.segments.last() {
            Some(RouteSegment::Line(to) | RouteSegment::Cubic(_, _, to)) => *to,
            None => self.start,
        }
    }
}

const ARROW_LENGTH: f32 = 8.0;
const ARROW_HALF_WIDTH: f32 = 4.0;
const LOOP_HEIGHT: f32 = 48.0;
/// How far a spread end stays from the corners of its box.
const CORNER_INSET: f32 = 4.0;
/// How far an orthogonal detour runs outside the boxes.
const GAP: f32 = 20.0;

fn normalize(vector: Vec2) -> Vec2 {
    let size = vector.length();
    if size == 0.0 {
        vec2(1.0, 0.0)
    } else {
        vector / size
    }
}

/// The right-hand perpendicular of the direction from `from` to `to` (y grows downward).
fn right_hand(from: Pos2, to: Pos2) -> Vec2 {
    let direction = normalize(to - from);
    vec2(-direction.y, direction.x)
}

fn arrow(tip: Pos2, direction: Vec2) -> [Pos2; 3] {
    let unit = normalize(direction);
    let base = tip - unit * ARROW_LENGTH;
    let side = vec2(-unit.y, unit.x);
    [
        tip,
        base + side * ARROW_HALF_WIDTH,
        base - side * ARROW_HALF_WIDTH,
    ]
}

fn sign(value: f32) -> f32 {
    if value > 0.0 {
        1.0
    } else if value < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// Fits a parallel edge's offset within `reach` of the middle: unchanged up to half the room, then
/// easing toward the corner inset without passing it.
fn fit_offset(offset: f32, reach: f32) -> f32 {
    let knee = (reach - CORNER_INSET) / 2.0;
    if knee <= 0.0 {
        return 0.0;
    }
    let size = offset.abs();
    if size <= knee {
        return offset;
    }
    sign(offset) * (knee + knee * ((size - knee) / knee).tanh())
}

/// The point of a port on its box (`resolvePortPoint`).
pub fn port_point(rect: Rect, port: PortPlace) -> Pos2 {
    // A place that is not a number is the middle.
    let position = if port.position.is_finite() {
        port.position
    } else {
        0.5
    };
    let along = rect.min + rect.size() * position;
    match port.side {
        DiagramPortSide::Top => pos2(along.x, rect.top()),
        DiagramPortSide::Bottom => pos2(along.x, rect.bottom()),
        DiagramPortSide::Left => pos2(rect.left(), along.y),
        DiagramPortSide::Right => pos2(rect.right(), along.y),
    }
}

/// The side of `from` that faces `to`: on the axis with the wider gap between the boxes.
fn facing_side(from: Rect, to: Rect) -> DiagramPortSide {
    let delta = to.center() - from.center();
    let horizontal = delta.x.abs() - f32::midpoint(from.width(), to.width());
    let vertical = delta.y.abs() - f32::midpoint(from.height(), to.height());
    if horizontal >= vertical {
        if delta.x >= 0.0 {
            DiagramPortSide::Right
        } else {
            DiagramPortSide::Left
        }
    } else if delta.y >= 0.0 {
        DiagramPortSide::Bottom
    } else {
        DiagramPortSide::Top
    }
}

/// Where the ray from `origin`, inside the box, along `direction` leaves the box.
fn exit_point(rect: Rect, origin: Pos2, direction: Vec2) -> Pos2 {
    let reach = |start: f32, size: f32, at: f32, toward: f32| {
        if toward > 0.0 {
            (start + size - at) / toward
        } else if toward < 0.0 {
            (start - at) / toward
        } else {
            f32::INFINITY
        }
    };
    let scale = reach(rect.left(), rect.width(), origin.x, direction.x).min(reach(
        rect.top(),
        rect.height(),
        origin.y,
        direction.y,
    ));
    if scale.is_finite() {
        origin + direction * scale.max(0.0)
    } else {
        origin
    }
}

/// One end of a route: its point, the outward direction of its side (none on a straight line) and
/// how far it slid along its side for a parallel edge.
#[derive(Clone, Copy, Debug)]
struct Anchor {
    point: Pos2,
    normal: Option<Vec2>,
    slide: f32,
}

fn port_anchor(end: &DiagramEdgeEnd) -> Option<Anchor> {
    end.port.map(|port| Anchor {
        point: port_point(end.rect, port),
        normal: Some(port.side.normal()),
        slide: 0.0,
    })
}

fn straight_anchors(source: &DiagramEdgeEnd, target: &DiagramEdgeEnd, offset: f32) -> [Anchor; 2] {
    let source_port = port_anchor(source);
    let target_port = port_anchor(target);
    let from = source_port.map_or(source.rect.center(), |anchor| anchor.point);
    let to = target_port.map_or(target.rect.center(), |anchor| anchor.point);
    let shift = right_hand(from, to);
    let direction = normalize(to - from);
    let shifted = |end: &DiagramEdgeEnd, outward: Vec2| {
        let half = f32::midpoint(
            shift.x.abs() * end.rect.width(),
            shift.y.abs() * end.rect.height(),
        );
        let origin = end.rect.center() + shift * fit_offset(offset, half);
        Anchor {
            point: exit_point(end.rect, origin, outward),
            normal: None,
            slide: 0.0,
        }
    };
    [
        source_port.unwrap_or_else(|| shifted(source, direction)),
        target_port.unwrap_or_else(|| shifted(target, -direction)),
    ]
}

fn side_anchor(end: &DiagramEdgeEnd, other: &DiagramEdgeEnd) -> Anchor {
    let facing = facing_side(end.rect, other.rect);
    Anchor {
        point: port_point(
            end.rect,
            PortPlace {
                side: facing,
                position: 0.5,
            },
        ),
        normal: Some(facing.normal()),
        slide: 0.0,
    }
}

fn side_anchors(source: &DiagramEdgeEnd, target: &DiagramEdgeEnd, offset: f32) -> [Anchor; 2] {
    let from = port_anchor(source).unwrap_or_else(|| side_anchor(source, target));
    let to = port_anchor(target).unwrap_or_else(|| side_anchor(target, source));
    let shift = right_hand(from.point, to.point);
    let slide = |anchor: Anchor, end: &DiagramEdgeEnd| {
        let Some(normal) = anchor.normal else {
            return anchor;
        };
        if end.port.is_some() || offset == 0.0 {
            return anchor;
        }
        let across = normal.x == 0.0;
        let or_one = |value: f32| if value == 0.0 { 1.0 } else { sign(value) };
        let along = if across {
            vec2(or_one(shift.x), 0.0)
        } else {
            vec2(0.0, or_one(shift.y))
        };
        let reach = if across {
            end.rect.width()
        } else {
            end.rect.height()
        } / 2.0;
        let slide = fit_offset(offset, reach);
        Anchor {
            point: anchor.point + along * slide,
            slide,
            ..anchor
        }
    };
    [slide(from, source), slide(to, target)]
}

fn curve(from: Pos2, controls: [Pos2; 2], to: Pos2) -> DiagramRoute {
    let [a, b] = controls;
    DiagramRoute {
        start: from,
        segments: vec![RouteSegment::Cubic(a, b, to)],
        arrow: arrow(to, to - b),
        label: ((from.to_vec2() + a.to_vec2() * 3.0 + b.to_vec2() * 3.0 + to.to_vec2()) / 8.0)
            .to_pos2(),
    }
}

/// A curve out of each side; a parallel edge whose ends could not slide its whole offset bends
/// through a middle point moved to the right of travel by the rest.
fn route_bezier([from, to]: [Anchor; 2], offset: f32) -> DiagramRoute {
    let reach = 24.0_f32.max((to.point - from.point).length() * 0.4);
    let from_normal = from
        .normal
        .unwrap_or_else(|| normalize(to.point - from.point));
    let to_normal = to
        .normal
        .unwrap_or_else(|| normalize(from.point - to.point));
    let from_control = from.point + from_normal * reach;
    let to_control = to.point + to_normal * reach;
    let spare = offset - f32::midpoint(from.slide, to.slide);
    if spare.abs() < 0.01 {
        return curve(from.point, [from_control, to_control], to.point);
    }
    let direction = normalize(to.point - from.point);
    let middle =
        from.point + (to.point - from.point) * 0.5 + right_hand(from.point, to.point) * spare;
    let half = reach / 2.0;
    let first = curve(
        from.point,
        [from_control, middle - direction * half],
        middle,
    );
    let second = curve(middle, [middle + direction * half, to_control], to.point);
    DiagramRoute {
        start: first.start,
        segments: [first.segments, second.segments].concat(),
        arrow: second.arrow,
        label: middle,
    }
}

/// A loop from the top of a box back to it; further loops reach higher and wider by their offset.
fn route_loop(rect: Rect, offset: f32) -> DiagramRoute {
    let middle = rect.center();
    let spread = (rect.width() / 4.0).min(16.0);
    let from = pos2(middle.x - spread, rect.top());
    let to = pos2(middle.x + spread, rect.top());
    let grow = offset.abs();
    let width = spread * 2.5 + grow / 2.0;
    let top = rect.top() - LOOP_HEIGHT - grow;
    curve(
        from,
        [pos2(middle.x - width, top), pos2(middle.x + width, top)],
        to,
    )
}

/// Drops repeated points and points in the middle of a straight run.
fn simplify(points: &[Pos2]) -> Vec<Pos2> {
    let distinct: Vec<Pos2> = points
        .iter()
        .enumerate()
        .filter(|&(index, point)| {
            index
                .checked_sub(1)
                .and_then(|before| points.get(before))
                .is_none_or(|before| (*point - *before).length() > 1e-6)
        })
        .map(|(_, point)| *point)
        .collect();
    distinct
        .iter()
        .enumerate()
        .filter(|(index, point)| {
            let (Some(before), Some(after)) = (
                index.checked_sub(1).and_then(|i| distinct.get(i)),
                distinct.get(index + 1),
            ) else {
                return true;
            };
            let inbound = **point - *before;
            let outbound = *after - **point;
            let cross = inbound.x * outbound.y - inbound.y * outbound.x;
            let dot = inbound.dot(outbound);
            cross.abs() > 1e-6 || dot < 0.0
        })
        .map(|(_, point)| *point)
        .collect()
}

/// The point halfway along a polyline.
fn polyline_middle(points: &[Pos2]) -> Pos2 {
    let total: f32 = points
        .array_windows()
        .map(|&[first, second]| (second - first).length())
        .sum();
    let mut remaining = total / 2.0;
    for &[first, second] in points.array_windows() {
        let size = (second - first).length();
        if remaining <= size && size > 0.0 {
            return first + (second - first) * (remaining / size);
        }
        remaining -= size;
    }
    points.first().copied().unwrap_or(Pos2::ZERO)
}

fn route_polyline(points: &[Pos2]) -> DiagramRoute {
    let simple = simplify(points);
    let start = simple.first().copied().unwrap_or(Pos2::ZERO);
    let last = simple.last().copied().unwrap_or(start);
    let before = simple
        .len()
        .checked_sub(2)
        .and_then(|index| simple.get(index))
        .copied()
        .unwrap_or(start);
    DiagramRoute {
        start,
        segments: simple
            .iter()
            .skip(1)
            .map(|point| RouteSegment::Line(*point))
            .collect(),
        arrow: arrow(last, last - before),
        label: polyline_middle(&simple),
    }
}

/// The geometry of an edge between two boxes: its path, an arrowhead at the target and the middle
/// of the path for its label (`routeDiagramEdge`). `offset` shifts it to the right of travel so
/// edges between the same two nodes stay apart.
pub fn route_diagram_edge(
    source: &DiagramEdgeEnd,
    target: &DiagramEdgeEnd,
    routing: DiagramEdgeRouting,
    offset: f32,
) -> DiagramRoute {
    let [source, target] = &[source.placed(), target.placed()];
    let offset = if offset.is_finite() { offset } else { 0.0 };
    if source.port.is_none() && target.port.is_none() && source.rect == target.rect {
        return route_loop(source.rect, offset);
    }
    match routing {
        DiagramEdgeRouting::Straight => {
            let [from, to] = straight_anchors(source, target, offset);
            let mut route = route_polyline(&[from.point, to.point]);
            if source.port.is_some() && target.port.is_some() && offset != 0.0 {
                route.label += right_hand(from.point, to.point) * offset;
            }
            route
        }
        DiagramEdgeRouting::Bezier => route_bezier(side_anchors(source, target, offset), offset),
        DiagramEdgeRouting::Orthogonal => {
            let [from, to] = side_anchors(source, target, offset);
            let mut points = vec![from.point];
            points.extend(orthogonal_corners(
                End {
                    point: from.point,
                    normal: from.normal.unwrap_or(vec2(1.0, 0.0)),
                },
                End {
                    point: to.point,
                    normal: to.normal.unwrap_or(vec2(-1.0, 0.0)),
                },
                [source.rect, target.rect],
                offset,
            ));
            points.push(to.point);
            route_polyline(&points)
        }
    }
}

/// One end of an orthogonal route: its point and the outward direction of the side it leaves.
#[derive(Clone, Copy, Debug)]
struct End {
    point: Pos2,
    normal: Vec2,
}

fn step(point: Pos2, normal: Vec2) -> Pos2 {
    point + normal * GAP
}

fn swap_point(point: Pos2) -> Pos2 {
    pos2(point.y, point.x)
}

fn swap_end(end: End) -> End {
    End {
        point: swap_point(end.point),
        normal: vec2(end.normal.y, end.normal.x),
    }
}

fn swap_rect(rect: Rect) -> Rect {
    Rect::from_min_size(swap_point(rect.min), vec2(rect.height(), rect.width()))
}

fn is_horizontal(normal: Vec2) -> bool {
    normal.y == 0.0
}

/// Whether a horizontal or vertical segment runs through the inside of a box.
fn crosses_box(a: Pos2, b: Pos2, rect: Rect) -> bool {
    let margin = 1e-6;
    a.x.min(b.x) < rect.right() - margin
        && a.x.max(b.x) > rect.left() + margin
        && a.y.min(b.y) < rect.bottom() - margin
        && a.y.max(b.y) > rect.top() + margin
}

/// How many times a polyline runs through the boxes, and its length.
fn measure(points: &[Pos2], boxes: [Rect; 2]) -> (usize, f32) {
    let mut crossings = 0;
    let mut size = 0.0;
    for &[first, second] in points.array_windows() {
        crossings += boxes
            .iter()
            .filter(|rect| crosses_box(first, second, **rect))
            .count();
        size += (second - first).length();
    }
    (crossings, size)
}

/// Which way a parallel edge moves its free runs: its offset, signed by its direction of travel.
fn find_turn(from: End, to: End, shift: f32) -> f32 {
    let delta = to.point - from.point;
    let direction = if sign(delta.x) != 0.0 {
        sign(delta.x)
    } else if sign(delta.y) != 0.0 {
        sign(delta.y)
    } else {
        1.0
    };
    shift * direction
}

/// The ways around for ends on horizontal sides: over lanes, and past both boxes on a shared side.
fn list_detours(from: End, to: End, boxes: [Rect; 2], shift: f32) -> Vec<Vec<Pos2>> {
    let turn = find_turn(from, to, shift);
    let start = step(from.point, from.normal);
    let end = step(to.point, to.normal);
    let (upper, lower) = if boxes[1].top() < boxes[0].top() {
        (boxes[1], boxes[0])
    } else {
        (boxes[0], boxes[1])
    };
    let lanes = [
        f32::midpoint(from.point.y, to.point.y),
        f32::midpoint(upper.bottom(), lower.top()),
        upper.top().min(lower.top()) - GAP,
        upper.bottom().max(lower.bottom()) + GAP,
    ];
    let mut detours: Vec<Vec<Pos2>> = lanes
        .iter()
        .map(|lane| {
            let y = lane + turn;
            vec![start, pos2(start.x, y), pos2(end.x, y), end]
        })
        .collect();
    let side = from.normal.x;
    // Normals are unit axis vectors, so their parts are exactly -1, 0 or 1.
    if (side - to.normal.x).abs() < 0.5 {
        let edges = boxes.map(|rect| {
            if side > 0.0 {
                rect.right()
            } else {
                rect.left()
            }
        });
        let x = if side > 0.0 {
            edges[0].max(edges[1]) + GAP
        } else {
            edges[0].min(edges[1]) - GAP
        } + turn;
        detours.push(vec![pos2(x, from.point.y), pos2(x, to.point.y)]);
    }
    detours
}

/// The corners between ends on horizontal sides: a mid run when they face each other, else a
/// detour that clears both boxes where one does.
fn level_corners(from: End, to: End, boxes: [Rect; 2], shift: f32) -> Vec<Pos2> {
    let ahead = (step(to.point, to.normal).x - step(from.point, from.normal).x) * from.normal.x;
    if ahead >= 0.0 && (from.normal.x - to.normal.x).abs() > 0.5 {
        let turn = find_turn(from, to, shift);
        if turn != 0.0 && (from.point.y - to.point.y).abs() < 1e-6 {
            let lane = from.point.y + turn;
            let start = step(from.point, from.normal);
            let end = step(to.point, to.normal);
            return vec![start, pos2(start.x, lane), pos2(end.x, lane), end];
        }
        let middle_x = f32::midpoint(from.point.x, to.point.x) + turn;
        return vec![pos2(middle_x, from.point.y), pos2(middle_x, to.point.y)];
    }
    let scored: Vec<(Vec<Pos2>, usize, f32)> = list_detours(from, to, boxes, shift)
        .into_iter()
        .map(|corners| {
            let mut path = vec![from.point];
            path.extend(&corners);
            path.push(to.point);
            let (crossings, size) = measure(&path, boxes);
            (corners, crossings, size)
        })
        .collect();
    if scored
        .first()
        .is_some_and(|(_, crossings, _)| *crossings == 0)
    {
        return scored[0].0.clone();
    }
    let mut chosen = &scored[0];
    for option in scored.get(1..).unwrap_or_default() {
        if option.1 < chosen.1 || (option.1 == chosen.1 && option.2 < chosen.2) {
            chosen = option;
        }
    }
    chosen.0.clone()
}

/// The single corner between ends on crossing sides, or, for a parallel edge, a notch of its turn's
/// size there.
fn crossing_corners(from: End, to: End, shift: f32) -> Vec<Pos2> {
    let a = from.normal;
    let b = to.normal;
    let turn = find_turn(from, to, shift);
    let room = (to.point.x - from.point.x)
        .abs()
        .min((to.point.y - from.point.y).abs());
    let size = turn.abs().min(room / 2.0);
    let toward = sign(turn) * size;
    if is_horizontal(a) {
        let x = to.point.x + toward * a.x;
        let y = from.point.y - size * b.y;
        return vec![pos2(x, from.point.y), pos2(x, y), pos2(to.point.x, y)];
    }
    let y = to.point.y + toward * a.y;
    let x = from.point.x - size * b.x;
    vec![pos2(from.point.x, y), pos2(x, y), pos2(x, to.point.y)]
}

/// The corners of an orthogonal route between two ends that leave the sides of their boxes.
fn orthogonal_corners(from: End, to: End, boxes: [Rect; 2], shift: f32) -> Vec<Pos2> {
    let a = from.normal;
    let b = to.normal;
    if is_horizontal(a) && is_horizontal(b) {
        return level_corners(from, to, boxes, shift);
    }
    if !is_horizontal(a) && !is_horizontal(b) {
        let swapped = boxes.map(swap_rect);
        return level_corners(swap_end(from), swap_end(to), swapped, shift)
            .into_iter()
            .map(swap_point)
            .collect();
    }
    let corner = if is_horizontal(a) {
        pos2(to.point.x, from.point.y)
    } else {
        pos2(from.point.x, to.point.y)
    };
    let fits = (corner - from.point).dot(a) > 0.0 && (corner - to.point).dot(b) > 0.0;
    if fits {
        return crossing_corners(from, to, shift);
    }
    let start = step(from.point, a);
    let end = step(to.point, b);
    if is_horizontal(a) {
        vec![start, pos2(start.x, end.y), end]
    } else {
        vec![start, pos2(end.x, start.y), end]
    }
}
