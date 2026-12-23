//! Search pane: a find row over a caller's document with its results as one-line snippets
//! (`specs/SEARCH-PANE.md`, after ui-components' `SearchPane`).

use std::collections::BTreeSet;
use std::fmt;
use std::ops::Range;

use egui::{
    Align, EventFilter, FontId, Galley, Id, IdSalt, Key, Layout, Modifiers, Painter, Popup, Rect,
    Response, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo,
    accesskit, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};
use unicode_segmentation::UnicodeSegmentation as _;

use crate::common::access::{accesskit_node, widget_info};
use crate::common::reveal::RevealingScroll as _;
use crate::{
    Button, FindBar, FindOption, Glyph, Variant,
    common::{focus_visible, galley, live_region, paint_focus_inset},
    find_bar::{BarFit, EmptyNavigation, FindFocus},
    search_snippet::{SearchSnippet, SnippetContext, build_search_snippet},
    strings,
};

/// One match the caller found, in the text around it (`SearchPaneResult`).
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct SearchResult {
    id: String,
    source: String,
    range: Range<usize>,
    label: Option<String>,
    description: Option<String>,
    replaceable: bool,
}

impl SearchResult {
    /// A result keyed `id`: the match at `range` (byte offsets) in `source`, the text around it
    /// as the document holds it; the pane cuts its snippet from it.
    pub fn new(id: impl Into<String>, source: impl Into<String>, range: Range<usize>) -> Self {
        Self {
            id: id.into(),
            source: source.into(),
            range,
            label: None,
            description: None,
            replaceable: true,
        }
    }

    /// Where the match is, such as its section or page.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// More about the match, after its label.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// `false` when the match cannot be replaced (`isReplaceable`): Replace is disabled while it
    /// is current.
    pub fn replaceable(mut self, replaceable: bool) -> Self {
        self.replaceable = replaceable;
        self
    }

    /// The result's key.
    pub fn id(&self) -> &str {
        &self.id
    }
}

/// Where the search stands, as the caller reports it (`SearchPaneStatus`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SearchStatus {
    /// The query has not been searched yet.
    Idle,
    /// A search is running.
    Pending,
    /// The results are the query's: the default.
    #[default]
    Ready,
    /// The search failed.
    Error,
    /// No search is possible.
    Unavailable,
}

/// What the pane shows (`SearchPaneState`, RC-SEARCH-PANE-2.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SearchPaneState {
    /// No query.
    Empty,
    /// A query not searched yet.
    Idle,
    /// A search running.
    Pending,
    /// Results.
    Results,
    /// No results.
    NoResults,
    /// A failed search.
    Error,
    /// No search possible.
    Unavailable,
}

impl SearchPaneState {
    /// What the pane shows for the caller's status, the query and how many results there are.
    pub fn resolve(status: SearchStatus, query: &str, count: usize) -> Self {
        match status {
            SearchStatus::Unavailable => Self::Unavailable,
            SearchStatus::Error => Self::Error,
            _ if query.trim().is_empty() => Self::Empty,
            SearchStatus::Idle => Self::Idle,
            SearchStatus::Pending => Self::Pending,
            SearchStatus::Ready if count > 0 => Self::Results,
            SearchStatus::Ready => Self::NoResults,
        }
    }
}

/// The result a step lands on, wrapping at either end; from no current result, the first or the
/// last (RC-SEARCH-PANE-2.2).
pub fn step_search_result(current: Option<usize>, count: usize, forward: bool) -> Option<usize> {
    if count == 0 {
        return None;
    }
    Some(match current.filter(|current| *current < count) {
        None if forward => 0,
        None => count - 1,
        Some(current) if forward => (current + 1) % count,
        Some(current) => (current + count - 1) % count,
    })
}

/// Whether the pane offers replacing (`SearchPaneReplaceMode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ReplaceMode {
    /// Not at all: the default.
    #[default]
    None,
    /// Behind a toggle the reader opens and closes.
    Hidable,
    /// Always.
    Shown,
}

/// A search pane, as ui-components' `SearchPane` (RC-SEARCH-PANE-1): a find row with the query,
/// matching options, the count and stepping, replace controls that [`ReplaceMode`] leaves out,
/// hides behind a toggle or always shows, and the results as a list of one-line snippets. The
/// caller matches, navigates, replaces and decides what may be replaced; the pane draws the
/// search, steps through it with wrapping and keeps the current result in view.
#[must_use = "show it with `.show(ui)`"]
pub struct SearchPane<'a> {
    query: &'a mut String,
    results: &'a [SearchResult],
    current: &'a mut Option<String>,
    label: Option<String>,
    placeholder: Option<String>,
    options: Option<(&'a [FindOption], &'a mut BTreeSet<String>)>,
    status: SearchStatus,
    message: Option<String>,
    replacement: Option<&'a mut String>,
    replace_mode: ReplaceMode,
    replace: bool,
    replace_all: bool,
    replace_disabled: bool,
    replace_all_disabled: bool,
    expanded: Option<&'a mut bool>,
    empty_navigation: EmptyNavigation,
    closable: bool,
    focus: Option<FindFocus>,
    max_mounted: usize,
    max_height: Option<f32>,
    id_salt: Option<IdSalt>,
}

/// What [`SearchPane::show`] reports.
pub struct SearchPaneResponse {
    /// The whole pane.
    pub response: Response,
    /// What the pane shows.
    pub state: SearchPaneState,
    /// The query changed this frame.
    pub query_changed: bool,
    /// A step or a chosen row made this result current, or chose the current one again
    /// (`onCurrentKeyChange`): reveal it.
    pub current_changed: Option<String>,
    /// An option was turned on or off.
    pub options_changed: bool,
    /// Replace, with the replacement and the current result's key (`onReplace`).
    pub replace: Option<(String, String)>,
    /// Replace all, with the replacement (`onReplaceAll`).
    pub replace_all: Option<String>,
    /// Close, or Escape anywhere in the pane (`onClose`).
    pub close: bool,
    /// A hidable pane's replace controls were shown or hidden.
    pub expanded_changed: bool,
}

impl fmt::Debug for SearchPaneResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SearchPaneResponse")
            .field("state", &self.state)
            .field("query_changed", &self.query_changed)
            .field("current_changed", &self.current_changed)
            .field("options_changed", &self.options_changed)
            .field("replace", &self.replace)
            .field("replace_all", &self.replace_all)
            .field("close", &self.close)
            .field("expanded_changed", &self.expanded_changed)
            .finish_non_exhaustive()
    }
}

/// The result Replace was pressed on, to make the result now in its place current once the
/// caller removes it (RC-SEARCH-PANE-4.2).
#[derive(Clone, Debug)]
struct ReplacedNote {
    key: String,
    index: usize,
    query: String,
}

/// A page the Show buttons turned to, held until the current result changes.
#[derive(Clone, Debug)]
struct TurnedPage {
    key: String,
    index: usize,
    owner: (Option<usize>, Option<String>),
}

/// What the pane remembers between frames.
#[derive(Clone, Debug, Default)]
struct PaneMemory {
    focus_within: bool,
    query_focused: bool,
    query_id: Option<Id>,
    expanded: bool,
    note: Option<ReplacedNote>,
    turned: Option<TurnedPage>,
    focus_row: Option<String>,
    keyed: bool,
    shown_current: Option<String>,
}

/// `.ui-search-pane { gap: 8px }`.
const PANE_GAP: f32 = 8.0;
/// `.ui-search-pane__results { gap: 2px }`.
const ROW_GAP: f32 = 2.0;

impl<'a> SearchPane<'a> {
    /// A pane editing `query` over `results`, in document order, with `current` holding the key
    /// of the current result.
    pub fn new(
        query: &'a mut String,
        results: &'a [SearchResult],
        current: &'a mut Option<String>,
    ) -> Self {
        Self {
            query,
            results,
            current,
            label: None,
            placeholder: None,
            options: None,
            status: SearchStatus::default(),
            message: None,
            replacement: None,
            replace_mode: ReplaceMode::default(),
            replace: true,
            replace_all: true,
            replace_disabled: false,
            replace_all_disabled: false,
            expanded: None,
            empty_navigation: EmptyNavigation::default(),
            closable: false,
            focus: None,
            max_mounted: 200,
            max_height: None,
            id_salt: None,
        }
    }

    /// Names the query box; "Find" by default.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// A hint shown in the empty query box.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// Ways of matching, offered in a menu; `selected` holds the keys of those on.
    pub fn options(
        mut self,
        options: &'a [FindOption],
        selected: &'a mut BTreeSet<String>,
    ) -> Self {
        self.options = Some((options, selected));
        self
    }

    /// Where the search stands; ready by default.
    pub fn status(mut self, status: SearchStatus) -> Self {
        self.status = status;
        self
    }

    /// Says why the search failed or is unavailable, instead of the default text.
    pub fn message(mut self, message: impl Into<String>) -> Self {
        self.message = Some(message.into());
        self
    }

    /// Lets the pane replace, behind a toggle or always, editing `replacement`
    /// (RC-SEARCH-PANE-4.1).
    pub fn replace(mut self, mode: ReplaceMode, replacement: &'a mut String) -> Self {
        self.replace_mode = mode;
        self.replacement = Some(replacement);
        self
    }

    /// Which of Replace and Replace all the pane offers; both by default.
    pub fn replace_actions(mut self, replace: bool, replace_all: bool) -> Self {
        self.replace = replace;
        self.replace_all = replace_all;
        self
    }

    /// Disables Replace, as when the reader may not change the current result.
    pub fn replace_disabled(mut self, disabled: bool) -> Self {
        self.replace_disabled = disabled;
        self
    }

    /// Disables Replace all.
    pub fn replace_all_disabled(mut self, disabled: bool) -> Self {
        self.replace_all_disabled = disabled;
        self
    }

    /// Holds whether a hidable pane shows its replace controls; the pane keeps it otherwise.
    pub fn replace_expanded(mut self, expanded: &'a mut bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    /// What Previous and Next match do while there is no result.
    pub fn empty_navigation(mut self, empty_navigation: EmptyNavigation) -> Self {
        self.empty_navigation = empty_navigation;
        self
    }

    /// Adds a Close button, which Escape anywhere in the pane also presses.
    pub fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    /// Focuses the query and selects it this frame, as a host's Ctrl+F does (`focusQuery`).
    pub fn focus_query(mut self, focus: bool) -> Self {
        if focus {
            self.focus = Some(FindFocus::Query);
        }
        self
    }

    /// Shows the replace controls and focuses the replacement this frame, as a host's Ctrl+H
    /// does (`focusReplacement`); does nothing when the pane cannot replace.
    pub fn focus_replacement(mut self, focus: bool) -> Self {
        if focus {
            self.focus = Some(FindFocus::Replacement);
        }
        self
    }

    /// The most result rows drawn at once; 200 by default (`maxMountedResults`).
    pub fn max_mounted(mut self, max_mounted: usize) -> Self {
        self.max_mounted = max_mounted.max(1);
        self
    }

    /// The tallest the result list grows before it scrolls; the space left by default.
    pub fn max_height(mut self, max_height: f32) -> Self {
        self.max_height = Some(max_height);
        self
    }

    /// Names the pane's kept state.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + fmt::Debug) -> Self {
        self.id_salt = Some(IdSalt::new(id_salt));
        self
    }

    /// Draws the pane.
    pub fn show(self, ui: &mut Ui) -> SearchPaneResponse {
        crate::common::upright(ui, |ui| self.show_upright(ui))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(self, ui: &mut Ui) -> SearchPaneResponse {
        let salt = self.id_salt.unwrap_or_else(|| IdSalt::new("search-pane"));
        ui.scope_builder(
            UiBuilder::new()
                .id_salt(salt)
                .layout(Layout::top_down(Align::Min)),
            |ui| self.show_inside(ui),
        )
        .inner
    }

    /// Keys anywhere in the pane (RC-SEARCH-PANE-1.3): Ctrl+F focuses the query, Ctrl+H the
    /// replacement, and Escape closes the pane or keeps the query from emptying. Gives the part
    /// to focus and whether to close.
    fn pane_keys(
        &self,
        ui: &Ui,
        memory: &PaneMemory,
        can_replace: bool,
    ) -> (Option<FindFocus>, bool) {
        let focus = ui.input_mut(|input| {
            let query = input.consume_key(Modifiers::COMMAND, Key::F);
            if can_replace && input.consume_key(Modifiers::COMMAND, Key::H) {
                Some(FindFocus::Replacement)
            } else {
                query.then_some(FindFocus::Query)
            }
        });
        let escape = !Popup::is_any_open(ui.ctx())
            && (self.closable || memory.query_focused)
            && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
        if escape
            && !self.closable
            && let Some(query_id) = memory.query_id
        {
            // egui drops focus on Escape; the query keeps it and its text.
            ui.memory_mut(|memory| memory.request_focus(query_id));
        }
        (focus, escape && self.closable)
    }

    fn show_inside(mut self, ui: &mut Ui) -> SearchPaneResponse {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let id = ui.scope_id();
        accesskit_node(ui.ctx(), ui.unique_id(), &mut |node| {
            node.set_role(accesskit::Role::Search);
            node.set_label(strings::SEARCH);
        });
        ui.spacing_mut().item_spacing.y = PANE_GAP;
        let memory_id = id.with("memory");
        let mut memory: PaneMemory = ui.data(|data| data.get_temp(memory_id)).unwrap_or_default();
        let can_replace = self.replace_mode != ReplaceMode::None && self.replacement.is_some();

        // Keys anywhere in the pane (RC-SEARCH-PANE-1.3): Ctrl+F focuses the query, Ctrl+H the
        // replacement, and Escape closes the pane or keeps the query from emptying.
        let (keyed, mut close) = if memory.focus_within {
            self.pane_keys(ui, &memory, can_replace)
        } else {
            (None, false)
        };
        let focus = keyed
            .or(self.focus)
            .filter(|focus| *focus != FindFocus::Replacement || can_replace);
        let mut expanded_changed = false;
        let mut expanded = match self.replace_mode {
            ReplaceMode::None => false,
            ReplaceMode::Shown => true,
            ReplaceMode::Hidable => self.expanded.as_deref().copied().unwrap_or(memory.expanded),
        };
        if focus == Some(FindFocus::Replacement)
            && self.replace_mode == ReplaceMode::Hidable
            && !expanded
        {
            expanded = true;
            expanded_changed = true;
        }

        // The current result, repaired after a replaced one went away.
        let results = self.results;
        let mut current_changed = None;
        let note_live = memory.note.as_ref().is_some_and(|note| {
            Some(&note.key) == self.current.as_ref()
                && note.query == *self.query
                && !results.is_empty()
        });
        if !note_live {
            memory.note = None;
        }
        let mut current_index = self
            .current
            .as_ref()
            .and_then(|key| results.iter().position(|result| &result.id == key));
        if current_index.is_none()
            && let Some(note) = memory.note.take()
            && let index = note.index.min(results.len().saturating_sub(1))
            && let Some(result) = results.get(index)
        {
            let key = result.id.clone();
            *self.current = Some(key.clone());
            current_changed = Some(key);
            current_index = Some(index);
        }
        let state = SearchPaneState::resolve(self.status, self.query, results.len());
        let has_list = !results.is_empty()
            && matches!(state, SearchPaneState::Results | SearchPaneState::Pending);

        // The header: the replace toggle and the find bar.
        let height = Size::Sm.control_height(tokens);
        let top_left = ui.cursor().min;
        let width = ui.available_width();
        let mut bar_left = top_left.x;
        if self.replace_mode == ReplaceMode::Hidable && can_replace {
            let mut toggle_ui = ui.new_child(
                UiBuilder::new()
                    .id_salt("replace-toggle")
                    .max_rect(Rect::from_min_size(top_left, vec2(height, height))),
            );
            let glyph = if expanded {
                Glyph::ChevronDown
            } else {
                Glyph::ChevronRight
            };
            let toggle = toggle_ui.add(Button::icon(glyph, strings::TOGGLE_REPLACE).size(Size::Sm));
            accesskit_node(ui.ctx(), toggle.id, &mut |node| node.set_expanded(expanded));
            if toggle.clicked() {
                expanded = !expanded;
                expanded_changed = true;
            }
            // `.ui-search-pane__header { gap: 4px }`.
            bar_left += height + 4.0;
        }
        let ready = state == SearchPaneState::Results;
        let current = current_index.and_then(|index| results.get(index));
        let mut bar_ui = ui.new_child(
            UiBuilder::new()
                .id_salt("find")
                .max_rect(Rect::from_min_size(
                    pos2(bar_left, top_left.y),
                    vec2(top_left.x + width - bar_left, 10_000.0),
                ))
                .layout(Layout::top_down(Align::Min)),
        );
        let mut bar = FindBar::new(&mut *self.query)
            .matches(
                (has_list || state == SearchPaneState::NoResults).then_some(results.len()),
                current_index,
            )
            .pending(state == SearchPaneState::Pending)
            .empty_navigation(self.empty_navigation)
            .closable(self.closable)
            .fit(BarFit::Pane)
            .landmark(false)
            .focus(focus)
            .id_salt("bar");
        if let Some(label) = &self.label {
            bar = bar.label(label.clone());
        }
        if let Some(placeholder) = &self.placeholder {
            bar = bar.placeholder(placeholder.clone());
        }
        if let Some((options, selected)) = self.options {
            bar = bar.options(options, selected);
        }
        if expanded && let Some(replacement) = self.replacement {
            bar = bar
                .replacement(replacement)
                .replace_actions(self.replace, self.replace_all)
                .replace_disabled(
                    !ready
                        || self.replace_disabled
                        || current.is_none_or(|current| !current.replaceable),
                )
                .replace_all_disabled(
                    !ready
                        || self.replace_all_disabled
                        || !results.iter().any(|result| result.replaceable),
                );
        }
        let found = bar.show(&mut bar_ui);
        let header_bottom = found.response.rect.max.y.max(top_left.y + height);
        ui.allocate_rect(
            Rect::from_min_max(top_left, pos2(top_left.x + width, header_bottom)),
            Sense::hover(),
        );
        let query = self.query.clone();
        let mut activate = None;
        if found.next {
            activate = step_search_result(current_index, results.len(), true);
        }
        if found.previous {
            activate = step_search_result(current_index, results.len(), false);
        }
        let mut replace = None;
        if let (Some(replacement), Some(index)) = (found.replace, current_index)
            && let Some(result) = results.get(index)
        {
            let key = result.id.clone();
            memory.note = Some(ReplacedNote {
                key: key.clone(),
                index,
                query,
            });
            replace = Some((replacement, key));
        }
        close |= found.close;

        // The message a state shows in place of results.
        let message = match state {
            SearchPaneState::Empty => Some(strings::SEARCH_PROMPT.to_owned()),
            SearchPaneState::NoResults => Some(strings::NO_RESULTS.to_owned()),
            SearchPaneState::Error => Some(
                self.message
                    .clone()
                    .unwrap_or_else(|| strings::SEARCH_ERROR.to_owned()),
            ),
            SearchPaneState::Unavailable => Some(
                self.message
                    .clone()
                    .unwrap_or_else(|| strings::SEARCH_FAILED.to_owned()),
            ),
            SearchPaneState::Idle | SearchPaneState::Pending | SearchPaneState::Results => None,
        };
        if let Some(message) = message {
            let color = if state == SearchPaneState::Error {
                tokens.danger.color()
            } else {
                theme.muted()
            };
            let font = theme.font(tokens.font_size_sm, Weight::Regular);
            let text = ui.fonts_mut(|fonts| {
                fonts.layout(
                    message.clone(),
                    font,
                    color,
                    (ui.available_width() - 16.0).max(0.0),
                )
            });
            // `.ui-search-pane__message { padding: 4px 8px }`.
            let (rect, response) =
                ui.allocate_exact_size(text.size() + vec2(16.0, 8.0), Sense::hover());
            ui.painter().galley(rect.min + vec2(8.0, 4.0), text, color);
            widget_info(&response, &|| {
                WidgetInfo::labeled(egui::Role::Label, true, &message)
            });
            if state == SearchPaneState::Error {
                live_region(
                    ui,
                    response.id,
                    accesskit::Role::Alert,
                    accesskit::Live::Assertive,
                );
            }
            accesskit_node(ui.ctx(), response.id, &mut |node| {
                node.set_label(message.as_str());
            });
        }

        if has_list {
            let list = ResultList {
                results,
                current_index,
                read_only: self.replace_mode != ReplaceMode::None,
                size: self.max_mounted.max(1),
                max_height: self.max_height,
                id,
            };
            if let Some(index) = list.show(ui, &theme, &mut memory) {
                activate = Some(index);
            }
        }

        if let Some(result) = activate.and_then(|index| results.get(index)) {
            // Choosing the current result again still asks the caller to reveal it.
            let key = result.id.clone();
            *self.current = Some(key.clone());
            current_changed = Some(key);
        }
        match (&mut self.expanded, self.replace_mode) {
            (Some(held), ReplaceMode::Hidable) => **held = expanded,
            _ => memory.expanded = expanded,
        }
        let focused = ui.memory(egui::Memory::focused);
        memory.query_id = Some(found.query_id);
        memory.query_focused = focused == Some(found.query_id);
        // Focus anywhere in the pane: its widgets are all drawn inside the pane's rectangle.
        let pane_rect = ui.min_rect();
        memory.focus_within = focused
            .and_then(|focused| ui.ctx().read_response(focused))
            .is_some_and(|response| pane_rect.intersects(response.rect));
        ui.data_mut(|data| data.insert_temp(memory_id, memory));
        let response = ui.interact(pane_rect, id.with("pane"), Sense::hover());
        SearchPaneResponse {
            response,
            state,
            query_changed: found.query_changed,
            current_changed,
            options_changed: found.options_changed,
            replace,
            replace_all: found.replace_all,
            close,
            expanded_changed,
        }
    }
}

/// The result rows: a page of them at a time, with Show buttons for the pages before and after.
struct ResultList<'r> {
    results: &'r [SearchResult],
    current_index: Option<usize>,
    read_only: bool,
    size: usize,
    max_height: Option<f32>,
    id: Id,
}

impl ResultList<'_> {
    fn row_id(&self, index: usize) -> Id {
        match self.results.get(index) {
            Some(result) => self.id.with(("result", &result.id)),
            None => self.id.with(("result", index)),
        }
    }

    /// The first row of the page shown: the current result's page, or the one a Show button
    /// turned to until the current result changes (RC-SEARCH-PANE-3.3).
    fn first(&self, memory: &mut PaneMemory) -> usize {
        let count = self.results.len();
        let owner = (
            self.current_index,
            self.current_index
                .and_then(|index| self.results.get(index))
                .map(|result| result.id.clone()),
        );
        if memory
            .turned
            .as_ref()
            .is_some_and(|turned| turned.owner != owner)
        {
            memory.turned = None;
        }
        let anchor = memory.turned.as_ref().map_or_else(
            || self.current_index.unwrap_or(0),
            |turned| {
                if self.results.get(turned.index).map(SearchResult::id) == Some(turned.key.as_str())
                {
                    turned.index
                } else {
                    self.results
                        .iter()
                        .position(|result| result.id == turned.key)
                        .unwrap_or(turned.index)
                }
            },
        );
        let last_page = (count.saturating_sub(1) / self.size) * self.size;
        (anchor - anchor % self.size).min(last_page)
    }

    fn turn_to(&self, index: usize, memory: &mut PaneMemory) {
        let Some(result) = self.results.get(index) else {
            return;
        };
        memory.turned = Some(TurnedPage {
            key: result.id.clone(),
            index,
            owner: (
                self.current_index,
                self.current_index
                    .and_then(|index| self.results.get(index))
                    .map(|result| result.id.clone()),
            ),
        });
        // The new page's first row takes focus from the Show button.
        memory.focus_row = Some(result.id.clone());
    }

    /// Draws the page; returns the row chosen this frame.
    fn show(&self, ui: &mut Ui, theme: &Theme, memory: &mut PaneMemory) -> Option<usize> {
        let count = self.results.len();
        let first = self.first(memory);
        let last = (first + self.size).min(count);
        if first > 0
            && ui
                .add(
                    Button::new(strings::show_earlier_results(first))
                        .size(Size::Sm)
                        .variant(Variant::Ghost),
                )
                .clicked()
        {
            self.turn_to(first.saturating_sub(self.size), memory);
        }
        let max_height = self.max_height.unwrap_or_else(|| ui.available_height());
        let chosen = ScrollArea::vertical()
            .id_salt(self.id.with("results"))
            .max_height(max_height.max(48.0))
            .auto_shrink([false, true])
            .show_revealing(ui, |ui| self.rows(ui, theme, memory, first..last))
            .inner;
        if last < count
            && ui
                .add(
                    Button::new(strings::show_later_results(count - last))
                        .size(Size::Sm)
                        .variant(Variant::Ghost),
                )
                .clicked()
        {
            self.turn_to(last, memory);
        }
        chosen
    }

    fn rows(
        &self,
        ui: &mut Ui,
        theme: &Theme,
        memory: &mut PaneMemory,
        page: Range<usize>,
    ) -> Option<usize> {
        let tokens = theme.tokens;
        accesskit_node(ui.ctx(), ui.unique_id(), &mut |node| {
            node.set_role(accesskit::Role::ListBox);
            node.set_label(strings::SEARCH_RESULTS);
            node.set_orientation(accesskit::Orientation::Vertical);
        });
        ui.spacing_mut().item_spacing.y = ROW_GAP;
        let font = theme.font(tokens.font_size_sm, Weight::Regular);
        let strong = theme.font(tokens.font_size_sm, Weight::Medium);
        let line = ui.fonts_mut(|fonts| fonts.row_height(&font));
        let width = ui.available_width();
        let focused = page
            .clone()
            .find(|index| ui.memory(|m| m.has_focus(self.row_id(*index))));
        // One tab stop: the focused row, else the current one, else the page's first.
        let stop = focused
            .or(self.current_index.filter(|index| page.contains(index)))
            .unwrap_or(page.start);
        let mut chosen = None;
        let mut move_to = None;
        let current_key = self
            .current_index
            .and_then(|index| self.results.get(index))
            .map(|result| result.id.clone());
        let scroll_current = current_key.is_some() && memory.shown_current != current_key;
        for index in page.clone() {
            let Some(result) = self.results.get(index) else {
                continue;
            };
            let row_id = self.row_id(index);
            let read_only = self.read_only && !result.replaceable;
            let has_meta = result.label.is_some() || result.description.is_some() || read_only;
            // `.ui-search-pane__result { padding: 6px 8px; gap: 2px 8px }`.
            let height = 12.0 + line + if has_meta { line + 2.0 } else { 0.0 };
            let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            let response = crate::common::press::once(ui.interact(
                rect,
                row_id,
                if stop == index {
                    Sense::click()
                } else {
                    Sense::CLICK
                },
            ));
            let snippet = || {
                build_search_snippet(
                    &result.source,
                    result.range.clone(),
                    SnippetContext::default(),
                )
            };
            let is_current = self.current_index == Some(index);
            // The name, and the snippet in it, are built only when it is read.
            widget_info(&response, &|| {
                let text = snippet().text();
                let name = [
                    result.label.as_deref(),
                    result.description.as_deref(),
                    read_only.then_some(strings::NOT_REPLACEABLE),
                    Some(text.as_str()),
                ]
                .into_iter()
                .flatten()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
                WidgetInfo::labeled(egui::Role::ListBoxOption, true, name)
            });
            accesskit_node(ui.ctx(), row_id, &mut |node| node.set_selected(is_current));
            if ui
                .input(|input| input.has_accesskit_action_request(row_id, accesskit::Action::Focus))
            {
                ui.memory_mut(|memory| memory.request_focus(row_id));
            }
            if memory.focus_row.as_deref() == Some(result.id.as_str()) {
                memory.focus_row = None;
                memory.keyed = true;
                ui.memory_mut(|memory| memory.request_focus(row_id));
            }
            if response.is_pointer_button_down_on() {
                memory.keyed = false;
            }
            // A press, Enter or Space makes the row current (RC-SEARCH-PANE-3.2).
            if response.clicked() {
                chosen = Some(index);
                ui.memory_mut(|memory| memory.request_focus(row_id));
            }
            if response.has_focus() {
                ui.memory_mut(|memory| {
                    memory.set_focus_lock_filter(
                        row_id,
                        EventFilter {
                            vertical_arrows: true,
                            ..EventFilter::default()
                        },
                    );
                });
                let (down, up, home, end) = ui.input(|input| {
                    (
                        input.key_pressed(Key::ArrowDown),
                        input.key_pressed(Key::ArrowUp),
                        input.key_pressed(Key::Home),
                        input.key_pressed(Key::End),
                    )
                });
                if down && index + 1 < page.end {
                    move_to = Some(index + 1);
                } else if up && index > page.start {
                    move_to = Some(index - 1);
                } else if home {
                    move_to = Some(page.start);
                } else if end {
                    move_to = Some(page.end - 1);
                }
            }
            if is_current && scroll_current {
                ui.scroll_to_rect(rect, None);
            }
            if !ui.is_rect_visible(rect) {
                continue;
            }
            let snippet = snippet();
            let painter = ui.painter_at(rect);
            let corner = rusty_theme::radius(tokens.radius_sm);
            let fill = if is_current {
                Some(theme.selected())
            } else if response.is_pointer_button_down_on() {
                Some(theme.pressed())
            } else if response.hovered() {
                Some(theme.hover())
            } else {
                None
            };
            if let Some(fill) = fill {
                painter.rect_filled(rect, corner, fill);
            }
            let inner = rect.shrink2(vec2(8.0, 6.0));
            let mut y = inner.min.y;
            if has_meta {
                paint_meta(
                    ui,
                    &painter,
                    Rect::from_min_size(pos2(inner.min.x, y), vec2(inner.width(), line)),
                    (result, read_only),
                    (&font, &strong, theme),
                );
                y += line + 2.0;
            }
            paint_snippet(
                ui,
                &painter,
                Rect::from_min_size(pos2(inner.min.x, y), vec2(inner.width(), line)),
                &snippet,
                &font,
                theme,
            );
            if response.has_focus() && (memory.keyed || focus_visible(&response)) {
                paint_focus_inset(ui.painter(), rect, corner, theme);
            }
        }
        if let Some(next) = move_to {
            memory.keyed = true;
            ui.memory_mut(|memory| memory.request_focus(self.row_id(next)));
            ui.scroll_to_rect(Rect::from_min_size(ui.min_rect().min, vec2(0.0, 0.0)), None);
        }
        memory.shown_current = current_key;
        chosen
    }
}

/// Lays `text` out on one line in `font` and `color`.
fn line_galley(ui: &Ui, text: &str, font: &FontId, color: egui::Color32) -> std::sync::Arc<Galley> {
    galley(ui, RichText::new(text).color(color), font.clone())
}

fn text_width(ui: &Ui, text: &str, font: &FontId) -> f32 {
    galley(ui, text, font.clone()).size().x
}

/// The most of `text` from its start that fits `width` with an ellipsis after it, cut
/// between letters.
fn fit_end(ui: &Ui, text: &str, font: &FontId, width: f32) -> String {
    if text_width(ui, text, font) <= width {
        return text.to_owned();
    }
    let letters: Vec<&str> = text.graphemes(true).collect();
    let (mut low, mut high) = (0, letters.len());
    while low < high {
        let mid = (low + high).div_ceil(2);
        let candidate: String = letters.get(..mid).unwrap_or_default().concat() + "…";
        if text_width(ui, &candidate, font) <= width {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    letters.get(..low).unwrap_or_default().concat() + "…"
}

/// The most of `text` from its end that fits `width` with an ellipsis before it, cut
/// between letters.
fn fit_start(ui: &Ui, text: &str, font: &FontId, width: f32) -> String {
    if text_width(ui, text, font) <= width {
        return text.to_owned();
    }
    let letters: Vec<&str> = text.graphemes(true).collect();
    let (mut low, mut high) = (0, letters.len());
    while low < high {
        let mid = (low + high).div_ceil(2);
        let candidate = String::from("…")
            + &letters
                .get(letters.len() - mid..)
                .unwrap_or_default()
                .concat();
        if text_width(ui, &candidate, font) <= width {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    String::from("…")
        + &letters
            .get(letters.len() - low..)
            .unwrap_or_default()
            .concat()
}

/// A result's first line: its label, its description and, when it cannot be replaced, a mark.
fn paint_meta(
    ui: &Ui,
    painter: &Painter,
    rect: Rect,
    (result, read_only): (&SearchResult, bool),
    (font, strong, theme): (&FontId, &FontId, &Theme),
) {
    let tokens = theme.tokens;
    let mut right = rect.max.x;
    if read_only {
        // `.ui-search-pane__result-read-only { padding: 0 6px; border; radius full; font xs }`.
        let small = theme.font(tokens.font_size_xs, Weight::Regular);
        let text = line_galley(ui, strings::NOT_REPLACEABLE, &small, theme.muted());
        let pill = Rect::from_min_size(
            pos2(
                right - text.size().x - 14.0,
                rect.center().y - text.size().y / 2.0 - 1.0,
            ),
            vec2(text.size().x + 14.0, text.size().y + 2.0),
        );
        painter.rect_stroke(
            pill,
            rusty_theme::radius(tokens.radius_full),
            Stroke::new(1.0, theme.border()),
            StrokeKind::Inside,
        );
        painter.galley(pill.min + vec2(7.0, 1.0), text, theme.muted());
        right = pill.min.x - 8.0;
    }
    let mut x = rect.min.x;
    let room = (right - x).max(0.0);
    let description_width = result
        .description
        .as_deref()
        .map_or(0.0, |description| text_width(ui, description, font));
    if let Some(label) = &result.label {
        let label_room = (room - description_width - 8.0).max(room * 0.4);
        let text = fit_end(ui, label, strong, label_room);
        let shown = line_galley(ui, &text, strong, theme.text());
        let width = shown.size().x;
        painter.galley(
            pos2(x, rect.center().y - shown.size().y / 2.0),
            shown,
            theme.text(),
        );
        x += width + 8.0;
    }
    if let Some(description) = &result.description {
        let text = fit_end(ui, description, font, (right - x).max(0.0));
        let shown = line_galley(ui, &text, font, theme.muted());
        painter.galley(
            pos2(x, rect.center().y - shown.size().y / 2.0),
            shown,
            theme.muted(),
        );
    }
}

/// Draws a snippet on one line: the leading context, the words next to the match, the match on
/// the highlight and the context after, with an ellipsis where text was left out. A narrow row
/// gives up the leading context from its start first, then the context after, and keeps the
/// words next to the match and the match in view (RC-SEARCH-PANE-3.1).
fn paint_snippet(
    ui: &Ui,
    painter: &Painter,
    rect: Rect,
    snippet: &SearchSnippet,
    font: &FontId,
    theme: &Theme,
) {
    let ellipsis_lead = snippet.start_omitted && !snippet.lead.is_empty();
    let ellipsis_near = snippet.start_omitted && snippet.lead.is_empty();
    let lead = if ellipsis_lead {
        format!("…{}", snippet.lead)
    } else {
        snippet.lead.clone()
    };
    let near = if ellipsis_near {
        format!("…{}", snippet.near)
    } else {
        snippet.near.clone()
    };
    let after = if snippet.end_omitted {
        format!("{}…", snippet.after)
    } else {
        snippet.after.clone()
    };
    let width = rect.width();
    let measure = |text: &str| text_width(ui, text, font);
    // `.ui-search-snippet__near { max-width: 60% }`, `.ui-search-snippet__match { max-width:
    // 100% }`.
    let near_width = measure(&near).min(width * 0.6);
    let match_width = measure(&snippet.matched).min(width);
    let room = (width - near_width - match_width).max(0.0);
    let (lead_full, after_full) = (measure(&lead), measure(&after));
    // `.ui-search-snippet__lead { flex-shrink: 1000; min-width: 1.5em }`.
    let lead_min = if lead.is_empty() {
        0.0
    } else {
        (font.size * 1.5).min(lead_full)
    };
    let (lead_width, after_width) = if lead_full + after_full <= room {
        (lead_full, after_full)
    } else {
        let lead_width = (room - after_full).max(lead_min).min(lead_full);
        (lead_width, (room - lead_width).clamp(0.0, after_full))
    };
    let shorten_start = |text: &str, full: f32, room: f32| {
        if full <= room {
            text.to_owned()
        } else {
            fit_start(ui, text.trim_start_matches('…'), font, room)
        }
    };
    let shorten_end = |text: &str, full: f32, room: f32| {
        if full <= room {
            text.to_owned()
        } else {
            fit_end(ui, text.trim_end_matches('…'), font, room)
        }
    };
    let parts = [
        (shorten_start(&lead, lead_full, lead_width), false),
        (shorten_start(&near, measure(&near), near_width), false),
        (
            shorten_end(&snippet.matched, measure(&snippet.matched), match_width),
            true,
        ),
        (shorten_end(&after, after_full, after_width), false),
    ];
    let mut x = rect.min.x;
    for (text, is_match) in parts {
        if text.is_empty() {
            continue;
        }
        let shown = line_galley(ui, &text, font, theme.text());
        let size = shown.size();
        let at = pos2(x, rect.center().y - size.y / 2.0);
        if is_match {
            painter.rect_filled(
                Rect::from_min_size(at, size),
                rusty_theme::radius(theme.tokens.radius_xs),
                theme.tokens.highlight.color(),
            );
        }
        // An ellipsis is muted (`.ui-search-snippet__ellipsis`); the rest reads in the text color.
        if let Some(rest) = text.strip_prefix('…') {
            let dots = line_galley(ui, "…", font, theme.muted());
            let dots_width = dots.size().x;
            painter.galley(at, dots, theme.muted());
            let body = line_galley(ui, rest, font, theme.text());
            painter.galley(at + vec2(dots_width, 0.0), body, theme.text());
        } else if let Some(rest) = text.strip_suffix('…') {
            let body = line_galley(ui, rest, font, theme.text());
            let body_width = body.size().x;
            painter.galley(at, body, theme.text());
            painter.galley(
                at + vec2(body_width, 0.0),
                line_galley(ui, "…", font, theme.muted()),
                theme.muted(),
            );
        } else {
            painter.galley(at, shown, theme.text());
        }
        x += size.x;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-SEARCH-PANE-3.1: text cut to its room keeps an accent with its letter.
    #[test]
    fn text_is_cut_between_letters() {
        egui::__run_test_ui(|ui| {
            let font = FontId::default();
            let text = "e\u{301}".repeat(20);
            for width in 10..100 {
                for cut in [
                    fit_end(ui, &text, &font, width as f32),
                    fit_start(ui, &text, &font, width as f32),
                ] {
                    let kept = cut.trim_matches('…');
                    assert_eq!(kept.chars().count() % 2, 0, "{cut} in {width}");
                    assert!(kept.is_empty() || kept.starts_with('e'), "{cut} in {width}");
                }
            }
        });
    }

    #[test]
    fn resolves_what_the_pane_shows() {
        use SearchPaneState as S;
        assert_eq!(S::resolve(SearchStatus::Ready, "  ", 3), S::Empty);
        assert_eq!(S::resolve(SearchStatus::Error, "", 0), S::Error);
        assert_eq!(
            S::resolve(SearchStatus::Unavailable, "a", 0),
            S::Unavailable
        );
        assert_eq!(S::resolve(SearchStatus::Idle, "a", 0), S::Idle);
        assert_eq!(S::resolve(SearchStatus::Pending, "a", 2), S::Pending);
        assert_eq!(S::resolve(SearchStatus::Ready, "a", 2), S::Results);
        assert_eq!(S::resolve(SearchStatus::Ready, "a", 0), S::NoResults);
    }

    #[test]
    fn steps_wrap_at_either_end() {
        assert_eq!(step_search_result(None, 0, true), None);
        assert_eq!(step_search_result(None, 3, true), Some(0));
        assert_eq!(step_search_result(None, 3, false), Some(2));
        assert_eq!(step_search_result(Some(2), 3, true), Some(0));
        assert_eq!(step_search_result(Some(0), 3, false), Some(2));
        assert_eq!(step_search_result(Some(7), 3, true), Some(0));
    }
}
