//! The Git graph: its order and lanes, reading Git's output, its rows, card and toolbar, the
//! controller, and the dock panel segment that is its default home, driven as a reader would.

use egui::{Key, Role, vec2};
use egui_kittest::kittest::Queryable as _;
use rusty_components::Button;
use rusty_components::{
    DockPane, DockPanel, DockSegment, GitBranchKind, GitChangeStats, GitCommit, GitCommitLink,
    GitGraph, GitGraphController, GitLineKind, GitLogSource, GitPerson, GitRead, GitReadOptions,
    GitRef, GitRefKind, GitRepository, layout_git_graph, order_git_commits, read_git_branches,
    read_git_log,
};

use super::support::{Drive as _, window_of};

fn commit(hash: &str, parents: &[&str], date: &str) -> GitCommit {
    GitCommit {
        hash: hash.to_owned(),
        parents: parents.iter().map(|parent| (*parent).to_owned()).collect(),
        subject: format!("Commit {hash}"),
        author: GitPerson::new("Maria Santos").email("maria@example.com"),
        date: date.to_owned(),
        ..GitCommit::default()
    }
}

/// `a` forks into `b` and `c`, which `d` merges, given out of order.
fn fork_and_merge() -> Vec<GitCommit> {
    vec![
        commit("b", &["a"], "2026-01-02T00:00:00Z"),
        commit("d", &["b", "c"], "2026-01-04T00:00:00Z"),
        commit("a", &[], "2026-01-01T00:00:00Z"),
        commit("c", &["a"], "2026-01-03T00:00:00Z"),
        commit("b", &["a"], "2026-01-09T00:00:00Z"),
    ]
}

fn record(fields: [&str; 11]) -> String {
    format!("\u{1e}{}", fields.join("\u{1f}"))
}

const HASH_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const HASH_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const HASH_C: &str = "cccccccccccccccccccccccccccccccccccccccc";

fn sample_log() -> String {
    [
        record([
            HASH_C,
            &format!("{HASH_B} {HASH_A}"),
            "Maria Santos",
            "maria@example.com",
            "2026-02-03T10:00:00+01:00",
            "Maria Santos",
            "maria@example.com",
            "HEAD -> refs/heads/main, refs/remotes/origin/main, refs/remotes/origin/HEAD, tag: refs/tags/v1.0",
            "Merge branch feature",
            "Brings the feature in.\n\nCo-authored-by: Kenji Watanabe <kenji@example.com>",
            "",
        ]),
        record([
            HASH_B,
            HASH_A,
            "Amara Okafor",
            "amara@example.com",
            "2026-02-02T10:00:00Z",
            "Jonas Berg",
            "jonas@example.com",
            "refs/heads/feature",
            "Add the feature",
            "",
            "\n\n 3 files changed, 12 insertions(+), 1 deletion(-)\n",
        ]),
        record([
            HASH_A,
            "",
            "Maria Santos",
            "maria@example.com",
            "2026-02-01T10:00:00Z",
            "Maria Santos",
            "maria@example.com",
            "",
            "Start",
            "",
            "\n\n 1 file changed, 4 insertions(+)\n",
        ]),
    ]
    .join("\n")
}

// RC-GIT-GRAPH-1.1: commits given out of order come each before its parents, newest first, a
// repeated hash once; the fork opens a lane with a new color and the merge closes it.
#[test]
fn orders_and_lays_out_a_fork_and_merge() {
    let ordered = order_git_commits(fork_and_merge());
    let hashes: Vec<&str> = ordered.iter().map(|commit| commit.hash.as_str()).collect();
    assert_eq!(hashes, ["d", "c", "b", "a"]);
    let rows = layout_git_graph(&ordered);
    let columns: Vec<usize> = rows.iter().map(|row| row.column).collect();
    assert_eq!(
        columns,
        [0, 1, 0, 0],
        "the second parent takes the next lane"
    );
    let merge = rows.first().expect("a row for the merge");
    assert!(
        merge
            .lines
            .iter()
            .any(|line| line.kind == GitLineKind::Out && line.to == 1)
    );
    let side = rows.get(1).expect("a row for c");
    assert_ne!(side.color, merge.color, "the new lane takes a new color");
    let root = rows.get(3).expect("a row for a");
    assert_eq!(
        root.lines
            .iter()
            .filter(|line| line.kind == GitLineKind::In)
            .count(),
        2,
        "both lanes end in the fork's node"
    );
    assert_eq!(root.width, 2);
}

// RC-GIT-GRAPH-1.1: at equal instants a tip already waiting precedes a newly available parent.
#[test]
fn keeps_equal_dates_stable_and_visits_each_parent_once() {
    let ordered = order_git_commits(vec![
        commit("base", &[], "2026-01-01T00:00:00Z"),
        commit("first", &["base", "base"], "2026-01-02T00:00:00Z"),
        commit("second", &[], "2026-01-01T01:00:00+01:00"),
        commit("third", &[], "2026-01-01T00:00:00Z"),
        commit("unknown", &[], ""),
    ]);
    let hashes: Vec<_> = ordered.iter().map(|commit| commit.hash.as_str()).collect();
    assert_eq!(hashes, ["first", "second", "third", "base", "unknown"]);
    let rows = layout_git_graph(&ordered);
    let first = rows.first().expect("the first tip");
    assert_eq!(first.lines.len(), 1, "one line to the repeated parent");
}

// RC-GIT-GRAPH-2.1: the log's records, refs, co-authors and committer, and the branches local
// first without a remote's HEAD.
#[test]
fn reads_git_log_and_branch_output() {
    let commits = read_git_log(&sample_log());
    assert_eq!(commits.len(), 3);
    let merge = commits.first().expect("the merge");
    assert_eq!(merge.parents, [HASH_B, HASH_A]);
    assert!(merge.is_merge() && merge.is_head());
    assert_eq!(
        merge.refs,
        [
            GitRef::new(GitRefKind::Head, "main"),
            GitRef::new(GitRefKind::Remote, "origin/main"),
            GitRef::new(GitRefKind::Tag, "v1.0"),
        ]
    );
    assert_eq!(merge.body.as_deref(), Some("Brings the feature in."));
    assert_eq!(merge.stats, None, "a merge has no counts");
    let counts = |files, insertions, deletions| {
        Some(GitChangeStats {
            files,
            insertions,
            deletions,
        })
    };
    assert_eq!(
        commits.get(1).and_then(|commit| commit.stats),
        counts(3, 12, 1)
    );
    assert_eq!(
        commits.get(2).and_then(|commit| commit.stats),
        counts(1, 4, 0)
    );
    assert_eq!(
        merge.co_authors,
        [GitPerson::new("Kenji Watanabe").email("kenji@example.com")]
    );
    assert_eq!(merge.committer, None, "the author committed it");
    let feature = commits.get(1).expect("the feature");
    assert_eq!(
        feature
            .committer
            .as_ref()
            .map(|person| person.name.as_str()),
        Some("Jonas Berg")
    );
    assert_eq!(feature.body, None);
    let same_address = sample_log()
        .replace("Jonas Berg", "Amara")
        .replace("jonas@example.com", "AMARA@example.com");
    let history = read_git_log(&same_address);
    let feature = history.get(1).expect("the feature");
    assert!(feature.committer.is_none(), "one person with two names");
    let branches = read_git_branches(
        "refs/remotes/origin/HEAD\u{1f} \nrefs/remotes/origin/main\u{1f} \nrefs/heads/main\u{1f}*\nrefs/heads/feature\u{1f} ",
    );
    let names: Vec<(&str, GitBranchKind, bool)> = branches
        .iter()
        .map(|branch| (branch.name.as_str(), branch.kind, branch.current))
        .collect();
    assert_eq!(
        names,
        [
            ("main", GitBranchKind::Local, true),
            ("feature", GitBranchKind::Local, false),
            ("origin/main", GitBranchKind::Remote, false),
        ]
    );
}

// RC-GIT-GRAPH-2.2: a branch is never read as an option; every branch reads with `--all`.
#[test]
fn asks_git_for_one_branch_or_all() {
    let one = GitReadOptions {
        branch: Some("--output=x".to_owned()),
        limit: 50,
    };
    let args = GitLogSource::<fn(&str, &[String]) -> GitRead<String>>::log_args(&one);
    let tail: Vec<&str> = args
        .iter()
        .rev()
        .take(3)
        .rev()
        .map(String::as_str)
        .collect();
    assert_eq!(tail, ["--end-of-options", "--output=x", "--"]);
    assert!(args.contains(&"--max-count=50".to_owned()));
    assert!(args.contains(&"--shortstat".to_owned()));
    let all = GitReadOptions {
        branch: None,
        limit: 0,
    };
    let args = GitLogSource::<fn(&str, &[String]) -> GitRead<String>>::log_args(&all);
    assert!(args.contains(&"--all".to_owned()) && args.contains(&"--max-count=1".to_owned()));
}

#[derive(Default)]
struct Shown {
    opened: Vec<String>,
}

fn graph_window(commits: Vec<GitCommit>) -> egui_kittest::Harness<'static, Shown> {
    window_of(vec2(720.0, 640.0), Shown::default(), move |ui, shown| {
        let links = |commit: &GitCommit| {
            Some(GitCommitLink {
                url: format!("https://example.com/commit/{}", commit.hash),
                label: "Open on example.com".to_owned(),
            })
        };
        let response = GitGraph::new("test-graph", "History", &commits)
            .commit_links(&links)
            .show(ui);
        shown.opened.extend(response.opened);
    })
}

// RC-GIT-GRAPH-1.2: a button per row named by its subject, merge and refs; a press opens
// the commit; Down and Up move between rows.
#[test]
fn names_rows_and_moves_between_them() {
    let mut harness = graph_window(read_git_log(&sample_log()));
    harness.run();
    let list = harness.get_by_role_and_label(Role::List, "History");
    assert!(list.rect().width() > 0.0);
    let merge =
        "Merge branch feature, Merge, Current branch main, Remote branch origin/main, Tag v1.0";
    assert!(harness.shows(Role::Button, merge));
    harness
        .click(Role::Button, "Add the feature, Branch feature")
        .run();
    assert_eq!(harness.state().opened, [HASH_B]);
    harness.press(Key::ArrowDown).run();
    assert!(harness.has_focus(Role::Button, "Start"));
    harness.press(Key::ArrowUp).run();
    harness.press(Key::ArrowUp).run();
    assert!(harness.has_focus(Role::Button, merge));
}

// RC-GIT-GRAPH-1.3: hovering a row opens its card: the people, each once, the author with the
// full date, the change counts, a button that copies the hash and the commit's link.
#[test]
fn opens_a_card_with_the_contributors_and_the_hash() {
    let mut harness = graph_window(read_git_log(&sample_log()));
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Add the feature, Branch feature")
        .hover();
    for _ in 0..6 {
        harness.step();
    }
    harness.run();
    let people = harness.get_by_role_and_label(Role::List, "Contributors");
    assert!(people.rect().height() > 0.0);
    assert!(harness.shows(Role::Link, "Amara Okafor"));
    assert!(harness.shows_label("(February 2, 2026 at 10:00 AM)"));
    assert!(harness.shows(Role::Link, "Jonas Berg"));
    assert!(harness.shows_label("(Committer)"));
    assert!(harness.shows_label("3 files changed, 12 insertions(+), 1 deletion(-)"));
    assert!(harness.shows_label("bbbbbbb"));
    assert!(harness.shows(Role::Link, "Open on example.com (opens in a new tab)"));
    harness.click(Role::Button, "Copy commit hash").step();
    assert_eq!(super::support::copied_texts(&harness), [HASH_B]);
}

/// A runner answering from the sample log after `frames` polls; `broken` fails.
fn runner(frames: u32) -> impl FnMut(&str, &[String]) -> GitRead<String> {
    let mut polls = 0;
    move |repository: &str, args: &[String]| {
        polls += 1;
        if polls <= frames {
            return GitRead::Pending;
        }
        polls = 0;
        match (repository, args.first().map(String::as_str)) {
            ("broken", _) => GitRead::Failed("fatal: not a git repository".to_owned()),
            (_, Some("for-each-ref")) => {
                GitRead::Ready("refs/heads/main\u{1f}*\nrefs/heads/feature\u{1f} ".to_owned())
            }
            _ => GitRead::Ready(sample_log()),
        }
    }
}

type Runner = Box<dyn FnMut(&str, &[String]) -> GitRead<String>>;
type TestController = GitGraphController<GitLogSource<Runner>>;

fn controlled_window(
    frames: u32,
    repositories: Vec<GitRepository>,
) -> egui_kittest::Harness<'static, TestController> {
    let run: Runner = Box::new(runner(frames));
    let controller = GitGraphController::new(GitLogSource::new(run), repositories);
    window_of(vec2(720.0, 360.0), controller, |ui, controller| {
        controller.poll();
        let response = controller.graph("test-controlled", "History").show(ui);
        controller.apply(&response);
    })
}

/// Runs frames until the controller has read what it shows.
fn settle(harness: &mut egui_kittest::Harness<'_, TestController>) {
    for _ in 0..200 {
        if !harness.state().is_loading() {
            break;
        }
        harness.step();
    }
    harness.run_steps(2);
}

// RC-GIT-GRAPH-1.4, 1.5, 2.3: the controller reads while the toolbar spins, then the menus pick a
// branch and a repository; a failed read says so with a retry.
#[test]
fn reads_through_the_controller_and_the_toolbar() {
    let mut harness = controlled_window(
        40,
        vec![
            GitRepository::new("app", "app"),
            GitRepository::new("broken", "broken"),
        ],
    );
    harness.step();
    assert!(harness.state().is_loading());
    assert!(harness.is_disabled(Role::Button, "Refresh"));
    settle(&mut harness);
    assert!(!harness.state().is_loading());
    assert_eq!(harness.state().commits().len(), 3);
    harness.click(Role::Button, "All branches").run();
    harness
        .click(Role::MenuItemCheckBox, "feature")
        .run_steps(6);
    assert_eq!(harness.state().branch(), Some("feature"));
    harness.run();
    settle(&mut harness);
    harness.click(Role::Button, "app").run();
    harness.click(Role::MenuItemCheckBox, "broken").run_steps(2);
    settle(&mut harness);
    assert!(harness.state().is_failed());
    assert!(harness.shows(Role::Alert, "The history could not be read."));
    let refreshes = harness
        .query_all_by_role_and_label(Role::Button, "Refresh")
        .count();
    assert_eq!(refreshes, 2, "the toolbar's button and the retry");
    harness.click(Role::Button, "broken").run();
    harness.click(Role::MenuItemCheckBox, "app").run_steps(2);
    assert_eq!(harness.state().branch(), Some("feature"));
    assert!(
        !harness.state().is_loading(),
        "returning uses the saved history"
    );
    assert!(harness.shows(Role::Button, "Start"));
}

// RC-GIT-GRAPH-1.5, 2.3: without repositories there is no read under way or action to retry.
#[test]
fn an_empty_controller_shows_the_empty_history() {
    let mut harness = controlled_window(0, Vec::new());
    harness.run();
    assert!(!harness.state().is_loading());
    assert!(harness.shows_label("No commits"));
    assert!(!harness.shows(Role::Button, "Refresh"));
}

fn scripted_controller<const N: usize>(
    branches: [GitRead<String>; N],
    mut history: impl FnMut(&[String]) -> GitRead<String> + 'static,
) -> TestController {
    let mut branches = branches.into_iter();
    let run: Runner = Box::new(move |_, args| {
        if args.first().is_some_and(|arg| arg == "for-each-ref") {
            branches.next().expect("a branch read")
        } else {
            history(args)
        }
    });
    GitGraphController::new(
        GitLogSource::new(run),
        vec![GitRepository::new("app", "app")],
    )
}

// RC-GIT-GRAPH-2.3: a refresh or a retry while the old log is pending discards its answer.
#[test]
fn refresh_waits_for_a_fresh_pair_after_an_interrupted_read() {
    for failed in [false, true] {
        let first = if failed {
            GitRead::Failed("unavailable".to_owned())
        } else {
            GitRead::Ready(String::new())
        };
        let branches = [first, GitRead::Ready("refs/heads/main".to_owned())];
        let mut logs = [
            GitRead::Pending,
            GitRead::Ready(String::new()),
            GitRead::Ready(sample_log()),
        ]
        .into_iter();
        let mut controller =
            scripted_controller(branches, move |_| logs.next().expect("a history read"));
        controller.poll();
        assert_eq!(controller.is_failed(), failed);
        controller.refresh();
        controller.poll();
        assert!(!controller.is_loading() && !controller.is_failed());
        assert_eq!(controller.commits().len(), 3, "the fresh history");
        assert_eq!(controller.branches().len(), 1);
    }
}

// RC-GIT-GRAPH-2.3: a slow history on one branch cannot hold up another branch.
#[test]
fn switches_branches_while_the_previous_history_is_pending() {
    let branches = [
        GitRead::Pending,
        GitRead::Ready("refs/heads/old".to_owned()),
        GitRead::Ready("refs/heads/main".to_owned()),
    ];
    let mut controller = scripted_controller(branches, |args| {
        if args.iter().any(|arg| arg == "--all") {
            GitRead::Pending
        } else {
            GitRead::Ready(sample_log())
        }
    });
    controller.poll();
    assert!(controller.is_loading());
    controller.select_branch(Some("main".to_owned()));
    controller.poll();
    assert_eq!(controller.commits().len(), 3);
    assert_eq!(
        controller
            .branches()
            .first()
            .map(|branch| branch.name.as_str()),
        Some("main")
    );
}

// RC-DOCK-PANEL-6.1, 6.2: a dock panel's segment sits under the panes with its title and the graph's
// toolbar in its header; Up on its separator grows it, and it has no collapse control.
#[test]
fn dock_segment_resizes_and_hosts_the_toolbar() {
    let commits = read_git_log(&sample_log());
    let mut harness = window_of(vec2(900.0, 600.0), (), move |ui, ()| {
        let segment = DockSegment::new("test-segment", "Graph", |segment| {
            drop(
                GitGraph::new("test-dock-graph", "History", &commits)
                    .refreshable(true)
                    .show_in(segment),
            );
        });
        drop(
            DockPanel::new("test-segment-dock", "Workspace")
                .pane(DockPane::new("files", "Files"))
                .segment(segment)
                .show(ui, |pane| pane.content(|ui| drop(ui.label("Files pane")))),
        );
    });
    harness.run();
    let region = harness.rect_of(Role::Region, "Graph");
    let pane = harness.rect_of_label("Files pane");
    assert!(
        pane.max.y <= region.min.y,
        "the segment sits under the panes"
    );
    let refresh = harness.rect_of(Role::Button, "Refresh");
    assert!(
        refresh.max.y <= region.min.y + 27.0,
        "the toolbar draws in the header"
    );
    let before = DockSegment::size_of(&harness.ctx, "test-segment").expect("a kept height");
    harness
        .focus(Role::Splitter, "Resize Graph")
        .press(Key::ArrowUp)
        .run();
    let after = DockSegment::size_of(&harness.ctx, "test-segment").expect("a kept height");
    assert!(after > before, "Up grows the segment");
    assert!(!harness.shows_label("Collapse Graph"));
    harness.set_size(vec2(900.0, 240.0));
    harness.run_steps(3);
    assert!(harness.rect_of(Role::Region, "Graph").height() < after);
    harness.set_size(vec2(900.0, 600.0));
    harness.run_steps(3);
    let restored = harness.rect_of(Role::Region, "Graph").height();
    assert!(
        (restored - after).abs() < 1.0,
        "resizing the window preserves the chosen height"
    );
}

// RC-DOCK-PANEL-6.2: a title too long for the header is cut, and the actions stay inside the
// segment.
#[test]
fn a_long_segment_title_leaves_the_actions_inside() {
    let title = "A very long segment title for history";
    let mut harness = window_of(vec2(200.0, 400.0), (), move |ui, ()| {
        drop(
            DockSegment::new("long-segment", title, |mut segment| {
                segment.actions(|ui| drop(ui.add(Button::new("Act"))));
                segment.content(|ui| drop(ui.label("Body")));
            })
            .show(ui),
        );
    });
    harness.run();
    let region = harness.rect_of(Role::Region, title);
    let act = harness.rect_of(Role::Button, "Act");
    assert!(
        region.contains_rect(act),
        "segment {region:?} action {act:?}"
    );
    assert!(
        harness.shows(Role::Label, title),
        "the title keeps its whole name"
    );
}

// RC-GIT-GRAPH-1.5: a failed graph says so and still lists the history it was given, as
// ui-components does.
#[test]
fn a_failed_graph_keeps_its_rows() {
    let commits = vec![commit("a", &[], "2026-01-01T00:00:00Z")];
    let mut harness = window_of(vec2(500.0, 300.0), (), move |ui, ()| {
        drop(
            GitGraph::new("failed-graph", "History", &commits)
                .failed(true)
                .show(ui),
        );
    });
    harness.run();
    assert!(harness.shows(Role::Alert, "The history could not be read."));
    assert!(harness.shows(Role::Button, "Commit a"));
}

// RC-GIT-GRAPH-1.2: a commit that names one parent twice is no merge.
#[test]
fn a_repeated_parent_is_no_merge() {
    let commits = vec![
        commit("a", &[], "2026-01-01T00:00:00Z"),
        commit("b", &["a", "a"], "2026-01-02T00:00:00Z"),
    ];
    assert!(!commits.iter().any(GitCommit::is_merge));
    let mut harness = window_of(vec2(500.0, 300.0), (), move |ui, ()| {
        drop(GitGraph::new("twice-graph", "History", &commits).show(ui));
    });
    harness.run();
    assert!(harness.shows(Role::Button, "Commit b"));
    assert!(!harness.shows(Role::Button, "Commit b, Merge"));
}
