//! The tree's data walks: rows shown, filtering, selection propagation and lookups. Every walk is
//! iterative, so deep hierarchies never recurse (RC-TREE-5.2, RC-TREE-6.1).

use std::collections::{BTreeMap, BTreeSet};

use crate::text_match::{MatchOptions, split_match_terms, text_matches_terms};

use super::TreeNode;

/// One node met in a preorder walk.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Visit<'a> {
    pub node: &'a TreeNode,
    /// The index of the parent's visit, if any.
    pub parent: Option<usize>,
    /// 1 for a top-level node.
    pub level: usize,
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
        });
        stack.extend(
            node.children
                .iter()
                .rev()
                .map(|child| (child, Some(index), level + 1)),
        );
    }
    visits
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
    let mut shown = BTreeSet::new();
    for (index, visit) in visits.iter().enumerate() {
        let matched = text_matches_terms(visit.node.text(), &terms, options);
        let ancestor_shown = visit.parent.is_some_and(|parent| {
            // A descendant of a match shows: walk up for a matching ancestor.
            let mut at = Some(parent);
            while let Some(here) = at {
                if text_matches_terms(visits[here].node.text(), &terms, options) {
                    return true;
                }
                at = visits[here].parent;
            }
            false
        });
        if matched || ancestor_shown {
            shown.insert(index);
            let mut at = visit.parent;
            while let Some(here) = at {
                if !shown.insert(here) {
                    break;
                }
                at = visits[here].parent;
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
    let mut open = BTreeSet::new();
    for visit in visits {
        if text_matches_terms(visit.node.text(), &terms, options) {
            let mut at = visit.parent;
            while let Some(here) = at {
                if !open.insert(visits[here].node.id.clone()) {
                    break;
                }
                at = visits[here].parent;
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
            while let Some(here) = at {
                let id = &visits[here].node.id;
                if selected.contains(id) || !mixed.insert(id.clone()) {
                    break;
                }
                at = visits[here].parent;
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
                groups[at].2.push(index);
            }
        }
    }
    (loose, groups)
}
