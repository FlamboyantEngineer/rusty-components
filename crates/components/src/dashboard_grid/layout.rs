//! Tile layouts on a column grid: normalising, placing with push-down, and reflowing to fewer
//! columns (`specs/DASHBOARD-GRID.md`, ui-components' `dashboard-layout.ts`).

use std::collections::{HashMap, HashSet};

/// Where a tile sits on a [`crate::DashboardGrid`], in whole columns and rows counted from 0
/// (`DashboardGridItem`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct DashboardItem {
    /// Identifies the tile.
    pub id: String,
    /// The first column it covers.
    pub x: u32,
    /// The first row it covers.
    pub y: u32,
    /// How many columns it spans.
    pub w: u32,
    /// How many rows it spans.
    pub h: u32,
}

impl DashboardItem {
    /// The tile `id` at column `x`, row `y`, spanning `w` columns and `h` rows.
    pub fn new(id: impl Into<String>, x: u32, y: u32, w: u32, h: u32) -> Self {
        Self {
            id: id.into(),
            x,
            y,
            w,
            h,
        }
    }

    /// Whether it covers the same cells as `other`.
    pub(crate) fn same_cells(&self, other: &Self) -> bool {
        (self.x, self.y, self.w, self.h) == (other.x, other.y, other.w, other.h)
    }

    /// The row below its last one.
    pub(crate) fn bottom(&self) -> u32 {
        self.y.saturating_add(self.h)
    }

    /// The item with its rows held to [`MAX_ROWS`].
    fn held(&self) -> Self {
        Self {
            y: self.y.min(MAX_ROWS),
            h: self.h.clamp(1, MAX_ROWS),
            ..self.clone()
        }
    }

    fn overlaps(&self, other: &Self) -> bool {
        self.x < other.x.saturating_add(other.w)
            && other.x < self.x.saturating_add(self.w)
            && self.y < other.bottom()
            && other.y < self.bottom()
    }
}

/// The lowest row a tile may start at, and the most rows it may span: far past any dashboard, and
/// low enough that rows of settled tiles never overflow (RC-DASHBOARD-GRID-1.2).
pub(crate) const MAX_ROWS: u32 = 10_000;

/// The column count, at least 1.
fn column_count(columns: u32) -> u32 {
    columns.max(1)
}

/// An item kept inside `columns` and the rows a grid may have: at least one cell, never past
/// either edge.
fn fit(item: &DashboardItem, columns: u32) -> DashboardItem {
    let w = item.w.clamp(1, columns);
    DashboardItem {
        x: item.x.min(columns - w),
        w,
        ..item.held()
    }
}

/// Reading order: by row, then column.
fn by_position(items: &mut [DashboardItem]) {
    items.sort_by_key(|item| (item.y, item.x));
}

/// Settles items in order: each stays where it is unless it overlaps one settled before it, and
/// then moves down just below that one, again until it overlaps none.
fn settle(ordered: Vec<DashboardItem>) -> HashMap<String, DashboardItem> {
    let mut settled: Vec<DashboardItem> = Vec::with_capacity(ordered.len());
    for mut item in ordered {
        // A later push can reach a tile already visited, such as the tile the reader moved.
        let mut moved = true;
        while moved {
            moved = false;
            for other in &settled {
                if other.overlaps(&item) {
                    item.y = other.bottom();
                    moved = true;
                }
            }
        }
        settled.push(item);
    }
    settled
        .into_iter()
        .map(|item| (item.id.clone(), item))
        .collect()
}

/// The items in their given order, positioned as `settled` says.
fn in_order(
    items: &[DashboardItem],
    settled: &HashMap<String, DashboardItem>,
) -> Vec<DashboardItem> {
    items
        .iter()
        .map(|item| settled.get(&item.id).unwrap_or(item).clone())
        .collect()
}

/// A layout every tile of which fits `columns`, in which no two tiles overlap: where tiles
/// overlap, the lower one (or the later in reading order) moves down. The first item with a
/// repeated id wins; the order of the items is kept (RC-DASHBOARD-GRID-1.2).
pub fn normalize_dashboard_layout(layout: &[DashboardItem], columns: u32) -> Vec<DashboardItem> {
    let count = column_count(columns);
    let mut seen = HashSet::new();
    let items: Vec<DashboardItem> = layout
        .iter()
        .filter(|item| seen.insert(item.id.as_str()))
        .map(|item| fit(item, count))
        .collect();
    let mut ordered = items.clone();
    by_position(&mut ordered);
    in_order(&items, &settle(ordered))
}

/// The layout of exactly the tiles `items` names, on `columns`: placed tiles it does not name are
/// dropped, and each named tile without a place takes its place in `fallback` (else the whole
/// width, two rows high) below the bottom of the settled layout (RC-DASHBOARD-GRID-1.2).
pub fn place_dashboard_tiles(
    layout: &[DashboardItem],
    items: &[String],
    columns: u32,
    fallback: &[DashboardItem],
) -> Vec<DashboardItem> {
    let named: HashSet<&str> = items.iter().map(String::as_str).collect();
    let placed: Vec<DashboardItem> = layout
        .iter()
        .filter(|item| named.contains(item.id.as_str()))
        .cloned()
        .collect();
    let mut kept = normalize_dashboard_layout(&placed, columns);
    let bottom = kept.iter().map(DashboardItem::bottom).max().unwrap_or(0);
    let mut seen: HashSet<&str> = kept.iter().map(|item| item.id.as_str()).collect();
    let added: Vec<DashboardItem> = items
        .iter()
        .filter(|id| seen.insert(id.as_str()))
        .map(|id| {
            let item = fallback.iter().find(|item| &item.id == id);
            item.map_or_else(
                || DashboardItem::new(id.clone(), 0, 0, columns, 2),
                |item| DashboardItem {
                    y: 0,
                    ..item.clone()
                },
            )
        })
        .collect();
    let settled = normalize_dashboard_layout(&added, columns);
    kept.extend(settled.into_iter().map(|item| DashboardItem {
        y: item.y.saturating_add(bottom),
        ..item
    }));
    kept
}

/// The layout with one tile moved or resized to `next`, kept inside `columns`; tiles it now
/// overlaps move down out of its way, pushing the tiles below them in turn. The order of the items
/// is kept (RC-DASHBOARD-GRID-2.4).
pub fn place_dashboard_item(
    layout: &[DashboardItem],
    next: &DashboardItem,
    columns: u32,
) -> Vec<DashboardItem> {
    let placed = fit(next, column_count(columns));
    let mut others: Vec<DashboardItem> = layout
        .iter()
        .filter(|item| item.id != next.id)
        .map(DashboardItem::held)
        .collect();
    by_position(&mut others);
    let mut ordered = vec![placed];
    ordered.extend(others);
    in_order(layout, &settle(ordered))
}

/// The layout for a narrower grid of `to` columns instead of `from`: each tile's column and span
/// scale in proportion (spanning at least one column), and the tiles then settle in reading order
/// (RC-DASHBOARD-GRID-3.1).
pub fn reflow_dashboard_layout(layout: &[DashboardItem], from: u32, to: u32) -> Vec<DashboardItem> {
    let count = column_count(to);
    let ratio = f64::from(count) / f64::from(column_count(from));
    let scale = |value: u32| {
        // Rounds half away from zero, as `Math.round` does for these non-negative values.
        let scaled = (f64::from(value) * ratio).round();
        // The product of a u32 and a ratio of at most 1 fits a u32.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let whole = scaled as u32;
        whole
    };
    let scaled: Vec<DashboardItem> = layout
        .iter()
        .map(|item| {
            fit(
                &DashboardItem {
                    x: scale(item.x),
                    w: scale(item.w).max(1),
                    ..item.clone()
                },
                count,
            )
        })
        .collect();
    let mut ordered = scaled.clone();
    by_position(&mut ordered);
    in_order(&scaled, &settle(ordered))
}

/// How many columns of at least `min_width` fit across `width` with `gap` between each two, at
/// least one. A measurement a hair short of a whole fit still fits (RC-DASHBOARD-GRID-3.1).
pub fn fit_columns(width: f32, min_width: f32, gap: f32) -> u32 {
    let fit = ((width + gap) / (min_width + gap) + 1e-4).floor();
    if fit.is_finite() && fit >= 1.0 {
        // Bounded by the width in pixels.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let whole = fit as u32;
        whole
    } else {
        1
    }
}

/// The layout in reading order (by row, then column).
pub(crate) fn reading_order(layout: &[DashboardItem]) -> Vec<DashboardItem> {
    let mut items = layout.to_vec();
    by_position(&mut items);
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, x: u32, y: u32, w: u32, h: u32) -> DashboardItem {
        DashboardItem::new(id, x, y, w, h)
    }

    #[test]
    fn normalizing_fits_columns_drops_repeats_and_settles_overlaps() {
        let layout = [
            item("a", 0, 0, 2, 1),
            item("b", 0, 0, 2, 1),
            item("a", 3, 3, 1, 1),
            item("c", 5, 0, 9, 0),
        ];
        assert_eq!(
            normalize_dashboard_layout(&layout, 4),
            vec![
                item("a", 0, 0, 2, 1),
                item("b", 0, 1, 2, 1),
                item("c", 0, 2, 4, 1)
            ]
        );
    }

    #[test]
    fn placing_pushes_the_tiles_it_overlaps_down_in_turn() {
        let layout = [
            item("a", 0, 0, 2, 1),
            item("b", 2, 0, 2, 1),
            item("c", 2, 1, 2, 1),
        ];
        assert_eq!(
            place_dashboard_item(&layout, &item("a", 2, 0, 2, 1), 4),
            vec![
                item("a", 2, 0, 2, 1),
                item("b", 2, 1, 2, 1),
                item("c", 2, 2, 2, 1)
            ]
        );
    }

    #[test]
    fn named_tiles_without_a_place_go_below_the_others() {
        let layout = [item("a", 0, 0, 2, 2), item("gone", 2, 0, 1, 1)];
        let items = ["a".to_owned(), "new".to_owned(), "wide".to_owned()];
        assert_eq!(
            place_dashboard_tiles(&layout, &items, 4, &[item("new", 1, 5, 2, 1)]),
            vec![
                item("a", 0, 0, 2, 2),
                item("new", 1, 4, 2, 1),
                item("wide", 0, 2, 4, 2)
            ]
        );
    }

    #[test]
    fn reflowing_scales_columns_and_settles() {
        let layout = [
            item("a", 2, 0, 2, 3),
            item("b", 0, 1, 2, 1),
            item("c", 4, 1, 2, 1),
            item("d", 0, 2, 2, 1),
        ];
        let reflowed = reflow_dashboard_layout(&layout, 6, 2);
        let ordered = reading_order(&reflowed);
        let ids: Vec<&str> = ordered.iter().map(|item| item.id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "d", "c"]);
        assert_eq!(fit_columns(319.9, 100.0, 12.0), 2);
        assert_eq!(fit_columns(324.0, 100.0, 12.0), 3);
        assert_eq!(fit_columns(10.0, 100.0, 12.0), 1);
    }
}
