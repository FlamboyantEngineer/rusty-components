//! The paths every line-drawing chart shares: runs between missing values, the per-pixel-column
//! decimation of dense runs (UIC-CHART-6.6, 15.1) and the filled strip between two edges.

use egui::{Color32, Mesh, Pos2, Shape};

/// The maximal runs of consecutive items for which `present` holds, each with the position of
/// its first item: a missing value breaks a line.
pub(super) fn runs<T>(items: &[T], present: impl Fn(&T) -> bool) -> Vec<(usize, &[T])> {
    let mut start = 0;
    let mut runs = Vec::new();
    for run in items.chunk_by(|a, b| present(a) == present(b)) {
        if run.first().is_some_and(&present) {
            runs.push((start, run));
        }
        start += run.len();
    }
    runs
}

/// Of the points of a run in x order, the ones to draw: in each pixel column (points with equal
/// `column` next to each other) the first, the lowest `key` (the first of equals), the highest
/// `key` (the last of equals) and the last, in order and each once. A column with one point
/// keeps it, so a sparse run keeps every point.
pub(super) fn decimate<T: Copy, C: PartialEq>(
    items: &[T],
    column: impl Fn(&T) -> C,
    key: impl Fn(&T) -> f64,
) -> Vec<T> {
    let mut thinned = Thinned::new();
    for item in items {
        thinned.push(*item, column(item), key(item));
    }
    thinned.finish()
}

/// A run being thinned as [`decimate`] says, one point after the other.
pub(super) struct Thinned<T, C> {
    kept: Vec<T>,
    column: Option<(C, Ends<T>)>,
    pushed: usize,
}

/// What a pixel column keeps so far, each with its place in the run.
struct Ends<T> {
    first: (usize, T),
    lowest: (usize, T, f64),
    highest: (usize, T, f64),
    last: (usize, T),
}

impl<T: Copy, C: PartialEq> Thinned<T, C> {
    pub(super) fn new() -> Self {
        Self {
            kept: Vec::new(),
            column: None,
            pushed: 0,
        }
    }

    /// How many points the run has.
    pub(super) fn len(&self) -> usize {
        self.pushed
    }

    pub(super) fn push(&mut self, item: T, column: C, key: f64) {
        let at = self.pushed;
        self.pushed += 1;
        if let Some((_, ends)) = self.column.as_mut().filter(|(held, _)| *held == column) {
            if key.total_cmp(&ends.lowest.2).is_lt() {
                ends.lowest = (at, item, key);
            }
            if key.total_cmp(&ends.highest.2).is_ge() {
                ends.highest = (at, item, key);
            }
            ends.last = (at, item);
            return;
        }
        self.keep_column();
        let ends = Ends {
            first: (at, item),
            lowest: (at, item, key),
            highest: (at, item, key),
            last: (at, item),
        };
        self.column = Some((column, ends));
    }

    fn keep_column(&mut self) {
        let Some((_, ends)) = self.column.take() else {
            return;
        };
        let (lowest, highest) = (ends.lowest, ends.highest);
        let mut chosen = [
            ends.first,
            (lowest.0, lowest.1),
            (highest.0, highest.1),
            ends.last,
        ];
        chosen.sort_unstable_by_key(|(at, _)| *at);
        let mut previous = None;
        for (at, item) in chosen {
            if previous != Some(at) {
                self.kept.push(item);
            }
            previous = Some(at);
        }
    }

    /// The points to draw.
    pub(super) fn finish(mut self) -> Vec<T> {
        self.keep_column();
        self.kept
    }
}

/// A filled strip through `edges`, each a pair of points across it, broken where an edge is
/// missing: one quad between each two edges that follow each other.
pub(super) fn strip(edges: impl IntoIterator<Item = Option<(Pos2, Pos2)>>, fill: Color32) -> Shape {
    let mut mesh = Mesh::default();
    let mut previous: Option<(Pos2, Pos2)> = None;
    for edge in edges {
        if let (Some((a_one, a_other)), Some((b_one, b_other))) = (previous, edge) {
            let base = mesh.vertices.len() as u32;
            for point in [a_one, a_other, b_other, b_one] {
                mesh.colored_vertex(point, fill);
            }
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base, base + 2, base + 3);
        }
        previous = edge;
    }
    Shape::mesh(mesh)
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-CHART-6.5, 12.3, 15.1: a missing value breaks a run.
    #[test]
    fn runs_break_at_missing_values() {
        let values = [1.0, f64::NAN, 2.0, 3.0, f64::NAN, f64::NAN, 4.0];
        let found: Vec<(usize, usize)> = runs(&values, |value| value.is_finite())
            .into_iter()
            .map(|(start, run)| (start, run.len()))
            .collect();
        assert_eq!(found, vec![(0, 1), (2, 2), (6, 1)]);
        let none: [f64; 0] = [];
        assert_eq!(runs(&none, |value| value.is_finite()).len(), 0);
    }

    // RC-CHART-6.5, 15.1, UIC-CHART-6.6: each pixel column keeps its first, lowest, highest and
    // last point; ties keep the first lowest and the last highest.
    #[test]
    fn decimation_keeps_each_columns_extremes() {
        // Column 0 holds five points, column 1 one, column 2 two.
        let points = [
            (0.1, 3.0),
            (0.2, 1.0),
            (0.3, 5.0),
            (0.4, 5.0),
            (0.5, 2.0),
            (1.5, 9.0),
            (2.1, 4.0),
            (2.9, 4.0),
        ];
        let kept = decimate(&points, |point| (point.0 as f32).floor(), |point| point.1);
        assert_eq!(
            kept,
            vec![
                (0.1, 3.0),
                (0.2, 1.0),
                (0.4, 5.0),
                (0.5, 2.0),
                (1.5, 9.0),
                (2.1, 4.0),
                (2.9, 4.0)
            ]
        );
        let sparse = decimate(&[0, 1, 2], |index| *index, |_| 0.0);
        assert_eq!(sparse, vec![0, 1, 2]);
    }

    // A strip is one quad between each two present edges.
    #[test]
    fn strips_break_at_missing_edges() {
        let edge = |x: f32| Some((Pos2::new(x, 0.0), Pos2::new(x, 1.0)));
        let Shape::Mesh(mesh) = strip(
            [edge(0.0), edge(1.0), None, edge(2.0), edge(3.0)],
            Color32::RED,
        ) else {
            panic!("a strip is a mesh");
        };
        assert_eq!(mesh.vertices.len(), 8);
        assert_eq!(mesh.indices.len(), 12);
    }
}
