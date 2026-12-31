//! Reading the shown repository through a source and keeping what each one showed
//! (RC-GIT-GRAPH-2.3).

use std::collections::HashMap;

use super::log::{GitBranch, GitGraphSource, GitRead, GitReadOptions};
use super::model::GitCommit;
use super::toolbar::GitRepository;
use super::{GitGraph, GitGraphResponse};

/// A branch list and a history read together. Only a complete pair updates the graph.
#[derive(Debug)]
struct Reading {
    options: GitReadOptions,
    branches: GitRead<Vec<GitBranch>>,
    commits: GitRead<Vec<GitCommit>>,
}

#[derive(Debug, Default, PartialEq, Eq)]
enum Status {
    #[default]
    Loading,
    Ready,
    Failed,
}

/// What one repository shows, and the read under way.
#[derive(Debug, Default)]
struct View {
    branch: Option<String>,
    branches: Vec<GitBranch>,
    commits: Vec<GitCommit>,
    status: Status,
    reading: Option<Reading>,
    // Sources identify pending work by its arguments. Discard its answer before reusing
    // those arguments, without making another branch wait for a superseded history.
    stale_branches: bool,
    stale_histories: Vec<GitReadOptions>,
}

impl View {
    fn refresh(&mut self) {
        self.status = Status::Loading;
        if let Some(reading) = self.reading.take() {
            self.stale_branches |= matches!(reading.branches, GitRead::Pending);
            if matches!(reading.commits, GitRead::Pending)
                && !self.stale_histories.contains(&reading.options)
            {
                self.stale_histories.push(reading.options);
            }
        }
    }

    fn poll(&mut self, source: &mut impl GitGraphSource, key: &str, limit: usize) {
        if self.stale_branches {
            self.stale_branches = matches!(source.read_branches(key), GitRead::Pending);
        }
        self.stale_histories
            .retain(|options| matches!(source.read_commits(key, options), GitRead::Pending));
        let mut reading = self.reading.take().unwrap_or_else(|| Reading {
            options: GitReadOptions {
                branch: self.branch.clone(),
                limit,
            },
            branches: GitRead::Pending,
            commits: GitRead::Pending,
        });
        if matches!(reading.branches, GitRead::Pending) && !self.stale_branches {
            reading.branches = source.read_branches(key);
        }
        if matches!(reading.commits, GitRead::Pending)
            && !self.stale_histories.contains(&reading.options)
        {
            reading.commits = source.read_commits(key, &reading.options);
        }
        match (reading.branches, reading.commits) {
            (GitRead::Ready(branches), GitRead::Ready(commits)) => {
                self.branches = branches;
                self.commits = commits;
                self.status = Status::Ready;
            }
            (branches, commits) => {
                if matches!(branches, GitRead::Failed(_)) || matches!(commits, GitRead::Failed(_)) {
                    self.status = Status::Failed;
                }
                self.reading = Some(Reading {
                    branches,
                    commits,
                    options: reading.options,
                });
            }
        }
    }
}

/// Reads the shown one of several repositories through a [`GitGraphSource`] and hands a
/// [`GitGraph`] what to draw: the commits, the branches and whether it is reading. Each repository
/// keeps its branch and history while another shows; picking a branch or refreshing reads again
/// (RC-GIT-GRAPH-2.3).
///
/// Each frame, [`Self::graph`] draws through a graph built from the controller and
/// [`Self::apply`] takes what the reader did:
///
/// ```ignore
/// controller.poll();
/// let response = controller.graph("history", "History").now(now).show(ui);
/// controller.apply(&response);
/// ```
#[derive(Debug)]
pub struct GitGraphController<S> {
    source: S,
    repositories: Vec<GitRepository>,
    shown: Option<String>,
    views: HashMap<String, View>,
    limit: usize,
}

impl<S: GitGraphSource> GitGraphController<S> {
    /// A controller reading `repositories` through `source`, showing the first one.
    pub fn new(source: S, repositories: Vec<GitRepository>) -> Self {
        let shown = repositories
            .first()
            .map(|repository| repository.key.clone());
        Self {
            source,
            repositories,
            shown,
            views: HashMap::new(),
            limit: 200,
        }
    }

    /// The most commits read per history (200 by default).
    #[must_use]
    pub fn limit(mut self, limit: usize) -> Self {
        self.limit = limit.max(1);
        self
    }

    /// The source, for a host that changes how it reads.
    pub fn source_mut(&mut self) -> &mut S {
        &mut self.source
    }

    /// The key of the repository shown.
    pub fn repository(&self) -> Option<&str> {
        self.shown.as_deref()
    }

    /// Shows the repository `key`, reading it the first time.
    pub fn select_repository(&mut self, key: &str) {
        if self
            .repositories
            .iter()
            .any(|repository| repository.key == key)
        {
            self.shown = Some(key.to_owned());
        }
    }

    /// Shows the history of `branch` in the shown repository, `None` for every branch.
    pub fn select_branch(&mut self, branch: Option<String>) {
        if let Some(view) = self.view_mut()
            && view.branch != branch
        {
            view.branch = branch;
            view.refresh();
        }
    }

    /// Reads the shown repository again.
    pub fn refresh(&mut self) {
        if let Some(view) = self.view_mut() {
            view.refresh();
        }
    }

    fn view(&self) -> Option<&View> {
        self.shown.as_ref().and_then(|key| self.views.get(key))
    }

    fn view_mut(&mut self) -> Option<&mut View> {
        let key = self.shown.clone()?;
        Some(self.views.entry(key).or_default())
    }

    /// The shown repository's commits.
    pub fn commits(&self) -> &[GitCommit] {
        self.view().map_or(&[], |view| view.commits.as_slice())
    }

    /// The shown repository's branches.
    pub fn branches(&self) -> &[GitBranch] {
        self.view().map_or(&[], |view| view.branches.as_slice())
    }

    /// The branch shown, `None` for every branch.
    pub fn branch(&self) -> Option<&str> {
        self.view().and_then(|view| view.branch.as_deref())
    }

    /// Whether the shown repository is being read.
    pub fn is_loading(&self) -> bool {
        self.shown.is_some()
            && self
                .view()
                .is_none_or(|view| view.status == Status::Loading)
    }

    /// Whether the shown repository's last read failed.
    pub fn is_failed(&self) -> bool {
        self.view()
            .is_some_and(|view| view.status == Status::Failed)
    }

    /// Advances the shown repository's read: call it once a frame, before [`Self::graph`].
    pub fn poll(&mut self) {
        let Some(key) = &self.shown else {
            return;
        };
        if !self.is_loading() {
            return;
        }
        self.views
            .entry(key.clone())
            .or_default()
            .poll(&mut self.source, key, self.limit);
    }

    /// A graph of the shown repository, with its toolbar's repositories, branches, refresh and
    /// reading state; draw it with [`GitGraph::show`] or [`GitGraph::show_in`].
    pub fn graph(
        &self,
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        label: impl Into<String>,
    ) -> GitGraph<'_> {
        let graph = GitGraph::new(id_salt, label, self.commits());
        let Some(key) = self.repository() else {
            return graph;
        };
        graph
            .repositories(&self.repositories)
            .repository(key)
            .branches(self.branches())
            .branch(self.branch())
            .refreshable(true)
            .loading(self.is_loading())
            .failed(self.is_failed())
    }

    /// Takes what the reader did in the graph's toolbar: a repository, a branch, a refresh.
    pub fn apply(&mut self, response: &GitGraphResponse) {
        if let Some(key) = &response.repository_changed {
            self.select_repository(key);
        }
        if response.branch_changed {
            self.select_branch(response.branch.clone());
        }
        if response.refresh {
            self.refresh();
        }
    }
}
