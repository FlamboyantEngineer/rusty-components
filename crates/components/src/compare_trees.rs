//! Two hierarchies aligned row by row, nodes matched by id (RC-TREE-COMPARE-1, ui-components
//! `src/utils/compare-trees.ts`). Indexing and alignment use explicit stacks, never recursion.

use std::collections::{HashMap, HashSet};

use crate::diff::{DiffKind, diff_ranges, hunk_items};

/// A node of a compared hierarchy.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CompareTreeNode {
    /// Identifies the node in both trees; unique within each tree.
    pub id: String,
    /// What the node shows.
    pub label: String,
    /// The nodes under it.
    pub children: Vec<CompareTreeNode>,
}

impl CompareTreeNode {
    /// A node without children.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            children: Vec::new(),
        }
    }

    /// The nodes under it.
    #[must_use]
    pub fn children(mut self, children: Vec<CompareTreeNode>) -> Self {
        self.children = children;
        self
    }
}

/// How a row differs between the left and the right tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TreeChange {
    /// Both trees hold the node, equal, in the same place.
    Unchanged,
    /// Only the right tree holds it.
    Added,
    /// Only the left tree holds it.
    Removed,
    /// Both trees hold it in the same place, not equal.
    Changed,
    /// Both trees hold it under another parent or in another order.
    Moved,
}

/// How many nodes were added, removed, changed and moved; a moved node counts once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TreeChangeCounts {
    /// Nodes only the right tree holds.
    pub added: usize,
    /// Nodes only the left tree holds.
    pub removed: usize,
    /// Nodes in place but not equal.
    pub changed: usize,
    /// Nodes in another place.
    pub moved: usize,
}

impl TreeChangeCounts {
    /// Whether the trees differ at all.
    pub fn any(&self) -> bool {
        self.added + self.removed + self.changed + self.moved > 0
    }
}

/// One aligned row: a node on the left, on the right or on both sides, and its child rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComparedTreeRow {
    /// Unique among rows: the node's id, or an unused `moved-from:<id>` for its old position.
    pub id: String,
    /// The node's id.
    pub node_id: String,
    /// The node's label in the left tree, when the row shows it there.
    pub left: Option<String>,
    /// The node's label in the right tree, when the row shows it there.
    pub right: Option<String>,
    /// How the row differs.
    pub change: TreeChange,
    /// For a moved node, the id of its row at the other position.
    pub counterpart_id: Option<String>,
    /// The rows under it.
    pub children: Vec<ComparedTreeRow>,
}

impl Drop for ComparedTreeRow {
    /// Takes the rows below apart with a stack, so a deep tree never overflows the thread's
    /// stack.
    fn drop(&mut self) {
        let mut stack = std::mem::take(&mut self.children);
        while let Some(mut row) = stack.pop() {
            stack.append(&mut row.children);
        }
    }
}

/// The aligned rows of two trees and the counts of each difference.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeComparison {
    /// The rows, nested like the trees.
    pub rows: Vec<ComparedTreeRow>,
    /// The counts of each difference.
    pub counts: TreeChangeCounts,
}

struct Comparison<'a, F> {
    left: HashMap<&'a str, &'a CompareTreeNode>,
    right: HashMap<&'a str, &'a CompareTreeNode>,
    is_equal: F,
    counts: TreeChangeCounts,
    moved_from: HashMap<String, String>,
    row_ids: HashSet<String>,
}

fn index_tree(nodes: &[CompareTreeNode]) -> HashMap<&str, &CompareTreeNode> {
    let mut index = HashMap::new();
    let mut stack: Vec<&CompareTreeNode> = nodes.iter().rev().collect();
    while let Some(node) = stack.pop() {
        index.insert(node.id.as_str(), node);
        stack.extend(node.children.iter().rev());
    }
    index
}

impl<F: FnMut(&CompareTreeNode, &CompareTreeNode) -> bool> Comparison<'_, F> {
    /// The old position's row id of a moved node: `moved-from:<id>`, suffixed `:2`, `:3`… past
    /// ids already taken (RC-TREE-COMPARE-1.3).
    fn moved_from_id(&mut self, id: &str) -> String {
        if let Some(known) = self.moved_from.get(id) {
            return known.clone();
        }
        let base = format!("moved-from:{id}");
        let mut candidate = base.clone();
        let mut suffix = 2;
        while self.row_ids.contains(&candidate) {
            candidate = format!("{base}:{suffix}");
            suffix += 1;
        }
        self.row_ids.insert(candidate.clone());
        self.moved_from.insert(id.to_owned(), candidate.clone());
        candidate
    }

    fn row(&mut self, kind: DiffKind, id: &str) -> ComparedTreeRow {
        let row = |change, left: Option<&CompareTreeNode>, right: Option<&CompareTreeNode>| {
            ComparedTreeRow {
                id: id.to_owned(),
                node_id: id.to_owned(),
                left: left.map(|node| node.label.clone()),
                right: right.map(|node| node.label.clone()),
                change,
                counterpart_id: None,
                children: Vec::new(),
            }
        };
        match kind {
            DiffKind::Equal => {
                let (left, right) = (self.left.get(id).copied(), self.right.get(id).copied());
                let change = match (left, right) {
                    (Some(left), Some(right)) if !(self.is_equal)(left, right) => {
                        self.counts.changed += 1;
                        TreeChange::Changed
                    }
                    _ => TreeChange::Unchanged,
                };
                row(change, left, right)
            }
            DiffKind::Delete => {
                let left = self.left.get(id).copied();
                if self.right.contains_key(id) {
                    let mut moved = row(TreeChange::Moved, left, None);
                    moved.id = self.moved_from_id(id);
                    moved.counterpart_id = Some(id.to_owned());
                    return moved;
                }
                self.counts.removed += 1;
                row(TreeChange::Removed, left, None)
            }
            DiffKind::Insert => {
                let right = self.right.get(id).copied();
                if self.left.contains_key(id) {
                    self.counts.moved += 1;
                    let mut moved = row(TreeChange::Moved, None, right);
                    moved.counterpart_id = Some(self.moved_from_id(id));
                    return moved;
                }
                self.counts.added += 1;
                row(TreeChange::Added, None, right)
            }
        }
    }
}

/// A sibling list being aligned: its parent row's place and the entries left.
struct Frame<'a> {
    parent: Option<usize>,
    entries: std::vec::IntoIter<(DiffKind, &'a str)>,
}

/// Two sibling lists aligned on their longest common run of ids.
fn align<'a>(
    left: &'a [CompareTreeNode],
    right: &'a [CompareTreeNode],
) -> Vec<(DiffKind, &'a str)> {
    let ids = |nodes: &'a [CompareTreeNode]| {
        nodes
            .iter()
            .map(|node| node.id.as_str())
            .collect::<Vec<_>>()
    };
    let (left, right) = (ids(left), ids(right));
    diff_ranges(&left, &right)
        .into_iter()
        .flat_map(|hunk| {
            let kind = hunk.0;
            let ids = hunk_items(hunk, &left, &right).iter();
            ids.map(move |id| (kind, *id))
        })
        .collect()
}

/// Aligns two hierarchies, matching nodes by id, equal when their labels are
/// (RC-TREE-COMPARE-1).
pub fn compare_trees(left: &[CompareTreeNode], right: &[CompareTreeNode]) -> TreeComparison {
    compare_trees_with(left, right, |left, right| left.label == right.label)
}

/// Aligns two hierarchies, matching nodes by id: a node in the same place on both sides is one
/// row, `Unchanged` when `is_equal` holds and `Changed` otherwise; a node on one side only is
/// `Added` or `Removed` with its subtree; a node in another place is `Moved` and has two rows,
/// its old position (left only, no children) and its new one (right only, its children compared
/// under it), each naming the other. `is_equal` runs in depth-first reading order
/// (RC-TREE-COMPARE-1.1 to 1.4).
pub fn compare_trees_with(
    left: &[CompareTreeNode],
    right: &[CompareTreeNode],
    is_equal: impl FnMut(&CompareTreeNode, &CompareTreeNode) -> bool,
) -> TreeComparison {
    let mut comparison = Comparison {
        left: index_tree(left),
        right: index_tree(right),
        is_equal,
        counts: TreeChangeCounts::default(),
        moved_from: HashMap::new(),
        row_ids: HashSet::new(),
    };
    comparison.row_ids = comparison
        .left
        .keys()
        .chain(comparison.right.keys())
        .map(|id| (*id).to_owned())
        .collect();
    // Rows in reading order, each with its parent's place, and the child places of each.
    let mut flat: Vec<(ComparedTreeRow, Vec<usize>)> = Vec::new();
    let mut roots = Vec::new();
    let mut stack = vec![Frame {
        parent: None,
        entries: align(left, right).into_iter(),
    }];
    while let Some(frame) = stack.last_mut() {
        let Some((kind, id)) = frame.entries.next() else {
            stack.pop();
            continue;
        };
        let parent = frame.parent;
        let row = comparison.row(kind, id);
        let at = flat.len();
        match parent {
            Some(parent) => {
                if let Some((_, children)) = flat.get_mut(parent) {
                    children.push(at);
                }
            }
            None => roots.push(at),
        }
        let old_position = row.change == TreeChange::Moved && row.right.is_none();
        flat.push((row, Vec::new()));
        if old_position {
            continue;
        }
        // The node's children before (its left node's, moved or not) and after.
        let old_children: &[CompareTreeNode] =
            comparison.left.get(id).map_or(&[], |node| &node.children);
        let new_children: &[CompareTreeNode] = if kind == DiffKind::Delete {
            &[]
        } else {
            comparison.right.get(id).map_or(&[], |node| &node.children)
        };
        if old_children.is_empty() && new_children.is_empty() {
            continue;
        }
        stack.push(Frame {
            parent: Some(at),
            entries: align(old_children, new_children).into_iter(),
        });
    }
    // Children sit after their parent in reading order: build from the end.
    let mut built: Vec<Option<ComparedTreeRow>> = Vec::with_capacity(flat.len());
    built.resize_with(flat.len(), || None);
    for (at, (mut row, children)) in flat.into_iter().enumerate().rev() {
        row.children = children
            .iter()
            .filter_map(|child| built.get_mut(*child).and_then(Option::take))
            .collect();
        if let Some(slot) = built.get_mut(at) {
            *slot = Some(row);
        }
    }
    TreeComparison {
        rows: roots
            .iter()
            .filter_map(|root| built.get_mut(*root).and_then(Option::take))
            .collect(),
        counts: comparison.counts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: &str, children: Vec<CompareTreeNode>) -> CompareTreeNode {
        CompareTreeNode::new(id, id.to_uppercase()).children(children)
    }

    fn shape(rows: &[ComparedTreeRow]) -> Vec<(String, TreeChange, usize)> {
        rows.iter()
            .map(|row| (row.id.clone(), row.change, row.children.len()))
            .collect()
    }

    // RC-TREE-COMPARE-1.1, 1.2, 1.4: rows pair by id, one-sided nodes keep their subtrees, and
    // left-only rows come first.
    #[test]
    fn aligns_added_removed_and_changed() {
        let left = vec![
            node("a", vec![node("a1", vec![])]),
            node("b", vec![node("b1", vec![])]),
        ];
        let mut right = vec![node("a", vec![node("a1", vec![])]), node("c", vec![])];
        right[0].children[0].label = "First".to_owned();
        let comparison = compare_trees(&left, &right);
        assert_eq!(
            shape(&comparison.rows),
            vec![
                ("a".to_owned(), TreeChange::Unchanged, 1),
                ("b".to_owned(), TreeChange::Removed, 1),
                ("c".to_owned(), TreeChange::Added, 0),
            ]
        );
        assert_eq!(comparison.rows[0].children[0].change, TreeChange::Changed);
        assert_eq!(comparison.rows[1].children[0].change, TreeChange::Removed);
        assert_eq!(
            comparison.counts,
            TreeChangeCounts {
                added: 1,
                removed: 2,
                changed: 1,
                moved: 0
            }
        );
    }

    // RC-TREE-COMPARE-1.3: a node under another parent has two rows that name each other; a
    // colliding old-position id takes a suffix.
    #[test]
    fn moved_nodes_link_their_positions() {
        let left = vec![
            node("a", vec![node("x", vec![node("x1", vec![])])]),
            node("b", vec![]),
            node("moved-from:x", vec![]),
        ];
        let right = vec![
            node("a", vec![]),
            node("b", vec![node("x", vec![node("x1", vec![])])]),
            node("moved-from:x", vec![]),
        ];
        let comparison = compare_trees(&left, &right);
        let old = &comparison.rows[0].children[0];
        assert_eq!(old.id, "moved-from:x:2");
        assert_eq!(old.counterpart_id.as_deref(), Some("x"));
        assert_eq!(old.children.len(), 0);
        let new = &comparison.rows[1].children[0];
        assert_eq!(new.counterpart_id.as_deref(), Some("moved-from:x:2"));
        assert_eq!(new.children[0].change, TreeChange::Unchanged);
        assert_eq!(comparison.counts.moved, 1);
    }

    // RC-TREE-COMPARE-1.3: a node and its parent swapping places stay finite.
    #[test]
    fn swapped_parent_and_child_stay_finite() {
        let left = vec![node("p", vec![node("c", vec![])])];
        let right = vec![node("c", vec![node("p", vec![])])];
        let comparison = compare_trees(&left, &right);
        assert_eq!(comparison.counts.moved, 2);
    }

    // RC-TREE-COMPARE-1.1: deep trees align without recursion.
    #[test]
    fn aligns_deep_trees() {
        let chain = |top: &str| {
            let mut deep = CompareTreeNode::new("n0", "N");
            for level in 1..1_000 {
                deep = CompareTreeNode::new(format!("n{level}"), "N").children(vec![deep]);
            }
            deep.label = top.to_owned();
            deep
        };
        let (deep, other) = (chain("N"), chain("Top"));
        let comparison = compare_trees(&[deep], &[other]);
        assert_eq!(comparison.counts.changed, 1);
    }
}
