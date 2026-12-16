//! The paths every line-drawing chart shares: runs between missing values, the per-pixel-column
//! decimation of dense runs (UIC-CHART-6.6, 15.1) and the filled strip between two edges.

use std::ops::Range;

use egui::{Color32, Mesh, Pos2, Shape};

/// The maximal runs of consecutive indices below `len` for which `present` holds: a missing
/// value breaks a line.
pub(super) fn runs(len: usize, present: impl Fn(usize) -> bool) -> Vec<Range<usize>> {
    let mut runs = Vec::new();
    let mut start = None;
    for index in 0..len {
        match (present(index), start) {
            (true, None) => start = Some(index),
            (false, Some(from)) => {
                runs.push(from..index);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(from) = start {
        runs.push(from..len);
    }
    runs
}

/// Of the `len` points of a run in x order, the positions to draw: in each pixel column (points
/// with equal `column` next to each other) the first, the lowest `key` (the first of equals), the
/// highest `key` (the last of equals) and the last, in order and each once. A column with one
/// point keeps it, so a sparse run keeps every point.
pub(super) fn decimate<C: PartialEq>(
    len: usize,
    column: impl Fn(usize) -> C,
    key: impl Fn(usize) -> f64,
) -> Vec<usize> {
    let mut kept = Vec::new();
    let mut start = 0;
    while start < len {
        let at = column(start);
        let end = (start + 1..len)
            .find(|&index| column(index) != at)
            .unwrap_or(len);
        let by_key = |a: &usize, b: &usize| key(*a).total_cmp(&key(*b));
        let lowest = (start..end).min_by(by_key).unwrap_or(start);
        let highest = (start..end).max_by(by_key).unwrap_or(start);
        let mut chosen = [start, lowest, highest, end - 1];
        chosen.sort_unstable();
        for index in chosen {
            if kept.last() != Some(&index) {
                kept.push(index);
            }
        }
        start = end;
    }
    kept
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
        let present = |index: usize| values[index].is_finite();
        assert_eq!(runs(values.len(), present), vec![0..1, 2..4, 6..7]);
        assert_eq!(runs(0, present), Vec::<Range<usize>>::new());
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
        let kept = decimate(
            points.len(),
            |index| (points[index].0 as f32).floor(),
            |index| points[index].1,
        );
        assert_eq!(kept, vec![0, 1, 3, 4, 5, 6, 7]);
        let sparse = decimate(3, |index| index, |_| 0.0);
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
