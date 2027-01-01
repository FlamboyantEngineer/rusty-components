//! The settings view: a search box and a tree of sections beside the current section's page
//! (RC-SETTINGS-DIALOG-1, 2, 3, 5).

use std::collections::BTreeSet;

use egui::{
    Align, Id, IdSalt, Label, Rect, Response, ScrollArea, Sense, Stroke, Ui, UiBuilder, accesskit,
    pos2, vec2,
};
use rusty_theme::{Theme, Weight};

use super::dialog::SettingsError;
use super::model::{
    LastSearch, SettingsItem, SettingsSection, branch_ids, first_page_section, group_page_settings,
    section_path,
};
use crate::common::{
    access::{self, accesskit_node, name_node, placed_at},
    setters,
};
use crate::common::{focus_by_key, focus_visible, live_region, paint_focus_halo, row_with_trail};
use crate::heading::Heading;
use crate::text_match::match_job;
use crate::{
    Button, EmptyState, Glyph, SearchField, Size, TextMatchQuery, Tree, TreeNode, TreeState,
    Variant, strings,
};

/// `@container ui-settings-view (width >= 35rem)`: the view shows the tree beside the page.
pub const SETTINGS_WIDE: f32 = 560.0;
/// `grid-template-columns: 15rem minmax(0, 1fr)`: the search box and tree column.
const NAV_WIDTH: f32 = 240.0;
/// The height the view takes in a ui of unbounded height.
const FALLBACK_HEIGHT: f32 = 480.0;

/// Which part a narrow view shows (`data-pane`, RC-SETTINGS-DIALOG-5.1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SettingsPane {
    /// The search box and the tree: until the reader opens a section.
    #[default]
    Nav,
    /// The current section's page, or the search results.
    Page,
}

/// Whether focus a widget is given shows its ring: a press moves it without one (RC-FOCUS-1.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FocusRing {
    Shown,
    Hidden,
}

impl FocusRing {
    /// For focus that moves on this pass's input: hidden after a click.
    fn after_input(ctx: &egui::Context) -> Self {
        if ctx.input(|input| input.pointer.any_click()) {
            Self::Hidden
        } else {
            Self::Shown
        }
    }
}

/// What a settings view keeps between frames: the owner holds it, so it can open a section,
/// set the query or persist the tree's expansion.
#[derive(Clone, Debug, Default)]
pub struct SettingsViewState {
    /// The section whose page shows; the first section with a page when `None`.
    pub current: Option<String>,
    /// The search query.
    pub query: String,
    /// The tree's expansion.
    pub tree: TreeState,
    /// Which part a narrow view shows.
    pub pane: SettingsPane,
    /// The page last drawn and whether a search stood in its place: another one starts at its top.
    shown: Option<(Option<String>, bool)>,
    /// The branches seen so far: each opens once, when it first comes.
    branches: BTreeSet<String>,
    /// The page whose branches were opened last.
    revealed: Option<String>,
    focus_current: bool,
    /// A refused Save, shown on a page (RC-SETTINGS-DIALOG-4.3).
    pub(super) refusal: Option<Refusal>,
    focus_search: bool,
    /// What the query found last.
    searched: LastSearch,
    /// The page's heading takes the focus next, with its ring or without.
    focus_title: Option<FocusRing>,
}

/// A refused Save: what the host said, and the page that shows it.
#[derive(Clone, Debug)]
pub(super) struct Refusal {
    pub(super) error: SettingsError,
    page: Option<String>,
}

impl SettingsViewState {
    /// The section whose page shows: the current one's, or the first with a page.
    fn page<'s>(&self, sections: &'s [SettingsSection]) -> Option<&'s SettingsSection> {
        self.current
            .as_deref()
            .and_then(|current| section_path(sections, current).last().copied())
            .and_then(SettingsSection::page_section)
            .or_else(|| first_page_section(sections))
    }

    /// The view goes with its dialog: its page shows from the top when that opens again.
    pub(super) fn leave(&mut self) {
        self.refusal = None;
        self.shown = None;
    }

    /// Shows a refused Save under the heading of the page its section opens, or of the one that
    /// shows when no section has that id, and gives that heading the focus
    /// (RC-SETTINGS-DIALOG-4.3).
    pub(super) fn refuse(
        &mut self,
        ctx: &egui::Context,
        sections: &[SettingsSection],
        error: SettingsError,
    ) {
        self.open(sections, &error.section);
        self.pane = SettingsPane::Page;
        self.query.clear();
        self.focus_title = Some(FocusRing::after_input(ctx));
        let page = self.page(sections).map(|page| page.id.clone());
        self.refusal = Some(Refusal { error, page });
    }

    /// Opens the page of section `id`, or of its first descendant with a page, expanding the
    /// branches above it; a narrow view shows the page (RC-SETTINGS-DIALOG-1.2).
    pub fn open(&mut self, sections: &[SettingsSection], id: &str) {
        let path = section_path(sections, id);
        let Some(page) = path.last().and_then(|section| section.page_section()) else {
            return;
        };
        self.reveal(sections, &page.id);
        self.current = Some(page.id.clone());
        self.pane = SettingsPane::Page;
    }

    /// Expands the branches above section `id`.
    fn reveal(&mut self, sections: &[SettingsSection], id: &str) {
        let path = section_path(sections, id);
        let above = path.iter().take(path.len().saturating_sub(1));
        self.tree
            .expanded
            .extend(above.map(|branch| branch.id.clone()));
    }

    /// Expands the branches that came since the last pass, and those above `page` when another one
    /// is current, by the reader or the host (RC-SETTINGS-DIALOG-1.2).
    fn expand_new(&mut self, sections: &[SettingsSection], page: Option<&str>) {
        for id in branch_ids(sections) {
            if !self.branches.contains(&id) {
                self.tree.expanded.insert(id.clone());
                self.branches.insert(id);
            }
        }
        if self.revealed.as_deref() != page {
            self.revealed = page.map(str::to_owned);
            if let Some(page) = page {
                self.reveal(sections, page);
            }
        }
    }

    /// Returns a narrow view to the tree and focuses the current section's row.
    pub fn back(&mut self) {
        self.pane = SettingsPane::Nav;
        self.focus_current = true;
    }
}

/// What [`SettingsView::show`] reports.
#[derive(Debug)]
pub struct SettingsViewResponse {
    /// The view's area.
    pub response: Response,
    /// The setting whose control reported a change this frame (RC-SETTINGS-DIALOG-3.1).
    pub changed: Option<String>,
    /// The current section changed this frame.
    pub current_changed: bool,
}

/// Draws a setting's control: the host's callback, given the setting and the values.
type ControlFn<'f, V> = &'f mut dyn FnMut(&mut Ui, &SettingsItem, &mut V) -> Response;

/// What every row needs: the values, the host's control, the query to mark and what changed.
struct Rows<'f, V> {
    values: &'f mut V,
    control: ControlFn<'f, V>,
    query: Option<TextMatchQuery>,
    base: Id,
    changed: Option<String>,
}

impl<V> Rows<'_, V> {
    /// One setting as a label and control row (RC-SETTINGS-DIALOG-1.3).
    fn row(&mut self, ui: &mut Ui, setting: &SettingsItem, last: bool) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let id = self.base.with(&setting.id);
        // `.ui-property-row { padding-block: 12px }`.
        ui.add_space(12.0);
        let query = self.query.clone();
        let query = query.as_ref();
        let label_id = std::cell::Cell::new(None);
        let text = |ui: &mut Ui| {
            ui.spacing_mut().item_spacing.y = 2.0; // `row-gap: 2px`
            let mut job = match_job(
                &theme,
                &setting.label,
                query,
                theme.font(tokens.font_size_md, Weight::Regular),
                theme.text(),
            );
            job.wrap.max_width = ui.available_width();
            label_id.set(Some(ui.add(Label::new(job).wrap()).id));
            if let Some(description) = &setting.description {
                let mut job = match_job(
                    &theme,
                    description,
                    query,
                    theme.font(tokens.font_size_sm, Weight::Regular),
                    theme.muted(),
                );
                job.wrap.max_width = ui.available_width();
                ui.add(Label::new(job).wrap());
            }
        };
        let control = |ui: &mut Ui, rows: &mut Self| {
            let response = (rows.control)(ui, setting, rows.values);
            // A control that names nothing takes its setting's label (RC-SETTINGS-DIALOG-3.1).
            accesskit_node(ui.ctx(), response.id, &mut |node| {
                if node.label().is_none_or(str::is_empty) {
                    node.set_label(setting.label.clone());
                }
            });
            if let Some(label) = label_id.get() {
                accesskit_node(ui.ctx(), response.id, &mut |node| {
                    node.push_labelled_by(label.accesskit_id());
                });
            }
            if response.changed() {
                rows.changed = Some(setting.id.clone());
            }
        };
        // The setting's own scope keeps the unnamed controls of two settings apart.
        let own = UiBuilder::new().scope_id(id.with("control"));
        if setting.wide {
            ui.scope(text);
            // `.ui-property-row[data-wide] .ui-property-row__control { padding-top: 8px }`.
            ui.add_space(8.0);
            ui.scope_builder(own, |ui| control(ui, self));
        } else {
            // `column-gap: 16px`; the control at the end, beside the label and description.
            row_with_trail(ui, id, Align::Center, 0.0, 16.0, text, |ui| {
                ui.scope_builder(own, |ui| control(ui, self));
            });
        }
        ui.add_space(12.0);
        let bottom = ui.cursor().min.y;
        if !last {
            // `border-bottom: 1px solid var(--ref-border)`, none after the last row.
            let rect = ui.max_rect();
            ui.painter().hline(
                rect.x_range(),
                bottom - 0.5,
                Stroke::new(1.0, theme.border()),
            );
        }
    }

    /// Settings under an optional group heading (RC-SETTINGS-DIALOG-1.3, 2.2).
    fn group(&mut self, ui: &mut Ui, heading: Option<&str>, settings: &[&SettingsItem]) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let mut builder = UiBuilder::new();
        if let Some(heading) = heading {
            builder = builder
                .accessibility_role(accesskit::Role::Group)
                .accessibility_label(heading.to_owned());
        }
        access::scope(ui, builder, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if let Some(heading) = heading {
                // `.ui-settings-view .ui-property-group { margin-top: 20px }`, its heading the
                // medium strong text with 4 pixels below.
                ui.add_space(20.0);
                let job = match_job(
                    &theme,
                    heading,
                    self.query.as_ref(),
                    theme.font(tokens.font_size_md, Weight::Strong),
                    theme.text(),
                );
                ui.add(Label::new(job).wrap());
                ui.add_space(4.0);
            }
            for (index, setting) in settings.iter().enumerate() {
                self.row(ui, setting, index + 1 == settings.len());
            }
        });
    }

    /// A page's settings, by group.
    fn page(&mut self, ui: &mut Ui, section: &SettingsSection) {
        for (name, settings) in group_page_settings(&section.settings) {
            self.group(ui, name, &settings);
        }
    }
}

/// A custom page being drawn: the ui below the page header, the section, the values and the
/// section's settings as default rows (RC-SETTINGS-DIALOG-1.4).
pub struct SettingsPage<'p, 'f, V> {
    ui: &'p mut Ui,
    section: &'p SettingsSection,
    rows: &'p mut Rows<'f, V>,
}

impl<V> SettingsPage<'_, '_, V> {
    /// The ui to draw the page in.
    pub fn ui(&mut self) -> &mut Ui {
        self.ui
    }

    /// The section whose page this is.
    pub fn section(&self) -> &SettingsSection {
        self.section
    }

    /// The values the controls edit.
    pub fn values(&mut self) -> &mut V {
        self.rows.values
    }

    /// Draws the section's setting `id` as its default row; `false` when the section has no
    /// such setting.
    pub fn setting(&mut self, id: &str) -> bool {
        let Some(setting) = self
            .section
            .settings
            .iter()
            .find(|setting| setting.id == id)
        else {
            return false;
        };
        self.rows.row(self.ui, setting, false);
        true
    }
}

/// Draws a custom page.
pub(super) type PageFn<'f, V> = &'f mut dyn FnMut(&mut SettingsPage<'_, '_, V>);

/// A search box and a tree of settings sections beside the current section's page; a query
/// lists the matching settings of every page, with their controls, in place of the page
/// (`SettingsView`, RC-SETTINGS-DIALOG).
#[must_use = "show it with `.show(ui, &mut state, &mut values, control)`"]
pub struct SettingsView<'a> {
    id_salt: IdSalt,
    sections: &'a [SettingsSection],
    label: Option<String>,
    empty_text: Option<String>,
    height: Option<f32>,
}

impl<'a> SettingsView<'a> {
    /// A view keyed by `id_salt` of `sections`.
    pub fn new(
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        sections: &'a [SettingsSection],
    ) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            sections,
            label: None,
            empty_text: None,
            height: None,
        }
    }

    setters! {
        /// The view's accessible name; "Settings" by default.
        label(label: impl Into<String>) = Some(label.into());
        /// What a query nothing matches shows, in place of "No settings match …".
        empty_text(text: impl Into<String>) = Some(text.into());
        /// The view's height; the ui's available height by default (480 pixels when unbounded).
        height(height: f32) = Some(height);
    }

    /// Shows the view, `control` drawing each setting's control from `values` and returning
    /// its response; a change it reports is the view's `changed`.
    pub fn show<V>(
        self,
        ui: &mut Ui,
        state: &mut SettingsViewState,
        values: &mut V,
        mut control: impl FnMut(&mut Ui, &SettingsItem, &mut V) -> Response,
    ) -> SettingsViewResponse {
        self.show_dyn(ui, state, values, &mut control, None)
    }

    /// [`SettingsView::show`], with `page` drawing the page of every section marked
    /// [`SettingsSection::custom_page`] below its header.
    pub fn show_with_pages<V>(
        self,
        ui: &mut Ui,
        state: &mut SettingsViewState,
        values: &mut V,
        mut control: impl FnMut(&mut Ui, &SettingsItem, &mut V) -> Response,
        mut page: impl FnMut(&mut SettingsPage<'_, '_, V>),
    ) -> SettingsViewResponse {
        self.show_dyn(ui, state, values, &mut control, Some(&mut page))
    }

    fn show_dyn<V>(
        self,
        ui: &mut Ui,
        state: &mut SettingsViewState,
        values: &mut V,
        control: ControlFn<'_, V>,
        page_fn: Option<PageFn<'_, V>>,
    ) -> SettingsViewResponse {
        crate::common::upright(ui, |ui| {
            self.show_dyn_upright(ui, state, values, control, page_fn)
        })
    }

    /// [`Self::show_dyn`] in a layout that runs down from the top left.
    fn show_dyn_upright<V>(
        self,
        ui: &mut Ui,
        state: &mut SettingsViewState,
        values: &mut V,
        control: ControlFn<'_, V>,
        page_fn: Option<PageFn<'_, V>>,
    ) -> SettingsViewResponse {
        let id = ui.make_persistent_id(self.id_salt);
        let theme = Theme::of(ui);
        let label = self
            .label
            .clone()
            .unwrap_or_else(|| strings::SETTINGS.to_owned());
        let before = state.current.clone();
        let page = state.page(self.sections);
        state.expand_new(self.sections, page.map(|page| page.id.as_str()));
        let searching = !state.query.trim().is_empty();
        let search = state.searched.search(self.sections, &state.query);
        let width = ui.available_width();
        let height = self
            .height
            .unwrap_or_else(|| ui.available_height())
            .min(1.0e6);
        let height = if height >= 1.0e6 {
            FALLBACK_HEIGHT
        } else {
            height
        };
        let wide = width >= SETTINGS_WIDE;
        let rect = Rect::from_min_size(ui.cursor().min, vec2(width, height));
        let shown_pane = if searching {
            SettingsPane::Page
        } else {
            state.pane
        };
        let mut view = ui.new_child(UiBuilder::new().id_salt(id).max_rect(rect));
        name_node(view.ctx(), view.unique_id(), egui::Role::Region, &label);
        placed_at(view.ctx(), view.unique_id(), rect);
        // The search box: `padding: 12px 12px 8px`, the nav column's width when wide.
        let column = if wide { NAV_WIDTH } else { width };
        let search_rect = Rect::from_min_max(
            rect.min + vec2(12.0, 12.0),
            pos2(rect.left() + column - 12.0, rect.bottom()),
        );
        let mut search_ui =
            view.new_child(UiBuilder::new().id_salt("search").max_rect(search_rect));
        let typed = SearchField::new(strings::SEARCH_SETTINGS, &mut state.query)
            .of_view()
            .placeholder(strings::SEARCH)
            .width(search_rect.width())
            .show(&mut search_ui);
        if std::mem::take(&mut state.focus_search) {
            typed.response.request_focus();
        }
        let part_top = search_ui.min_rect().bottom() + 8.0;
        let mut rows = Rows {
            values,
            control,
            query: searching.then(|| TextMatchQuery::new(&state.query)),
            base: id.with("rows"),
            changed: None,
        };
        let mut opened = None;
        // The tree: `padding: 0 8px 12px`, beside the page when wide.
        if wide || shown_pane == SettingsPane::Nav {
            let nav_rect = Rect::from_min_max(
                pos2(rect.left() + 8.0, part_top),
                pos2(rect.left() + column - 8.0, rect.bottom() - 12.0),
            );
            let mut nav_ui = view.new_child(UiBuilder::new().id_salt("nav").max_rect(nav_rect));
            name_node(
                nav_ui.ctx(),
                nav_ui.unique_id(),
                egui::Role::Navigation,
                &label,
            );
            placed_at(nav_ui.ctx(), nav_ui.unique_id(), nav_rect);
            let nodes = tree_nodes(self.sections, searching.then_some(&search.section_ids));
            if !nodes.is_empty() {
                let mut tree_state = if searching {
                    let mut open = TreeState::default();
                    open_ids(&nodes, &mut open.expanded);
                    open
                } else {
                    state.tree.clone()
                };
                let current = if searching {
                    None
                } else {
                    page.map(|page| page.id.as_str())
                };
                let mut tree = Tree::new(id.with("tree"), label)
                    .actions(true)
                    // `.ui-settings-view__tree.ui-tree { font-size: inherit }`.
                    .inherit_size(theme.tokens.font_size_md)
                    .current(current)
                    .max_height(nav_rect.height());
                if state.focus_current {
                    state.focus_current = false;
                    if let Some(current) = current {
                        tree = tree.reveal(current, true);
                    }
                }
                let response = tree.show(&mut nav_ui, &nodes, &mut tree_state, |_, _| {});
                if !searching {
                    state.tree = tree_state;
                }
                opened = response.action;
            }
        }
        // The page: `padding: 4px 20px 20px`, after a 1 pixel rule when wide.
        if wide || shown_pane == SettingsPane::Page {
            let left = if wide {
                rect.left() + column
            } else {
                rect.left()
            };
            if wide {
                view.painter()
                    .vline(left + 0.5, rect.y_range(), Stroke::new(1.0, theme.border()));
            }
            let top = if wide { rect.top() } else { part_top };
            let page_rect = Rect::from_min_max(pos2(left + 1.0, top), rect.max);
            let mut page_ui = view.new_child(UiBuilder::new().id_salt("page").max_rect(page_rect));
            let mut scroll = ScrollArea::vertical()
                .id_salt(
                    id.with("page-scroll")
                        .with(page.map(|page| page.id.as_str())),
                )
                .auto_shrink([false, false]);
            // Another page, or a search that starts or ends, shows from its top
            // (RC-SETTINGS-DIALOG-1.2).
            let shown = (page.map(|page| page.id.clone()), searching);
            let focus_title = std::mem::take(&mut state.focus_title);
            if focus_title.is_some() || state.shown.as_ref() != Some(&shown) {
                scroll = scroll.vertical_scroll_offset(0.0);
                state.shown = Some(shown);
            }
            scroll.show(&mut page_ui, |ui| {
                egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: 20,
                        right: 20,
                        top: 4,
                        bottom: 20,
                    })
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 0.0;
                        if searching {
                            results(ui, &search, &mut rows, self.empty_text.as_deref(), state);
                        } else if let Some(page) = page {
                            if page_header(ui, page, !wide, focus_title) {
                                state.back();
                            }
                            if let Some(refusal) = state
                                .refusal
                                .as_ref()
                                .filter(|refusal| refusal.page.as_ref() == Some(&page.id))
                            {
                                let _ = crate::InlineError::new(&refusal.error.message).show(ui);
                                ui.add_space(8.0);
                            }
                            match page_fn.filter(|_| page.custom_page) {
                                Some(draw) => draw(&mut SettingsPage {
                                    ui,
                                    section: page,
                                    rows: &mut rows,
                                }),
                                None => rows.page(ui, page),
                            }
                        }
                    });
            });
        }
        let changed = rows.changed.take();
        if let Some(key) = opened {
            if searching {
                state.query.clear();
            }
            state.open(self.sections, &key);
            // The page takes the place of the tree and of its focused row (RC-SETTINGS-DIALOG-5.1).
            state.focus_title = (!wide && state.pane == SettingsPane::Page)
                .then(|| FocusRing::after_input(ui.ctx()));
        }
        let response = ui.allocate_rect(rect, Sense::hover());
        SettingsViewResponse {
            response,
            changed,
            current_changed: state.current != before && state.current.is_some(),
        }
    }
}

/// The tree's nodes of `sections`, a top-level section's category as its tree section. With
/// `keep`, only the sections in it and the branches above them (RC-SETTINGS-DIALOG-2.2).
fn tree_nodes(sections: &[SettingsSection], keep: Option<&BTreeSet<String>>) -> Vec<TreeNode> {
    let nodes = sections.iter().filter_map(|section| {
        let children = tree_nodes(&section.children, keep);
        if children.is_empty() && keep.is_some_and(|keep| !keep.contains(&section.id)) {
            return None;
        }
        let mut node = TreeNode::new(&section.id, &section.label).children(children);
        if let Some(icon) = section.icon {
            node = node.icon(icon);
        }
        if let Some(category) = &section.category {
            node = node.section(format!("category:{category}"), category);
        }
        Some(node)
    });
    nodes.collect()
}

/// Adds the ids of every node that has children.
fn open_ids(nodes: &[TreeNode], ids: &mut BTreeSet<String>) {
    for node in nodes.iter().filter(|node| !node.children.is_empty()) {
        ids.insert(node.id.clone());
        open_ids(&node.children, ids);
    }
}

/// The page header: Back in a narrow view, the title and the description
/// (`.ui-settings-view__page-header`, RC-SETTINGS-DIALOG-1.3, 5.1). `focus` gives the title the
/// keyboard. Reports a press of Back.
fn page_header(
    ui: &mut Ui,
    section: &SettingsSection,
    narrow: bool,
    focus: Option<FocusRing>,
) -> bool {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let mut back = false;
    // `padding: 12px 0 8px; gap: 2px`.
    ui.add_space(12.0);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        if narrow {
            back = ui
                .add(
                    Button::new(strings::BACK)
                        .variant(Variant::Ghost)
                        .start_glyph(Glyph::ChevronLeft),
                )
                .clicked();
        }
        let title = ui.add(Heading::new(&section.label, 2).keeps_focus());
        // `tabindex={-1}`: a focus stop only while it has the focus it was given.
        match focus {
            Some(FocusRing::Shown) => focus_by_key(ui.ctx(), title.id),
            Some(FocusRing::Hidden) => title.request_focus(),
            None => {}
        }
        if focus.is_some() || title.has_focus() {
            let title = title.interact(Sense::FOCUSABLE);
            if focus_visible(&title) {
                let corner = rusty_theme::radius(tokens.radius_sm);
                paint_focus_halo(ui.painter(), title.rect, corner, &theme);
            }
        }
        if let Some(description) = &section.description {
            crate::common::muted_text(ui, description, tokens.font_size_sm);
        }
    });
    ui.add_space(8.0);
    back
}

/// The matching rows of every page under their section paths, or the empty notice
/// (`.ui-settings-view__results`, RC-SETTINGS-DIALOG-2.2).
fn results<V>(
    ui: &mut Ui,
    search: &super::model::SettingsSearch<'_>,
    rows: &mut Rows<'_, V>,
    empty_text: Option<&str>,
    state: &mut SettingsViewState,
) {
    if search.groups.is_empty() {
        // `.ui-settings-view__empty { padding-top: 24px }`: a status with Clear search.
        ui.add_space(24.0);
        let text =
            empty_text.map_or_else(|| strings::no_settings_match(&state.query), str::to_owned);
        ui.scope(|ui| {
            live_region(
                ui,
                ui.unique_id(),
                accesskit::Role::Status,
                accesskit::Live::Polite,
            );
            let _ = EmptyState::new("")
                .description(text)
                .size(Size::Sm)
                .show(ui, |ui| {
                    if ui
                        .add(
                            Button::new(strings::CLEAR_SEARCH)
                                .variant(Variant::Ghost)
                                .size(Size::Xs),
                        )
                        .clicked()
                    {
                        state.query.clear();
                        state.focus_search = true;
                    }
                });
        });
        return;
    }
    let results = UiBuilder::new()
        .accessibility_role(accesskit::Role::Group)
        .accessibility_label(strings::SEARCH_RESULTS);
    access::scope(ui, results, |ui| {
        let separator = format!(" {} ", strings::SETTINGS_PATH_SEPARATOR);
        for group in &search.groups {
            rows.group(ui, Some(&group.heading.join(&separator)), &group.settings);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-SETTINGS-DIALOG-2.2: pruning keeps the branches above the matches, which show open.
    #[test]
    fn a_query_keeps_the_branches_above_its_matches() {
        let sections = [
            SettingsSection::new("network", "Network"),
            SettingsSection::new("device", "Device")
                .children(vec![SettingsSection::new("display", "Display")]),
        ];
        let keep = BTreeSet::from(["display".to_owned()]);
        let pruned = tree_nodes(&sections, Some(&keep));
        assert_eq!(pruned.len(), 1);
        assert_eq!(pruned[0].children[0].id, "display");
        let mut open = BTreeSet::new();
        open_ids(&pruned, &mut open);
        assert_eq!(open, BTreeSet::from(["device".to_owned()]));
        assert_eq!(tree_nodes(&sections, None).len(), 2);
    }
}
