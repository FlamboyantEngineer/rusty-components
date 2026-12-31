//! The graph's toolbar: the repository and branch menus, the spinner and the refresh button
//! (RC-GIT-GRAPH-1.4).

use egui::{Ui, vec2};
use rusty_theme::Size;

use super::log::{GitBranch, GitBranchKind};
use crate::{Button, DropdownMenu, Glyph, Spinner, Variant};

/// One of the repositories a graph may show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitRepository {
    /// What names it to its source: a directory, a key.
    pub key: String,
    /// What the menu shows.
    pub label: String,
}

impl GitRepository {
    /// The repository `key`, shown as `label`.
    pub fn new(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
        }
    }
}

/// What the toolbar shows.
pub(crate) struct Toolbar<'a> {
    pub(crate) repositories: &'a [GitRepository],
    pub(crate) repository: Option<&'a str>,
    pub(crate) branches: Option<&'a [GitBranch]>,
    pub(crate) branch: Option<&'a str>,
    pub(crate) refreshable: bool,
    pub(crate) loading: bool,
}

/// What the reader did in the toolbar.
#[derive(Default)]
pub(crate) struct ToolbarActions {
    pub(crate) repository: Option<String>,
    pub(crate) branch_changed: bool,
    pub(crate) branch: Option<String>,
    pub(crate) refresh: bool,
}

/// A branch picked in the menu, `None` for every branch.
struct Picked(Option<String>);

fn ghost(label: impl Into<egui::WidgetText>) -> Button {
    Button::new(label).variant(Variant::Ghost).size(Size::Sm)
}

impl Toolbar<'_> {
    fn repository_menu(&self, ui: &mut Ui, actions: &mut ToolbarActions) {
        if self.repositories.len() < 2 {
            return;
        }
        let shown = self
            .repositories
            .iter()
            .find(|repository| Some(repository.key.as_str()) == self.repository);
        let label = shown.map_or(crate::strings::GIT_GRAPH_REPOSITORY, |shown| {
            shown.label.as_str()
        });
        let trigger = ghost(label).tooltip(crate::strings::GIT_GRAPH_REPOSITORY);
        let mut current = self.repository.map(str::to_owned);
        let (_, picked) = DropdownMenu::from_button(trigger)
            .size(Size::Sm)
            .show(ui, |menu| {
                let mut picked = None;
                for repository in self.repositories {
                    let value = Some(repository.key.clone());
                    if menu
                        .radio(&mut current, value, repository.label.as_str())
                        .changed()
                    {
                        picked = Some(repository.key.clone());
                    }
                }
                picked
            });
        actions.repository = picked.flatten();
    }

    fn branch_menu(&self, ui: &mut Ui, actions: &mut ToolbarActions) {
        let Some(branches) = self.branches else {
            return;
        };
        let label = self
            .branch
            .unwrap_or(crate::strings::GIT_GRAPH_ALL_BRANCHES);
        let trigger = ghost(label)
            .start_glyph(Glyph::GitBranch)
            .tooltip(crate::strings::GIT_GRAPH_BRANCH);
        let mut current = self.branch.map(str::to_owned);
        let (_, picked) = DropdownMenu::from_button(trigger)
            .size(Size::Sm)
            .show(ui, |menu| {
                let mut picked = None;
                if menu
                    .radio(&mut current, None, crate::strings::GIT_GRAPH_ALL_BRANCHES)
                    .changed()
                {
                    picked = Some(Picked(None));
                }
                let sections = [
                    (
                        GitBranchKind::Local,
                        crate::strings::GIT_GRAPH_LOCAL_BRANCHES,
                    ),
                    (
                        GitBranchKind::Remote,
                        crate::strings::GIT_GRAPH_REMOTE_BRANCHES,
                    ),
                ];
                for (kind, title) in sections {
                    let mut listed = branches
                        .iter()
                        .filter(|branch| branch.kind == kind)
                        .peekable();
                    if listed.peek().is_some() {
                        menu.separator();
                        menu.section(title);
                    }
                    for branch in listed {
                        let value = Some(branch.name.clone());
                        if menu
                            .radio(&mut current, value, branch.name.as_str())
                            .changed()
                        {
                            picked = Some(Picked(Some(branch.name.clone())));
                        }
                    }
                }
                picked
            });
        if let Some(Picked(branch)) = picked.flatten() {
            actions.branch_changed = true;
            actions.branch = branch;
        }
    }

    /// Draws the toolbar's controls in `ui`, a row: the menus at the start, the spinner and the
    /// refresh button at the end.
    pub(crate) fn show(&self, ui: &mut Ui) -> ToolbarActions {
        let mut actions = ToolbarActions::default();
        ui.spacing_mut().item_spacing.x = 4.0;
        self.repository_menu(ui, &mut actions);
        self.branch_menu(ui, &mut actions);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if self.refreshable {
                let refresh = Button::icon(Glyph::ArrowPath, crate::strings::GIT_GRAPH_REFRESH)
                    .variant(Variant::Ghost)
                    .size(Size::Sm)
                    .enabled(!self.loading)
                    .focusable_when_disabled(true);
                actions.refresh = ui.add(refresh).clicked();
            }
            if self.loading {
                let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), egui::Sense::hover());
                Spinner::new().size(14.0).paint(ui, rect);
            }
        });
        actions
    }
}
