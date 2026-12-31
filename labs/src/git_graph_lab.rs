//! The Git graph lab: a busy history and a linear one, on a page and in a dock panel's segment.

use egui::{Sense, Stroke, Ui, UiBuilder, vec2};
use rusty_components::{
    DockPane, DockPanel, DockSegment, GitCommit, GitGraph, GitGraphController, GitLogSource,
    GitRepository, Glyph, Theme, read_git_log,
};

use crate::git_graph_samples::{SampleRunner, lab_now, linear, link_commit};
use crate::section::{caption, section};

type Controller = GitGraphController<GitLogSource<SampleRunner>>;

fn controller() -> Controller {
    let repositories = vec![
        GitRepository::new("app", "app"),
        GitRepository::new("handbook", "handbook"),
        GitRepository::new("archive", "archive"),
    ];
    GitGraphController::new(GitLogSource::new(SampleRunner::new(20)), repositories)
}

/// What the lab keeps between frames.
#[derive(Debug)]
pub struct GitGraphState {
    page: Controller,
    dock: Controller,
    linear: Vec<GitCommit>,
    opened: Option<String>,
}

impl Default for GitGraphState {
    fn default() -> Self {
        Self {
            page: controller(),
            dock: controller(),
            linear: read_git_log(&linear().log(None, 200)),
            opened: None,
        }
    }
}

/// A framed stage `width` by `height` for `content` to fill.
fn frame(ui: &mut Ui, (width, height): (f32, f32), content: impl FnOnce(&mut Ui)) {
    let theme = Theme::of(ui);
    let width = width.min(ui.available_width());
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme.canvas());
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect.shrink(1.0)));
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    content(&mut child);
    ui.painter().rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0, theme.border_strong()),
        egui::StrokeKind::Inside,
    );
}

fn on_page(ui: &mut Ui, state: &mut GitGraphState) {
    frame(ui, (760.0, 460.0), |ui| {
        state.page.poll();
        let response = state
            .page
            .graph("lab-page", "History of the app")
            .now(lab_now())
            .commit_links(&|commit| Some(link_commit(commit)))
            .show(ui);
        state.page.apply(&response);
        if let Some(hash) = response.opened {
            state.opened = state
                .page
                .commits()
                .iter()
                .find(|commit| commit.hash == hash)
                .map(|commit| commit.subject.clone());
        }
    });
    caption(
        ui,
        &format!(
            "Opened commit: {}",
            state.opened.as_deref().unwrap_or("none")
        ),
    );
}

fn in_dock(ui: &mut Ui, state: &mut GitGraphState) {
    frame(ui, (980.0, 620.0), |ui| {
        let dock = &mut state.dock;
        let segment = DockSegment::new("lab-graph", "Graph", |segment| {
            dock.poll();
            let response = dock
                .graph("lab-dock", "History")
                .now(lab_now())
                .commit_links(&|commit| Some(link_commit(commit)))
                .show_in(segment);
            dock.apply(&response);
        })
        .default_size(300.0);
        let response = DockPanel::new("lab-git-dock", "Workspace")
            .default_size(420.0)
            .size_range(260.0..=720.0)
            .pane(DockPane::new("files", "Files").glyph(Glyph::Folder))
            .pane(DockPane::new("search", "Search").glyph(Glyph::MagnifyingGlass))
            .pane(DockPane::new("people", "People").glyph(Glyph::Users))
            .segment(segment)
            .show(ui, |pane| {
                pane.content(|ui| {
                    for file in ["README.md", "src/index.ts", "src/search.ts"] {
                        drop(ui.label(file));
                    }
                });
            });
        response.main(ui, |ui| {
            egui::Frame::NONE.inner_margin(12).show(ui, |ui| {
                drop(ui.label("The page beside the panel."));
            });
        });
    });
}

fn states(ui: &mut Ui, state: &GitGraphState) {
    let examples: [(&str, bool, bool, &[GitCommit]); 4] = [
        ("Loading", true, false, &[]),
        ("Failed", false, true, &[]),
        ("Empty", false, false, &[]),
        ("Ready", false, false, state.linear.get(..3).unwrap_or(&[])),
    ];
    for pair in examples.chunks(2) {
        ui.horizontal(|ui| {
            for &(title, loading, failed, commits) in pair {
                ui.vertical(|ui| {
                    caption(ui, title);
                    frame(ui, (420.0, 160.0), |ui| {
                        drop(
                            GitGraph::new(("lab-state", title), title, commits)
                                .refreshable(true)
                                .loading(loading)
                                .failed(failed)
                                .now(lab_now())
                                .show(ui),
                        );
                    });
                });
            }
        });
    }
}

/// The Git graph lab page.
pub fn git_graph(ui: &mut Ui, state: &mut GitGraphState) {
    section(
        ui,
        "Many branches",
        "Branches that fork from and merge into each other, read through the controller from `git log` output written out of order. Hover or focus a row for its card; the menus pick a repository (archive fails to read) and a branch.",
        |ui| on_page(ui, state),
    );
    section(
        ui,
        "One branch",
        "A linear history read with `read_git_log`, without a toolbar.",
        |ui| {
            frame(ui, (560.0, 300.0), |ui| {
                drop(
                    GitGraph::new("lab-linear", "History of the handbook", &state.linear)
                        .now(lab_now())
                        .show(ui),
                );
            });
        },
    );
    section(
        ui,
        "In the dock panel",
        "The graph's default home: a segment under the panes, resized from its top edge and never collapsed. Its toolbar draws in the segment's header, beside the title.",
        |ui| in_dock(ui, state),
    );
    section(
        ui,
        "States",
        "Reading, a failed read with a retry, an empty history, and a short one.",
        |ui| {
            states(ui, state);
        },
    );
}
