//! Property panel: the labelled settings of one subject in collapsible sections, groups, cards,
//! rows, strips and icon groups, filtered by a query (`specs/PROPERTY-PANEL.md`, after
//! ui-components' `PropertyPanel` family).
//!
//! The parts find each other through the ui stack. A scope (the panel's, or a
//! [`PropertyScope`]) publishes the query; each section, group and card publishes the texts its
//! rows match against, the counter its parts report to and the label column its rows share. A
//! part decides whether it hides from what the parts inside it reported the frame before; until
//! they have reported it stays visible, and a change asks for another pass.

mod disclosure;
mod row;

use std::fmt;
use std::sync::Arc;

use egui::{
    Align, Id, IdSalt, Layout, Response, Stroke, Ui, UiBuilder, UiStackInfo, WidgetInfo, accesskit,
    vec2,
};
use rusty_theme::{Size, Theme, Weight};

pub use disclosure::{PropertyCard, PropertyDisclosureResponse, PropertySection};
pub use row::{
    PropertyDetails, PropertyInheritance, PropertyRow, PropertyRowResponse, PropertyStrip,
    PropertyStripCell,
};
pub(crate) use row::{letter_size, paint_letter_at};

use crate::common::{
    access::{name_node, widget_info},
    setters,
};
use crate::common::{memory, reveal::RevealingScroll as _};
use crate::{
    Button, EmptyState, Label, SearchField, TextMatch, TextMatchQuery, Variant,
    common::live_region, strings, with_text_match,
};

/// Content or buttons drawn into a part.
pub(crate) type Actions<'a> = Box<dyn FnOnce(&mut Ui) + 'a>;

/// A caller's `FnOnce` content run through `&mut dyn FnMut(&mut Ui)`, so the body that draws
/// around it is compiled once instead of once per call site: the generic `show` builds one, hands
/// [`Self::call`] to the body and takes the result back with [`Self::into_inner`].
pub(crate) struct DynOnce<F, R> {
    content: Option<F>,
    result: Option<R>,
}

impl<F: FnOnce(&mut Ui) -> R, R> DynOnce<F, R> {
    pub(crate) fn new(content: F) -> Self {
        Self {
            content: Some(content),
            result: None,
        }
    }

    /// Runs the content the first time; later calls do nothing.
    pub(crate) fn call(&mut self, ui: &mut Ui) {
        if let Some(content) = self.content.take() {
            self.result = Some(content(ui));
        }
    }

    /// What the content returned.
    pub(crate) fn into_inner(self) -> R {
        self.result
            .unwrap_or_else(|| unreachable!("the body always draws its content once"))
    }
}

const SCOPE_TAG: &str = "rusty-components/property-scope";
const PANEL_TAG: &str = "rusty-components/property-panel";

/// `@container ui-property-panel (width < 22.5rem)`: a responsive panel stacks its labels.
const STACKED_BELOW: f32 = 360.0;
/// `@container ui-property-panel (width >= 32.5rem)`: a lone row's label column widens.
const WIDE_FROM: f32 = 520.0;

/// Decides whether a row matches, in place of the query's terms: called with the texts of its
/// section, group and card, its label and its keywords joined by spaces, and the query as typed.
pub type PropertyFilter = Arc<dyn Fn(&str, &str) -> bool + Send + Sync>;

/// Where row labels sit (`labelLayout`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PropertyLabelLayout {
    /// Beside the control, stacked over it in a panel narrower than 360 pixels.
    #[default]
    Responsive,
    /// Beside the control at every width.
    Inline,
}

/// What a part reports to the level that holds it (`PropertyTally`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Tally {
    /// Properties inside.
    pub count: usize,
    /// Properties that match the active query; all of them while none is active.
    pub matches: usize,
    /// A property inside overrides an inherited value.
    pub overridden: bool,
}

impl Tally {
    fn add(&mut self, other: Self) {
        self.count += other.count;
        self.matches += other.matches;
        self.overridden |= other.overridden;
    }
}

/// The label and actions columns the rows of a container share (a subgrid).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Grid {
    /// The memory the rows raise their widths in.
    pub id: Id,
    /// The label column: as wide as last frame's longest label, up to 40% of the width
    /// (`fit-content(40%)`); zero before any row reported.
    pub label: f32,
    /// The actions column: as wide as last frame's widest actions.
    pub actions: f32,
    /// The container's width.
    pub width: f32,
}

/// The parts a level holds, for the spacing between siblings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Row,
    Group,
    Card,
    Section,
}

/// What one level hands to the parts inside it (`PropertyScopeValue`).
#[derive(Clone)]
pub(crate) struct Scope {
    /// A query is active.
    pub filtering: bool,
    /// The query's terms, which the default matching needs every one of.
    pub query: TextMatchQuery,
    /// The query as typed, for the caller's filter.
    pub typed: String,
    pub filter: Option<PropertyFilter>,
    /// The texts of the enclosing section, group and card, joined by spaces.
    pub path: String,
    /// The counter the parts report to.
    pub tally: Id,
    /// The columns the rows share; `None` outside any container.
    pub grid: Option<Grid>,
    /// The memory of the last visible part drawn at this level.
    pub siblings: Id,
}

impl Scope {
    /// Whether the path followed by `texts` matches: holds every term, or passes the caller's
    /// filter. True without a query (`matchesPropertyScope`).
    pub fn matches(&self, texts: &[&str]) -> bool {
        if !self.filtering {
            return true;
        }
        let text = join_texts(std::iter::once(self.path.as_str()).chain(texts.iter().copied()));
        match &self.filter {
            Some(filter) => filter(&text, &self.typed),
            None => self.query.matches(&text),
        }
    }
}

/// What a panel tells the parts inside it.
#[derive(Clone)]
pub(crate) struct PanelInfo {
    /// Labels stack over their controls.
    pub stacked: bool,
    /// The panel is at least 520 pixels wide.
    pub wide: bool,
    /// Every row's controls are disabled.
    pub disabled: bool,
    /// The panel opens and closes its sections.
    pub sections: Option<Sections>,
}

/// The open sections of a panel that manages them.
#[derive(Clone, Copy)]
pub(crate) struct Sections {
    /// The memory of the open keys (`Vec<String>`).
    pub keys: Id,
    /// The memory of the keys whose starting state was read (`Vec<String>`), while the panel
    /// derives its start from the sections; `None` while the caller holds the keys.
    pub seen: Option<Id>,
    /// One section open at a time.
    pub accordion: bool,
}

fn join_texts<'t>(texts: impl Iterator<Item = &'t str>) -> String {
    texts
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The nearest scope around `ui`.
pub(crate) fn scope(ui: &Ui) -> Option<Scope> {
    ui.stack()
        .iter()
        .find_map(|frame| frame.tags().get_downcast::<Scope>(SCOPE_TAG).cloned())
}

/// The panel around `ui`.
pub(crate) fn panel_info(ui: &Ui) -> Option<PanelInfo> {
    ui.stack()
        .iter()
        .find_map(|frame| frame.tags().get_downcast::<PanelInfo>(PANEL_TAG).cloned())
}

/// Adds `tally` to the counter at `id` for this frame.
pub(crate) fn report(ui: &Ui, id: Id, tally: Tally) {
    ui.data_mut(|data| {
        data.get_temp_mut_or_default::<Tally>(id.with("now"))
            .add(tally);
    });
}

/// The space before a part of `kind` at `scope`'s level: `.ui-property-group + .ui-property-group`
/// and the like. Records the part as the last one drawn there.
pub(crate) fn space_before(ui: &Ui, scope: Option<&Scope>, kind: Part) -> f32 {
    let Some(scope) = scope else { return 0.0 };
    let before = ui.data_mut(|data| {
        let last = data.get_temp::<Part>(scope.siblings);
        data.insert_temp(scope.siblings, kind);
        last
    });
    match (before, kind) {
        (Some(Part::Group), Part::Group | Part::Card) | (Some(Part::Card), Part::Group) => 10.0,
        (Some(Part::Card), Part::Card) => 6.0,
        _ => 0.0,
    }
}

/// Whether the last part drawn at `scope`'s level was a section (for the hairline between).
pub(crate) fn after_section(ui: &Ui, scope: Option<&Scope>) -> bool {
    scope.is_some_and(|scope| memory::load::<Part>(ui.ctx(), scope.siblings) == Some(Part::Section))
}

/// Raises the column widths of `grid` for this frame.
pub(crate) fn raise_grid(ui: &Ui, grid: &Grid, label: f32, actions: f32) {
    ui.data_mut(|data| {
        let now = data.get_temp_mut_or_default::<(f32, f32)>(grid.id.with("now"));
        now.0 = now.0.max(label);
        now.1 = now.1.max(actions);
    });
}

/// How a level's rows find their columns.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Columns {
    /// Its own, fitted to its rows within `width`: a panel body, a section or a card.
    Own(f32),
    /// Its parent's: a group or a scope.
    Shared,
}

/// One level of the scope: a section, group, card or scope that adds its title to the path and
/// sums what the parts inside report (`usePropertyScopeLevel`).
pub(crate) struct Level {
    /// The enclosing level.
    pub parent: Option<Scope>,
    /// What the parts inside receive.
    pub inner: Scope,
    /// What the parts inside reported last frame; `None` until they have.
    pub last: Option<Tally>,
    own_grid: bool,
}

impl Level {
    /// Starts the level at `id`, publishing `title` to the parts inside.
    pub fn begin(ui: &Ui, id: Id, title: Option<&str>, columns: Columns) -> Self {
        let parent = scope(ui);
        let last = ui.data_mut(|data| {
            data.insert_temp(id.with("tally").with("now"), Tally::default());
            data.remove::<Part>(id.with("siblings"));
            data.get_temp::<Tally>(id.with("tally").with("last"))
        });
        let (grid, own_grid) = match columns {
            Columns::Own(width) => {
                let grid_id = id.with("grid");
                let (label, actions) = ui.data_mut(|data| {
                    data.insert_temp(grid_id.with("now"), (0.0f32, 0.0f32));
                    data.get_temp::<(f32, f32)>(grid_id.with("last"))
                        .unwrap_or_default()
                });
                let grid = Grid {
                    id: grid_id,
                    label: label.min(width * 0.4),
                    actions,
                    width,
                };
                (Some(grid), true)
            }
            Columns::Shared => (parent.as_ref().and_then(|parent| parent.grid), false),
        };
        let path = join_texts(
            parent
                .as_ref()
                .map(|parent| parent.path.as_str())
                .into_iter()
                .chain(title),
        );
        let inner = match &parent {
            Some(parent) => Scope {
                path,
                tally: id.with("tally"),
                grid,
                siblings: id.with("siblings"),
                ..parent.clone()
            },
            None => Scope {
                filtering: false,
                query: TextMatchQuery::new(""),
                typed: String::new(),
                filter: None,
                path,
                tally: id.with("tally"),
                grid,
                siblings: id.with("siblings"),
            },
        };
        Self {
            parent,
            inner,
            last,
            own_grid,
        }
    }

    /// Whether the enclosing scope filters.
    pub fn filtering(&self) -> bool {
        self.inner.filtering
    }

    /// Whether a query is active and every part inside reported last frame that none matches
    /// (`hasNoPropertyMatch`).
    pub fn no_match(&self) -> bool {
        self.filtering() && self.last.is_some_and(|last| last.matches == 0)
    }

    /// Draws `content` with the level published: in the flow while `visible`, otherwise
    /// invisibly, taking no room, so its parts still report.
    pub fn draw(&self, ui: &mut Ui, salt: Id, visible: bool, content: &mut dyn FnMut(&mut Ui)) {
        let builder = UiBuilder::new()
            .id_salt(salt)
            .layout(Layout::top_down(Align::Min))
            .ui_stack_info(UiStackInfo::default().with_tag_value(SCOPE_TAG, self.inner.clone()));
        if visible {
            ui.scope_builder(builder, |ui| {
                ui.set_width(ui.available_width());
                content(ui);
            });
        } else {
            let mut child = ui.new_child(builder.invisible());
            content(&mut child);
        }
    }

    /// Draws the content of a collapsed part, `body` being what it draws while open. Usually
    /// `content` alone reports, invisibly; while a form checks its fields, `body` draws unseen
    /// and the part opens when this returns true (RC-FORM-1.12).
    pub fn draw_collapsed(
        &self,
        ui: &mut Ui,
        salt: Id,
        body: &mut dyn FnMut(&mut Ui, bool),
    ) -> bool {
        if !crate::form::collapsed(ui) {
            self.draw(ui, salt, false, &mut |ui| body(ui, false));
            return false;
        }
        let builder = UiBuilder::new()
            .id_salt(salt)
            .layout(Layout::top_down(Align::Min))
            .ui_stack_info(UiStackInfo::default().with_tag_value(SCOPE_TAG, self.inner.clone()));
        crate::form::unseen(ui, builder, &mut |ui| body(ui, true))
    }

    /// Draws a disclosure's body within `margin` while `shown`; collapsed, as
    /// [`Self::draw_collapsed`], whose answer it gives.
    pub fn draw_body(
        &self,
        ui: &mut Ui,
        salt: Id,
        shown: bool,
        margin: egui::Margin,
        content: &mut dyn FnMut(&mut Ui),
    ) -> bool {
        let mut draw = |ui: &mut Ui, framed: bool| {
            if framed {
                egui::Frame::new().inner_margin(margin).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    content(ui);
                });
            } else {
                content(ui);
            }
        };
        if shown {
            self.draw(ui, salt, true, &mut |ui| draw(ui, true));
            return false;
        }
        self.draw_collapsed(ui, salt, &mut draw)
    }

    /// Ends the level as [`Self::finish`] and reports what its parts did to the enclosing level,
    /// as `told` puts it.
    pub fn finish_into_parent(self, ui: &Ui, told: impl FnOnce(Tally) -> Tally) -> Tally {
        let parent = self.parent.as_ref().map(|parent| parent.tally);
        let tally = self.finish(ui);
        if let Some(parent) = parent {
            report(ui, parent, told(tally));
        }
        tally
    }

    /// Ends the level: keeps what its parts reported for the next frame, asking for another pass
    /// when it changed, and returns it.
    pub fn finish(self, ui: &Ui) -> Tally {
        let id = self.inner.tally;
        let now = memory::load::<Tally>(ui.ctx(), id.with("now")).unwrap_or_default();
        memory::store(ui.ctx(), id.with("last"), now);
        let mut changed = self.last != Some(now);
        let mut first = self.last.is_none();
        if let (true, Some(grid)) = (self.own_grid, self.inner.grid) {
            let (now, last): ((f32, f32), Option<(f32, f32)>) = ui.data(|data| {
                (
                    data.get_temp(grid.id.with("now")).unwrap_or_default(),
                    data.get_temp(grid.id.with("last")),
                )
            });
            memory::store(ui.ctx(), grid.id.with("last"), now);
            first |= last.is_none();
            changed |= last
                .is_none_or(|last| (last.0 - now.0).abs() > 0.5 || (last.1 - now.1).abs() > 0.5);
        }
        if changed {
            crate::common::lay_out_again(ui.ctx(), first, "a property level measured");
        }
        now
    }
}

/// What [`PropertyScope::show`] and [`PropertyPanel::show`] report.
#[derive(Debug)]
pub struct PropertyScopeResponse<R> {
    /// What the content returned.
    pub inner: R,
    /// The reader pressed "Clear filter" this frame (`onClear`).
    pub cleared: bool,
}

/// The scope's own level: the query, the parts and the status under them (`ScopeLevel`).
/// Returns whether the reader pressed "Clear filter".
fn scope_level(
    ui: &mut Ui,
    id: Id,
    typed: &str,
    filter: Option<PropertyFilter>,
    clearable: bool,
    content: &mut dyn FnMut(&mut Ui),
) -> bool {
    let query = TextMatchQuery::new(typed);
    let filtering = if filter.is_some() {
        !typed.trim().is_empty()
    } else {
        !query.terms().is_empty()
    };
    let mut level = Level::begin(ui, id, None, Columns::Shared);
    level.inner.filtering = filtering;
    level.inner.query = query.clone();
    typed.clone_into(&mut level.inner.typed);
    level.inner.filter = filter;
    let no_match = level.no_match();
    let shown = if filtering {
        query
    } else {
        TextMatchQuery::new("")
    };
    with_text_match(ui, &shown, |ui| {
        level.draw(ui, id.with("parts"), true, content);
    });
    let tally = level.finish_into_parent(ui, |tally| tally);
    let mut cleared = false;
    // RC-PROPERTY-PANEL-5.3: the status region says when nothing matches.
    ui.scope_builder(UiBuilder::new().id_salt(id.with("status")), |ui| {
        live_region(
            ui,
            ui.unique_id(),
            accesskit::Role::Status,
            accesskit::Live::Polite,
        );
        if no_match && tally.matches == 0 {
            // `.ui-property-scope__status { padding: 4px 10px }`.
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(10, 4))
                .show(ui, |ui| {
                    let _ = EmptyState::new("")
                        .description(strings::no_property_matches(typed.trim()))
                        .size(Size::Sm)
                        .show(ui, |ui| {
                            if clearable
                                && ui
                                    .add(
                                        Button::new(strings::CLEAR_FILTER)
                                            .variant(Variant::Ghost)
                                            .size(Size::Xs),
                                    )
                                    .clicked()
                            {
                                cleared = true;
                            }
                        });
                });
        }
    });
    cleared
}

/// Filters the property sections, groups, cards and rows inside it by a query the caller holds,
/// as ui-components' `PropertyScope` (RC-PROPERTY-PANEL-5).
#[must_use = "show it with `.show(ui, |ui| …)`"]
pub struct PropertyScope<'q> {
    id_salt: IdSalt,
    query: &'q str,
    filter: Option<PropertyFilter>,
    clearable: bool,
}

impl fmt::Debug for PropertyScope<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PropertyScope")
            .field("query", &self.query)
            .field("clearable", &self.clearable)
            .finish_non_exhaustive()
    }
}

impl<'q> PropertyScope<'q> {
    /// A scope filtering by `query`, its counters named by `id_salt`.
    pub fn new(id_salt: impl std::hash::Hash + fmt::Debug, query: &'q str) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            query,
            filter: None,
            clearable: false,
        }
    }

    setters! {
        /// Replaces the term matching (RC-PROPERTY-PANEL-5.2).
        filter(filter: impl Fn(&str, &str) -> bool + Send + Sync + 'static)
            = Some(Arc::new(filter));
        /// Offers "Clear filter" in the no-match message; [`PropertyScopeResponse::cleared`] reports
        /// a press (`onClear`).
        clearable(clearable: bool) = clearable;
    }

    /// Draws the scope.
    pub fn show<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> PropertyScopeResponse<R> {
        let id = ui.make_persistent_id(self.id_salt);
        let mut content = DynOnce::new(content);
        let cleared = scope_level(ui, id, self.query, self.filter, self.clearable, &mut |ui| {
            content.call(ui);
        });
        PropertyScopeResponse {
            inner: content.into_inner(),
            cleared,
        }
    }
}

/// The labelled settings of one subject, as ui-components' `PropertyPanel` (RC-PROPERTY-PANEL-1).
#[must_use = "show it with `.show(ui, |ui| …)`"]
pub struct PropertyPanel<'a> {
    id_salt: IdSalt,
    label: Option<String>,
    layout: PropertyLabelLayout,
    searchable: bool,
    query: Option<&'a mut String>,
    filter: Option<PropertyFilter>,
    placeholder: Option<String>,
    disabled: bool,
    accordion: bool,
    expanded_keys: Option<&'a mut Vec<String>>,
    header: Option<Actions<'a>>,
    title: Option<String>,
    fill: bool,
    to_top: bool,
}

impl fmt::Debug for PropertyPanel<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PropertyPanel")
            .field("label", &self.label)
            .field("layout", &self.layout)
            .field("searchable", &self.searchable)
            .finish_non_exhaustive()
    }
}

/// What [`PropertyPanel::show`] reports.
#[derive(Debug)]
pub struct PropertyPanelResponse<R> {
    /// What the content returned.
    pub inner: R,
    /// The whole panel.
    pub response: Response,
    /// The query changed this frame (`onQueryChange`).
    pub query_changed: bool,
    /// The panel's sections opened or closed this frame (`onExpandedChange`).
    pub expanded_changed: bool,
}

impl<'a> PropertyPanel<'a> {
    /// A panel whose kept state is named by `id_salt`.
    pub fn new(id_salt: impl std::hash::Hash + fmt::Debug) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            label: None,
            layout: PropertyLabelLayout::Responsive,
            searchable: false,
            query: None,
            filter: None,
            placeholder: None,
            disabled: false,
            accordion: false,
            expanded_keys: None,
            header: None,
            title: None,
            fill: false,
            to_top: false,
        }
    }

    setters! {
        /// Names the panel (`aria-label`), and its search box (`Filter <label>`).
        label(label: impl Into<String>) = Some(label.into());
        /// Where row labels sit (RC-PROPERTY-PANEL-4.4).
        label_layout(layout: PropertyLabelLayout) => layout = layout;
        /// Adds a search box that filters the panel (RC-PROPERTY-PANEL-5.1).
        searchable(searchable: bool) = searchable;
        /// The query, held by the caller; it filters also without a search box.
        query(query: &'a mut String) = Some(query);
        /// Replaces the term matching (RC-PROPERTY-PANEL-5.2).
        filter(filter: impl Fn(&str, &str) -> bool + Send + Sync + 'static)
            = Some(Arc::new(filter));
        /// The search box's placeholder.
        placeholder(placeholder: impl Into<String>) = Some(placeholder.into());
        /// Disables every row's controls; section and card triggers stay usable
        /// (RC-PROPERTY-PANEL-1.3).
        enabled(enabled: bool) => disabled = !enabled;
        /// Opens one section at a time: opening one closes the one open before
        /// (`allowsMultipleExpanded={false}`, RC-PROPERTY-PANEL-2.4).
        accordion(accordion: bool) = accordion;
        /// The keys of the open sections, held by the caller: the panel opens and closes its
        /// sections (RC-PROPERTY-PANEL-2.4).
        expanded_keys(keys: &'a mut Vec<String>) = Some(keys);
        /// The name of what the panel describes: a large heading on a line of its own at the top of
        /// the header, cut with an ellipsis where it is too long (RC-PROPERTY-PANEL-1.4).
        title(title: impl Into<String>) = Some(title.into());
        /// Fills the height it is given: the header stays in place and the parts under it scroll
        /// (RC-PROPERTY-PANEL-1.5). How far they are scrolled is kept under the panel's id.
        fill(fill: bool) = fill;
        /// Scrolls a [`PropertyPanel::fill`] panel to its first part in this pass: set it in the
        /// pass the panel shows another subject (RC-PROPERTY-PANEL-1.6).
        scroll_to_top(to_top: bool) => to_top = to_top;
        /// Content drawn in the header, under the title and before the search box.
        header(header: impl FnOnce(&mut Ui) + 'a) = Some(Box::new(header));
    }

    /// Draws the panel; `content` draws its sections, groups, cards and rows.
    pub fn show<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> PropertyPanelResponse<R> {
        let mut content = DynOnce::new(content);
        let response = self.show_dyn(ui, &mut |ui| content.call(ui));
        PropertyPanelResponse {
            inner: content.into_inner(),
            response: response.response,
            query_changed: response.query_changed,
            expanded_changed: response.expanded_changed,
        }
    }

    /// The body of [`Self::show`], compiled once.
    fn show_dyn(self, ui: &mut Ui, content: &mut dyn FnMut(&mut Ui)) -> PropertyPanelResponse<()> {
        crate::common::upright(ui, |ui| self.show_dyn_upright(ui, content))
    }

    /// [`Self::show_dyn`] in a layout that runs down from the top left.
    fn show_dyn_upright(
        self,
        ui: &mut Ui,
        content: &mut dyn FnMut(&mut Ui),
    ) -> PropertyPanelResponse<()> {
        let theme = Theme::of(ui);
        let id = ui.make_persistent_id(self.id_salt);
        let query_id = id.with("query");
        let mut own_query: String = memory::load(ui.ctx(), query_id).unwrap_or_default();
        let held_query = self.query.is_some();
        let sections = self.section_memory(ui, id);
        let query = match self.query {
            Some(query) => query,
            None => &mut own_query,
        };
        let before = query.clone();
        // `.ui-property-panel { min-width: 12rem }`.
        let width = ui.available_width().max(192.0);
        let info = PanelInfo {
            stacked: self.layout == PropertyLabelLayout::Responsive && width < STACKED_BELOW,
            wide: width >= WIDE_FROM,
            disabled: self.disabled,
            sections,
        };
        let has_scope = self.searchable || held_query || self.filter.is_some();
        let label = self.label.clone();
        let searchable = self.searchable;
        let placeholder = self.placeholder;
        let header = self.header;
        let filter = self.filter;
        let title = self.title;
        // A title is a heading over the sections, which stand one level under it.
        let level = crate::heading::section_level(ui).map_or(2, |level| (level + 1).min(6));
        let (fill, to_top) = (self.fill, self.to_top);
        let inner = ui.scope_builder(
            UiBuilder::new()
                .id_salt(id)
                .layout(Layout::top_down(Align::Min))
                .ui_stack_info(UiStackInfo::default().with_tag_value(PANEL_TAG, info)),
            |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.set_width(width);
                let mut search_id = None;
                if title.is_some() || header.is_some() || searchable {
                    search_id = panel_header(
                        ui,
                        &theme,
                        (title.as_deref().map(|title| (title, level)), header),
                        searchable.then(|| {
                            let name = label
                                .as_deref()
                                .map_or_else(|| strings::SEARCH.to_owned(), strings::filter_label);
                            (name, placeholder, id.with("search"))
                        }),
                        query,
                    );
                }
                let typed = query.clone();
                let titled = title.is_some();
                let mut cleared = false;
                let mut filter = filter;
                let mut parts = |ui: &mut Ui| {
                    // `.ui-property-panel__body { padding-block: 4px }`, its rows on one grid.
                    ui.add_space(4.0);
                    // A scroll bar with a place of its own takes it from the parts.
                    let width = width.min(ui.available_width());
                    let body = Level::begin(ui, id.with("body"), None, Columns::Own(width - 20.0));
                    body.draw(ui, id.with("body"), true, &mut |ui| {
                        if has_scope {
                            let (scope, filter) = (id.with("scope"), filter.take());
                            cleared = scope_level(ui, scope, &typed, filter, true, content);
                        } else if titled {
                            crate::heading::with_section_level(ui, level, |ui| content(ui));
                        } else {
                            content(ui);
                        }
                    });
                    let _ = body.finish(ui);
                    ui.add_space(4.0);
                };
                if fill {
                    let mut page = egui::ScrollArea::vertical()
                        .id_salt(id.with("scroll"))
                        .auto_shrink([false, false]);
                    if to_top {
                        page = page.vertical_scroll_offset(0.0);
                    }
                    page.show_revealing(ui, |ui| parts(ui));
                } else {
                    parts(ui);
                }
                if cleared {
                    query.clear();
                    if let Some(search) = search_id {
                        ui.memory_mut(|memory| memory.request_focus(search));
                    }
                }
            },
        );
        let query_changed = *query != before;
        if !held_query {
            memory::store(ui.ctx(), query_id, own_query);
        }
        if query_changed {
            ui.ctx().request_repaint();
        }
        let keys_after: Option<Vec<String>> =
            sections.map(|sections| memory::load(ui.ctx(), sections.keys).unwrap_or_default());
        // A press, not a section recording how it starts (RC-PROPERTY-PANEL-2.4).
        let expanded_changed = sections.is_some_and(|sections| {
            ui.data_mut(|data| data.remove_temp::<bool>(sections.keys.with("toggled")))
                .unwrap_or(false)
        });
        if let (Some(keys), Some(after)) = (self.expanded_keys, keys_after) {
            *keys = after;
        }
        let response = inner.response;
        if let Some(label) = &self.label {
            widget_info(&response, &|| {
                WidgetInfo::labeled(egui::Role::Region, true, label)
            });
        }
        PropertyPanelResponse {
            inner: (),
            response,
            query_changed,
            expanded_changed,
        }
    }

    /// The memory of the open sections while the panel manages them: when the caller holds
    /// the keys or makes the panel an accordion (`isManagingSections`).
    fn section_memory(&self, ui: &Ui, id: Id) -> Option<Sections> {
        let keys = id.with("open-sections");
        match &self.expanded_keys {
            Some(held) => {
                let mut held = (*held).clone();
                if self.accordion {
                    held.truncate(1);
                }
                memory::store(ui.ctx(), keys, held);
                Some(Sections {
                    keys,
                    seen: None,
                    accordion: self.accordion,
                })
            }
            None if self.accordion => Some(Sections {
                keys,
                seen: Some(id.with("seen-sections")),
                accordion: true,
            }),
            None => None,
        }
    }
}

/// `.ui-property-panel__header`: the title, the caller's header content, then the search box;
/// returns the search box's id.
fn panel_header(
    ui: &mut Ui,
    theme: &Theme,
    (title, header): (Option<(&str, u8)>, Option<Actions<'_>>),
    search: Option<(String, Option<String>, Id)>,
    query: &mut String,
) -> Option<Id> {
    let mut search_id = None;
    // `gap: 8px; padding: 8px 10px; border-bottom: 1px solid var(--ref-border)`.
    let frame = egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.0;
            if let Some((title, level)) = title {
                panel_title(ui, theme, title, level);
            }
            if header.is_none() && search.is_none() {
                return;
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                if let Some(header) = header {
                    header(ui);
                }
                if let Some((name, placeholder, salt)) = search {
                    // `.ui-property-panel__search { flex: 1 1 12rem }`: the rest of the line, or a
                    // line of its own when less than its basis is left.
                    let left = |ui: &Ui| ui.available_size_before_wrap().x;
                    if left(ui) < 192.0 && ui.cursor().min.x > ui.max_rect().min.x + 0.5 {
                        ui.end_row();
                    }
                    let mut field = SearchField::new(name, query)
                        .of_view()
                        .width(left(ui).max(192.0))
                        .id_salt(salt);
                    if let Some(placeholder) = placeholder {
                        field = field.placeholder(placeholder);
                    }
                    search_id = Some(field.show(ui).response.id);
                }
            });
        });
    let rect = frame.response.rect;
    ui.painter().hline(
        rect.x_range(),
        rect.max.y - 0.5,
        Stroke::new(1.0, theme.border()),
    );
    search_id
}

/// The panel's title: one line, its full text in a tooltip while it is cut.
fn panel_title(ui: &mut Ui, theme: &Theme, title: &str, level: u8) {
    let text = Label::new(title)
        .font_size(theme.tokens.font_size_xl)
        .weight(Weight::Strong)
        .truncate(true);
    let response = ui.add(text);
    widget_info(&response, &|| {
        WidgetInfo::labeled(egui::Role::Heading, true, title)
    });
    crate::common::access::accesskit_node(ui.ctx(), response.id, &mut |node| {
        crate::common::access::set_level(node, usize::from(level));
    });
}

/// A run of rows under an optional title, as ui-components' `PropertyGroup`: a query hides it
/// while no row inside matches (RC-PROPERTY-PANEL-3).
#[derive(Clone, Debug, Default)]
#[must_use = "show it with `.show(ui, |ui| …)`"]
pub struct PropertyGroup {
    title: Option<String>,
}

impl PropertyGroup {
    /// A group without a title.
    pub fn new() -> Self {
        Self::default()
    }

    /// The title over the rows, which also names the group; a query matches it for every row
    /// inside.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Draws the group.
    pub fn show<R>(self, ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
        let mut content = DynOnce::new(content);
        self.show_dyn(ui, &mut |ui| content.call(ui));
        content.into_inner()
    }

    /// The body of [`Self::show`], compiled once.
    fn show_dyn(self, ui: &mut Ui, content: &mut dyn FnMut(&mut Ui)) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let salt = self.title.clone().unwrap_or_default();
        let id = memory::own_id(ui, ("property-group", salt));
        let level = Level::begin(ui, id, self.title.as_deref(), Columns::Shared);
        let hidden = level.no_match();
        if !hidden {
            ui.add_space(space_before(ui, level.parent.as_ref(), Part::Group));
        }
        let title = self.title;
        level.draw(ui, id.with("rows"), !hidden, &mut |ui| {
            if let Some(title) = &title {
                name_node(ui.ctx(), ui.unique_id(), accesskit::Role::Group, title);
                // `.ui-property-group__heading { margin-bottom: 2px; padding: 4px 0;
                // border-bottom: 1px solid var(--ref-border) }`, the xs strong muted capitals.
                let top = ui.cursor().min.y;
                ui.add_space(4.0);
                ui.add(
                    TextMatch::new(title.to_uppercase())
                        .font(theme.font(tokens.font_size_xs, Weight::Strong))
                        .color(theme.muted()),
                );
                ui.add_space(4.0);
                let bottom = ui.cursor().min.y.max(top);
                ui.painter().hline(
                    ui.max_rect().x_range(),
                    bottom - 0.5,
                    Stroke::new(1.0, theme.border()),
                );
                ui.add_space(2.0);
            }
            content(ui);
        });
        level.finish_into_parent(ui, |tally| tally);
    }
}

/// How a [`PropertyIconGroup`] frames its buttons.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PropertyIconGroupVariant {
    /// A border around each button, 4 pixels apart.
    #[default]
    Separate,
    /// One border around the run, with dividers between the buttons.
    Segmented,
}

/// A named group of related icon buttons inside one property row, such as text alignments, as
/// ui-components' `PropertyIconGroup` (RC-PROPERTY-PANEL-6.2).
#[must_use = "show it with `.show(ui)`"]
pub struct PropertyIconGroup {
    label: String,
    variant: PropertyIconGroupVariant,
    buttons: Vec<Button>,
}

impl fmt::Debug for PropertyIconGroup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PropertyIconGroup")
            .field("label", &self.label)
            .field("variant", &self.variant)
            .field("buttons", &self.buttons.len())
            .finish()
    }
}

impl PropertyIconGroup {
    /// A group named `label`.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            variant: PropertyIconGroupVariant::Separate,
            buttons: Vec::new(),
        }
    }

    /// How the buttons are framed.
    pub fn variant(mut self, variant: PropertyIconGroupVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Adds a button, usually a ghost icon button.
    pub fn button(mut self, button: Button) -> Self {
        self.buttons.push(button);
        self
    }

    /// Shows the buttons and returns their responses, in order.
    pub fn show(self, ui: &mut Ui) -> Vec<Response> {
        let theme = Theme::of(ui);
        let corner = rusty_theme::radius(theme.tokens.radius);
        let stroke = Stroke::new(1.0, theme.border());
        let segmented = self.variant == PropertyIconGroupVariant::Segmented;
        let label = self.label;
        ui.horizontal(|ui| {
            name_node(ui.ctx(), ui.unique_id(), accesskit::Role::Group, &label);
            // `.ui-property-icon-group { gap: 4px }`, none while segmented.
            ui.spacing_mut().item_spacing.x = if segmented { 0.0 } else { 4.0 };
            let responses: Vec<Response> = self
                .buttons
                .into_iter()
                .map(|button| ui.add(button))
                .collect();
            let painter = ui.painter();
            if segmented {
                if let (Some(first), Some(last)) = (responses.first(), responses.last()) {
                    let rect = first.rect.union(last.rect);
                    painter.rect_stroke(rect, corner, stroke, egui::StrokeKind::Inside);
                    for response in responses.iter().skip(1) {
                        painter.vline(response.rect.min.x + 0.5, rect.y_range(), stroke);
                    }
                }
            } else {
                for response in &responses {
                    painter.rect_stroke(response.rect, corner, stroke, egui::StrokeKind::Inside);
                }
            }
            responses
        })
        .inner
    }
}
