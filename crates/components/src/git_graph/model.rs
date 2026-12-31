//! A commit history's data and its lanes (RC-GIT-GRAPH-1.1).

use std::collections::{HashMap, HashSet};

use crate::relative_time::instant_seconds;

/// A person who wrote or committed a commit.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct GitPerson {
    /// The name Git records.
    pub name: String,
    /// The address Git records, when known.
    pub email: Option<String>,
}

impl GitPerson {
    /// The person called `name`, with no address.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            email: None,
        }
    }

    /// The person with the address `email`.
    #[must_use]
    pub fn email(mut self, email: impl Into<String>) -> Self {
        self.email = Some(email.into());
        self
    }

    /// Whether `other` is the same person: the same address, or the same name where either has
    /// none.
    pub(crate) fn same_as(&self, other: &Self) -> bool {
        match (&self.email, &other.email) {
            (Some(mine), Some(theirs)) => mine.eq_ignore_ascii_case(theirs),
            _ => self.name == other.name,
        }
    }
}

/// What a ref at a commit is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GitRefKind {
    /// The checked-out branch, or a detached checkout.
    Head,
    /// A local branch.
    Branch,
    /// A remote-tracking branch.
    Remote,
    /// A tag.
    Tag,
}

impl GitRefKind {
    /// The words a reader hears before its name (`gitGraphRef`).
    pub(crate) fn words(self) -> &'static str {
        match self {
            Self::Head => "Current branch",
            Self::Branch => "Branch",
            Self::Remote => "Remote branch",
            Self::Tag => "Tag",
        }
    }
}

/// A branch or tag at a commit.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GitRef {
    /// What it is.
    pub kind: GitRefKind,
    /// Its short name: `main`, `origin/main`, `v1.0`.
    pub name: String,
}

impl GitRef {
    /// A ref of `kind` called `name`.
    pub fn new(kind: GitRefKind, name: impl Into<String>) -> Self {
        Self {
            kind,
            name: name.into(),
        }
    }
}

/// One commit of a history.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct GitCommit {
    /// The full hash.
    pub hash: String,
    /// The parents' hashes, the first parent first.
    pub parents: Vec<String>,
    /// The message's first line.
    pub subject: String,
    /// The rest of the message, without the co-author trailers.
    pub body: Option<String>,
    /// Who wrote it.
    pub author: GitPerson,
    /// Who wrote it with the author (`Co-authored-by:` trailers).
    pub co_authors: Vec<GitPerson>,
    /// Who committed it, when someone else than the author did.
    pub committer: Option<GitPerson>,
    /// When it was written, in ISO 8601.
    pub date: String,
    /// The branches and tags at it.
    pub refs: Vec<GitRef>,
    /// How much it changed against its first parent, when known (`--shortstat`).
    pub stats: Option<GitChangeStats>,
}

/// How much a commit changed, as `git log --shortstat` counts it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct GitChangeStats {
    /// The files changed.
    pub files: u32,
    /// The lines added.
    pub insertions: u32,
    /// The lines removed.
    pub deletions: u32,
}

/// A page about a commit that its card links to, such as the commit on the remote's site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitCommitLink {
    /// Where it goes.
    pub url: String,
    /// The link's text, such as `Open on example.com`.
    pub label: String,
}

impl GitCommit {
    /// Whether it has more than one parent.
    pub fn is_merge(&self) -> bool {
        self.parents.len() > 1
    }

    /// Whether the checkout is at it.
    pub fn is_head(&self) -> bool {
        self.refs.iter().any(|item| item.kind == GitRefKind::Head)
    }

    /// Its refs, the checked-out branch first.
    pub(crate) fn ordered_refs(&self) -> Vec<&GitRef> {
        let heads = self
            .refs
            .iter()
            .filter(|item| item.kind == GitRefKind::Head);
        heads
            .chain(
                self.refs
                    .iter()
                    .filter(|item| item.kind != GitRefKind::Head),
            )
            .collect()
    }
}

/// What a line in a row does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GitLineKind {
    /// A lane passing the row, top to bottom.
    Pass,
    /// A lane ending in the row's node, from the top.
    In,
    /// A lane leaving the row's node, to the bottom.
    Out,
}

/// A line drawn in a row, between lanes counted from 0 at the start edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GitGraphLine {
    /// What it does.
    pub kind: GitLineKind,
    /// The lane at the row's top (`Pass`, `In`) or at its node (`Out`).
    pub from: usize,
    /// The lane at the row's node (`In`) or at its bottom (`Pass`, `Out`).
    pub to: usize,
    /// Its lane's color slot.
    pub color: usize,
}

/// Where a commit's row draws its node and lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitGraphRow {
    /// The node's lane.
    pub column: usize,
    /// The node's color slot.
    pub color: usize,
    /// How many lanes the row spans.
    pub width: usize,
    /// Its lines.
    pub lines: Vec<GitGraphLine>,
}

#[derive(Clone, Debug)]
struct Lane {
    hash: String,
    color: usize,
}

#[derive(Default)]
struct Layout {
    lanes: Vec<Option<Lane>>,
    next_color: usize,
}

impl Layout {
    fn new_color(&mut self) -> usize {
        let color = self.next_color;
        self.next_color += 1;
        color
    }

    /// The first free lane from `from`, opening one after the last.
    fn free_lane(&mut self, from: usize) -> usize {
        let free =
            (from..self.lanes.len()).find(|&index| matches!(self.lanes.get(index), Some(None)));
        free.unwrap_or_else(|| {
            let slot = self.lanes.len().max(from);
            self.lanes.resize(slot + 1, None);
            slot
        })
    }

    fn set(&mut self, index: usize, lane: Lane) {
        if self.lanes.len() <= index {
            self.lanes.resize(index + 1, None);
        }
        if let Some(slot) = self.lanes.get_mut(index) {
            *slot = Some(lane);
        }
    }

    fn waiting_for(&self, hash: &str) -> Option<(usize, usize)> {
        self.lanes.iter().enumerate().find_map(|(index, lane)| {
            lane.as_ref()
                .filter(|lane| lane.hash == hash)
                .map(|lane| (index, lane.color))
        })
    }

    /// Sends the commit's parents down: the first in its own lane, the others into the lane
    /// waiting for them or a new one after it.
    fn place_parents(
        &mut self,
        commit: &GitCommit,
        column: usize,
        color: usize,
    ) -> Vec<GitGraphLine> {
        let mut lines = Vec::new();
        let mut seen = HashSet::new();
        for (index, parent) in commit
            .parents
            .iter()
            .filter(|parent| seen.insert(*parent))
            .enumerate()
        {
            let out = |to, color| GitGraphLine {
                kind: GitLineKind::Out,
                from: column,
                to,
                color,
            };
            if index == 0 {
                self.set(
                    column,
                    Lane {
                        hash: parent.clone(),
                        color,
                    },
                );
                lines.push(out(column, color));
            } else if let Some((waiting, lane_color)) = self.waiting_for(parent) {
                lines.push(out(waiting, lane_color));
            } else {
                let slot = self.free_lane(column + 1);
                let color = self.new_color();
                self.set(
                    slot,
                    Lane {
                        hash: parent.clone(),
                        color,
                    },
                );
                lines.push(out(slot, color));
            }
        }
        lines
    }

    fn trim(&mut self) {
        while matches!(self.lanes.last(), Some(None)) {
            self.lanes.pop();
        }
    }

    fn row(&mut self, commit: &GitCommit) -> GitGraphRow {
        let before = self.lanes.len();
        let incoming: Vec<(usize, usize)> = self
            .lanes
            .iter()
            .enumerate()
            .filter_map(|(index, lane)| {
                lane.as_ref()
                    .filter(|lane| lane.hash == commit.hash)
                    .map(|lane| (index, lane.color))
            })
            .collect();
        let (column, color) = if let Some(&first) = incoming.first() {
            first
        } else {
            let column = self.free_lane(0);
            (column, self.new_color())
        };
        let mut lines: Vec<GitGraphLine> = incoming
            .iter()
            .map(|&(from, color)| GitGraphLine {
                kind: GitLineKind::In,
                from,
                to: column,
                color,
            })
            .collect();
        for &(index, _) in &incoming {
            if let Some(slot) = self.lanes.get_mut(index) {
                *slot = None;
            }
        }
        lines.extend(self.lanes.iter().enumerate().filter_map(|(index, lane)| {
            lane.as_ref().map(|lane| GitGraphLine {
                kind: GitLineKind::Pass,
                from: index,
                to: index,
                color: lane.color,
            })
        }));
        lines.extend(self.place_parents(commit, column, color));
        self.trim();
        GitGraphRow {
            column,
            color,
            width: before.max(self.lanes.len()).max(column + 1),
            lines,
        }
    }
}

/// Lays the commits out in lanes, one row each, in the order given, which lists every commit
/// before its parents ([`order_git_commits`]). A commit takes the leftmost lane waiting for it, or
/// the first free one; its first parent continues that lane and each other parent joins the lane
/// waiting for it or opens a new lane, with a new color, after it (RC-GIT-GRAPH-1.1).
pub fn layout_git_graph(commits: &[GitCommit]) -> Vec<GitGraphRow> {
    lay_out(commits.iter())
}

/// [`layout_git_graph`] over commits given by reference.
pub(crate) fn lay_out<'c>(commits: impl Iterator<Item = &'c GitCommit>) -> Vec<GitGraphRow> {
    let mut layout = Layout::default();
    commits.map(|commit| layout.row(commit)).collect()
}

/// Orders commits given in any order so that each comes before its parents, newest first among
/// those that may come next, as `git log --date-order` does. Commits that share a hash keep the
/// first (RC-GIT-GRAPH-1.1).
pub fn order_git_commits(commits: Vec<GitCommit>) -> Vec<GitCommit> {
    let order = order_of(&commits);
    let mut slots: Vec<Option<GitCommit>> = commits.into_iter().map(Some).collect();
    order
        .into_iter()
        .filter_map(|at| slots.get_mut(at).and_then(Option::take))
        .collect()
}

/// The places of the commits in [`order_git_commits`]'s order, each hash once.
pub(crate) fn order_of(commits: &[GitCommit]) -> Vec<usize> {
    let mut index: HashMap<&str, usize> = HashMap::new();
    for (at, commit) in commits.iter().enumerate() {
        index.entry(commit.hash.as_str()).or_insert(at);
    }
    let unique: Vec<usize> = (0..commits.len())
        .filter(|&at| {
            commits
                .get(at)
                .is_some_and(|commit| index.get(commit.hash.as_str()) == Some(&at))
        })
        .collect();
    let parents_of = |at: usize| -> Vec<usize> {
        let mut seen = HashSet::new();
        commits.get(at).map_or_else(Vec::new, |commit| {
            commit
                .parents
                .iter()
                .filter(|parent| seen.insert(parent.as_str()))
                .filter_map(|parent| index.get(parent.as_str()).copied())
                .collect()
        })
    };
    let mut children = vec![0_usize; commits.len()];
    for &at in &unique {
        for parent in parents_of(at) {
            if let Some(count) = children.get_mut(parent) {
                *count += 1;
            }
        }
    }
    let time = |at: usize| {
        commits
            .get(at)
            .and_then(|commit| instant_seconds(&commit.date))
            .unwrap_or(i64::MIN)
    };
    let mut ready: Vec<usize> = unique
        .iter()
        .copied()
        .filter(|&at| children.get(at) == Some(&0))
        .collect();
    let mut order = Vec::with_capacity(unique.len());
    // The first of the newest: ties keep their given order.
    while let Some(newest) = (0..ready.len()).reduce(|best, at| {
        let pick = |place: usize| ready.get(place).map_or(i64::MIN, |&commit| time(commit));
        if pick(at) > pick(best) { at } else { best }
    }) {
        let picked = ready.remove(newest);
        order.push(picked);
        for parent in parents_of(picked) {
            if let Some(count) = children.get_mut(parent) {
                *count = count.saturating_sub(1);
                if *count == 0 {
                    ready.push(parent);
                }
            }
        }
    }
    order
}
