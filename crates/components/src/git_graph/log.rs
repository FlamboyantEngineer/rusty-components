//! Reading a history from Git's own output, through any source (RC-GIT-GRAPH-2).

use super::model::{GitChangeStats, GitCommit, GitPerson, GitRef, GitRefKind};

/// Starts each commit record.
const RECORD: char = '\u{1e}';
/// Separates a record's fields.
const FIELD: char = '\u{1f}';

/// The `git log --format` that [`read_git_log`] reads: hash, parents, author name, address and
/// date, committer name and address, full ref names (with `--decorate=full`), subject and body,
/// then a last field that `--shortstat` writes its summary into.
pub const GIT_GRAPH_LOG_FORMAT: &str =
    "%x1e%H%x1f%P%x1f%an%x1f%ae%x1f%aI%x1f%cn%x1f%ce%x1f%D%x1f%s%x1f%b%x1f";

/// The `git for-each-ref --format` that [`read_git_branches`] reads: the full name, then `*` when
/// it is checked out.
pub const GIT_GRAPH_BRANCH_FORMAT: &str = "%(refname)%1f%(HEAD)";

/// Whether a branch is local or remote-tracking.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GitBranchKind {
    /// A local branch.
    Local,
    /// A remote-tracking branch.
    Remote,
}

/// A branch the graph can show alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitBranch {
    /// The short name, such as `main` or `origin/main`, which `git log` takes.
    pub name: String,
    /// Local or remote-tracking.
    pub kind: GitBranchKind,
    /// Whether it is checked out.
    pub current: bool,
}

/// What to read from a repository.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GitReadOptions {
    /// The branch whose history to read, or `None` for every branch.
    pub branch: Option<String>,
    /// The most commits to read, newest first.
    pub limit: usize,
}

/// A read that may take a while: polled each frame until it is ready or failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GitRead<T> {
    /// Still reading: poll again on a later frame.
    Pending,
    /// The value read.
    Ready(T),
    /// The read failed, with the reason.
    Failed(String),
}

impl<T> GitRead<T> {
    /// The value read through `map`, keeping a pending or failed read as it is.
    pub fn map<U>(self, map: impl FnOnce(T) -> U) -> GitRead<U> {
        match self {
            Self::Pending => GitRead::Pending,
            Self::Ready(value) => GitRead::Ready(map(value)),
            Self::Failed(reason) => GitRead::Failed(reason),
        }
    }
}

/// Where a graph's history comes from: the branches of a repository and its commits. The graph
/// does not depend on how they are read, so a source may run Git, call a server or read a file
/// (RC-GIT-GRAPH-2.2). The controller polls a read with the same arguments each frame until it is
/// no longer pending.
pub trait GitGraphSource {
    /// The branches of `repository`.
    fn read_branches(&mut self, repository: &str) -> GitRead<Vec<GitBranch>>;
    /// The commits of `repository` that `options` asks for, newest first.
    fn read_commits(
        &mut self,
        repository: &str,
        options: &GitReadOptions,
    ) -> GitRead<Vec<GitCommit>>;
}

/// Runs `git` with the arguments in a repository and gives its standard output: the host's way to
/// reach Git (a process call, a server endpoint). It is polled with the same arguments until it is
/// no longer pending.
pub trait GitCommandRunner {
    /// Runs, or polls, `git <args>` in `repository`.
    fn run(&mut self, repository: &str, args: &[String]) -> GitRead<String>;
}

impl<F: FnMut(&str, &[String]) -> GitRead<String>> GitCommandRunner for F {
    fn run(&mut self, repository: &str, args: &[String]) -> GitRead<String> {
        self(repository, args)
    }
}

/// A source that runs Git through a [`GitCommandRunner`] and reads its output: `for-each-ref` for
/// the branches, and `log` for the commits of one branch or of every branch, newest first
/// (RC-GIT-GRAPH-2.2).
#[derive(Clone, Debug)]
pub struct GitLogSource<R> {
    runner: R,
}

impl<R: GitCommandRunner> GitLogSource<R> {
    /// A source running Git through `runner`.
    pub fn new(runner: R) -> Self {
        Self { runner }
    }

    /// The arguments that read the branches.
    pub fn branch_args() -> Vec<String> {
        [
            "for-each-ref",
            &format!("--format={GIT_GRAPH_BRANCH_FORMAT}"),
            "refs/heads",
            "refs/remotes",
        ]
        .map(str::to_owned)
        .to_vec()
    }

    /// The arguments that read the commits `options` asks for. A branch name never starts an
    /// option, even one a reader typed.
    pub fn log_args(options: &GitReadOptions) -> Vec<String> {
        let mut args: Vec<String> = [
            "log".to_owned(),
            "--date-order".to_owned(),
            "--decorate=full".to_owned(),
            "--shortstat".to_owned(),
            format!("--format={GIT_GRAPH_LOG_FORMAT}"),
            format!("--max-count={}", options.limit.max(1)),
        ]
        .to_vec();
        match &options.branch {
            None => args.push("--all".to_owned()),
            Some(branch) => args.extend(["--end-of-options".to_owned(), branch.clone()]),
        }
        args.push("--".to_owned());
        args
    }
}

impl<R: GitCommandRunner> GitGraphSource for GitLogSource<R> {
    fn read_branches(&mut self, repository: &str) -> GitRead<Vec<GitBranch>> {
        self.runner
            .run(repository, &Self::branch_args())
            .map(|output| read_git_branches(&output))
    }

    fn read_commits(
        &mut self,
        repository: &str,
        options: &GitReadOptions,
    ) -> GitRead<Vec<GitCommit>> {
        self.runner
            .run(repository, &Self::log_args(options))
            .map(|output| read_git_log(&output))
    }
}

fn read_person(name: &str, email: &str) -> GitPerson {
    let (name, email) = (name.trim(), email.trim());
    let shown = if name.is_empty() { email } else { name };
    GitPerson {
        name: if shown.is_empty() {
            "?".to_owned()
        } else {
            shown.to_owned()
        },
        email: (!email.is_empty()).then(|| email.to_owned()),
    }
}

/// One decoration of `%D` with `--decorate=full`, or `None` for one the graph leaves out.
fn read_ref(decoration: &str) -> Option<GitRef> {
    if decoration == "HEAD" {
        return Some(GitRef::new(GitRefKind::Head, "HEAD"));
    }
    let known = [
        ("HEAD -> refs/heads/", GitRefKind::Head),
        ("tag: refs/tags/", GitRefKind::Tag),
        ("refs/heads/", GitRefKind::Branch),
        ("refs/remotes/", GitRefKind::Remote),
    ];
    let (kind, name) = known
        .iter()
        .find_map(|(prefix, kind)| decoration.strip_prefix(prefix).map(|name| (*kind, name)))?;
    // A remote's HEAD only repeats its default branch.
    let skipped = name.is_empty() || (kind == GitRefKind::Remote && name.ends_with("/HEAD"));
    (!skipped).then(|| GitRef::new(kind, name))
}

/// A `Co-authored-by: Name <address>` trailer's person.
fn read_co_author(line: &str) -> Option<GitPerson> {
    let (key, value) = line.trim().split_once(':')?;
    if !key.trim().eq_ignore_ascii_case("co-authored-by") {
        return None;
    }
    let value = value.trim();
    let person = match value.split_once('<') {
        Some((name, rest)) => read_person(name, rest.split('>').next().unwrap_or_default()),
        None => read_person(value, ""),
    };
    Some(person)
}

fn read_record(record: &str) -> Option<GitCommit> {
    let mut fields = record.split(FIELD);
    let mut next = || fields.next().unwrap_or_default();
    let hash = next().trim();
    let readable =
        (4..=64).contains(&hash.len()) && hash.bytes().all(|byte| byte.is_ascii_hexdigit());
    if !readable {
        return None;
    }
    let (parents, author_name, author_email, date) = (next(), next(), next(), next());
    let (committer_name, committer_email, refs, subject) = (next(), next(), next(), next());
    let (rest, stat) = (next(), next());
    let author = read_person(author_name, author_email);
    let committer = read_person(committer_name, committer_email);
    let mut co_authors = Vec::new();
    let body: Vec<&str> = rest
        .lines()
        .filter(|line| match read_co_author(line) {
            Some(person) => {
                co_authors.push(person);
                false
            }
            None => true,
        })
        .collect();
    let body = body.join("\n").trim().to_owned();
    let other_committer = !committer_name.trim().is_empty() && committer != author;
    Some(GitCommit {
        hash: hash.to_owned(),
        parents: parents.split_whitespace().map(str::to_owned).collect(),
        subject: subject.trim().to_owned(),
        body: (!body.is_empty()).then_some(body),
        author,
        co_authors,
        committer: other_committer.then_some(committer),
        date: date.trim().to_owned(),
        refs: refs
            .split(", ")
            .filter_map(|item| read_ref(item.trim()))
            .collect(),
        stats: read_stats(stat),
    })
}

/// The summary `--shortstat` writes (`3 files changed, 12 insertions(+), 1 deletion(-)`), or
/// `None` without one, as for a merge or an empty commit.
fn read_stats(text: &str) -> Option<GitChangeStats> {
    let mut stats = GitChangeStats::default();
    let mut changed = false;
    for part in text.trim().split(',') {
        let part = part.trim();
        let Some(count) = part
            .split_whitespace()
            .next()
            .and_then(|word| word.parse::<u32>().ok())
        else {
            continue;
        };
        if part.ends_with("changed") {
            stats.files = count;
            changed = true;
        } else if part.ends_with("(+)") {
            stats.insertions = count;
        } else if part.ends_with("(-)") {
            stats.deletions = count;
        }
    }
    changed.then_some(stats)
}

/// Reads the output of `git log --decorate=full --shortstat --format=<GIT_GRAPH_LOG_FORMAT>` into
/// commits, in the order Git wrote them, with their change counts where Git wrote them. A record
/// without a hash is skipped (RC-GIT-GRAPH-2.1).
pub fn read_git_log(output: &str) -> Vec<GitCommit> {
    output.split(RECORD).filter_map(read_record).collect()
}

/// Reads the output of `git for-each-ref --format=<GIT_GRAPH_BRANCH_FORMAT> refs/heads
/// refs/remotes` into branches, local ones first, leaving out each remote's HEAD
/// (RC-GIT-GRAPH-2.1).
pub fn read_git_branches(output: &str) -> Vec<GitBranch> {
    let (local, remote): (Vec<_>, Vec<_>) = output
        .lines()
        .filter_map(|line| {
            let (name, head) = line.trim().split_once(FIELD).unwrap_or((line.trim(), ""));
            if let Some(local) = name.strip_prefix("refs/heads/") {
                return Some(GitBranch {
                    name: local.to_owned(),
                    kind: GitBranchKind::Local,
                    current: head.trim() == "*",
                });
            }
            let remote = name.strip_prefix("refs/remotes/")?;
            (!remote.ends_with("/HEAD")).then(|| GitBranch {
                name: remote.to_owned(),
                kind: GitBranchKind::Remote,
                current: false,
            })
        })
        .partition(|branch| branch.kind == GitBranchKind::Local);
    local.into_iter().chain(remote).collect()
}
