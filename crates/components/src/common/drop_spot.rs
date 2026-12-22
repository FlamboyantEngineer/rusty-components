//! Where dragged rows may land in a list or a table, and what the drop names as its target
//! (RC-TABLE-5.1, RC-LIST-ROW-3.5). A spot is an index between the rows of an order: 0 before the
//! first, the row count after the last.

use crate::DropPosition;

/// Whether dropping `keys` at `spot` changes the order: not when they already sit together there.
pub(crate) fn spot_allowed<K: AsRef<str>>(order: &[K], keys: &[String], spot: usize) -> bool {
    let mut dragged = order
        .iter()
        .enumerate()
        .filter(|(_, key)| is_among(keys, *key))
        .map(|(at, _)| at);
    let Some(first) = dragged.next() else {
        return false;
    };
    let (last, count) = dragged.fold((first, 1), |(_, count), at| (at, count + 1));
    let together = last - first + 1 == count;
    !together || spot < first || spot > last + 1
}

/// The next allowed spot from `from`, forwards or backwards; `from` when there is none.
pub(crate) fn next_spot<K: AsRef<str>>(
    order: &[K],
    keys: &[String],
    from: usize,
    forward: bool,
) -> usize {
    let allowed = |spot: &usize| spot_allowed(order, keys, *spot);
    let next = if forward {
        (from + 1..=order.len()).find(allowed)
    } else {
        (0..from).rev().find(allowed)
    };
    next.unwrap_or(from)
}

/// The row a drop of `keys` at `spot` lands beside: the row after the spot, unless it is dragged
/// too or there is none; then the nearest row before it that stays, else the nearest after it.
pub(crate) fn drop_target<K: AsRef<str>>(
    order: &[K],
    keys: &[String],
    spot: usize,
) -> Option<(String, DropPosition)> {
    let stays = |key: &&K| !is_among(keys, *key);
    let (before, after) = order.split_at(spot.min(order.len()));
    let named = |key: &K, position| (key.as_ref().to_owned(), position);
    if let Some(next) = after.first().filter(stays) {
        return Some(named(next, DropPosition::Before));
    }
    let previous = before.iter().rev().find(stays);
    previous
        .map(|key| named(key, DropPosition::After))
        .or_else(|| {
            let next = after.iter().find(stays)?;
            Some(named(next, DropPosition::Before))
        })
}

fn is_among<K: AsRef<str>>(keys: &[String], key: &K) -> bool {
    keys.iter().any(|dragged| dragged == key.as_ref())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORDER: [&str; 5] = ["a", "b", "c", "d", "e"];

    fn keys(list: &[&str]) -> Vec<String> {
        list.iter().map(|key| (*key).to_owned()).collect()
    }

    fn allowed(dragged: &[&str]) -> Vec<usize> {
        let dragged = keys(dragged);
        (0..=ORDER.len())
            .filter(|&spot| spot_allowed(&ORDER, &dragged, spot))
            .collect()
    }

    #[test]
    fn only_spots_that_change_nothing_are_refused() {
        // RC-TABLE-5.1
        assert_eq!(allowed(&["b"]), [0, 3, 4, 5]);
        assert_eq!(allowed(&["b", "c"]), [0, 4, 5], "neighbours");
        assert_eq!(allowed(&["a", "c"]), [0, 1, 2, 3, 4, 5], "rows apart");
        assert_eq!(allowed(&["gone"]), [0; 0]);
        assert_eq!(next_spot(&ORDER, &keys(&["b"]), 1, true), 3);
        assert_eq!(next_spot(&ORDER, &keys(&["b"]), 1, false), 0);
    }

    #[test]
    fn a_drop_names_a_row_that_stays() {
        // RC-TABLE-5.1
        let dragged = keys(&["a", "c"]);
        let target = |spot| drop_target(&ORDER, &dragged, spot);
        let before = |key: &str| Some((key.to_owned(), DropPosition::Before));
        let after = |key: &str| Some((key.to_owned(), DropPosition::After));
        assert_eq!(target(0), before("b"));
        assert_eq!(target(1), before("b"));
        assert_eq!(target(2), after("b"));
        assert_eq!(target(3), before("d"));
        assert_eq!(target(5), after("e"));
        assert_eq!(drop_target(&ORDER, &keys(&ORDER), 2), None);
    }
}
