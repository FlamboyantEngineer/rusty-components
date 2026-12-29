//! Stable sorting compiled once. The standard library's stable sort is about 4 KB of code for each
//! element type and comparison. These sort positions behind a `dyn` comparison and then move the
//! elements, so an element type costs one small loop. Library code sorts with these. Two sorts stay
//! with the standard library: `sort_unstable` on numbers, one copy a type, and a chart's points,
//! long lists sorted each frame, which its own copy sorts about three times as fast.

use std::cmp::Ordering;

/// Stable sorts for the short lists widgets order, in place of `sort_by` and `sort_by_key`.
pub(crate) trait OrderOnce<T> {
    /// `sort_by`, without a copy of the sort for each element type.
    fn order_by(&mut self, compare: impl FnMut(&T, &T) -> Ordering);

    /// `sort_by_key`, without a copy of the sort for each element type.
    fn order_by_key<K: Ord>(&mut self, key: impl FnMut(&T) -> K);
}

impl<T> OrderOnce<T> for [T] {
    fn order_by(&mut self, mut compare: impl FnMut(&T, &T) -> Ordering) {
        let mut from = positions(self.len(), &mut |left, right| match (
            self.get(left),
            self.get(right),
        ) {
            (Some(left), Some(right)) => compare(left, right),
            _ => Ordering::Equal,
        });
        for start in 0..from.len() {
            // Fills the places of one cycle, each from the place that holds its element.
            let mut at = start;
            while let Some(source) = from.get_mut(at) {
                let source = std::mem::replace(source, at);
                if source == start || source == at {
                    break;
                }
                self.swap(at, source);
                at = source;
            }
        }
    }

    fn order_by_key<K: Ord>(&mut self, mut key: impl FnMut(&T) -> K) {
        self.order_by(|left, right| key(left).cmp(&key(right)));
    }
}

/// `items` in an ordered set or map, put in one by one: what `collect` answers, whose stable sort
/// is another copy for each element type. Of two equal keys the last value stays, as there.
pub(crate) fn ordered<T, C: Default + Extend<T>>(items: impl IntoIterator<Item = T>) -> C {
    let mut ordered = C::default();
    ordered.extend(items);
    ordered
}

/// The positions `0..count` in the order `compare` gives them, ties in their given order.
pub(crate) fn positions(
    count: usize,
    compare: &mut dyn FnMut(usize, usize) -> Ordering,
) -> Vec<usize> {
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by(|&left, &right| compare(left, right));
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    // Every list of up to seven of three values comes out as the standard library's stable sort
    // orders it, ties in their given order.
    #[test]
    fn orders_as_the_standard_library_does() {
        for count in 0..=7_u32 {
            for code in 0..3_u32.pow(count) {
                let given: Vec<(u32, u32)> = (0..count)
                    .map(|at| (code / 3_u32.pow(at) % 3, at))
                    .collect();
                let (mut expected, mut by, mut by_key) =
                    (given.clone(), given.clone(), given.clone());
                expected.sort_by_key(|item| item.0);
                by.order_by(|left, right| left.0.cmp(&right.0));
                by_key.order_by_key(|item| item.0);
                assert_eq!(by, expected, "ordering {given:?} by a comparison");
                assert_eq!(by_key, expected, "ordering {given:?} by a key");
            }
        }
    }
}
