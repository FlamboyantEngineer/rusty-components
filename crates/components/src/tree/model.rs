//! The tree's data walks: rows shown, filtering, selection propagation and lookups. Every walk is
//! iterative, so deep hierarchies never recurse (RC-TREE-5.2, RC-TREE-6.1).

use std::collections::{BTreeMap, BTreeSet};

use crate::common::flag;
use crate::text_match::{MatchOptions, split_match_terms, terms_matcher};

use super::TreeNode;

/// One node met in a preorder walk.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Visit<'a> {
    pub node: &'a TreeNode,
    /// The index of the parent's visit, if any.
    pub parent: Option<usize>,
    /// 1 for a top-level node.
    pub level: usize,
    /// One past the last visit of this node's subtree: its children start at the next index and
    /// each child's own `end` leads to its next sibling.
    pub end: usize,
}

/// The direct children of the visit at `index`, in order, found by skipping their subtrees.
pub(crate) fn children<'v>(
    visits: &'v [Visit<'_>],
    index: usize,
) -> impl Iterator<Item = usize> + 'v {
    let end = visits.get(index).map_or(index, |visit| visit.end);
    std::iter::successors(Some(index + 1), move |&child| {
        visits.get(child).map(|visit| visit.end)
    })
    .take_while(move |&child| child < end)
}

/// Every loaded node, in reading order.
pub(crate) fn preorder(nodes: &[TreeNode]) -> Vec<Visit<'_>> {
    let mut visits = Vec::new();
    // (node, parent visit, level), pushed in reverse so the first child pops first.
    let mut stack: Vec<(&TreeNode, Option<usize>, usize)> =
        nodes.iter().rev().map(|node| (node, None, 1)).collect();
    while let Some((node, parent, level)) = stack.pop() {
        let index = visits.len();
        visits.push(Visit {
            node,
            parent,
            level,
            end: index + 1,
        });
        stack.extend(
            node.children
                .iter()
                .rev()
                .map(|child| (child, Some(index), level + 1)),
        );
    }
    // Descendants come after their ancestors, so a backward pass closes every subtree.
    for index in (0..visits.len()).rev() {
        let Some((parent, end)) = visits
            .get(index)
            .and_then(|visit| Some((visit.parent?, visit.end)))
        else {
            continue;
        };
        if let Some(parent) = visits.get_mut(parent) {
            parent.end = parent.end.max(end);
        }
    }
    visits
}

/// What [`filter_shown`] reads of the visits: each node's id, text and its parent's place.
pub(crate) struct Filtered<'v, 'a>(pub &'v [Visit<'a>]);

impl std::hash::Hash for Filtered<'_, '_> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        for visit in self.0 {
            visit.node.id.hash(state);
            visit.node.text().hash(state);
            visit.parent.hash(state);
        }
    }
}

/// The ids of the visits a filter shows: matches, their ancestors and their descendants
/// (RC-TREE-6.1). `None` while the filter is blank.
pub(crate) fn filter_shown(visits: &[Visit<'_>], filter: &str) -> Option<BTreeSet<usize>> {
    let options = MatchOptions {
        ignore_accents: true,
        ..MatchOptions::default()
    };
    let terms = split_match_terms(filter, options);
    if terms.is_empty() {
        return None;
    }
    let holds_terms = terms_matcher(&terms, options);
    let mut shown = BTreeSet::new();
    // Each node is matched once; whether an ancestor matched passes down the preorder, where a
    // parent always comes before its children.
    let mut matched = Vec::with_capacity(visits.len());
    let mut ancestor_matched = Vec::with_capacity(visits.len());
    for (index, visit) in visits.iter().enumerate() {
        let here_matched = holds_terms(visit.node.text());
        // A descendant of a match shows.
        let ancestor_shown = visit
            .parent
            .is_some_and(|parent| flag(&matched, parent) || flag(&ancestor_matched, parent));
        matched.push(here_matched);
        ancestor_matched.push(ancestor_shown);
        if here_matched || ancestor_shown {
            shown.insert(index);
            let mut at = visit.parent;
            while let Some(here) = at {
                if !shown.insert(here) {
                    break;
                }
                at = visits.get(here).and_then(|visit| visit.parent);
            }
        }
    }
    Some(shown)
}

/// The ids of every ancestor of a filter match: what the filter opens first (RC-TREE-6.1).
pub(crate) fn match_ancestors(visits: &[Visit<'_>], filter: &str) -> BTreeSet<String> {
    let options = MatchOptions {
        ignore_accents: true,
        ..MatchOptions::default()
    };
    let terms = split_match_terms(filter, options);
    let holds_terms = terms_matcher(&terms, options);
    let mut open = BTreeSet::new();
    for visit in visits {
        if holds_terms(visit.node.text()) {
            let mut at = visit.parent;
            while let Some(up) = at.and_then(|here| visits.get(here)) {
                if !open.insert(up.node.id.clone()) {
                    break;
                }
                at = up.parent;
            }
        }
    }
    open
}

/// The loaded descendants of `node` that are not disabled, in reading order.
fn enabled_descendants(node: &TreeNode) -> Vec<&TreeNode> {
    let mut out = Vec::new();
    let mut stack: Vec<&TreeNode> = node.children.iter().rev().collect();
    while let Some(next) = stack.pop() {
        if !next.disabled {
            out.push(next);
        }
        stack.extend(next.children.iter().rev());
    }
    out
}

/// Selects or deselects `id` and its enabled loaded descendants, then makes every branch
/// selected exactly when all its enabled children are (RC-TREE-5.2).
pub(crate) fn propagate(nodes: &[TreeNode], selected: &mut BTreeSet<String>, id: &str, on: bool) {
    let visits = preorder(nodes);
    let Some(visit) = visits.iter().find(|visit| visit.node.id == id) else {
        return;
    };
    let mut changed = vec![visit.node];
    changed.extend(enabled_descendants(visit.node));
    for node in changed {
        if on {
            selected.insert(node.id.clone());
        } else {
            selected.remove(&node.id);
        }
    }
    settle_branches(&visits, selected);
}

/// Selects the loaded, enabled descendants of every selected branch, so children that load under one
/// arrive selected. Returns whether any was missing (RC-TREE-5.2).
pub(crate) fn select_descendants(visits: &[Visit<'_>], selected: &mut BTreeSet<String>) -> bool {
    if selected.is_empty() {
        return false;
    }
    let mut missing = Vec::new();
    // Whether each visit or an ancestor of it is a selected, enabled row: parents come first.
    let mut covered = Vec::with_capacity(visits.len());
    for visit in visits {
        let node = visit.node;
        let inherited = visit
            .parent
            .is_some_and(|parent: usize| flag(&covered, parent));
        let own = !node.disabled && selected.contains(&node.id);
        if inherited && !own && !node.disabled {
            missing.push(node.id.clone());
        }
        covered.push(inherited || own);
    }
    let any = !missing.is_empty();
    selected.extend(missing);
    any
}

/// Each loaded branch, deepest first, is selected exactly when all its enabled children are.
pub(crate) fn settle_branches(visits: &[Visit<'_>], selected: &mut BTreeSet<String>) {
    for visit in visits.iter().rev() {
        let node = visit.node;
        if node.disabled {
            continue;
        }
        let enabled: Vec<&TreeNode> = node
            .children
            .iter()
            .filter(|child| !child.disabled)
            .collect();
        if enabled.is_empty() {
            continue;
        }
        if enabled.iter().all(|child| selected.contains(&child.id)) {
            selected.insert(node.id.clone());
        } else {
            selected.remove(&node.id);
        }
    }
}

/// The ids of rows not selected while a descendant is: their checkboxes show mixed.
pub(crate) fn indeterminate(visits: &[Visit<'_>], selected: &BTreeSet<String>) -> BTreeSet<String> {
    let mut mixed = BTreeSet::new();
    for visit in visits {
        if selected.contains(&visit.node.id) {
            let mut at = visit.parent;
            while let Some(up) = at.and_then(|here| visits.get(here)) {
                let id = &up.node.id;
                if selected.contains(id) || !mixed.insert(id.clone()) {
                    break;
                }
                at = up.parent;
            }
        }
    }
    mixed
}

/// Why a row cannot be revealed (RC-TREE-9.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevealMiss {
    /// No loaded node has the id.
    Missing,
    /// The filter hides it.
    Filtered,
    /// A collapsed ancestor holds it.
    Collapsed,
}

/// What the rows a section groups: the section's id, its label and its items' visit indices.
pub(crate) type Sections = Vec<(String, String, Vec<usize>)>;

/// Groups top-level visits by section, in the order of each section's first item; top-level
/// items without one come first (RC-TREE-8.1).
pub(crate) fn sections(visits: &[Visit<'_>]) -> (Vec<usize>, Sections) {
    let mut loose = Vec::new();
    let mut groups: Sections = Vec::new();
    let mut place: BTreeMap<String, usize> = BTreeMap::new();
    for (index, visit) in visits.iter().enumerate() {
        if visit.parent.is_some() {
            continue;
        }
        match &visit.node.section {
            None => loose.push(index),
            Some((id, label)) => {
                let at = *place.entry(id.clone()).or_insert_with(|| {
                    groups.push((id.clone(), label.clone(), Vec::new()));
                    groups.len() - 1
                });
                if let Some((_, _, members)) = groups.get_mut(at) {
                    members.push(index);
                }
            }
        }
    }
    (loose, groups)
}

/// A tree's branches, in reading order (RC-TREE-3.10).
pub(crate) struct Branches<'a> {
    /// Branches whose children are loaded: Expand all opens these.
    pub loaded: Vec<&'a str>,
    /// Every branch, loaded or not: Collapse all closes these.
    pub all: Vec<&'a str>,
}

/// Every branch of `nodes`, loaded or not.
pub(crate) fn branches(nodes: &[TreeNode]) -> Branches<'_> {
    let mut found = Branches {
        loaded: Vec::new(),
        all: Vec::new(),
    };
    let mut stack: Vec<&TreeNode> = nodes.iter().rev().collect();
    while let Some(node) = stack.pop() {
        if !node.children.is_empty() {
            found.loaded.push(node.id.as_str());
            found.all.push(node.id.as_str());
            stack.extend(node.children.iter().rev());
        } else if node.has_children {
            found.all.push(node.id.as_str());
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<TreeNode> {
        vec![
            TreeNode::new("fruit", "Fruit").children(vec![
                TreeNode::new("apple", "Apple").children(vec![
                    TreeNode::new("gala", "Gala"),
                    TreeNode::new("fuji", "Fuji"),
                ]),
                TreeNode::new("pear", "Pear"),
            ]),
            TreeNode::new("nuts", "Nuts").children(vec![TreeNode::new("pecan", "Pecan")]),
            TreeNode::new("salt", "Salt"),
        ]
    }

    // RC-TREE-6: children found by skipping subtrees are the visits naming the parent.
    #[test]
    fn children_skip_subtrees() {
        let nodes = sample();
        let visits = preorder(&nodes);
        for index in 0..visits.len() {
            let scanned: Vec<usize> = (index + 1..visits.len())
                .filter(|child| visits[*child].parent == Some(index))
                .collect();
            assert_eq!(children(&visits, index).collect::<Vec<_>>(), scanned);
        }
    }

    // RC-TREE-6.1: a match shows with its ancestors and its descendants, nothing else.
    #[test]
    fn filter_shows_matches_ancestors_and_descendants() {
        let nodes = sample();
        let visits = preorder(&nodes);
        let ids = |shown: BTreeSet<usize>| -> Vec<&str> {
            shown
                .into_iter()
                .map(|index| visits[index].node.id.as_str())
                .collect()
        };
        let apple = filter_shown(&visits, "apple").expect("a filter");
        assert_eq!(ids(apple), ["fruit", "apple", "gala", "fuji"]);
        let pecan = filter_shown(&visits, "pec").expect("a filter");
        assert_eq!(ids(pecan), ["nuts", "pecan"]);
        assert_eq!(filter_shown(&visits, "  "), None);
    }
}
