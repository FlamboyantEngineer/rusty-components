//! A commit history drawn as colored lanes that fork and merge, with a card per commit
//! (`specs/GIT-GRAPH.md`).

mod card;
mod controller;
mod log;
mod model;
#[cfg(not(target_arch = "wasm32"))]
mod process;
mod rows;
mod toolbar;

use std::sync::Arc;

use egui::{Id, Rect, Response, Sense, Ui, UiBuilder, pos2, vec2};
use rusty_theme::{Theme, Weight};

pub use controller::GitGraphController;
pub use log::{
    GIT_GRAPH_BRANCH_FORMAT, GIT_GRAPH_LOG_FORMAT, GitBranch, GitBranchKind, GitCommandRunner,
    GitGraphSource, GitLogSource, GitRead, GitReadOptions, read_git_branches, read_git_log,
};
pub use model::{
    GitCommit, GitGraphLine, GitGraphRow, GitLineKind, GitPerson, GitRef, GitRefKind,
    layout_git_graph, order_git_commits,
};
#[cfg(not(target_arch = "wasm32"))]
pub use process::GitProcessRunner;
pub use toolbar::GitRepository;

use crate::HoverCard;
use crate::common::{focus_visible, galley, paint_focus_inset, setters};
use crate::dock_segment::DockSegmentUi;
use crate::fit::Arrows;
use rows::{
    ROW, cell_width, chips_width, cut_galley, lane_color, paint_cell, paint_chips, row_name,
    share_text,
};
use toolbar::{Toolbar, ToolbarActions};

/// The toolbar's height when it heads the graph.
const TOOLBAR: f32 = 30.0;

/// What a [`GitGraph`] did this frame.
#[derive(Debug)]
pub struct GitGraphResponse {
    /// The list's response.
    pub response: Response,
    /// The repository the reader picked.
    pub repository_changed: Option<String>,
    /// The reader picked a branch: [`Self::branch`].
    pub branch_changed: bool,
    /// The branch the reader picked, `None` for every branch.
    pub branch: Option<String>,
    /// The reader asked to read the history again.
    pub refresh: bool,
    /// The hash of the commit the reader pressed, or chose with Enter or Space.
    pub opened: Option<String>,
}

/// The order and lanes of a list of commits, kept while the commits stay the same.
struct Laid {
    order: Vec<usize>,
    rows: Vec<GitGraphRow>,
}

/// A commit history after the source control graph of a code editor: one row per commit with
/// colored lanes that fork and merge, a node, its subject, author and ref chips. Hovering or
/// focusing a row opens its card; a toolbar picks a repository and a branch, and refreshes
/// (RC-GIT-GRAPH-1). It fills the space it is given; in a [`DockSegment`] its toolbar draws in
/// the segment's header ([`Self::show_in`]).
///
/// [`DockSegment`]: crate::DockSegment
#[must_use = "show it with `.show(ui)` or `.show_in(segment)`"]
pub struct GitGraph<'a> {
    id: Id,
    label: String,
    commits: &'a [GitCommit],
    repositories: &'a [GitRepository],
    repository: Option<&'a str>,
    branches: Option<&'a [GitBranch]>,
    branch: Option<&'a str>,
    refreshable: bool,
    loading: bool,
    failed: bool,
    now: f64,
    color_count: usize,
}

impl<'a> GitGraph<'a> {
    /// A graph named `label` of `commits`, given in any order; `id_salt` keys its state.
    pub fn new(
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        label: impl Into<String>,
        commits: &'a [GitCommit],
    ) -> Self {
        Self {
            id: Id::unique(("rusty-git-graph", id_salt)),
            label: label.into(),
            commits,
            repositories: &[],
            repository: None,
            branches: None,
            branch: None,
            refreshable: false,
            loading: false,
            failed: false,
            now: 0.0,
            color_count: 10,
        }
    }

    setters! {
        /// The repositories the toolbar's menu offers, shown with more than one.
        repositories(repositories: &'a [GitRepository]) = repositories;
        /// The key of the repository shown.
        repository(key: &'a str) = Some(key);
        /// The branches the toolbar's branch menu offers; without them there is no branch menu.
        branches(branches: &'a [GitBranch]) = Some(branches);
        /// The branch shown, `None` for every branch.
        branch(branch: Option<&'a str>) = branch;
        /// Offers the refresh button.
        refreshable(refreshable: bool) = refreshable;
        /// Shows the spinner and refuses the refresh button while the history is read.
        loading(loading: bool) = loading;
        /// Shows that the history could not be read, with a retry where it is refreshable.
        failed(failed: bool) = failed;
        /// Now, in seconds since 1970, for the cards' relative dates.
        now(now: f64) = now;
        /// How many lane colors there are before they repeat (10 by default).
        color_count(count: usize) = count.max(1);
    }

    fn toolbar(&self) -> Toolbar<'a> {
        Toolbar {
            repositories: self.repositories,
            repository: self.repository,
            branches: self.branches,
            branch: self.branch,
            refreshable: self.refreshable,
            loading: self.loading,
        }
    }

    /// Whether the toolbar has anything to show.
    fn has_toolbar(&self) -> bool {
        self.repositories.len() > 1 || self.branches.is_some() || self.refreshable || self.loading
    }

    /// Draws the toolbar over the graph, when it has a control or the spinner to show, and the
    /// graph in the rest of the space left in `ui`.
    pub fn show(self, ui: &mut Ui) -> GitGraphResponse {
        let area = ui.available_rect_before_wrap();
        let height = if self.has_toolbar() { TOOLBAR } else { 0.0 };
        let bar = Rect::from_min_size(area.min, vec2(area.width(), height));
        let mut bar_ui = ui.new_child(
            UiBuilder::new()
                .id_salt(self.id.with("toolbar"))
                .max_rect(bar.shrink2(vec2(4.0, 0.0)))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        let actions = self.toolbar().show(&mut bar_ui);
        let body = Rect::from_min_max(pos2(area.min.x, bar.max.y), area.max);
        let mut body_ui =
            ui.new_child(crate::common::column_in(body).id_salt(self.id.with("body")));
        let response = self.body(&mut body_ui, actions);
        ui.allocate_rect(area, Sense::hover());
        response
    }

    /// Draws the toolbar in a dock segment's header, beside its title, and the graph as its
    /// content (RC-GIT-GRAPH-1.4).
    pub fn show_in(self, mut segment: DockSegmentUi<'_>) -> GitGraphResponse {
        let toolbar = self.toolbar();
        let actions = segment.actions(|ui| toolbar.show(ui));
        segment.content(|ui| self.body(ui, actions))
    }

    fn laid(&self, ui: &Ui) -> Arc<Laid> {
        crate::common::memory::memo(ui.ctx(), self.id.with("laid"), self.commits, || {
            let order = model::order_of(self.commits);
            let rows = model::lay_out(order.iter().filter_map(|&at| self.commits.get(at)));
            Arc::new(Laid { order, rows })
        })
    }

    fn status(&self, ui: &mut Ui, actions: &mut ToolbarActions) -> bool {
        let empty = self.commits.is_empty() && !self.loading;
        if !self.failed && !empty {
            return false;
        }
        let theme = Theme::of(ui);
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                let words = if self.failed {
                    crate::strings::GIT_GRAPH_LOAD_FAILED
                } else {
                    crate::strings::GIT_GRAPH_EMPTY
                };
                let color = if self.failed {
                    theme.tokens.danger.color()
                } else {
                    theme.muted()
                };
                let shown = crate::common::text(
                    ui,
                    words,
                    theme.font(theme.tokens.font_size_sm, Weight::Regular),
                    color,
                );
                if self.failed {
                    crate::common::access::info_labeled(
                        &shown,
                        egui::accesskit::Role::Alert,
                        true,
                        words,
                    );
                    if self.refreshable {
                        let retry = crate::Button::new(crate::strings::GIT_GRAPH_REFRESH)
                            .size(rusty_theme::Size::Sm);
                        actions.refresh |= ui.add(retry).clicked();
                    }
                }
            });
        true
    }

    fn body(self, ui: &mut Ui, mut actions: ToolbarActions) -> GitGraphResponse {
        let shown_status = self.status(ui, &mut actions);
        let laid = self.laid(ui);
        let list_id = self.id.with("list");
        let builder = UiBuilder::new()
            .id_salt(list_id)
            .accessibility_role(egui::accesskit::Role::List)
            .accessibility_label(self.label.clone());
        let mut opened = None;
        let shown = crate::common::access::scope(ui, builder, |ui| {
            if shown_status && self.failed {
                return;
            }
            egui::ScrollArea::vertical()
                .id_salt(list_id.with("scroll"))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    opened = self.rows(ui, &laid);
                });
        });
        if self.loading {
            crate::common::access::accesskit_node(ui.ctx(), shown.response.id, &mut |node| {
                node.set_busy();
            });
        }
        GitGraphResponse {
            response: shown.response,
            repository_changed: actions.repository,
            branch_changed: actions.branch_changed,
            branch: actions.branch,
            refresh: actions.refresh,
            opened,
        }
    }

    fn rows(&self, ui: &mut Ui, laid: &Laid) -> Option<String> {
        let mut opened = None;
        let mut move_to = None;
        let count = laid.order.len();
        for (place, (&at, row)) in laid.order.iter().zip(&laid.rows).enumerate() {
            let Some(commit) = self.commits.get(at) else {
                continue;
            };
            let row_id = self.id.with(("row", &commit.hash));
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
            let response = ui.interact(rect, row_id, Sense::click());
            let name = row_name(commit);
            crate::common::access::info_labeled(
                &response,
                egui::accesskit::Role::Button,
                true,
                &name,
            );
            if response.clicked() {
                opened = Some(commit.hash.clone());
                response.request_focus();
            }
            if response.has_focus() {
                let keys = crate::common::rove::Group::line(Arrows::Vertical);
                move_to = keys.target(ui, row_id, place, count, |_| true).or(move_to);
            }
            self.paint_row(ui, &response, commit, row);
            HoverCard::new(("git-graph-card", &commit.hash))
                .label(commit.subject.clone())
                .show(&response, |ui| {
                    card::card_ui(ui, commit, (self.now, row.color % self.color_count));
                });
        }
        if let Some(target) = move_to
            && let Some(commit) = laid.order.get(target).and_then(|&at| self.commits.get(at))
        {
            let id = self.id.with(("row", &commit.hash));
            crate::common::reveal::focus_by_key(ui.ctx(), id);
        }
        opened
    }

    fn paint_row(&self, ui: &Ui, response: &Response, commit: &GitCommit, row: &GitGraphRow) {
        let rect = response.rect;
        if !ui.is_rect_visible(rect) {
            return;
        }
        let theme = Theme::of(ui);
        let painter = ui.painter_at(rect);
        if response.is_pointer_button_down_on() {
            painter.rect_filled(rect, 0.0, theme.pressed());
        } else if response.hovered() {
            painter.rect_filled(rect, 0.0, theme.hover());
        }
        if focus_visible(response) {
            paint_focus_inset(&painter, rect, egui::CornerRadius::ZERO, &theme);
        }
        let (merge, head) = (commit.is_merge(), commit.is_head());
        let origin = pos2(rect.min.x + rows::PAD_START, rect.min.y);
        paint_cell(
            &painter,
            origin,
            row,
            (merge, head),
            (&theme, self.color_count),
        );
        let text_start = origin.x + cell_width(row.width) + rows::GAP;
        let refs = commit.ordered_refs();
        let chips = if refs.is_empty() {
            0.0
        } else {
            chips_width(ui, &refs, &theme)
        };
        let end = rect.max.x - rows::PAD_END;
        let chips_start = (end - chips).max(text_start);
        let room = chips_start - text_start - if refs.is_empty() { 0.0 } else { rows::GAP };
        let weight = if head {
            Weight::Medium
        } else {
            Weight::Regular
        };
        let subject_font = theme.font(theme.tokens.font_size, weight);
        let author_font = theme.font(theme.tokens.font_size_sm, Weight::Regular);
        let (subject_width, author_width) = (
            galley(ui, commit.subject.as_str(), subject_font.clone())
                .size()
                .x,
            galley(ui, commit.author.name.as_str(), author_font.clone())
                .size()
                .x,
        );
        let (subject_room, author_room) = share_text(room, subject_width, author_width);
        let middle = rect.center().y;
        let subject = cut_galley(
            ui,
            &commit.subject,
            subject_font,
            theme.text(),
            subject_room,
        );
        painter.galley(
            pos2(text_start, middle - subject.size().y / 2.0),
            subject.clone(),
            theme.text(),
        );
        if author_room > 8.0 {
            let author = cut_galley(
                ui,
                &commit.author.name,
                author_font,
                theme.muted(),
                author_room,
            );
            let x = text_start + subject.size().x + rows::GAP;
            painter.galley(
                pos2(x, middle - author.size().y / 2.0),
                author,
                theme.muted(),
            );
        }
        if !refs.is_empty() {
            let lane = lane_color(&theme, row.color % self.color_count);
            paint_chips(ui, &painter, (chips_start, middle), &refs, lane);
        }
    }
}
