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
    /// Each row's nested rows, in order; empty when no row can nest any.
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
            children: Vec::new(),
            roots: (0..rows.len()).collect(),
        };
        let Some(child_rows) = child_rows else {
            return forest;
        };
        forest.children = vec![Vec::new(); rows.len()];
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
        if self.children.is_empty() {
            let rows = &self.rows;
            self.roots
                .retain(|root| rows.get(*root).is_some_and(|row| passes(row)));
            return;
        }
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

/// What decides the drawn rows of a [`Forest`].
pub(super) struct RowLayout<'f, 'a, T> {
    pub forest: &'f Forest<'a, T>,
    pub key: &'f dyn Fn(&T) -> String,
    pub has_detail: Option<&'f dyn Fn(&T) -> bool>,
    pub expanded: &'f BTreeSet<String>,
}

impl<'a, T> RowLayout<'_, 'a, T> {
    /// Adds the drawn rows of `roots` to `nodes`, under `parent` and `depth` levels of groups: each
    /// row, then while expanded its detail row and its nested rows (RC-TABLE-9.1, RC-TABLE-9.2).
    pub fn add(
        &self,
        roots: &[usize],
        depth: usize,
        parent: Option<&str>,
        nodes: &mut Vec<Node<'a, T>>,
    ) {
        // Each waiting row with its level and the place of the node it is nested under.
        let mut stack: Vec<(usize, usize, Option<usize>)> = roots
            .iter()
            .rev()
            .map(|at| (*at, depth + 1, None))
            .collect();
        while let Some((at, level, under)) = stack.pop() {
            let Some(row) = self.forest.row(at) else {
                continue;
            };
            let key = (self.key)(row);
            let open = self.expanded.contains(&key);
            let with_detail = self.has_detail.is_some_and(|has| has(row));
            let children = self.forest.children_of(at);
            let parent = match under {
                Some(under) => nodes.get(under).map(|node| node.key.clone()),
                None => parent.map(str::to_owned),
            };
            if open {
                let place = Some(nodes.len());
                stack.extend(
                    children
                        .iter()
                        .rev()
                        .map(|child| (*child, level + 1, place)),
                );
            }
            let detail = (open && with_detail).then(|| Node {
                row,
                key: detail_key(&key),
                level,
                kind: NodeKind::Detail,
                expandable: false,
                expanded: false,
                parent: Some(key.clone()),
                group: None,
                pin: None,
            });
            nodes.push(Node {
                row,
                key,
                level,
                kind: NodeKind::Data,
                expandable: with_detail || !children.is_empty(),
                expanded: open,
                parent,
                group: None,
                pin: None,
            });
            nodes.extend(detail);
        }
    }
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
        let layout = RowLayout {
            forest: &forest,
            key: &key,
            has_detail: Some(&detail),
            expanded: &expanded,
        };
        let mut nodes = Vec::new();
        layout.add(&forest.roots, 0, None, &mut nodes);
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

    /// RC-TABLE-13.2: the rows of a group stand under it, laid out into the one list, and each
    /// row's key is asked for once.
    #[test]
    fn rows_of_a_group_join_the_list_under_it() {
        let rows = rows();
        let children: ChildRows<'_, Item> = Box::new(|row: &Item| row.children.as_slice());
        let forest = Forest::build(&rows, Some(&children));
        let expanded: BTreeSet<String> = ["b".to_owned()].into();
        let asked = std::cell::Cell::new(0);
        let key = |row: &Item| {
            asked.set(asked.get() + 1);
            row.name.to_owned()
        };
        let layout = RowLayout {
            forest: &forest,
            key: &key,
            has_detail: None,
            expanded: &expanded,
        };
        let mut nodes = Vec::new();
        layout.add(&[1], 1, Some("first"), &mut nodes);
        layout.add(&[0], 1, Some("second"), &mut nodes);
        let shown: Vec<(&str, usize, Option<&str>)> = nodes
            .iter()
            .map(|node| (node.key.as_str(), node.level, node.parent.as_deref()))
            .collect();
        assert_eq!(
            shown,
            vec![
                ("a", 2, Some("first")),
                ("b", 2, Some("second")),
                ("b2", 3, Some("b")),
                ("b1", 3, Some("b")),
            ]
        );
        assert_eq!(asked.get(), nodes.len(), "a key was asked for again");
    }
}
