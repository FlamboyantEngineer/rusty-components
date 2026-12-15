//! Hierarchical options for the tree select (RC-SELECT-FIELD-9, RC-SELECT-FIELD-10): the nodes a
//! caller gives, an index of their parents and leaves, the rows an open tree shows and the
//! propagation of a multiple choice through branches.

use std::collections::{HashMap, HashSet};

use super::PickerOption;
use crate::{
    Glyph,
    text_match::{MatchOptions, normalize_match_text},
};

/// One node of a tree select: an option with children, which make it a branch.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeNode {
    /// The id the value holds.
    pub id: String,
    /// The text shown and searched (`getTextValue`).
    pub label: String,
    /// A glyph before the label.
    pub icon: Option<Glyph>,
    /// Cannot be chosen.
    pub disabled: bool,
    /// The nodes under this one.
    pub children: Vec<TreeNode>,
}

impl TreeNode {
    /// A leaf with an id and a label.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            disabled: false,
            children: Vec::new(),
        }
    }

    /// Sets the children, which make the node a branch.
    #[must_use]
    pub fn children(mut self, children: impl IntoIterator<Item = TreeNode>) -> Self {
        self.children = children.into_iter().collect();
        self
    }

    /// Sets a glyph before the label.
    #[must_use]
    pub fn icon(mut self, icon: Glyph) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Marks the node as not choosable.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// How a tree select reads a chosen node (`valueDisplay`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ValueDisplay {
    /// The node's own label (the default).
    #[default]
    Label,
    /// The labels of its ancestors and itself, joined by `/` (`Europe/Norway/Oslo`).
    Path,
}

/// One indexed node.
#[derive(Debug)]
pub(crate) struct Indexed<'n> {
    pub node: &'n TreeNode,
    pub parent: Option<usize>,
    pub depth: usize,
    pub children: Vec<usize>,
}

/// The nodes in reading order with their parents and children.
#[derive(Debug)]
pub(crate) struct TreeIndex<'n> {
    pub nodes: Vec<Indexed<'n>>,
    by_id: HashMap<&'n str, usize>,
}

/// How a visible tree row draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TreeLook {
    pub depth: usize,
    /// `Some(expanded)` for a branch.
    pub branch: Option<bool>,
    /// Some but not all of a branch's descendants are chosen.
    pub partial: bool,
}

impl<'n> TreeIndex<'n> {
    /// Indexes `roots` depth first with an explicit stack.
    pub(crate) fn new(roots: &'n [TreeNode]) -> Self {
        let mut nodes: Vec<Indexed<'n>> = Vec::new();
        let mut by_id = HashMap::new();
        let mut stack: Vec<(&'n TreeNode, Option<usize>, usize)> =
            roots.iter().rev().map(|node| (node, None, 0)).collect();
        while let Some((node, parent, depth)) = stack.pop() {
            let at = nodes.len();
            by_id.entry(node.id.as_str()).or_insert(at);
            if let Some(parent) = parent {
                nodes[parent].children.push(at);
            }
            nodes.push(Indexed {
                node,
                parent,
                depth,
                children: Vec::new(),
            });
            stack.extend(
                node.children
                    .iter()
                    .rev()
                    .map(|child| (child, Some(at), depth + 1)),
            );
        }
        Self { nodes, by_id }
    }

    /// The index of the node `id`.
    pub(crate) fn find(&self, id: &str) -> Option<usize> {
        self.by_id.get(id).copied()
    }

    /// The node `id`.
    pub(crate) fn node(&self, id: &str) -> Option<&'n TreeNode> {
        self.find(id).map(|at| self.nodes[at].node)
    }

    /// Whether `id` names a branch.
    pub(crate) fn is_branch(&self, id: &str) -> bool {
        self.find(id)
            .is_some_and(|at| !self.nodes[at].children.is_empty())
    }

    /// The ancestors of node `at`, nearest first.
    pub(crate) fn ancestors(&self, at: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(self.nodes[at].parent, |&parent| self.nodes[parent].parent)
    }

    /// Node `at` and every node under it, in reading order.
    pub(crate) fn subtree(&self, at: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut stack = vec![at];
        while let Some(next) = stack.pop() {
            out.push(next);
            stack.extend(self.nodes[next].children.iter().rev());
        }
        out
    }

    /// How `id` reads in the trigger and its chip.
    pub(crate) fn display(&self, id: &str, display: ValueDisplay) -> Option<String> {
        let at = self.find(id)?;
        let label = self.nodes[at].node.label.clone();
        Some(match display {
            ValueDisplay::Label => label,
            ValueDisplay::Path => {
                let mut parts: Vec<&str> = self
                    .ancestors(at)
                    .map(|parent| self.nodes[parent].node.label.as_str())
                    .collect();
                parts.reverse();
                parts.push(&label);
                parts.join("/")
            }
        })
    }

    /// The distinct ancestors of the chosen ids: the branches an opening expands.
    pub(crate) fn expanded_for(&self, chosen: &[String]) -> Vec<String> {
        let mut seen: HashSet<usize> = HashSet::new();
        for id in chosen {
            let Some(at) = self.find(id) else { continue };
            for parent in self.ancestors(at) {
                if !seen.insert(parent) {
                    break;
                }
            }
        }
        let mut out: Vec<usize> = seen.into_iter().collect();
        out.sort_unstable();
        out.into_iter()
            .map(|at| self.nodes[at].node.id.clone())
            .collect()
    }

    /// The rows an open tree shows: every root and the children of expanded branches; while
    /// filtering, the nodes whose label holds every word, with their ancestors and descendants,
    /// all expanded.
    pub(crate) fn visible(&self, expanded: &[String], filter: &str) -> Vec<(usize, bool)> {
        let words: Vec<String> = normalize_match_text(
            filter.trim(),
            MatchOptions {
                ignore_accents: true,
                ..MatchOptions::default()
            },
        )
        .split_whitespace()
        .map(str::to_owned)
        .collect();
        if words.is_empty() {
            let mut out = Vec::new();
            let mut stack: Vec<usize> = self
                .nodes
                .iter()
                .enumerate()
                .filter(|(_, node)| node.parent.is_none())
                .map(|(at, _)| at)
                .rev()
                .collect();
            while let Some(at) = stack.pop() {
                let open = expanded.contains(&self.nodes[at].node.id);
                out.push((at, open));
                if open {
                    stack.extend(self.nodes[at].children.iter().rev());
                }
            }
            return out;
        }
        let options = MatchOptions {
            ignore_accents: true,
            ..MatchOptions::default()
        };
        let mut shown = vec![false; self.nodes.len()];
        for (at, node) in self.nodes.iter().enumerate() {
            let label = normalize_match_text(&node.node.label, options);
            if words.iter().all(|word| label.contains(word.as_str())) {
                for inner in self.subtree(at) {
                    shown[inner] = true;
                }
                for parent in self.ancestors(at) {
                    shown[parent] = true;
                }
            }
        }
        shown
            .iter()
            .enumerate()
            .filter(|(_, shown)| **shown)
            .map(|(at, _)| (at, true))
            .collect()
    }

    /// The options and looks of `rows` for the picker list.
    pub(crate) fn row_options(
        &self,
        rows: &[(usize, bool)],
        chosen: &HashSet<usize>,
    ) -> (Vec<PickerOption>, HashMap<String, TreeLook>) {
        let mut options = Vec::with_capacity(rows.len());
        let mut looks = HashMap::new();
        for &(at, open) in rows {
            let indexed = &self.nodes[at];
            let node = indexed.node;
            let mut option = PickerOption::new(node.id.clone(), node.label.clone());
            option.icon = node.icon;
            option.disabled = node.disabled;
            options.push(option);
            let branch = !indexed.children.is_empty();
            let partial = branch
                && !chosen.contains(&at)
                && self.subtree(at).iter().any(|inner| chosen.contains(inner));
            looks.insert(
                node.id.clone(),
                TreeLook {
                    depth: indexed.depth,
                    branch: branch.then_some(open),
                    partial,
                },
            );
        }
        (options, looks)
    }

    /// The chosen nodes of `value`: with propagation, a branch is chosen exactly when all its
    /// children are, and its own id counts only when branches are choosable.
    pub(crate) fn chosen(&self, value: &[String], propagation: bool) -> HashSet<usize> {
        let mut chosen: HashSet<usize> = value.iter().filter_map(|id| self.find(id)).collect();
        if propagation {
            // A chosen branch takes its descendants along.
            for at in chosen.clone() {
                chosen.extend(self.subtree(at));
            }
            // Bottom up: a branch is chosen exactly when all its children are.
            for at in (0..self.nodes.len()).rev() {
                let children = &self.nodes[at].children;
                if !children.is_empty() {
                    if children.iter().all(|child| chosen.contains(child)) {
                        chosen.insert(at);
                    } else {
                        chosen.remove(&at);
                    }
                }
            }
        }
        chosen
    }

    /// The value for the chosen nodes in reading order: leaves only unless branches are
    /// choosable; ids that name no node stay at the end.
    pub(crate) fn value_of(
        &self,
        chosen: &HashSet<usize>,
        previous: &[String],
        branches: bool,
    ) -> Vec<String> {
        let mut out: Vec<String> = (0..self.nodes.len())
            .filter(|at| chosen.contains(at))
            .filter(|&at| branches || self.nodes[at].children.is_empty())
            .map(|at| self.nodes[at].node.id.clone())
            .collect();
        out.extend(
            previous
                .iter()
                .filter(|id| self.find(id).is_none())
                .cloned(),
        );
        out
    }

    /// Toggles node `id` in a multiple choice and returns the new value.
    pub(crate) fn toggle(
        &self,
        value: &[String],
        id: &str,
        propagation: bool,
        branches: bool,
    ) -> Vec<String> {
        let Some(at) = self.find(id) else {
            return value.to_vec();
        };
        if !propagation {
            let mut out = value.to_vec();
            if let Some(pos) = out.iter().position(|chosen| chosen == id) {
                out.remove(pos);
            } else if branches || self.nodes[at].children.is_empty() {
                out.push(id.to_owned());
            }
            return out;
        }
        let mut chosen = self.chosen(value, true);
        if chosen.contains(&at) {
            for inner in self.subtree(at) {
                chosen.remove(&inner);
            }
            for parent in self.ancestors(at) {
                chosen.remove(&parent);
            }
        } else {
            chosen.extend(
                self.subtree(at)
                    .into_iter()
                    .filter(|&inner| !self.nodes[inner].node.disabled),
            );
        }
        let chosen = self.chosen(&self.value_of(&chosen, &[], true), true);
        self.value_of(&chosen, value, branches)
    }

    /// The ids a multiple choice shows as chips: every chosen id, or with propagation each
    /// chosen node whose parent is not chosen.
    pub(crate) fn chip_ids(&self, value: &[String], propagation: bool) -> Vec<String> {
        if !propagation {
            return value.to_vec();
        }
        let chosen = self.chosen(value, true);
        let mut out: Vec<String> = (0..self.nodes.len())
            .filter(|at| chosen.contains(at))
            .filter(|&at| {
                self.nodes[at]
                    .parent
                    .is_none_or(|parent| !chosen.contains(&parent))
            })
            .map(|at| self.nodes[at].node.id.clone())
            .collect();
        out.extend(value.iter().filter(|id| self.find(id).is_none()).cloned());
        out
    }
}
