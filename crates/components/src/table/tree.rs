//! The rows a table presents as a forest: each row with the rows nested under it, filtered and
//! sorted level by level, then laid out as the drawn rows of a page with their levels and detail
//! rows (RC-TABLE-9). Every walk keeps its own stack, so deep nesting never deepens the call
//! stack.

use std::collections::BTreeSet;

/// The nested rows under a row (`getChildRows`).
pub(super) type ChildRows<'a, T> = Box<dyn Fn(&'a T) -> &'a [T] + 'a>;

/// Rows and the rows nested under them, by index into `rows`.
pub(super) struct Forest<'a, T> {
    pub rows: Vec<&'a T>,
    /// Each row's nested rows, in order.
    pub children: Vec<Vec<usize>>,
    /// The top-level rows, in order.
    pub roots: Vec<usize>,
}

impl<'a, T> Forest<'a, T> {
    /// The row at `at`, if the forest holds one there.
    pub fn row(&self, at: usize) -> Option<&'a T> {
        self.rows.get(at).copied()
    }

    /// Each row's parent, by index; `None` for a top-level row.
    pub fn parents(&self) -> Vec<Option<usize>> {
        let mut parents = vec![None; self.rows.len()];
        for (at, list) in self.children.iter().enumerate() {
            for child in list {
                if let Some(parent) = parents.get_mut(*child) {
                    *parent = Some(at);
                }
            }
        }
        parents
    }

    /// The rows nested under the row at `at`, in order.
    pub fn children_of(&self, at: usize) -> &[usize] {
        self.children.get(at).map_or(&[], Vec::as_slice)
    }

    /// The forest of `rows`, each with the rows `child_rows` nests under it.
    pub fn build(rows: &'a [T], child_rows: Option<&ChildRows<'a, T>>) -> Self {
        let mut forest = Self {
            rows: rows.iter().collect(),
            children: vec![Vec::new(); rows.len()],
            roots: (0..rows.len()).collect(),
        };
        let Some(child_rows) = child_rows else {
            return forest;
        };
        // Breadth first: a row's nested rows always come after it.
        let mut at = 0;
        while let Some(row) = forest.row(at) {
            let nested = child_rows(row);
            let start = forest.rows.len();
            forest.rows.extend(nested.iter());
            forest.children.extend(nested.iter().map(|_| Vec::new()));
            if let Some(list) = forest.children.get_mut(at) {
                *list = (start..forest.rows.len()).collect();
            }
            at += 1;
        }
        forest
    }

    /// Keeps the rows that pass, or that hold a nested row that passes, with only their nested
    /// rows that are kept (RC-TABLE-9.3).
    pub fn retain(&mut self, mut passes: impl FnMut(&'a T) -> bool) {
        let mut kept = vec![false; self.rows.len()];
        let is_kept = |kept: &[bool], at: &usize| kept.get(*at).copied().unwrap_or(false);
        // Nested rows come after their row, so a reverse walk settles them first.
        for (at, (row, children)) in self.rows.iter().zip(&self.children).enumerate().rev() {
            let keep = passes(row) || children.iter().any(|child| is_kept(&kept, child));
            if let Some(slot) = kept.get_mut(at) {
                *slot = keep;
            }
        }
        for list in &mut self.children {
            list.retain(|child| is_kept(&kept, child));
        }
        self.roots.retain(|root| is_kept(&kept, root));
    }

    /// Orders each row's siblings by `order`, which returns the new order of a list of rows as
    /// positions into it.
    pub fn sort(&mut self, mut order: impl FnMut(&[&'a T]) -> Vec<usize>) {
        let mut sort = |list: &mut Vec<usize>, rows: &[&'a T]| {
            let siblings: Vec<&'a T> = list
                .iter()
                .filter_map(|at| rows.get(*at).copied())
                .collect();
            let sorted = order(&siblings);
            *list = sorted
                .into_iter()
                .filter_map(|at| list.get(at).copied())
                .collect();
        };
        let rows = self.rows.clone();
        sort(&mut self.roots, &rows);
        for list in &mut self.children {
            if list.len() > 1 {
                sort(list, &rows);
            }
        }
    }

    /// Every row under `roots` in reading order, nested rows under their row, descending into a
    /// row only when `open` says so.
    pub fn walk(
        &self,
        roots: &[usize],
        mut open: impl FnMut(usize) -> bool,
    ) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut stack: Vec<(usize, usize)> = roots.iter().rev().map(|root| (*root, 1)).collect();
        while let Some((at, level)) = stack.pop() {
            out.push((at, level));
            let children = self.children_of(at);
            if !children.is_empty() && open(at) {
                stack.extend(children.iter().rev().map(|child| (*child, level + 1)));
            }
        }
        out
    }
}

/// What a drawn body row is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NodeKind {
    /// A row of data.
    Data,
    /// The full-width detail row under an expanded row (RC-TABLE-9.2).
    Detail,
    /// A group header row (RC-TABLE-13.2); its `row` is the group's first row.
    Group,
}

/// The edge a pinned row stays at (`pinnedRows`, RC-TABLE-18).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RowPin {
    Top,
    Bottom,
}

/// A drawn body row.
pub(super) struct Node<'a, T> {
    pub row: &'a T,
    /// The row's key; a detail row's is its row's key and a NUL and `detail`.
    pub key: String,
    /// From 1 for a top-level row.
    pub level: usize,
    pub kind: NodeKind,
    /// Whether it expands: it has nested rows or detail.
    pub expandable: bool,
    pub expanded: bool,
    /// The key of the row or group it is nested under.
    pub parent: Option<String>,
    /// A group header row's group, by its place among the pass's groups (RC-TABLE-13.2).
    pub group: Option<usize>,
    /// The edge a pinned row stays at (RC-TABLE-18.1).
    pub pin: Option<RowPin>,
}

/// A detail row's key.
pub(super) fn detail_key(key: &str) -> String {
    format!("{key}\u{0}detail")
}

/// The drawn rows of `roots`: each row, then while expanded its detail row and its nested rows
/// (RC-TABLE-9.1, RC-TABLE-9.2).
pub(super) fn lay_out<'a, T>(
    forest: &Forest<'a, T>,
    roots: &[usize],
    key: &dyn Fn(&T) -> String,
    has_detail: Option<&dyn Fn(&T) -> bool>,
    expanded: &BTreeSet<String>,
) -> Vec<Node<'a, T>> {
    let keys: Vec<Option<String>> = vec![None; forest.rows.len()];
    let mut keys = keys;
    let mut key_of = |at: usize, row: &T| -> String {
        match keys.get_mut(at) {
            Some(kept) => kept.get_or_insert_with(|| key(row)).clone(),
            None => key(row),
        }
    };
    let parents = forest.parents();
    let walked = forest.walk(roots, |at| {
        forest
            .row(at)
            .is_some_and(|row| expanded.contains(&key(row)))
    });
    let mut nodes = Vec::with_capacity(walked.len());
    for (at, level) in walked {
        let Some(row) = forest.row(at) else {
            continue;
        };
        let row_key = key_of(at, row);
        let open = expanded.contains(&row_key);
        let with_detail = has_detail.is_some_and(|has| has(row));
        let parent = parents
            .get(at)
            .copied()
            .flatten()
            .and_then(|parent| forest.row(parent).map(|row| key_of(parent, row)));
        nodes.push(Node {
            row,
            key: row_key.clone(),
            level,
            kind: NodeKind::Data,
            expandable: with_detail || !forest.children_of(at).is_empty(),
            expanded: open,
            parent,
            group: None,
            pin: None,
        });
        if open && with_detail {
            nodes.push(Node {
                row,
                key: detail_key(&row_key),
                level,
                kind: NodeKind::Detail,
                expandable: false,
                expanded: false,
                parent: Some(row_key),
                group: None,
                pin: None,
            });
        }
    }
    nodes
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Item {
        name: &'static str,
        children: Vec<Item>,
    }

    fn item(name: &'static str, children: Vec<Item>) -> Item {
        Item { name, children }
    }

    fn rows() -> Vec<Item> {
        vec![
            item(
                "b",
                vec![item("b2", vec![]), item("b1", vec![item("b1x", vec![])])],
            ),
            item("a", vec![]),
        ]
    }

    #[test]
    fn filtering_keeps_ancestors_and_sorting_orders_siblings() {
        let rows = rows();
        let children: ChildRows<'_, Item> = Box::new(|row: &Item| row.children.as_slice());
        let mut forest = Forest::build(&rows, Some(&children));
        forest.sort(|siblings| {
            let mut order: Vec<usize> = (0..siblings.len()).collect();
            order.sort_by_key(|at| siblings[*at].name);
            order
        });
        let names = |forest: &Forest<'_, Item>| -> Vec<(&str, usize)> {
            forest
                .walk(&forest.roots, |_| true)
                .into_iter()
                .map(|(at, level)| (forest.rows[at].name, level))
                .collect()
        };
        assert_eq!(
            names(&forest),
            vec![("a", 1), ("b", 1), ("b1", 2), ("b1x", 3), ("b2", 2)]
        );
        forest.retain(|row| row.name == "b1x");
        assert_eq!(names(&forest), vec![("b", 1), ("b1", 2), ("b1x", 3)]);
    }

    #[test]
    fn layout_follows_expansion_and_adds_detail_rows() {
        let rows = rows();
        let children: ChildRows<'_, Item> = Box::new(|row: &Item| row.children.as_slice());
        let forest = Forest::build(&rows, Some(&children));
        let expanded: BTreeSet<String> = ["b".to_owned()].into();
        let key = |row: &Item| row.name.to_owned();
        let detail = |row: &Item| row.name == "b";
        let nodes = lay_out(&forest, &forest.roots, &key, Some(&detail), &expanded);
        let shown: Vec<(&str, usize, NodeKind, bool)> = nodes
            .iter()
            .map(|node| (node.key.as_str(), node.level, node.kind, node.expandable))
            .collect();
        assert_eq!(
            shown,
            vec![
                ("b", 1, NodeKind::Data, true),
                ("b\u{0}detail", 1, NodeKind::Detail, false),
                ("b2", 2, NodeKind::Data, false),
                ("b1", 2, NodeKind::Data, true),
                ("a", 1, NodeKind::Data, false),
            ]
        );
        assert_eq!(nodes[3].parent.as_deref(), Some("b"));
    }
}
