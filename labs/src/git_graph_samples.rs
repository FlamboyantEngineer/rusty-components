//! Sample repositories for the Git graph lab: a linear history and a busy one with branches that
//! fork from and merge into each other, answering `git log` and `git for-each-ref` as Git would.

use std::collections::{HashMap, HashSet};

use rusty_components::{Date, GitCommandRunner, GitCommit, GitCommitLink, GitRead};

/// A person of the sample histories.
#[derive(Clone, Copy, Debug)]
pub struct Person {
    name: &'static str,
    email: &'static str,
}

pub const MARIA: Person = Person {
    name: "Maria Santos",
    email: "maria@example.com",
};
pub const KENJI: Person = Person {
    name: "Kenji Watanabe",
    email: "kenji@example.com",
};
pub const AMARA: Person = Person {
    name: "Amara Okafor",
    email: "amara@example.com",
};
pub const LUCAS: Person = Person {
    name: "Lucas Martin",
    email: "lucas@example.com",
};
pub const PRIYA: Person = Person {
    name: "Priya Nair",
    email: "priya@example.com",
};
pub const JONAS: Person = Person {
    name: "Jonas Berg",
    email: "jonas@example.com",
};

#[derive(Clone, Debug)]
struct Commit {
    hash: String,
    parents: Vec<String>,
    subject: &'static str,
    body: String,
    author: Person,
    seconds: i64,
    /// What `--shortstat` prints: nothing for a merge, as Git prints by default.
    stat: String,
}

/// What a commit adds beside its branch, subject and author.
#[derive(Clone, Copy, Debug, Default)]
struct Extra {
    co_authors: &'static [Person],
    merge: Option<&'static str>,
    body: &'static str,
    minutes: Option<i64>,
}

/// `count` and `word`, with an `s` past one.
fn plural(count: usize, word: &str) -> String {
    if count == 1 {
        format!("{count} {word}")
    } else {
        format!("{count} {word}s")
    }
}

/// A `--shortstat` summary that varies with the commit's number, the same on every run.
fn sample_stat(seed: usize) -> String {
    let files = 1 + seed % 4;
    let insertions = 1 + (seed * 13) % 40;
    let deletions = (seed * 7) % 15;
    let mut parts = vec![
        format!(" {} changed", plural(files, "file")),
        format!("{}(+)", plural(insertions, "insertion")),
    ];
    if deletions > 0 {
        parts.push(format!("{}(-)", plural(deletions, "deletion")));
    }
    parts.join(", ")
}

/// Each card links to the commit's page on the sample remote.
pub fn link_commit(commit: &GitCommit) -> GitCommitLink {
    GitCommitLink {
        url: format!("https://example.com/app/commit/{}", commit.hash),
        label: "Open on example.com".to_owned(),
    }
}

/// A 40 digit hex hash from a counter, the same on every run.
fn sample_hash(seed: usize) -> String {
    let mut value = seed as u64 + 7;
    let mut hex = String::new();
    while hex.len() < 40 {
        value = (value * 7919 + 104_729) % 65_521;
        hex.extend(format!("{value:04x}").chars());
    }
    hex.chars().take(40).collect()
}

/// `seconds` since 1970 as an ISO 8601 time at UTC.
fn iso(seconds: i64) -> String {
    let (year, month, day) = Date::from_days(seconds.div_euclid(86_400)).ymd();
    let rest = seconds.rem_euclid(86_400);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// A tiny repository: branches as tips, commits made in time order.
#[derive(Clone, Debug, Default)]
pub struct Repository {
    commits: Vec<Commit>,
    branches: Vec<(String, String)>,
    remotes: Vec<(String, String)>,
    tags: Vec<(String, String)>,
    time: i64,
}

fn tip_of<'a>(list: &'a [(String, String)], name: &str) -> Option<&'a String> {
    list.iter()
        .find(|(known, _)| known == name)
        .map(|(_, tip)| tip)
}

fn set_tip(list: &mut Vec<(String, String)>, name: &str, tip: String) {
    match list.iter_mut().find(|(known, _)| known == name) {
        Some(entry) => entry.1 = tip,
        None => list.push((name.to_owned(), tip)),
    }
}

impl Repository {
    fn starting(day: Date) -> Self {
        Self {
            time: day.days() * 86_400 + 8 * 3600,
            ..Self::default()
        }
    }

    fn commit(&mut self, branch: &str, subject: &'static str, by: Person, extra: Extra) {
        self.time += extra.minutes.unwrap_or(47) * 60;
        let hash = sample_hash(self.commits.len());
        let parents = [Some(branch), extra.merge]
            .into_iter()
            .flatten()
            .filter_map(|name| tip_of(&self.branches, name).cloned())
            .collect();
        let trailers: Vec<String> = extra
            .co_authors
            .iter()
            .map(|person| format!("Co-authored-by: {} <{}>", person.name, person.email))
            .collect();
        let body = [extra.body.to_owned(), trailers.join("\n")]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        let stat = if extra.merge.is_some() {
            String::new()
        } else {
            sample_stat(self.commits.len() + 1)
        };
        self.commits.push(Commit {
            hash: hash.clone(),
            stat,
            parents,
            subject,
            body,
            author: by,
            seconds: self.time,
        });
        set_tip(&mut self.branches, branch, hash);
    }

    fn plain(&mut self, branch: &str, subject: &'static str, by: Person) {
        self.commit(branch, subject, by, Extra::default());
    }

    fn branch(&mut self, name: &str, from: &str) {
        if let Some(tip) = tip_of(&self.branches, from).cloned() {
            set_tip(&mut self.branches, name, tip);
        }
    }

    fn mark(&mut self, list: fn(&mut Self) -> &mut Vec<(String, String)>, name: &str) {
        if let Some(tip) = tip_of(&self.branches, "main").cloned() {
            set_tip(list(self), name, tip);
        }
    }

    fn reachable(&self, tips: &[String]) -> Vec<&Commit> {
        let mut seen = HashSet::new();
        let mut stack: Vec<String> = tips.to_vec();
        while let Some(hash) = stack.pop() {
            if seen.insert(hash.clone())
                && let Some(commit) = self.commits.iter().find(|commit| commit.hash == hash)
            {
                stack.extend(commit.parents.iter().cloned());
            }
        }
        self.commits
            .iter()
            .filter(|commit| seen.contains(&commit.hash))
            .collect()
    }

    fn decorate(&self, hash: &str) -> String {
        let at = |list: &[(String, String)]| -> Vec<String> {
            list.iter()
                .filter(|(_, tip)| tip == hash)
                .map(|(name, _)| name.clone())
                .collect()
        };
        let mut names: Vec<String> = at(&self.branches)
            .into_iter()
            .map(|name| {
                if name == "main" {
                    format!("HEAD -> refs/heads/{name}")
                } else {
                    format!("refs/heads/{name}")
                }
            })
            .collect();
        names.extend(
            at(&self.remotes)
                .into_iter()
                .map(|name| format!("refs/remotes/{name}")),
        );
        names.extend(
            at(&self.tags)
                .into_iter()
                .map(|name| format!("tag: refs/tags/{name}")),
        );
        names.join(", ")
    }

    /// What `git log` would print, in a scrambled order: the graph orders commits itself, so the
    /// lab shows that an out-of-order history still draws.
    pub fn log(&self, branch: Option<&str>, limit: usize) -> String {
        let tips: Vec<String> = match branch {
            None => [&self.branches, &self.remotes, &self.tags]
                .into_iter()
                .flat_map(|list| list.iter().map(|(_, tip)| tip.clone()))
                .collect(),
            Some(name) => tip_of(&self.branches, name)
                .or_else(|| tip_of(&self.remotes, name))
                .cloned()
                .into_iter()
                .collect(),
        };
        let mut commits = self.reachable(&tips);
        commits.sort_by_key(|commit| std::cmp::Reverse(commit.seconds));
        commits.truncate(limit);
        let count = commits.len();
        let mut ranked: Vec<(usize, &Commit)> = commits
            .into_iter()
            .enumerate()
            .map(|(index, commit)| ((index * 7919) % (count + 3), commit))
            .collect();
        ranked.sort_by_key(|(rank, _)| *rank);
        ranked
            .into_iter()
            .map(|(_, commit)| {
                [
                    format!("\u{1e}{}", commit.hash),
                    commit.parents.join(" "),
                    commit.author.name.to_owned(),
                    commit.author.email.to_owned(),
                    iso(commit.seconds),
                    commit.author.name.to_owned(),
                    commit.author.email.to_owned(),
                    self.decorate(&commit.hash),
                    commit.subject.to_owned(),
                    commit.body.clone(),
                    if commit.stat.is_empty() {
                        String::new()
                    } else {
                        format!("\n\n{}\n", commit.stat)
                    },
                ]
                .join("\u{1f}")
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn refs(&self) -> String {
        let local = self.branches.iter().map(|(name, _)| {
            let head = if name == "main" { "*" } else { " " };
            format!("refs/heads/{name}\u{1f}{head}")
        });
        let remote = self
            .remotes
            .iter()
            .map(|(name, _)| format!("refs/remotes/{name}\u{1f} "));
        local.chain(remote).collect::<Vec<_>>().join("\n")
    }
}

/// One branch of commits in a row, with two tags.
pub fn linear() -> Repository {
    let mut repo = Repository::starting(Date::new(2026, 11, 2).unwrap_or(Date::from_days(0)));
    let steps = [
        ("Start the handbook", MARIA),
        ("Add the contributing guide", MARIA),
        ("Describe the release steps", KENJI),
        ("Fix broken links in the setup page", MARIA),
        ("Add a glossary", AMARA),
        ("Reword the introduction", MARIA),
        ("Add diagrams to the overview", KENJI),
        ("Spell-check every page", AMARA),
        ("Move the FAQ under Help", MARIA),
        ("Document the keyboard shortcuts", KENJI),
        ("Update the screenshots", MARIA),
        ("Prepare the second edition", MARIA),
    ];
    for ((subject, by), index) in steps.into_iter().zip(0_i64..) {
        let minutes = Some(300 + index * 31);
        repo.commit(
            "main",
            subject,
            by,
            Extra {
                minutes,
                ..Extra::default()
            },
        );
        if index == 4 {
            repo.mark(|repo| &mut repo.tags, "v1.0");
        }
    }
    repo.mark(|repo| &mut repo.tags, "v2.0");
    repo.mark(|repo| &mut repo.remotes, "origin/main");
    repo
}

fn with(co_authors: &'static [Person], body: &'static str) -> Extra {
    Extra {
        co_authors,
        body,
        ..Extra::default()
    }
}

fn merging(branch: &'static str) -> Extra {
    Extra {
        merge: Some(branch),
        ..Extra::default()
    }
}

fn after(minutes: i64) -> Extra {
    Extra {
        minutes: Some(minutes),
        ..Extra::default()
    }
}

/// Many branches that fork from and merge into each other, with co-authors and remotes.
pub fn busy() -> Repository {
    let mut repo = Repository::starting(Date::new(2026, 12, 1).unwrap_or(Date::from_days(0)));
    repo.plain("main", "Set up the project", MARIA);
    repo.plain("main", "Add the build script", KENJI);
    repo.branch("feature/search", "main");
    repo.branch("feature/themes", "main");
    repo.plain("feature/search", "Add a search index", AMARA);
    repo.commit("main", "Add a changelog", MARIA, after(12));
    repo.commit(
        "feature/themes",
        "Add color tokens",
        LUCAS,
        with(&[PRIYA], ""),
    );
    repo.commit(
        "feature/search",
        "Rank results by match",
        AMARA,
        with(&[], "Exact words first, then prefixes, then fuzzy matches."),
    );
    repo.branch("feature/search-ui", "feature/search");
    repo.plain("feature/search-ui", "Draw the search box", PRIYA);
    repo.plain("feature/themes", "Add the dark theme", LUCAS);
    repo.commit("main", "Fix the start script on Windows", JONAS, after(20));
    repo.branch("fix/crash", "main");
    repo.plain("fix/crash", "Guard against an empty list", JONAS);
    repo.commit(
        "feature/search-ui",
        "Show results as you type",
        PRIYA,
        with(&[AMARA], ""),
    );
    repo.commit(
        "main",
        "Merge branch fix/crash",
        MARIA,
        merging("fix/crash"),
    );
    repo.commit(
        "feature/search",
        "Merge branch main into feature/search",
        AMARA,
        merging("main"),
    );
    repo.commit(
        "feature/themes",
        "Follow the system theme",
        LUCAS,
        with(
            &[PRIYA, KENJI],
            "Reads the preferred color scheme and updates when it changes.",
        ),
    );
    repo.commit(
        "feature/search",
        "Merge branch feature/search-ui",
        AMARA,
        merging("feature/search-ui"),
    );
    repo.commit(
        "main",
        "Merge branch feature/themes",
        MARIA,
        merging("feature/themes"),
    );
    repo.mark(|repo| &mut repo.tags, "v0.2.0");
    repo.branch("feature/export", "main");
    repo.plain("feature/export", "Export to Markdown", KENJI);
    repo.plain("feature/search", "Highlight matched words", AMARA);
    repo.commit("feature/export", "Export to PDF", KENJI, with(&[JONAS], ""));
    repo.commit(
        "main",
        "Merge branch feature/search",
        MARIA,
        merging("feature/search"),
    );
    if let Some(tip) = tip_of(&repo.branches, "feature/export").cloned() {
        set_tip(&mut repo.remotes, "origin/feature/export", tip);
    }
    repo.plain("feature/export", "Keep page breaks in PDF", KENJI);
    repo.commit("main", "Update the dependencies", JONAS, after(15));
    repo.mark(|repo| &mut repo.remotes, "origin/main");
    repo.commit(
        "main",
        "Merge branch feature/export",
        MARIA,
        merging("feature/export"),
    );
    repo.commit("main", "Write the release notes", MARIA, with(&[KENJI], ""));
    repo.branch("feature/sync", "main");
    repo.plain("feature/sync", "Sync settings between devices", PRIYA);
    repo.plain("main", "Bump the version to 0.3.0", MARIA);
    repo.mark(|repo| &mut repo.tags, "v0.3.0");
    repo.branches
        .retain(|(name, _)| name != "fix/crash" && name != "feature/search-ui");
    repo
}

/// The lab's now: a day after the busy history's last commit, in seconds since 1970.
pub fn lab_now() -> f64 {
    let day = Date::new(2026, 12, 3).unwrap_or(Date::from_days(0));
    (day.days() * 86_400 + 9 * 3600) as f64
}

/// Answers `git log` and `git for-each-ref` from the sample repositories after a few frames, as a
/// host's runner would answer from a server; `archive` always fails.
#[derive(Debug)]
pub struct SampleRunner {
    repositories: HashMap<&'static str, Repository>,
    waiting: HashMap<(String, Vec<String>), u32>,
    frames: u32,
}

impl SampleRunner {
    /// A runner answering after `frames` polls.
    pub fn new(frames: u32) -> Self {
        Self {
            repositories: HashMap::from([("app", busy()), ("handbook", linear())]),
            waiting: HashMap::new(),
            frames,
        }
    }
}

impl GitCommandRunner for SampleRunner {
    fn run(&mut self, repository: &str, args: &[String]) -> GitRead<String> {
        let job = (repository.to_owned(), args.to_vec());
        let polls = self.waiting.entry(job.clone()).or_insert(0);
        if *polls < self.frames {
            *polls += 1;
            return GitRead::Pending;
        }
        self.waiting.remove(&job);
        let Some(repo) = self.repositories.get(repository) else {
            return GitRead::Failed(format!("fatal: not a git repository: {repository}"));
        };
        if args.first().is_some_and(|arg| arg == "for-each-ref") {
            return GitRead::Ready(repo.refs());
        }
        let branch = args
            .iter()
            .position(|arg| arg == "--end-of-options")
            .and_then(|at| args.get(at + 1))
            .map(String::as_str);
        let limit = args
            .iter()
            .find_map(|arg| arg.strip_prefix("--max-count="))
            .and_then(|count| count.parse().ok())
            .unwrap_or(200);
        GitRead::Ready(repo.log(branch, limit))
    }
}
