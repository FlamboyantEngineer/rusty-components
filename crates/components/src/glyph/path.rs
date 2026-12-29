//! A small SVG path reader: the commands the glyph paths use (M L H V C S Q T A Z, absolute and
//! relative), flattened into polylines.

use crate::common::part::slice_part;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
};

use egui::{Pos2, Vec2, pos2, vec2};

/// One subpath, flattened.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Subpath {
    pub points: Vec<Pos2>,
    pub closed: bool,
}

/// The point at `t`, from 0 to 1, of the cubic Bézier curve from the first point to the last.
pub(crate) fn cubic_at([from, c1, c2, to]: [Pos2; 4], t: f32) -> Pos2 {
    let u = 1.0 - t;
    let point = from.to_vec2() * (u * u * u)
        + c1.to_vec2() * (3.0 * u * u * t)
        + c2.to_vec2() * (3.0 * u * t * t)
        + to.to_vec2() * (t * t * t);
    point.to_pos2()
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn skip_separators(&mut self) {
        while matches!(self.bytes.get(self.at), Some(b' ' | b',' | b'\n' | b'\t')) {
            self.at += 1;
        }
    }

    fn command(&mut self) -> Option<u8> {
        self.skip_separators();
        let byte = *self.bytes.get(self.at)?;
        if byte.is_ascii_alphabetic() {
            self.at += 1;
            Some(byte)
        } else {
            None
        }
    }

    fn has_number(&mut self) -> bool {
        self.skip_separators();
        self.bytes
            .get(self.at)
            .is_some_and(|byte| byte.is_ascii_digit() || matches!(byte, b'-' | b'+' | b'.'))
    }

    fn number(&mut self) -> f32 {
        self.skip_separators();
        let start = self.at;
        let mut seen_dot = false;
        let mut seen_exponent = false;
        while let Some(&byte) = self.bytes.get(self.at) {
            let first = self.at == start;
            let after_exponent = self.at > start
                && matches!(
                    self.at.checked_sub(1).and_then(|at| self.bytes.get(at)),
                    Some(b'e' | b'E')
                );
            match byte {
                b'-' | b'+' if first || after_exponent => {}
                b'.' if !seen_dot && !seen_exponent => seen_dot = true,
                b'e' | b'E' if !seen_exponent && !first => seen_exponent = true,
                b'0'..=b'9' => {}
                _ => break,
            }
            self.at += 1;
        }
        std::str::from_utf8(slice_part(self.bytes, start..self.at))
            .ok()
            .and_then(|text| text.parse().ok())
            .unwrap_or(0.0)
    }

    /// An arc flag: a single 0 or 1, which may run into the next number ("a1 1 0 0110 10").
    fn flag(&mut self) -> bool {
        self.skip_separators();
        let flag = self.bytes.get(self.at) == Some(&b'1');
        self.at += 1;
        flag
    }

    fn point(&mut self) -> Vec2 {
        let x = self.number();
        vec2(x, self.number())
    }
}

/// Builds subpaths, flattening the curves to segments no longer than about `tolerance`.
pub(crate) struct Builder {
    tolerance: f32,
    subpaths: Vec<Subpath>,
    current: Subpath,
    start: Pos2,
}

impl Builder {
    pub(crate) fn new(tolerance: f32) -> Self {
        Self {
            tolerance,
            subpaths: Vec::new(),
            current: Subpath::default(),
            start: Pos2::ZERO,
        }
    }

    /// The points of the subpath under way.
    pub(crate) fn into_points(self) -> Vec<Pos2> {
        self.current.points
    }

    fn last(&self) -> Pos2 {
        self.current.points.last().copied().unwrap_or(self.start)
    }

    pub(crate) fn move_to(&mut self, to: Pos2) {
        self.finish();
        self.start = to;
        self.current.points.push(to);
    }

    pub(crate) fn line_to(&mut self, to: Pos2) {
        if self.current.points.is_empty() {
            self.current.points.push(self.start);
        }
        self.current.points.push(to);
    }

    fn segments(&self, length: f32) -> usize {
        ((length / self.tolerance).sqrt().ceil() as usize).clamp(2, 64)
    }

    pub(crate) fn cubic(&mut self, c1: Pos2, c2: Pos2, to: Pos2) {
        let from = self.last();
        let length = (c1 - from).length() + (c2 - c1).length() + (to - c2).length();
        let count = self.segments(length);
        for step in 1..=count {
            self.line_to(cubic_at([from, c1, c2, to], step as f32 / count as f32));
        }
    }

    fn quadratic(&mut self, control: Pos2, to: Pos2) {
        let from = self.last();
        self.cubic(
            from + (control - from) * (2.0 / 3.0),
            to + (control - to) * (2.0 / 3.0),
            to,
        );
    }

    /// An SVG elliptical arc, by the endpoint-to-center conversion of SVG 1.1 appendix F.6.5.
    fn arc(&mut self, radii: Vec2, rotation: f32, large: bool, sweep: bool, to: Pos2) {
        let from = self.last();
        let (mut rx, mut ry) = (radii.x.abs(), radii.y.abs());
        if rx == 0.0 || ry == 0.0 || from == to {
            self.line_to(to);
            return;
        }
        let (sin, cos) = rotation.to_radians().sin_cos();
        let half = (from - to) / 2.0;
        let x1 = cos * half.x + sin * half.y;
        let y1 = -sin * half.x + cos * half.y;
        let lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
        if lambda > 1.0 {
            rx *= lambda.sqrt();
            ry *= lambda.sqrt();
        }
        let numerator = (rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1).max(0.0);
        let denominator = rx * rx * y1 * y1 + ry * ry * x1 * x1;
        let mut factor = (numerator / denominator).sqrt();
        if large == sweep {
            factor = -factor;
        }
        let cx1 = factor * rx * y1 / ry;
        let cy1 = -factor * ry * x1 / rx;
        let mid = (from.to_vec2() + to.to_vec2()) / 2.0;
        let center = pos2(cos * cx1 - sin * cy1 + mid.x, sin * cx1 + cos * cy1 + mid.y);
        let angle = |ux: f32, uy: f32, vx: f32, vy: f32| {
            let direction = if ux * vy - uy * vx < 0.0 { -1.0 } else { 1.0 };
            let dot =
                (ux * vx + uy * vy) / ((ux * ux + uy * uy).sqrt() * (vx * vx + vy * vy).sqrt());
            direction * dot.clamp(-1.0, 1.0).acos()
        };
        let start_angle = angle(1.0, 0.0, (x1 - cx1) / rx, (y1 - cy1) / ry);
        let mut delta = angle(
            (x1 - cx1) / rx,
            (y1 - cy1) / ry,
            (-x1 - cx1) / rx,
            (-y1 - cy1) / ry,
        );
        if !sweep && delta > 0.0 {
            delta -= std::f32::consts::TAU;
        } else if sweep && delta < 0.0 {
            delta += std::f32::consts::TAU;
        }
        let count = self.segments(delta.abs() * rx.max(ry));
        for step in 1..=count {
            let theta = start_angle + delta * step as f32 / count as f32;
            let (s, c) = theta.sin_cos();
            let point = if step == count {
                to
            } else {
                pos2(
                    center.x + cos * rx * c - sin * ry * s,
                    center.y + sin * rx * c + cos * ry * s,
                )
            };
            self.line_to(point);
        }
    }

    fn close(&mut self) {
        if !self.current.points.is_empty() {
            self.current.closed = true;
        }
        let start = self.start;
        self.finish();
        self.start = start;
    }

    fn finish(&mut self) {
        let subpath = std::mem::take(&mut self.current);
        if subpath.points.len() > 1 {
            self.subpaths.push(subpath);
        }
    }
}

/// What was read from path data, by the address and length of its text.
type Kept<T> = Mutex<Option<HashMap<(usize, usize), Arc<[T]>>>>;

fn kept<T>(all: &Kept<T>, data: &'static str, read: impl FnOnce() -> Vec<T>) -> Arc<[T]> {
    let key = (data.as_ptr() as usize, data.len());
    let mut all = all.lock().unwrap_or_else(PoisonError::into_inner);
    let entry = all.get_or_insert_with(HashMap::new).entry(key);
    Arc::clone(entry.or_insert_with(|| read().into()))
}

/// The path data `data`, built into the binary, flattened at the glyphs' tolerance (a quarter of
/// a view box unit) once and kept: painting a glyph maps the kept points into its rect instead of
/// reading the path text again (the flattening does not depend on the rect).
pub(crate) fn flattened(data: &'static str) -> Arc<[Subpath]> {
    static FLAT: Kept<Subpath> = Mutex::new(None);
    kept(&FLAT, data, || flatten(data, 0.25))
}

/// The triangles that fill each subpath of [`flattened`], kept likewise.
pub(crate) fn filled(data: &'static str) -> Arc<[Vec<[u32; 3]>]> {
    static FILLED: Kept<Vec<[u32; 3]>> = Mutex::new(None);
    kept(&FILLED, data, || {
        flattened(data)
            .iter()
            .map(|subpath| super::draw::ears(&subpath.points))
            .collect()
    })
}

/// Flattens SVG path data into subpaths, with curve segments no longer than about `tolerance`.
pub(crate) fn flatten(data: &str, tolerance: f32) -> Vec<Subpath> {
    let mut reader = Reader {
        bytes: data.as_bytes(),
        at: 0,
    };
    let mut builder = Builder::new(tolerance);
    // The previous curve's second control point, for S and T.
    let mut last_control: Option<Pos2> = None;
    let mut command = b'M';
    loop {
        if let Some(next) = reader.command() {
            command = next;
        } else if !reader.has_number() {
            break;
        }
        let relative = command.is_ascii_lowercase();
        let origin = if relative {
            builder.last().to_vec2()
        } else {
            Vec2::ZERO
        };
        let mut control = None;
        match command.to_ascii_uppercase() {
            b'M' => {
                builder.move_to((origin + reader.point()).to_pos2());
                // Further pairs after a move are lines.
                command = if relative { b'l' } else { b'L' };
            }
            b'L' => builder.line_to((origin + reader.point()).to_pos2()),
            b'H' => {
                let x = reader.number() + if relative { builder.last().x } else { 0.0 };
                builder.line_to(pos2(x, builder.last().y));
            }
            b'V' => {
                let y = reader.number() + if relative { builder.last().y } else { 0.0 };
                builder.line_to(pos2(builder.last().x, y));
            }
            b'C' => {
                let c1 = (origin + reader.point()).to_pos2();
                let c2 = (origin + reader.point()).to_pos2();
                let to = (origin + reader.point()).to_pos2();
                builder.cubic(c1, c2, to);
                control = Some(c2);
            }
            b'S' => {
                let from = builder.last();
                let c1 = last_control.map_or(from, |previous| from + (from - previous));
                let c2 = (origin + reader.point()).to_pos2();
                let to = (origin + reader.point()).to_pos2();
                builder.cubic(c1, c2, to);
                control = Some(c2);
            }
            b'Q' => {
                let c = (origin + reader.point()).to_pos2();
                let to = (origin + reader.point()).to_pos2();
                builder.quadratic(c, to);
                control = Some(c);
            }
            b'T' => {
                let from = builder.last();
                let c = last_control.map_or(from, |previous| from + (from - previous));
                let to = (origin + reader.point()).to_pos2();
                builder.quadratic(c, to);
                control = Some(c);
            }
            b'A' => {
                let radii = reader.point();
                let rotation = reader.number();
                let large = reader.flag();
                let sweep = reader.flag();
                let to = (origin + reader.point()).to_pos2();
                builder.arc(radii, rotation, large, sweep, to);
            }
            b'Z' => {
                builder.close();
                // Z takes no numbers: numbers after it, with no command, end the path.
                command = b'?';
            }
            _ => break,
        }
        last_control = control;
    }
    builder.finish();
    builder.subpaths
}
