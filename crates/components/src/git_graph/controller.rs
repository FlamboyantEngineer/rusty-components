//! Reading the shown repository through a source and keeping what each one showed
//! (RC-GIT-GRAPH-2.3).

use std::collections::HashMap;

use super::log::{GitBranch, GitGraphSource, GitRead, GitReadOptions};
use super::model::GitCommit;
use super::toolbar::GitRepository;
use super::{GitGraph, GitGraphResponse};

/// What one repository shows, and the read under way.
#[derive(Clone, Debug, Default)]
struct View {
    branch: Option<String>,
    branches: Vec<GitBranch>,
    commits: Vec<GitCommit>,
    /// The read the view shows: its branch and refresh count.
    read_for: Option<(Option<String>, u64)>,
    refreshes: u64,
    failed: bool,
    /// The read under way, and its parts that are in.
    reading: Option<(Option<String>, u64)>,
    got_branches: Option<Vec<GitBranch>>,
    got_commits: Option<Vec<GitCommit>>,
}

impl View {
    fn wanted(&self) -> (Option<String>, u64) {
        (self.branch.clone(), self.refreshes)
    }

    fn loading(&self) -> bool {
        self.read_for.as_ref() != Some(&self.wanted())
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
        if let Some(view) = self.view_mut() {
            view.branch = branch;
        }
    }

    /// Reads the shown repository again.
    pub fn refresh(&mut self) {
        if let Some(view) = self.view_mut() {
            view.refreshes += 1;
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
        self.view().is_none_or(View::loading)
    }

    /// Whether the shown repository's last read failed.
    pub fn is_failed(&self) -> bool {
        self.view()
            .is_some_and(|view| view.failed && !view.loading())
    }

    /// Advances the shown repository's read: call it once a frame, before [`Self::graph`].
    pub fn poll(&mut self) {
        let Some(key) = self.shown.clone() else {
            return;
        };
        let limit = self.limit;
        let view = self.views.entry(key.clone()).or_default();
        if !view.loading() {
            return;
        }
        let wanted = view.wanted();
        if view.reading.as_ref() != Some(&wanted) {
            view.reading = Some(wanted.clone());
            view.got_branches = None;
            view.got_commits = None;
        }
        let options = GitReadOptions {
            branch: view.branch.clone(),
            limit,
        };
        let mut failed = false;
        if view.got_branches.is_none() {
            match self.source.read_branches(&key) {
                GitRead::Ready(branches) => view.got_branches = Some(branches),
                GitRead::Failed(_) => failed = true,
                GitRead::Pending => {}
            }
        }
        if view.got_commits.is_none() {
            match self.source.read_commits(&key, &options) {
                GitRead::Ready(commits) => view.got_commits = Some(commits),
                GitRead::Failed(_) => failed = true,
                GitRead::Pending => {}
            }
        }
        if failed {
            view.got_branches = None;
            view.got_commits = None;
            view.failed = true;
            view.read_for = Some(wanted);
            return;
        }
        if view.got_branches.is_some() && view.got_commits.is_some() {
            view.branches = view.got_branches.take().unwrap_or_default();
            view.commits = view.got_commits.take().unwrap_or_default();
            view.failed = false;
            view.read_for = Some(wanted);
        }
    }

    /// A graph of the shown repository, with its toolbar's repositories, branches, refresh and
    /// reading state; draw it with [`GitGraph::show`] or [`GitGraph::show_in`].
    pub fn graph(
        &self,
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        label: impl Into<String>,
    ) -> GitGraph<'_> {
        let mut graph = GitGraph::new(id_salt, label, self.commits())
            .repositories(&self.repositories)
            .branches(self.branches())
            .branch(self.branch())
            .refreshable(true)
            .loading(self.is_loading())
            .failed(self.is_failed());
        if let Some(key) = self.repository() {
            graph = graph.repository(key);
        }
        graph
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
