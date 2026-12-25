//! Stroking and filling flattened glyph paths: the 24 by 24 view box mapped onto a rect, round
//! caps and joins as the glyphs' SVG draws them, dashes and fills.

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2};

/// The glyphs' 24 by 24 view box, mapped onto the largest square centered in a rect.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ViewBox {
    /// Where the view box's origin lands.
    pub origin: Pos2,
    /// Screen points per view box unit.
    pub scale: f32,
    /// A turn about the view box's center, clockwise.
    pub rotation: egui::emath::Rot2,
}

impl ViewBox {
    pub fn new(rect: Rect) -> Self {
        let side = rect.width().min(rect.height());
        Self {
            origin: rect.center() - Vec2::splat(side / 2.0),
            scale: side / 24.0,
            rotation: egui::emath::Rot2::IDENTITY,
        }
    }

    /// The same view box turned clockwise by `turns` of a full turn about its center.
    pub fn turned(mut self, turns: f32) -> Self {
        self.rotation = egui::emath::Rot2::from_angle(turns * std::f32::consts::TAU);
        self
    }

    /// A view box point on the screen.
    pub fn point(self, point: Pos2) -> Pos2 {
        let center = self.origin + Vec2::splat(12.0 * self.scale);
        center + self.rotation * ((point.to_vec2() - Vec2::splat(12.0)) * self.scale)
    }

    pub fn points(self, points: &[Pos2]) -> Vec<Pos2> {
        points.iter().map(|point| self.point(*point)).collect()
    }

    /// A view box length on the screen.
    pub fn width(self, width: f32) -> f32 {
        width * self.scale
    }

    /// A view box rect on the screen (unturned view boxes only).
    pub fn rect(self, rect: Rect) -> Rect {
        Rect::from_min_max(self.point(rect.min), self.point(rect.max))
    }
}

/// Strokes a polyline `width` wide; `round` adds the round caps of an open one. A polyline that
/// spans less than its own width (a lone dot: the point of a question mark) is drawn as a dot.
pub(crate) fn polyline(
    painter: &Painter,
    points: &[Pos2],
    closed: bool,
    width: f32,
    color: Color32,
    round: bool,
) {
    if points.len() < 2 || width <= 0.0 || color.a() == 0 {
        return;
    }
    let extent = Rect::from_points(points).size();
    if extent.x < width * 0.67 && extent.y < width * 0.67 {
        painter.circle_filled(Rect::from_points(points).center(), width * 0.6, color);
        return;
    }
    let stroke = Stroke::new(width, color);
    if closed {
        painter.add(Shape::closed_line(points.to_vec(), stroke));
        return;
    }
    painter.add(Shape::line(points.to_vec(), stroke));
    // Round caps, as the SVG's round line caps; a translucent line keeps butt ends, where a cap
    // would darken the overlap.
    if round && color.is_opaque() {
        for point in [points.first(), points.last()]
            .into_iter()
            .flatten()
            .copied()
        {
            painter.circle_filled(point, width / 2.0, color);
        }
    }
}

/// Strokes a dashed polyline: `dashes` holds dash and gap lengths in turn (repeated once when
/// odd, as SVG does), starting `offset` into the pattern. Each dash has round caps, so a dash of
/// length zero is a dot.
pub(crate) fn dashed(
    painter: &Painter,
    points: &[Pos2],
    closed: bool,
    dashes: &[f32],
    offset: f32,
    width: f32,
    color: Color32,
) {
    let mut pattern = dashes.to_vec();
    if pattern.len() % 2 == 1 {
        pattern.extend_from_slice(dashes);
    }
    let period: f32 = pattern.iter().sum();
    if period <= 0.0 || points.len() < 2 {
        return;
    }
    let mut line = points.to_vec();
    if closed && let Some(&first) = points.first() {
        line.push(first);
    }
    let length = polyline_length(&line);
    // Where the pattern starts: `offset` into it, so the first entry begins at -offset.
    let mut at = -offset.rem_euclid(period);
    let mut index = 0;
    while at < length {
        let Some(&size) = pattern.get(index % pattern.len()) else {
            return;
        };
        if index % 2 == 0 && at + size >= 0.0 {
            let run = sub_polyline(&line, at.max(0.0), (at + size).min(length));
            polyline(painter, &run, false, width, color, true);
            if let &[first, second] = run.as_slice()
                && first == second
            {
                painter.circle_filled(first, width / 2.0, color);
            }
        }
        at += size;
        index += 1;
    }
}

/// Fills a polygon, closing it as SVG fills an open subpath. The glyphs fill only convex shapes:
/// rounded tiles, pads, pins and arrowheads.
pub(crate) fn fill(painter: &Painter, points: &[Pos2], color: Color32) {
    if points.len() < 3 {
        return;
    }
    let mut polygon = points.to_vec();
    if polygon.first() == polygon.last() {
        polygon.pop();
    }
    painter.add(Shape::convex_polygon(polygon, color, Stroke::NONE));
}

/// Fills a shape by its `triangles`, corners among `points` ([`ears`]).
pub(crate) fn triangles(
    painter: &Painter,
    points: &[Pos2],
    triangles: &[[u32; 3]],
    color: Color32,
) {
    let mut mesh = egui::Mesh::default();
    for point in points {
        mesh.colored_vertex(*point, color);
    }
    for &[a, b, c] in triangles {
        mesh.add_triangle(a, b, c);
    }
    painter.add(Shape::mesh(mesh));
}

/// The triangles that fill the polygon `points`, by clipping its ears: a corner whose triangle
/// holds no other corner is cut off until none is left.
pub(crate) fn ears(points: &[Pos2]) -> Vec<[u32; 3]> {
    let twice = |a: Pos2, b: Pos2, c: Pos2| (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    let next = points.iter().cycle().skip(1);
    let outline: f32 = points
        .iter()
        .zip(next)
        .map(|(a, b)| a.x * b.y - a.y * b.x)
        .sum();
    let turn = outline.signum();
    let mut left: Vec<(u32, Pos2)> = (0..).zip(points.iter().copied()).collect();
    let mut found = Vec::new();
    while left.len() >= 3 {
        let count = left.len();
        let corner = |at: usize| {
            let before = left.get((at + count - 1) % count)?;
            Some((*before, *left.get(at)?, *left.get((at + 1) % count)?))
        };
        let clipped = (0..count).find_map(|at| {
            let (a, b, c) = corner(at)?;
            let size = twice(a.1, b.1, c.1) * turn;
            // A corner on a straight edge goes without a triangle.
            if size.abs() < 1e-6 {
                return Some((at, None));
            }
            let holds = |p: Pos2| {
                [(a.1, b.1), (b.1, c.1), (c.1, a.1)]
                    .into_iter()
                    .all(|(from, to)| twice(from, to, p) * turn > 0.0)
            };
            let clear = size > 0.0 && !left.iter().any(|(_, point)| holds(*point));
            clear.then_some((at, Some([a.0, b.0, c.0])))
        });
        // An outline that crosses itself has no ear left: what is cut stays filled.
        let Some((at, triangle)) = clipped else {
            break;
        };
        found.extend(triangle);
        left.remove(at);
    }
    found
}

/// The length of a polyline.
pub(crate) fn polyline_length(points: &[Pos2]) -> f32 {
    points
        .array_windows()
        .map(|&[first, second]| first.distance(second))
        .sum()
}

/// The part of a polyline between `from` and `to` along its length.
pub(crate) fn sub_polyline(points: &[Pos2], from: f32, to: f32) -> Vec<Pos2> {
    let mut run = Vec::new();
    let mut walked = 0.0;
    for &[first, second] in points.array_windows() {
        let size = first.distance(second);
        let (start, end) = (walked, walked + size);
        walked = end;
        if end < from || start > to || size == 0.0 {
            continue;
        }
        let at = |distance: f32| first.lerp(second, ((distance - start) / size).clamp(0.0, 1.0));
        if run.is_empty() {
            run.push(at(from.max(start)));
        }
        run.push(at(to.min(end)));
    }
    if let &[only] = run.as_slice() {
        run.push(only);
    }
    run
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    #[test]
    fn sub_polyline_cuts_inside_segments() {
        let line = [pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(10.0, 10.0)];
        assert_eq!(
            sub_polyline(&line, 5.0, 15.0),
            vec![pos2(5.0, 0.0), pos2(10.0, 0.0), pos2(10.0, 5.0)]
        );
        assert!((polyline_length(&line) - 20.0).abs() < 1e-4);
    }
}
