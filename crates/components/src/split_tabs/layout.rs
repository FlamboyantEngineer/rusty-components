//! The layout of a split tabs surface as plain data, and the moves that change it
//! (`specs/SPLIT-TABS.md`, RC-SPLIT-TABS-1).

use crate::{DropPosition, Orientation};

/// One view: a row of tabs and the panel of its selected tab.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct SplitTabsGroup<T> {
    /// The view's identity, unique in the layout.
    pub id: String,
    /// The view's tabs, in order. A tab belongs to one view.
    pub tabs: Vec<T>,
    /// The view's selected tab; its first tab when unset or not among its tabs.
    pub selected: Option<T>,
}

/// Views side by side or stacked, with a splitter between each pair.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct SplitTabsSplit<T> {
    /// The split's identity, unique in the layout.
    pub id: String,
    /// Side by side (`Horizontal`) or stacked (`Vertical`).
    pub orientation: Orientation,
    /// Two or more views or splits.
    pub children: Vec<SplitTabsNode<T>>,
    /// Each child's share in percent; equal shares when empty or of another length.
    pub sizes: Vec<f32>,
}

/// A view or a split of views.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub enum SplitTabsNode<T> {
    /// A view.
    Group(SplitTabsGroup<T>),
    /// A split of views.
    Split(SplitTabsSplit<T>),
}

/// Where a moved tab lands.
#[derive(Clone, Debug, PartialEq)]
pub enum SplitTabsDrop<T> {
    /// Beside a tab of a view.
    Tab {
        /// The tab it lands beside.
        target: T,
        /// Before or after it.
        position: DropPosition,
    },
    /// At the end of the view `group`.
    Group {
        /// The view's id.
        group: String,
    },
    /// In a new view on one side of the view `group`, splitting it along `orientation`.
    Split {
        /// The view's id.
        group: String,
        /// Side by side or stacked.
        orientation: Orientation,
        /// Before (left or above) or after (right or below) the view.
        position: DropPosition,
    },
}

/// A request to move the tab `key` to `drop`.
#[derive(Clone, Debug, PartialEq)]
pub struct SplitTabsMove<T> {
    /// The tab moved.
    pub key: T,
    /// Where it lands.
    pub drop: SplitTabsDrop<T>,
}

impl<T> SplitTabsGroup<T> {
    /// A view of `tabs`, selecting the first.
    pub fn new(id: impl Into<String>, tabs: Vec<T>) -> Self {
        Self {
            id: id.into(),
            tabs,
            selected: None,
        }
    }
}

impl<T: PartialEq> SplitTabsGroup<T> {
    /// The tab the view shows: its selected tab when it holds it, else its first.
    pub fn shown(&self) -> Option<&T> {
        self.selected
            .as_ref()
            .filter(|key| self.tabs.contains(key))
            .or_else(|| self.tabs.first())
    }
}

impl<T> SplitTabsSplit<T> {
    /// The children's shares, in percent.
    pub fn shares(&self) -> Vec<f32> {
        if self.sizes.len() == self.children.len() {
            self.sizes.clone()
        } else {
            let share = 100.0 / self.children.len().max(1) as f32;
            vec![share; self.children.len()]
        }
    }
}

impl<T> SplitTabsNode<T> {
    /// A lone view of `tabs`.
    pub fn group(id: impl Into<String>, tabs: Vec<T>) -> Self {
        Self::Group(SplitTabsGroup::new(id, tabs))
    }

    /// A split of `children` with equal shares.
    pub fn split(
        id: impl Into<String>,
        orientation: Orientation,
        children: Vec<SplitTabsNode<T>>,
    ) -> Self {
        Self::Split(SplitTabsSplit {
            id: id.into(),
            orientation,
            children,
            sizes: Vec::new(),
        })
    }

    /// The node's id.
    pub fn id(&self) -> &str {
        match self {
            Self::Group(group) => &group.id,
            Self::Split(split) => &split.id,
        }
    }

    /// The views, in reading order.
    pub fn groups(&self) -> Vec<&SplitTabsGroup<T>> {
        match self {
            Self::Group(group) => vec![group],
            Self::Split(split) => split.children.iter().flat_map(Self::groups).collect(),
        }
    }

    fn groups_mut(&mut self) -> Vec<&mut SplitTabsGroup<T>> {
        match self {
            Self::Group(group) => vec![group],
            Self::Split(split) => split
                .children
                .iter_mut()
                .flat_map(Self::groups_mut)
                .collect(),
        }
    }

    fn ids(&self) -> Vec<&str> {
        match self {
            Self::Group(group) => vec![group.id.as_str()],
            Self::Split(split) => std::iter::once(split.id.as_str())
                .chain(split.children.iter().flat_map(Self::ids))
                .collect(),
        }
    }

    /// An id the layout does not use yet, made from `base`.
    fn fresh_id(&self, base: &str) -> String {
        let used = self.ids();
        // One more candidate than there are ids always holds an unused one.
        (2..used.len() + 3)
            .map(|index| format!("{base}-{index}"))
            .find(|id| !used.contains(&id.as_str()))
            .unwrap_or_default()
    }

    /// Sets the shares of the split `id`'s children; false when there is no such split.
    pub fn resize(&mut self, id: &str, sizes: Vec<f32>) -> bool {
        match self {
            Self::Group(_) => false,
            Self::Split(split) if split.id == id => {
                split.sizes = sizes;
                true
            }
            Self::Split(split) => split
                .children
                .iter_mut()
                .any(|child| child.resize(id, sizes.clone())),
        }
    }
}

impl<T: PartialEq + Clone> SplitTabsNode<T> {
    /// The view holding `key`.
    pub fn group_of(&self, key: &T) -> Option<&SplitTabsGroup<T>> {
        self.groups()
            .into_iter()
            .find(|group| group.tabs.contains(key))
    }

    fn target_of(&self, drop: &SplitTabsDrop<T>) -> Option<&SplitTabsGroup<T>> {
        self.groups().into_iter().find(|group| match drop {
            SplitTabsDrop::Tab { target, .. } => group.tabs.contains(target),
            SplitTabsDrop::Group { group: id } | SplitTabsDrop::Split { group: id, .. } => {
                group.id == *id
            }
        })
    }

    /// Whether `tab_move` changes the layout: the tab and its landing exist, and it would not
    /// stay where it is (RC-SPLIT-TABS-1.4).
    pub fn can_move(&self, tab_move: &SplitTabsMove<T>) -> bool {
        let SplitTabsMove { key, drop } = tab_move;
        let (Some(source), Some(target)) = (self.group_of(key), self.target_of(drop)) else {
            return false;
        };
        let same = source.id == target.id;
        match drop {
            SplitTabsDrop::Split { .. } => !same || source.tabs.len() > 1,
            SplitTabsDrop::Group { .. } => !same,
            SplitTabsDrop::Tab { target: beside, .. } if beside == key => false,
            SplitTabsDrop::Tab { .. } if !same => true,
            SplitTabsDrop::Tab {
                target: beside,
                position,
            } => {
                let from = source.tabs.iter().position(|tab| tab == key);
                let to = source.tabs.iter().position(|tab| tab == beside);
                let (Some(from), Some(to)) = (from, to) else {
                    return false;
                };
                let stays = match position {
                    DropPosition::Before => to == from + 1,
                    DropPosition::After => to + 1 == from,
                };
                !stays
            }
        }
    }

    /// Moves a tab within its view, to another view or into a new view beside one, selecting
    /// it where it lands; a view left without tabs closes. False, changing nothing, when the
    /// move changes nothing (RC-SPLIT-TABS-1.4).
    pub fn move_tab(&mut self, tab_move: &SplitTabsMove<T>) -> bool {
        if !self.can_move(tab_move) {
            return false;
        }
        let SplitTabsMove { key, drop } = tab_move;
        let Some(fallback) = self.groups().first().map(|group| group.id.clone()) else {
            return false;
        };
        for group in self.groups_mut() {
            take_tab(group, key);
        }
        match drop {
            SplitTabsDrop::Split {
                group,
                orientation,
                position,
            } => {
                let added = SplitTabsNode::Group(SplitTabsGroup {
                    id: self.fresh_id(group),
                    tabs: vec![key.clone()],
                    selected: Some(key.clone()),
                });
                let split_id = self.fresh_id(&format!("{group}-split"));
                self.split_group(group, |old| {
                    let children = match position {
                        DropPosition::Before => vec![added, old],
                        DropPosition::After => vec![old, added],
                    };
                    SplitTabsNode::Split(SplitTabsSplit {
                        id: split_id,
                        orientation: *orientation,
                        children,
                        sizes: vec![50.0, 50.0],
                    })
                });
            }
            SplitTabsDrop::Tab { .. } | SplitTabsDrop::Group { .. } => {
                if let Some(group) = self.groups_mut().into_iter().find(|group| match drop {
                    SplitTabsDrop::Tab { target, .. } => group.tabs.contains(target),
                    SplitTabsDrop::Group { group: id } => group.id == *id,
                    SplitTabsDrop::Split { .. } => false,
                }) {
                    let at = match drop {
                        SplitTabsDrop::Tab { target, position } => {
                            let at = group.tabs.iter().position(|tab| tab == target);
                            at.map_or(group.tabs.len(), |at| match position {
                                DropPosition::Before => at,
                                DropPosition::After => at + 1,
                            })
                        }
                        SplitTabsDrop::Group { .. } | SplitTabsDrop::Split { .. } => {
                            group.tabs.len()
                        }
                    };
                    group.tabs.insert(at, key.clone());
                    group.selected = Some(key.clone());
                }
            }
        }
        self.prune(&fallback);
        true
    }

    /// Removes `keys` from their views, closing the views they empty; false when none was open.
    pub fn remove_tabs(&mut self, keys: &[T]) -> bool {
        // A saved layout may hold a split of nothing.
        let Some(fallback) = self.groups().first().map(|group| group.id.clone()) else {
            return false;
        };
        let mut removed = false;
        for key in keys {
            for group in self.groups_mut() {
                removed |= take_tab(group, key);
            }
        }
        if removed {
            self.prune(&fallback);
        }
        removed
    }

    /// Selects `key` in its view; false when it is not open.
    pub fn select(&mut self, key: &T) -> bool {
        let Some(group) = self
            .groups_mut()
            .into_iter()
            .find(|group| group.tabs.contains(key))
        else {
            return false;
        };
        group.selected = Some(key.clone());
        true
    }

    /// Replaces the view `id` with what `make` builds from it.
    fn split_group(&mut self, id: &str, make: impl FnOnce(Self) -> Self) {
        let mut make = Some(make);
        self.replace_group(id, &mut make);
    }

    fn replace_group(&mut self, id: &str, make: &mut Option<impl FnOnce(Self) -> Self>) {
        match self {
            Self::Group(group) if group.id == id => {
                if let Some(make) = make.take() {
                    let old = std::mem::replace(self, Self::group(String::new(), Vec::new()));
                    *self = make(old);
                }
            }
            Self::Group(_) => {}
            Self::Split(split) => {
                for child in &mut split.children {
                    child.replace_group(id, make);
                }
            }
        }
    }

    /// Drops empty views and splits left with one child, folding same-orientation splits; the
    /// root keeps one view (named `fallback` when it had to be made again).
    fn prune(&mut self, fallback: &str) {
        let node = std::mem::replace(self, Self::group(String::new(), Vec::new()));
        *self = prune_node(node).unwrap_or_else(|| Self::group(fallback, Vec::new()));
    }
}

/// Takes `key` out of `group`, moving its selection to the next tab, else the one before.
fn take_tab<T: PartialEq + Clone>(group: &mut SplitTabsGroup<T>, key: &T) -> bool {
    let Some(at) = group.tabs.iter().position(|tab| tab == key) else {
        return false;
    };
    let shown = group.shown().cloned();
    if shown.as_ref() == Some(key) {
        group.selected = group
            .tabs
            .get(at + 1)
            .or_else(|| at.checked_sub(1).and_then(|before| group.tabs.get(before)))
            .cloned();
    } else {
        group.selected = shown;
    }
    group.tabs.remove(at);
    true
}

fn prune_node<T>(node: SplitTabsNode<T>) -> Option<SplitTabsNode<T>> {
    match node {
        SplitTabsNode::Group(group) => {
            (!group.tabs.is_empty()).then_some(SplitTabsNode::Group(group))
        }
        SplitTabsNode::Split(split) => {
            let shares = split.shares();
            let orientation = split.orientation;
            let mut children = Vec::new();
            let mut sizes: Vec<f32> = Vec::new();
            let mut freed = 0.0;
            for (child, share) in split.children.into_iter().zip(shares) {
                match prune_node(child) {
                    Some(SplitTabsNode::Split(inner)) if inner.orientation == orientation => {
                        let inner_shares = inner.shares();
                        for (grandchild, inner_share) in
                            inner.children.into_iter().zip(inner_shares)
                        {
                            children.push(grandchild);
                            sizes.push(inner_share * share / 100.0);
                        }
                    }
                    Some(kept) => {
                        children.push(kept);
                        sizes.push(share);
                    }
                    // An emptied child's share goes to the one before it, else the next one.
                    None => match sizes.last_mut() {
                        Some(last) => *last += share,
                        None => freed += share,
                    },
                }
            }
            if let Some(first) = sizes.first_mut() {
                *first += freed;
            }
            match children.len() {
                0 => None,
                1 => children.pop(),
                _ => Some(SplitTabsNode::Split(SplitTabsSplit {
                    id: split.id,
                    orientation,
                    children,
                    sizes,
                })),
            }
        }
    }
}
