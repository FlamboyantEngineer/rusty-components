//! Row reordering's pure parts: the move a drop reports, where rows may land, and the helper that
//! applies a move to the owner's rows (RC-TABLE-5).

use crate::{
    DropPosition,
    common::drop_spot::{drop_target, spot_allowed},
};

/// A drop of dragged rows (`reorder.onMove`, RC-TABLE-5.1). The table never reorders its rows
/// itself: the owner applies the move ([`apply_table_move`]) and passes the new order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableMove {
    /// The keys of the rows moved, in their current order.
    pub keys: Vec<String>,
    /// The row they land beside.
    pub target: String,
    /// Before or after it.
    pub position: DropPosition,
}

/// A copy of `rows` with the moved rows, in their current order, placed before or after the
/// target; unchanged when the target is unknown or among the moved rows (RC-TABLE-5.4).
pub fn apply_table_move<T: Clone>(
    rows: &[T],
    key: impl Fn(&T) -> String,
    moved: &TableMove,
) -> Vec<T> {
    let keys: Vec<String> = rows.iter().map(&key).collect();
    if !keys.contains(&moved.target) || moved.keys.contains(&moved.target) {
        return rows.to_vec();
    }
    let moving = |key: &String| moved.keys.contains(key);
    let taken: Vec<T> = rows
        .iter()
        .zip(&keys)
        .filter(|(_, key)| moving(key))
        .map(|(row, _)| row.clone())
        .collect();
    let mut out: Vec<T> = Vec::with_capacity(rows.len());
    for (row, key) in rows.iter().zip(&keys).filter(|(_, key)| !moving(key)) {
        let is_target = *key == moved.target;
        if is_target && moved.position == DropPosition::Before {
            out.extend(taken.iter().cloned());
        }
        out.push(row.clone());
        if is_target && moved.position == DropPosition::After {
            out.extend(taken.iter().cloned());
        }
    }
    out
}

/// The move a drop of `keys` at `spot` reports, with only the rows `movable` still accepts;
/// `None` where nothing would move.
pub(super) fn drop_at(
    order: &[String],
    keys: &[String],
    spot: usize,
    movable: impl Fn(&str) -> bool,
) -> Option<TableMove> {
    let moved: Vec<String> = order
        .iter()
        .filter(|key| keys.contains(key) && movable(key))
        .cloned()
        .collect();
    if !spot_allowed(order, &moved, spot) {
        return None;
    }
    let (target, position) = drop_target(order, &moved, spot)?;
    Some(TableMove {
        keys: moved,
        target,
        position,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(list: &[&str]) -> Vec<String> {
        list.iter().map(|key| (*key).to_owned()).collect()
    }

    #[test]
    fn drops_beside_a_dragged_row_are_refused() {
        let order = keys(&["a", "b", "c"]);
        let dragged = keys(&["b"]);
        assert_eq!(drop_at(&order, &dragged, 1, |_| true), None);
        assert_eq!(drop_at(&order, &dragged, 2, |_| true), None);
        assert_eq!(
            drop_at(&order, &dragged, 3, |_| true),
            Some(TableMove {
                keys: dragged.clone(),
                target: "c".to_owned(),
                position: DropPosition::After,
            })
        );
        assert_eq!(drop_at(&order, &dragged, 0, |key| key != "b"), None);
    }

    #[test]
    fn applying_a_move_places_the_rows_in_order() {
        let rows = ["a", "b", "c", "d"];
        let moved = TableMove {
            keys: keys(&["d", "b"]),
            target: "a".to_owned(),
            position: DropPosition::Before,
        };
        let out = apply_table_move(&rows, |row| (*row).to_owned(), &moved);
        assert_eq!(out, ["b", "d", "a", "c"]);
    }
}
