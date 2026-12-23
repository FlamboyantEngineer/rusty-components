//! A hierarchy of rows: expansion, selection with checkboxes and propagation, keys, filtering,
//! loading children, renaming, sections and revealing rows (`specs/TREE.md`).

mod model;

use crate::common::reveal::RevealingScroll as _;
use crate::fit::{Step, Typeahead, TypeaheadFold, nearest_remaining_by, page_target, step_target};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use egui::{
    Color32, CornerRadius, FontSelection, Id, Key, Modifiers, Rect, Response, Role, ScrollArea,
    Sense, Stroke, StrokeKind, TextWrapMode, Ui, UiBuilder, WidgetInfo, WidgetText, pos2,
    text::{CCursor, CCursorRange},
    vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    Glyph, MenuEntry, SelectionBehavior, SelectionMode,
    choice::{CheckMark, paint_checkbox_mark},
    common::{focus_is_free, focus_visible, galley, memory::memo, paint_focus_inset},
    feedback::{EmptyState, EmptyVariant, InlineError},
    menu::{
        context_menu_shortcut, keyed_context_menu, keyed_context_menu_id, pointer_context_menu,
    },
    menu_entries::show_entries_with_focus,
    strings,
};

pub use model::RevealMiss;
use model::{
    Filtered, Visit, filter_shown, indeterminate, match_ancestors, preorder, propagate, sections,
};

/// Seconds within which typed letters search together.
const TYPEAHEAD_SECONDS: f64 = crate::fit::TYPEAHEAD_PAUSE;

/// A tree holding more items than this virtualizes by itself (RC-TREE-4.5).
pub const TREE_AUTO_VIRTUALIZE: usize = 100;

/// One node of the hierarchy: what a row shows and the nodes under it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeNode {
    /// The node's id, which selection, expansion and the responses report.
    pub id: String,
    /// The row's label.
    pub label: String,
    /// The text the row is named by and that typeahead and filters match, the label by default.
    pub text_value: Option<String>,
    /// A decorative icon before the label.
    pub icon: Option<Glyph>,
    /// Muted text after the label.
    pub meta: Option<String>,
    /// Loaded children.
    pub children: Vec<TreeNode>,
    /// The row can expand before its children are loaded (RC-TREE-2.2).
    pub has_children: bool,
    /// The row cannot be selected, activated or expanded (RC-TREE-3.2).
    pub disabled: bool,
    /// The row is marked new (RC-TREE-3.7).
    pub new: bool,
    /// The row is a link: activating it navigates (RC-TREE-3.4).
    pub link: bool,
    /// A top-level row's category section: id and heading label (RC-TREE-8.1).
    pub section: Option<(String, String)>,
}

impl TreeNode {
    /// A row `label` known by `id`.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            ..Self::default()
        }
    }

    /// Its children.
    #[must_use]
    pub fn children(mut self, children: Vec<TreeNode>) -> Self {
        self.children = children;
        self
    }

    /// A decorative icon before the label.
    #[must_use]
    pub fn icon(mut self, icon: Glyph) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Muted text after the label.
    #[must_use]
    pub fn meta(mut self, meta: impl Into<String>) -> Self {
        self.meta = Some(meta.into());
        self
    }

    /// Expandable before its children are loaded.
    #[must_use]
    pub fn has_children(mut self, has: bool) -> Self {
        self.has_children = has;
        self
    }

    /// Cannot be selected, activated or expanded.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Marked new.
    #[must_use]
    pub fn new_mark(mut self, new: bool) -> Self {
        self.new = new;
        self
    }

    /// A link row.
    #[must_use]
    pub fn link(mut self, link: bool) -> Self {
        self.link = link;
        self
    }

    /// The text the row is named by and matched with.
    #[must_use]
    pub fn text_value(mut self, text: impl Into<String>) -> Self {
        self.text_value = Some(text.into());
        self
    }

    /// Places a top-level row in a category section.
    #[must_use]
    pub fn section(mut self, id: impl Into<String>, label: impl Into<String>) -> Self {
        self.section = Some((id.into(), label.into()));
        self
    }

    /// The text the row is named by.
    pub fn text(&self) -> &str {
        self.text_value.as_deref().unwrap_or(&self.label)
    }

    fn expandable(&self) -> bool {
        !self.children.is_empty() || self.has_children
    }
}

/// Which glyphs the expand button draws (RC-TREE-1.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExpandGlyph {
    /// A chevron to the end, down while expanded.
    #[default]
    Chevron,
    /// Plus, minus while expanded.
    PlusMinus,
}

/// How the current row is marked (RC-TREE-3.7).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CurrentMark {
    /// An accent tint and outline.
    #[default]
    Tint,
    /// A strong label.
    Bold,
    /// An underlined label.
    Underline,
    /// An accent dot before the icon.
    Dot,
    /// An accent caret before the icon.
    Caret,
}

/// How selected rows are marked (RC-TREE-3.7).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SelectedMark {
    /// The selected fill.
    #[default]
    Tint,
    /// A muted dot before the icon.
    Dot,
    /// A muted caret before the icon.
    Caret,
}

/// Why the tree asks for a branch's children (RC-TREE-2.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadReason {
    /// An expanded branch with no children loaded came into view.
    Initial,
    /// The reader pressed Retry after a failure.
    Retry,
}

/// What [`Tree::show`] reports.
#[derive(Debug)]
pub struct TreeResponse {
    /// The tree's area.
    pub response: Response,
    /// The row the reader activated (RC-TREE-3.3).
    pub action: Option<String>,
    /// The expansion changed this frame.
    pub expanded_changed: bool,
    /// The selection changed this frame.
    pub selection_changed: bool,
    /// Branches whose children the owner should load (RC-TREE-2.4).
    pub load: Vec<(String, LoadReason)>,
    /// A row renamed: its id and the trimmed new name (RC-TREE-7.1).
    pub renamed: Option<(String, String)>,
    /// A row menu entry chosen: the row's id and the entry's key (RC-TREE-3.9).
    pub menu_action: Option<(String, String)>,
    /// The answer to [`Tree::reveal`]: `Ok` once the row is in view (RC-TREE-9).
    pub reveal: Option<Result<(), RevealMiss>>,
    /// The row that has focus, if one does.
    pub focused: Option<String>,
}

/// The key [`Tree`]'s own Expand all entry reports; reserved among the owner's (RC-TREE-3.10).
const EXPAND_ALL_KEY: &str = "ui-tree-expand-all";
/// The key [`Tree`]'s own Collapse all entry reports; reserved among the owner's (RC-TREE-3.10).
const COLLAPSE_ALL_KEY: &str = "ui-tree-collapse-all";

/// Build only the menu of the row being acted on.
type MenuFn<'a> = Box<dyn Fn(&TreeNode) -> Vec<MenuEntry> + 'a>;

/// What the tree keeps between frames.
#[derive(Clone, Debug, Default)]
struct TreeMemory {
    stop: Option<String>,
    pending_focus: Option<String>,
    typeahead: Typeahead,
    requested: BTreeSet<String>,
    filter: Option<String>,
    filter_expanded: BTreeSet<String>,
    /// The ancestors of matches the filter opened under this query, and what it matched then.
    filter_opened: BTreeSet<String>,
    filter_match: Option<Arc<FilterMatch>>,
    /// The row that had focus, and the shown rows, in the last pass.
    focused: Option<String>,
    order: Arc<Vec<String>>,
    /// Where a range of selected rows starts.
    anchor: Option<String>,
    rename: Option<Rename>,
}

/// What a filter shows, and the branches that lead to its matches (RC-TREE-6.1).
#[derive(Debug)]
struct FilterMatch {
    shown: BTreeSet<usize>,
    ancestors: BTreeSet<String>,
}

#[derive(Clone, Debug)]
struct Rename {
    id: String,
    draft: String,
    focused: bool,
}

/// What the tree keeps of its expansion and selection: the owner holds it, so it can persist
/// it (RC-TREE-2.1) or change it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeState {
    /// The expanded rows.
    pub expanded: BTreeSet<String>,
    /// The selected rows.
    pub selected: BTreeSet<String>,
}

/// One drawn line: a section heading or a row.
#[derive(Clone, Debug)]
enum Line {
    Heading(String),
    Row { visit: usize, expanded: bool },
    Loader { visit: usize },
}

/// Where a row's label goes, for [`Tree::label_painter`].
#[derive(Clone, Copy, Debug)]
pub struct TreeRowLabel {
    /// The whole row.
    pub rect: Rect,
    /// The row's depth, from 1.
    pub level: usize,
    /// The indent of one level.
    pub indent: f32,
    /// Whether the row shows its children.
    pub expanded: bool,
}

/// Draws a row's label in place of the tree's own (RC-TREE-1.4).
pub type TreeLabelPainter<'p> = &'p mut dyn FnMut(&mut Ui, &TreeNode, TreeRowLabel);

/// A hierarchy of rows on egui (RC-TREE).
#[must_use = "show it with `tree.show(ui, ..)`"]
pub struct Tree<'a> {
    id_salt: egui::IdSalt,
    label: String,
    selection_mode: SelectionMode,
    selection_behavior: SelectionBehavior,
    checkboxes: bool,
    propagation: bool,
    actions: bool,
    current: Option<String>,
    current_mark: CurrentMark,
    selected_mark: SelectedMark,
    expand_glyph: ExpandGlyph,
    size: Size,
    picker: bool,
    loading: bool,
    empty: Option<String>,
    filter: String,
    pending: BTreeSet<String>,
    errors: BTreeMap<String, String>,
    renamable: bool,
    virtualized: Option<bool>,
    max_height: Option<f32>,
    reveal: Option<(String, bool)>,
    menu: Option<MenuFn<'a>>,
    expansion_menu: bool,
    indent: Option<f32>,
    label_painter: std::cell::RefCell<Option<TreeLabelPainter<'a>>>,
}

impl<'a> Tree<'a> {
    /// A tree named `label`.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug, label: impl Into<String>) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            label: label.into(),
            selection_mode: SelectionMode::None,
            selection_behavior: SelectionBehavior::Toggle,
            checkboxes: false,
            propagation: false,
            actions: false,
            current: None,
            current_mark: CurrentMark::Tint,
            selected_mark: SelectedMark::Tint,
            expand_glyph: ExpandGlyph::Chevron,
            size: Size::Sm,
            picker: false,
            loading: false,
            empty: None,
            filter: String::new(),
            pending: BTreeSet::new(),
            errors: BTreeMap::new(),
            renamable: false,
            virtualized: None,
            max_height: None,
            reveal: None,
            menu: None,
            expansion_menu: true,
            indent: None,
            label_painter: std::cell::RefCell::new(None),
        }
    }

    /// None (the default), one row or many (RC-TREE-3.2).
    pub fn selection_mode(mut self, mode: SelectionMode) -> Self {
        self.selection_mode = mode;
        self
    }

    /// Whether a press toggles a row (the default) or replaces the selection (RC-TREE-3.3).
    pub fn selection_behavior(mut self, behavior: SelectionBehavior) -> Self {
        self.selection_behavior = behavior;
        self
    }

    /// Draws a selection checkbox in each row (RC-TREE-5.1).
    pub fn checkbox_selection(mut self, checkboxes: bool) -> Self {
        self.checkboxes = checkboxes;
        self
    }

    /// Selecting a row selects its descendants, and branches follow their children
    /// (RC-TREE-5.2).
    pub fn selection_propagation(mut self, propagation: bool) -> Self {
        self.propagation = propagation;
        self
    }

    /// Rows report activation in `action` (RC-TREE-3.3); otherwise pressing a branch toggles it.
    pub fn actions(mut self, actions: bool) -> Self {
        self.actions = actions;
        self
    }

    /// Marks the current row (RC-TREE-3.5).
    pub fn current(mut self, id: Option<&str>) -> Self {
        self.current = id.map(str::to_owned);
        self
    }

    /// How the current and selected rows are marked (RC-TREE-3.7).
    pub fn marks(mut self, current: CurrentMark, selected: SelectedMark) -> Self {
        self.current_mark = current;
        self.selected_mark = selected;
        self
    }

    /// Chevrons (the default) or plus and minus (RC-TREE-1.3).
    pub fn expand_glyph(mut self, glyph: ExpandGlyph) -> Self {
        self.expand_glyph = glyph;
        self
    }

    /// `Sm` (the default, 28 px rows), `Md` (32) or `Lg` (40) (RC-TREE-4.3).
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// A tree the reader picks one row from: unavailable rows grey out (RC-TREE-4.3).
    pub fn picker(mut self, picker: bool) -> Self {
        self.picker = picker;
        self
    }

    /// Marks the tree busy, with a loading row while it has no items (RC-TREE-4.1).
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// The notice of a tree without items (RC-TREE-4.2).
    pub fn empty_text(mut self, text: impl Into<String>) -> Self {
        self.empty = Some(text.into());
        self
    }

    /// Shows only the rows matching `text`, their ancestors and descendants (RC-TREE-6.1).
    pub fn filter(mut self, text: &str) -> Self {
        text.clone_into(&mut self.filter);
        self
    }

    /// Branches whose children are loading: a loading row shows under them (RC-TREE-2.2).
    pub fn pending(mut self, ids: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.pending = ids.into_iter().map(Into::into).collect();
        self
    }

    /// A branch whose load failed, with its message: shown with Retry (RC-TREE-2.4).
    pub fn load_error(mut self, id: impl Into<String>, message: impl Into<String>) -> Self {
        self.errors.insert(id.into(), message.into());
        self
    }

    /// F2 renames a row in place (RC-TREE-7.1).
    pub fn renamable(mut self, renamable: bool) -> Self {
        self.renamable = renamable;
        self
    }

    /// Forces virtualizing on or off; by default past 100 items (RC-TREE-4.5).
    pub fn virtualized(mut self, virtualized: Option<bool>) -> Self {
        self.virtualized = virtualized;
        self
    }

    /// Bounds the tree's height; it scrolls inside.
    pub fn max_height(mut self, height: f32) -> Self {
        self.max_height = Some(height);
        self
    }

    /// Scrolls the row `id` into view, and focuses it with `focus` (RC-TREE-9.1).
    pub fn reveal(mut self, id: impl Into<String>, focus: bool) -> Self {
        self.reveal = Some((id.into(), focus));
        self
    }

    /// Entries of each row's context menu, as (key, label) (RC-TREE-3.9).
    pub fn item_menu(self, menu: impl Fn(&TreeNode) -> Vec<(String, String)> + 'a) -> Self {
        self.item_menu_entries(move |node| {
            menu(node)
                .into_iter()
                .map(|(key, label)| MenuEntry::item(key, label).into())
                .collect()
        })
    }

    /// A row's context menu with glyphs, disabled commands, groups and submenus.
    /// Secondary click, Shift+F10 or the Menu key opens it. The chosen entry's id
    /// and the row id are reported in [`TreeResponse::menu_action`] (RC-TREE-3.9).
    pub fn item_menu_entries(mut self, menu: impl Fn(&TreeNode) -> Vec<MenuEntry> + 'a) -> Self {
        self.menu = Some(Box::new(menu));
        self
    }

    /// Whether every row's menu ends with Expand all and Collapse all while the tree has a
    /// branch; on by default, `false` leaves the menu to [`Tree::item_menu_entries`]
    /// (RC-TREE-3.10).
    pub fn expansion_menu(mut self, on: bool) -> Self {
        self.expansion_menu = on;
        self
    }

    /// The indent of one level; the `indent` token by default, also for one that is negative or
    /// not finite.
    pub fn indent(mut self, indent: f32) -> Self {
        self.indent = (indent.is_finite() && indent >= 0.0).then_some(indent);
        self
    }

    /// Draws each row's label (`renderLabel`): the painter gets the whole row and draws under
    /// the expand button, in place of the icon, label, new mark and meta (RC-TREE-1.4).
    pub fn label_painter(self, painter: TreeLabelPainter<'a>) -> Self {
        *self.label_painter.borrow_mut() = Some(painter);
        self
    }

    /// Paints a row's surface: the current row's tint, the selected row's fill, else the press
    /// and hover fills.
    fn paint_surface(
        &self,
        painter: &egui::Painter,
        row: &Response,
        theme: &Theme,
        marks: RowMarks,
    ) {
        let tokens = theme.tokens;
        let rect = row.rect;
        let corner = CornerRadius::from(tokens.radius);
        if marks.current && self.current_mark == CurrentMark::Tint {
            painter.rect_filled(rect, corner, theme.tint(theme.accent(), tokens.tint));
            painter.rect_stroke(
                rect,
                corner,
                Stroke::new(
                    1.0,
                    Theme::mix(Color32::TRANSPARENT, theme.accent(), tokens.tint_border),
                ),
                StrokeKind::Inside,
            );
        } else if marks.selected && self.selected_mark == SelectedMark::Tint {
            painter.rect_filled(rect, corner, theme.selected());
        } else if row.is_pointer_button_down_on() && !marks.disabled {
            painter.rect_filled(rect, corner, theme.pressed());
        } else if row.hovered() && !marks.disabled {
            painter.rect_filled(rect, corner, theme.hover());
        }
    }

    /// The expand button of an expandable row, 20 px, in `rect`: a press opens or closes the row
    /// and makes it the tab stop.
    fn expand_control(
        &self,
        ui: &Ui,
        pass: &mut Pass<'_, '_>,
        node: &TreeNode,
        (rect, expanded): (Rect, bool),
        painter: &egui::Painter,
    ) {
        let theme = Theme::of(ui);
        let id = pass.id.with(("row", &node.id)).with("expand");
        let sense = if node.disabled {
            Sense::hover()
        } else {
            Sense::CLICK
        };
        let expand = ui.interact(rect, id, sense);
        let verb = if expanded { "Collapse" } else { "Expand" };
        let name = node.text();
        crate::common::access::widget_info(&expand, &|| {
            WidgetInfo::labeled(Role::Button, !node.disabled, format!("{verb} {name}"))
        });
        if expand.hovered() && !node.disabled {
            painter.rect_filled(
                rect,
                CornerRadius::from(theme.tokens.radius_sm),
                theme.hover(),
            );
        }
        let glyph = match (self.expand_glyph, expanded) {
            (ExpandGlyph::Chevron, false) => Glyph::ChevronRight,
            (ExpandGlyph::Chevron, true) => Glyph::ChevronDown,
            (ExpandGlyph::PlusMinus, false) => Glyph::Plus,
            (ExpandGlyph::PlusMinus, true) => Glyph::Minus,
        };
        glyph.paint(painter, rect.shrink(3.0), theme.muted());
        if expand.clicked() {
            pass.toggle_expanded(&node.id, !expanded);
            // The press took focus from the row that had it, maybe one it hides.
            pass.memory.stop = Some(node.id.clone());
            pass.memory.pending_focus = Some(node.id.clone());
            ui.ctx().request_repaint();
        }
    }

    /// Paints the state marks a row reserves room for at `at` (RC-TREE-3.7): the current first,
    /// then the selected. Gives the width they take.
    fn paint_state_marks(
        &self,
        painter: &egui::Painter,
        at: egui::Pos2,
        theme: &Theme,
        (current, selected): (bool, bool),
    ) -> f32 {
        let marks = [
            (
                matches!(self.current_mark, CurrentMark::Dot | CurrentMark::Caret),
                current,
                self.current_mark == CurrentMark::Caret,
                theme.accent(),
            ),
            (
                matches!(self.selected_mark, SelectedMark::Dot | SelectedMark::Caret),
                selected,
                self.selected_mark == SelectedMark::Caret,
                theme.muted(),
            ),
        ];
        let mut x = at.x;
        for (reserved, on, caret, color) in marks {
            if !reserved {
                continue;
            }
            if on {
                paint_mark(painter, pos2(x + 3.0, at.y), caret, color);
            }
            x += 6.0 + 2.0; // 6 px mark, 2 px gap
        }
        if x > at.x { x - at.x + 2.0 } else { 0.0 }
    }

    fn indent_of(&self, theme: &Theme) -> f32 {
        self.indent.unwrap_or(theme.tokens.indent)
    }

    fn row_height(&self) -> f32 {
        match self.size {
            Size::Xs | Size::Sm => 28.0,
            Size::Md => 32.0,
            Size::Lg => 40.0,
        }
    }

    fn selects(&self) -> bool {
        self.selection_mode != SelectionMode::None
    }

    /// Shows the tree of `nodes`, keeping expansion and selection in `state`; `actions` draws a
    /// row's trailing controls.
    pub fn show(
        self,
        ui: &mut Ui,
        nodes: &[TreeNode],
        state: &mut TreeState,
        mut actions: impl FnMut(&mut Ui, &TreeNode),
    ) -> TreeResponse {
        self.show_dyn(ui, nodes, state, &mut actions)
    }

    /// [`Tree::show`]'s body, compiled once for every caller's `actions`.
    fn show_dyn(
        self,
        ui: &mut Ui,
        nodes: &[TreeNode],
        state: &mut TreeState,
        actions: &mut dyn FnMut(&mut Ui, &TreeNode),
    ) -> TreeResponse {
        let id = ui.make_persistent_id(self.id_salt);
        let mut memory: TreeMemory = ui.data(|data| data.get_temp(id)).unwrap_or_default();
        let visits = preorder(nodes);
        // Forget requests for branches that left (RC-TREE-2.4).
        if !memory.requested.is_empty() {
            let loaded: std::collections::HashSet<&str> =
                visits.iter().map(|visit| visit.node.id.as_str()).collect();
            memory
                .requested
                .retain(|requested| loaded.contains(requested.as_str()));
        }
        // The filter opens the ancestors of its matches; its own expansion ends with the query.
        let filter = self.filter.trim().to_owned();
        // Matched once while the filter and the nodes' texts stay the same.
        let matched = (!filter.is_empty())
            .then(|| {
                let inputs = (&filter, Filtered(&visits));
                memo(ui.ctx(), id.with("shown"), &inputs, || {
                    filter_shown(&visits, &filter).map(|shown| {
                        Arc::new(FilterMatch {
                            shown,
                            ancestors: match_ancestors(&visits, &filter),
                        })
                    })
                })
            })
            .flatten();
        memory.follow_filter(&filter, matched.as_ref());
        let shown = matched.as_deref().map(|matched| &matched.shown);
        // Children that loaded under a selected branch arrive selected (RC-TREE-5.2).
        let arrived = self.propagates() && model::select_descendants(&visits, &mut state.selected);
        let mut response = TreeResponse {
            response: ui.interact(Rect::NOTHING, id, Sense::hover()),
            action: None,
            expanded_changed: false,
            selection_changed: arrived,
            load: Vec::new(),
            renamed: None,
            menu_action: None,
            reveal: None,
            focused: None,
        };
        let lines = self.lines(&visits, shown, state, &memory);
        let rows: Vec<usize> = lines
            .iter()
            .filter_map(|line| match line {
                Line::Row { visit, .. } => Some(*visit),
                Line::Heading(_) | Line::Loader { .. } => None,
            })
            .collect();
        let usable = |visit: usize| visits.get(visit).is_some_and(|visit| !visit.node.disabled);
        memory.settle_rows(ui, id, &visits, &rows);
        let stop_index = memory
            .stop
            .as_ref()
            .and_then(|stop| {
                rows.iter()
                    .position(|row| visits.get(*row).is_some_and(|visit| &visit.node.id == stop))
            })
            .or_else(|| {
                self.current.as_ref().and_then(|current| {
                    rows.iter().position(|row| {
                        visits
                            .get(*row)
                            .is_some_and(|visit| &visit.node.id == current)
                    })
                })
            })
            .or_else(|| rows.iter().position(|row| usable(*row)));
        let stop = stop_index
            .and_then(|index| rows.get(index))
            .and_then(|row| visits.get(*row))
            .map(|visit| visit.node.id.clone());
        let mixed = if self.propagates() {
            indeterminate(&visits, &state.selected)
        } else {
            BTreeSet::new()
        };
        let row_height = self.row_height();
        let virtualized = self
            .virtualized
            .unwrap_or(visits.len() > TREE_AUTO_VIRTUALIZE && !self.renamable);
        // Reveal (RC-TREE-9).
        let mut reveal_index = None;
        if let Some((target, focus)) = &self.reveal {
            response.reveal = Some(match lines
                .iter()
                .position(|line| matches!(line, Line::Row { visit, .. } if visits.get(*visit).is_some_and(|visit| &visit.node.id == target)))
            {
                Some(index) => {
                    reveal_index = Some(index);
                    if *focus {
                        memory.pending_focus = Some(target.clone());
                        memory.stop = Some(target.clone());
                        ui.ctx().request_repaint();
                    }
                    Ok(())
                }
                None => Err(miss(&visits, shown, target)),
            });
        }
        let pending_index = memory.pending_focus.as_ref().and_then(|pending| {
            lines
                .iter()
                .position(|line| matches!(line, Line::Row { visit, .. } if visits.get(*visit).is_some_and(|visit| &visit.node.id == pending)))
        });
        if let Some(stop) = &memory.stop
            && ui.memory(|m| m.has_focus(id.with(("row", stop))))
        {
            memory.typeahead.hold_space(ui, TYPEAHEAD_SECONDS);
        }
        let theme = Theme::of(ui);
        let mut focused_row: Option<usize> = None;
        let mut pass = Pass {
            id,
            memory: &mut memory,
            state,
            response: &mut response,
            focused: &mut focused_row,
            stop: stop.as_deref(),
            mixed: &mixed,
            shown,
            nodes,
            has_branches: self.expansion_menu && visits.iter().any(|visit| visit.node.expandable()),
        };
        let total = lines.len();
        let empty = nodes.is_empty();
        let mut draw = |ui: &mut Ui, pass: &mut Pass<'_, '_>| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if empty {
                self.empty_or_loading(ui);
                return;
            }
            let width = ui.available_width();
            let (area, _) =
                ui.allocate_exact_size(vec2(width, row_height * total as f32), Sense::hover());
            let clip = ui.clip_rect().expand(row_height * 4.0);
            for (index, line) in lines.iter().enumerate() {
                let rect = Rect::from_min_size(
                    pos2(area.min.x, area.min.y + row_height * index as f32),
                    vec2(width, row_height),
                );
                let keep = matches!(line, Line::Row { visit, .. } if visits.get(*visit).map(|visit| visit.node.id.as_str()) == pass.stop)
                    || pending_index == Some(index);
                if virtualized && !keep && !rect.intersects(clip) {
                    continue;
                }
                if reveal_index == Some(index) || pending_index == Some(index) {
                    ui.scroll_to_rect(rect, None);
                }
                match *line {
                    Line::Heading(ref label) => Self::heading(ui, pass.id, rect, label, &theme),
                    Line::Row { visit, expanded } => {
                        self.row(
                            ui, pass, &visits, &rows, visit, expanded, rect, &theme, actions,
                        );
                    }
                    Line::Loader { visit } => {
                        if let Some(visit) = visits.get(visit) {
                            self.loader(ui, pass, visit, rect);
                        }
                    }
                }
            }
        };
        // Bounded by its own height or its container's, the tree scrolls (RC-TREE-4.5).
        let mut area = ScrollArea::vertical()
            .id_salt(id.with("scroll"))
            .auto_shrink([false, true]);
        if let Some(height) = self.max_height.filter(|height| height.is_finite()) {
            area = area.max_height(height);
        }
        let outer = area.show_revealing(ui, |ui| draw(ui, &mut pass)).inner_rect;
        // Keys of the focused row (RC-TREE-3.1, 5.2, 6.2, 7.1).
        if let Some(focused) = *pass.focused {
            let view = outer.intersect(ui.clip_rect()).height();
            let page = (view / row_height).floor().max(1.0) as usize;
            self.keys(ui, &mut pass, &visits, &rows, focused, page);
        }
        memory.focused = focused_row
            .and_then(|focused| visits.get(focused))
            .map(|visit| visit.node.id.clone());
        let shown_row = |key: &String| {
            rows.iter()
                .any(|row| visits.get(*row).is_some_and(|visit| &visit.node.id == key))
        };
        if memory
            .pending_focus
            .as_ref()
            .is_some_and(|pending| !shown_row(pending))
        {
            memory.pending_focus = None;
        }
        response.focused = focused_row
            .and_then(|focused| visits.get(focused))
            .map(|visit| visit.node.id.clone());
        if let Some(focused) = focused_row
            && memory.pending_focus.is_none()
        {
            memory.stop = visits.get(focused).map(|visit| visit.node.id.clone());
        } else if !memory.stop.as_ref().is_some_and(shown_row) {
            memory.stop.clone_from(&stop);
        }
        response.response = ui.interact(outer, id, Sense::hover());
        let label = self.label.clone();
        let multiple = self.selection_mode == SelectionMode::Multiple;
        let busy = self.loading && !empty;
        crate::common::access::accesskit_node(ui.ctx(), id, &mut |node| {
            node.set_role(Role::Tree);
            node.set_label(label.as_str());
            if multiple {
                node.set_multiselectable();
            }
            if busy {
                node.set_busy();
            }
        });
        ui.data_mut(|data| data.insert_temp(id, memory));
        response
    }

    /// The lines the tree draws: section headings, rows and loading rows, in reading order.
    fn lines(
        &self,
        visits: &[Visit<'_>],
        shown: Option<&BTreeSet<usize>>,
        state: &TreeState,
        memory: &TreeMemory,
    ) -> Vec<Line> {
        let expanded_set = if shown.is_some() {
            &memory.filter_expanded
        } else {
            &state.expanded
        };
        let (loose, groups) = sections(visits);
        let mut lines = Vec::new();
        let push_tree = |top: usize, lines: &mut Vec<Line>| {
            // Depth-first over shown, expanded rows from `top`.
            let mut stack = vec![top];
            while let Some(index) = stack.pop() {
                if shown.is_some_and(|shown| !shown.contains(&index)) {
                    continue;
                }
                let Some(node) = visits.get(index).map(|visit| visit.node) else {
                    continue;
                };
                // The reader cannot open a disabled branch, but the owner and the filter can.
                let expanded = node.expandable() && expanded_set.contains(&node.id);
                lines.push(Line::Row {
                    visit: index,
                    expanded,
                });
                if expanded {
                    // A branch already asked for that has no children loaded none (RC-TREE-2.2).
                    if (node.children.is_empty() && !memory.requested.contains(&node.id))
                        || self.pending.contains(&node.id)
                        || self.errors.contains_key(&node.id)
                    {
                        lines.push(Line::Loader { visit: index });
                    }
                    // Pushed in reverse so the first child pops first.
                    let first = stack.len();
                    stack.extend(model::children(visits, index));
                    if let Some(children) = stack.get_mut(first..) {
                        children.reverse();
                    }
                }
            }
        };
        for top in loose {
            push_tree(top, &mut lines);
        }
        for (_, label, items) in &groups {
            let before = lines.len();
            lines.push(Line::Heading(label.clone()));
            for top in items {
                push_tree(*top, &mut lines);
            }
            if lines.len() == before + 1 {
                lines.pop();
            }
        }
        lines
    }

    fn empty_or_loading(&self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.add_space(6.0); // .ui-tree__empty padding-inline: 6px
            if self.loading {
                EmptyState::new("Loading")
                    .variant(EmptyVariant::Loading)
                    .size(Size::Sm)
                    .show(ui, |_| {});
            } else if let Some(empty) = &self.empty {
                EmptyState::new(empty.as_str())
                    .size(Size::Sm)
                    .show(ui, |_| {});
            }
        });
    }

    fn heading(ui: &Ui, tree: Id, rect: Rect, label: &str, theme: &Theme) {
        // .ui-tree__section-header: padding 8px 6px 2px, xs strong muted, aligned to the end.
        let text = galley(
            ui,
            label,
            theme.font(theme.tokens.font_size_xs, Weight::Strong),
        );
        ui.painter().galley(
            pos2(rect.min.x + 6.0, rect.max.y - 2.0 - text.size().y),
            text,
            theme.muted(),
        );
        let heading = ui.interact(rect, tree.with(("heading", label)), Sense::hover());
        crate::common::access::widget_info(&heading, &|| {
            WidgetInfo::labeled(Role::RowHeader, true, label)
        });
    }

    fn loader(&self, ui: &mut Ui, pass: &mut Pass<'_, '_>, visit: &Visit<'_>, rect: Rect) {
        let indent = (visit.level as f32 - 1.0) * self.indent_of(&Theme::of(ui)) + 24.0; // .ui-tree__loader
        let inner = Rect::from_min_max(pos2(rect.min.x + indent, rect.min.y), rect.max);
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(inner)
                .id_salt(("loader", &visit.node.id))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        let id = &visit.node.id;
        if let Some(message) = self.errors.get(id) {
            let shown = InlineError::new(message.as_str()).retry().show(&mut child);
            if shown.retry {
                pass.response.load.push((id.clone(), LoadReason::Retry));
            }
        } else {
            EmptyState::new("Loading")
                .variant(EmptyVariant::Loading)
                .size(Size::Sm)
                .show(&mut child, |_| {});
            if !self.pending.contains(id) && pass.memory.requested.insert(id.clone()) {
                pass.response.load.push((id.clone(), LoadReason::Initial));
            }
        }
    }

    #[expect(clippy::too_many_arguments, reason = "one row's anatomy in order")]
    fn row(
        &self,
        ui: &mut Ui,
        pass: &mut Pass<'_, '_>,
        visits: &[Visit<'_>],
        rows: &[usize],
        index: usize,
        expanded: bool,
        rect: Rect,
        theme: &Theme,
        actions: &mut dyn FnMut(&mut Ui, &TreeNode),
    ) {
        let Some(visit) = visits.get(index) else {
            return;
        };
        let node = visit.node;
        let tokens = theme.tokens;
        let row_id = pass.id.with(("row", &node.id));
        let is_stop = pass.stop == Some(node.id.as_str());
        let sense = if node.disabled && !is_stop {
            Sense::hover()
        } else if is_stop {
            Sense::click()
        } else {
            Sense::CLICK
        };
        let row = ui.interact(rect, row_id, sense);
        pass.follow_row_focus(ui, &row, node, is_stop, index);
        let selected = pass.state.selected.contains(&node.id);
        let current = self.current.as_deref() == Some(node.id.as_str());
        let expandable = node.expandable();
        let name = node.text();
        let selects = self.selects();
        crate::common::access::widget_info(&row, &|| {
            WidgetInfo::labeled(Role::TreeItem, !node.disabled, name)
        });
        let level = visit.level;
        let is_new = node.new;
        let link = node.link;
        crate::common::access::accesskit_node(ui.ctx(), row.id, &mut |builder| {
            builder.set_level(level);
            if selects {
                builder.set_selected(selected);
            }
            if expandable {
                builder.set_expanded(expanded);
            }
            if current {
                builder.set_aria_current(if link {
                    egui::accesskit::AriaCurrent::Page
                } else {
                    egui::accesskit::AriaCurrent::True
                });
            }
            if is_new {
                builder.set_description("New");
            }
        });
        // Paint the row's surface.
        let corner = CornerRadius::from(tokens.radius);
        let painter = ui.painter().clone();
        let opacity = if node.disabled && self.picker {
            tokens.disabled_opacity
        } else {
            1.0
        };
        let marks = RowMarks {
            current,
            selected,
            disabled: node.disabled,
        };
        self.paint_surface(&painter, &row, theme, marks);
        // Anatomy, start to end (RC-TREE-1.2).
        let mut x = rect.min.x + (level as f32 - 1.0) * self.indent_of(theme); // padding-inline-start
        let custom = self.label_painter.borrow_mut().as_mut().map(|paint| {
            paint(
                ui,
                node,
                TreeRowLabel {
                    rect,
                    level,
                    indent: self.indent_of(theme),
                    expanded,
                },
            );
        });
        let center = rect.center().y;
        let text_color = if node.disabled && !self.picker {
            theme.disabled(theme.text())
        } else {
            Theme::mix(Color32::TRANSPARENT, theme.text(), opacity)
        };
        // Expand button or spacer, 20 px.
        let expand_rect = Rect::from_min_size(pos2(x, center - 10.0), vec2(20.0, 20.0));
        if expandable {
            self.expand_control(ui, pass, node, (expand_rect, expanded), &painter);
        }
        x += 20.0 + 4.0; // .ui-tree__item gap: 4px
        // Checkbox (RC-TREE-5.1).
        if self.checkboxes && selects {
            let side = tokens.mark_size_sm;
            let mark = Rect::from_min_size(pos2(x, center - side / 2.0), vec2(side, side));
            let check = ui.interact(
                mark.expand(2.0),
                row_id.with("check"),
                if node.disabled {
                    Sense::hover()
                } else {
                    Sense::CLICK
                },
            );
            let indeterminate = pass.mixed.contains(&node.id);
            crate::common::access::widget_info(&check, &|| {
                WidgetInfo::selected(
                    Role::CheckBox,
                    !node.disabled,
                    selected,
                    format!("Select {name}"),
                )
            });
            if check.clicked() {
                self.toggle_selected(pass, &node.id);
            }
            paint_checkbox_mark(
                ui,
                mark,
                CheckMark {
                    checked: selected,
                    indeterminate,
                    hovered: check.hovered(),
                    enabled: !node.disabled,
                    ..CheckMark::default()
                },
                theme,
            );
            x += side + 4.0;
        }
        x += self.paint_state_marks(&painter, pos2(x, center), theme, (current, selected));
        if let Some(icon) = node.icon
            && custom.is_none()
        {
            let side = tokens.icon_size_sm;
            icon.paint(
                &painter,
                Rect::from_min_size(pos2(x, center - side / 2.0), vec2(side, side)),
                text_color,
            );
            x += side + 4.0;
        }
        // Trailing actions, measured last frame.
        let trail_key = row_id.with("trail");
        let trail_width: f32 = ui.data(|data| data.get_temp(trail_key)).unwrap_or(0.0);
        let right = rect.max.x - 6.0; // padding-inline-end: 6px
        let trail_rect = Rect::from_min_max(
            pos2(right - trail_width, rect.min.y),
            pos2(right, rect.max.y),
        );
        // The controls lay out from where they ended last frame; the first frame measures them.
        let mut trail = ui.new_child(
            UiBuilder::new()
                .id_salt(trail_key)
                .max_rect(Rect::from_min_max(
                    pos2(trail_rect.min.x, rect.min.y),
                    pos2(trail_rect.min.x + 1000.0, rect.max.y),
                ))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        trail.spacing_mut().item_spacing.x = 2.0; // .ui-tree__actions gap: 2px
        actions(&mut trail, node);
        let used = trail.min_rect().width();
        let measured = if used > 0.5 { used } else { 0.0 };
        let reason = "a tree row's trailing width";
        crate::common::keep_size(ui, trail_key, trail_width, measured, reason);
        if custom.is_none() {
            let text_right = right - trail_width - if trail_width > 0.0 { 4.0 } else { 0.0 };
            // The label takes priority. Reserve only the fixed mark and controls.
            let painter = painter.with_clip_rect(Rect::from_min_max(
                pos2(x, rect.min.y),
                pos2(text_right.max(x), rect.max.y),
            ));
            let new_width = if node.new { 6.0 + 4.0 } else { 0.0 };
            // Label, or the rename field (RC-TREE-7).
            let renaming = pass
                .memory
                .rename
                .as_ref()
                .is_some_and(|rename| rename.id == node.id);
            let label_rect = Rect::from_min_max(
                pos2(x, rect.min.y),
                pos2((text_right - new_width).max(x), rect.max.y),
            );
            let mut label_end = if renaming {
                Self::rename_field(ui, pass, node, label_rect, row_id);
                label_rect.max.x
            } else {
                let weight = if current && self.current_mark == CurrentMark::Bold {
                    Weight::Strong
                } else {
                    Weight::Regular
                };
                let text = WidgetText::from(node.label.as_str()).into_galley(
                    ui,
                    Some(TextWrapMode::Truncate),
                    label_rect.width(),
                    FontSelection::FontId(theme.font(tokens.font_size_md, weight)),
                );
                let top = center - text.size().y / 2.0;
                let width = text.size().x;
                painter.galley(pos2(x, top), text, text_color);
                if current && self.current_mark == CurrentMark::Underline {
                    let y = top + theme.tokens.font_size_md + 3.0; // text-underline-offset: 3px
                    painter.hline(x..=x + width, y, Stroke::new(1.0, text_color));
                }
                x + width
            };
            if node.new {
                paint_mark(
                    &painter,
                    pos2(label_end + 4.0 + 3.0, center),
                    false,
                    tokens.success.color(),
                );
                label_end += new_width;
            }
            let meta_left = label_end + 4.0;
            if let Some(meta) = node.meta.as_deref()
                && !meta.is_empty()
                && meta_left < text_right
            {
                let room = text_right - meta_left;
                let text = WidgetText::from(meta).into_galley(
                    ui,
                    Some(TextWrapMode::Truncate),
                    room,
                    FontSelection::FontId(theme.font(tokens.font_size_sm, Weight::Regular)),
                );
                // Even an ellipsis can be wider than the remaining space.
                if text.size().x <= room {
                    painter.galley(
                        pos2(meta_left, center - text.size().y / 2.0),
                        text,
                        theme.muted(),
                    );
                }
            }
        }
        if focus_visible(&row) {
            paint_focus_inset(&painter, rect, corner, theme);
        }
        // Presses (RC-TREE-2.1, 3.2, 3.3). egui also reports Enter and Space on the focused row as
        // clicks; they are keys, handled once every row is drawn.
        let keyed = row.has_focus()
            && ui.input(|input| input.key_pressed(Key::Enter) || input.key_pressed(Key::Space));
        if !node.disabled && row.clicked() && !keyed {
            if is_stop {
                ui.memory_mut(|m| m.request_focus(row_id));
            } else {
                pass.memory.stop = Some(node.id.clone());
                pass.memory.pending_focus = Some(node.id.clone());
                ui.ctx().request_repaint();
            }
            self.press(ui, pass, visits, rows, index, expanded);
        }
        if !node.disabled && row.double_clicked() && self.replaces() && self.actions {
            pass.response.action = Some(node.id.clone());
        }
        self.row_menu(ui, pass, node, &row);
    }

    // A context action targets the row without activating it or replacing a selection.
    fn row_menu(&self, ui: &Ui, pass: &mut Pass<'_, '_>, node: &TreeNode, row: &Response) {
        if (self.menu.is_none() && !pass.has_branches) || node.disabled {
            return;
        }
        let open_keys = context_menu_shortcut(row, row.has_focus());
        let secondary = row.secondary_clicked();
        let keyed = open_keys
            || (!secondary && egui::Popup::is_id_open(ui.ctx(), keyed_context_menu_id(row)));
        let popup = if keyed {
            keyed_context_menu_id(row)
        } else {
            egui::Popup::default_response_id(row)
        };
        let opening = open_keys || secondary;
        if !opening && !egui::Popup::is_id_open(ui.ctx(), popup) {
            return;
        }
        let mut entries = self
            .menu
            .as_ref()
            .map(|menu| menu(node))
            .unwrap_or_default();
        if pass.has_branches {
            pass.push_expansion_entries(&mut entries);
        }
        if entries.is_empty() {
            egui::Popup::close_id(ui.ctx(), popup);
            return;
        }
        if opening {
            // Also keeps a virtualized row around while its popup has focus.
            pass.memory.stop = Some(node.id.clone());
            *pass.focused = None;
        }
        // Read first: the menu takes the key that closes it.
        let escape = ui.input(|input| input.key_pressed(Key::Escape));
        let content = |menu: &mut crate::Menu<'_>| show_entries_with_focus(menu, &entries, opening);
        let chosen = if keyed {
            keyed_context_menu(row, open_keys, content)
        } else {
            pointer_context_menu(row, content)
        }
        .flatten();
        if chosen.is_some() || escape {
            egui::Popup::close_id(ui.ctx(), popup);
            pass.memory.stop = Some(node.id.clone());
            pass.memory.pending_focus = Some(node.id.clone());
            ui.ctx().request_repaint();
        }
        if let Some(key) = chosen
            && !pass.run_expansion_entry(&key)
        {
            pass.response.menu_action = Some((node.id.clone(), key));
        }
    }

    fn replaces(&self) -> bool {
        self.selects() && self.selection_behavior == SelectionBehavior::Replace
    }

    fn propagates(&self) -> bool {
        self.propagation && self.selection_mode == SelectionMode::Multiple
    }

    /// Selects the row at `index` alone, or with `shift` the rows from the anchor to it.
    fn replace_selected(
        &self,
        pass: &mut Pass<'_, '_>,
        visits: &[Visit<'_>],
        rows: &[usize],
        index: usize,
        shift: bool,
    ) {
        let Some(id) = visits.get(index).map(|visit| &visit.node.id) else {
            return;
        };
        let place = |id: &String| {
            rows.iter()
                .position(|row| visits.get(*row).is_some_and(|visit| visit.node.id == *id))
        };
        let from = (shift && self.selection_mode == SelectionMode::Multiple)
            .then(|| pass.memory.anchor.as_ref().and_then(place))
            .flatten();
        let next: BTreeSet<String> = if let (Some(from), Some(to)) = (from, place(id)) {
            let mut range: BTreeSet<String> = rows
                .get(from.min(to)..=from.max(to))
                .unwrap_or_default()
                .iter()
                .filter_map(|row| visits.get(*row))
                .map(|visit| visit.node)
                .filter(|node| !node.disabled)
                .map(|node| node.id.clone())
                .collect();
            if self.propagates() {
                model::select_descendants(visits, &mut range);
                model::settle_branches(visits, &mut range);
            }
            range
        } else {
            pass.memory.anchor = Some(id.clone());
            let mut one = BTreeSet::from([id.clone()]);
            if self.propagates() {
                propagate(pass.nodes, &mut one, id, true);
            }
            one
        };
        if pass.state.selected != next {
            pass.state.selected = next;
            pass.response.selection_changed = true;
        }
    }

    fn press(
        &self,
        ui: &Ui,
        pass: &mut Pass<'_, '_>,
        visits: &[Visit<'_>],
        rows: &[usize],
        index: usize,
        expanded: bool,
    ) {
        let Some(node) = visits.get(index).map(|visit| visit.node) else {
            return;
        };
        if self.selects() && self.replaces() {
            let modifiers = ui.input(|input| input.modifiers);
            if modifiers.command && self.selection_mode == SelectionMode::Multiple {
                self.toggle_selected(pass, &node.id);
            } else {
                self.replace_selected(pass, visits, rows, index, modifiers.shift);
            }
        } else if self.selects() && !self.actions {
            self.toggle_selected(pass, &node.id);
        } else if self.actions || node.link {
            pass.response.action = Some(node.id.clone());
        } else if node.expandable() {
            pass.toggle_expanded(&node.id, !expanded);
        }
    }

    fn toggle_selected(&self, pass: &mut Pass<'_, '_>, id: &str) {
        let on = !pass.state.selected.contains(id);
        pass.memory.anchor = Some(id.to_owned());
        match self.selection_mode {
            SelectionMode::None => return,
            SelectionMode::Single => {
                pass.state.selected.clear();
                if on {
                    pass.state.selected.insert(id.to_owned());
                }
            }
            SelectionMode::Multiple if self.propagation => {
                propagate(pass.nodes, &mut pass.state.selected, id, on);
            }
            SelectionMode::Multiple => {
                if on {
                    pass.state.selected.insert(id.to_owned());
                } else {
                    pass.state.selected.remove(id);
                }
            }
        }
        pass.response.selection_changed = true;
    }

    fn rename_field(ui: &mut Ui, pass: &mut Pass<'_, '_>, node: &TreeNode, rect: Rect, row_id: Id) {
        let theme = Theme::of(ui);
        let Some(rename) = pass.memory.rename.as_mut() else {
            return;
        };
        let field_rect =
            Rect::from_center_size(rect.center(), vec2(rect.width(), rect.height() - 6.0));
        let edit_id = row_id.with("rename");
        let mut child = ui.new_child(UiBuilder::new().max_rect(field_rect));
        crate::common::typing::settle_composition(ui.ctx(), edit_id);
        crate::common::typing::before_edit(ui, edit_id, &rename.draft);
        let output = egui::TextEdit::singleline(&mut rename.draft)
            .id(edit_id)
            .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(4, 1)))
            .background_color(theme.canvas())
            .desired_width(field_rect.width())
            .return_key(None)
            .show(&mut child);
        ui.painter().rect_stroke(
            field_rect,
            CornerRadius::from(theme.tokens.radius_sm),
            Stroke::new(1.0, theme.accent()),
            StrokeKind::Inside,
        );
        crate::common::access::widget_info(&output.response, &|| {
            WidgetInfo::labeled(Role::TextInput, true, "Rename")
        });
        if !rename.focused {
            rename.focused = true;
            ui.memory_mut(|m| m.request_focus(edit_id));
            // The name opens selected, so typing replaces it (RC-TREE-7.1).
            let mut edit = egui::text_edit::TextEditState::default();
            edit.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(0),
                CCursor::new(rename.draft.chars().count()),
            )));
            edit.store(ui.ctx(), edit_id);
            return;
        }
        let (enter, escape) = ui.input_mut(|input| {
            (
                input.consume_key(Modifiers::NONE, Key::Enter),
                input.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        let has_focus = output.response.has_focus();
        if escape {
            pass.memory.rename = None;
            ui.memory_mut(|m| m.request_focus(row_id));
        } else if enter || (!has_focus && output.response.lost_focus()) {
            let name = rename.draft.trim().to_owned();
            if !name.is_empty() && name != node.text() {
                pass.response.renamed = Some((node.id.clone(), name));
            }
            pass.memory.rename = None;
            if enter {
                ui.memory_mut(|m| m.request_focus(row_id));
            }
        }
    }

    /// Keys on the focused row.
    fn keys(
        &self,
        ui: &Ui,
        pass: &mut Pass<'_, '_>,
        visits: &[Visit<'_>],
        rows: &[usize],
        focused: usize,
        page: usize,
    ) {
        let Some(node) = visits.get(focused).map(|visit| visit.node) else {
            return;
        };
        let row_id = pass.id.with(("row", &node.id));
        crate::fit::hold_arrows_of(ui, row_id);
        let place = rows.iter().position(|row| *row == focused).unwrap_or(0);
        let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        // With Ctrl or Cmd they move focus alone (RC-TREE-3.2).
        let moves =
            |key| pressed(key) || ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, key));
        let expanded = pass.expanded_set().contains(&node.id);
        // Disabled rows are passed over.
        let usable = |place: usize| {
            rows.get(place)
                .and_then(|row| visits.get(*row))
                .is_some_and(|visit| !visit.node.disabled)
        };
        let to = |step| {
            step_target(step, place, rows.len(), usable).and_then(|place| rows.get(place).copied())
        };
        let mut target = None;
        let paged = [(Key::PageDown, true), (Key::PageUp, false)]
            .into_iter()
            .find(|(key, _)| moves(*key));
        if moves(Key::ArrowDown) {
            target = to(Step::Next);
        } else if moves(Key::ArrowUp) {
            target = to(Step::Previous);
        } else if moves(Key::Home) {
            target = to(Step::First);
        } else if moves(Key::End) {
            target = to(Step::Last);
        } else if let Some((_, down)) = paged {
            target = page_target(down, place, page, rows.len(), usable)
                .and_then(|place| rows.get(place).copied());
        } else if pressed(Key::ArrowRight) {
            if node.expandable() && !node.disabled {
                if expanded {
                    target = rows
                        .get(place + 1..)
                        .unwrap_or_default()
                        .iter()
                        .copied()
                        .find(|next| {
                            visits.get(*next).is_some_and(|next| {
                                next.parent == Some(focused) && !next.node.disabled
                            })
                        });
                } else {
                    pass.toggle_expanded(&node.id, true);
                }
            }
        } else if pressed(Key::ArrowLeft) {
            if node.expandable() && expanded && !node.disabled {
                pass.toggle_expanded(&node.id, false);
            } else {
                let parent = |at: usize| visits.get(at).and_then(|visit| visit.parent);
                target = std::iter::successors(parent(focused), |up| parent(*up))
                    .find(|up| visits.get(*up).is_some_and(|up| !up.node.disabled));
            }
        } else if pressed(Key::Enter) && !node.disabled {
            if self.actions || node.link {
                pass.response.action = Some(node.id.clone());
            } else if self.replaces() {
                self.replace_selected(pass, visits, rows, focused, false);
            } else if self.selects() {
                self.toggle_selected(pass, &node.id);
            } else if node.expandable() {
                pass.toggle_expanded(&node.id, !expanded);
            }
        } else if pressed(Key::Space) && !node.disabled && self.selects() {
            self.toggle_selected(pass, &node.id);
        } else if pressed(Key::F2) && self.renamable && !node.disabled {
            pass.memory.rename = Some(Rename {
                id: node.id.clone(),
                draft: node.text().to_owned(),
                focused: false,
            });
        } else if ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::A))
            && self.selection_mode == SelectionMode::Multiple
        {
            // Every loaded row that is not disabled, open or not; under a filter only those it
            // shows, and each branch then follows its children (RC-TREE-6.2).
            for (index, visit) in visits.iter().enumerate() {
                if !visit.node.disabled && pass.shown.is_none_or(|shown| shown.contains(&index)) {
                    pass.state.selected.insert(visit.node.id.clone());
                }
            }
            if self.propagates() {
                model::settle_branches(visits, &mut pass.state.selected);
            }
            pass.response.selection_changed = true;
        } else if let Some(found) = Self::type_ahead(ui, pass, visits, rows, place) {
            target = Some(found);
        }
        if let Some(target) = target {
            let modifiers = ui.input(|input| input.modifiers);
            if self.replaces() && !modifiers.command {
                self.replace_selected(pass, visits, rows, target, modifiers.shift);
            }
            let Some(target_id) = visits.get(target).map(|visit| visit.node.id.clone()) else {
                return;
            };
            pass.memory.stop = Some(target_id.clone());
            pass.memory.pending_focus = Some(target_id);
            ui.ctx().request_repaint();
        }
    }

    fn type_ahead(
        ui: &Ui,
        pass: &mut Pass<'_, '_>,
        visits: &[Visit<'_>],
        rows: &[usize],
        place: usize,
    ) -> Option<usize> {
        if pass.memory.rename.is_some() {
            return None;
        }
        pass.memory
            .typeahead
            .step(
                ui,
                TYPEAHEAD_SECONDS,
                TypeaheadFold::Lowercase,
                place,
                rows.len(),
                |index| {
                    let node = visits.get(*rows.get(index)?)?.node;
                    (!node.disabled).then(|| node.text())
                },
            )
            .and_then(|index| rows.get(index).copied())
    }
}

/// Why `target` has no shown row (RC-TREE-9.2).
fn miss(visits: &[Visit<'_>], shown: Option<&BTreeSet<usize>>, target: &str) -> RevealMiss {
    match visits.iter().position(|visit| visit.node.id == target) {
        None => RevealMiss::Missing,
        Some(index) if shown.is_some_and(|shown| !shown.contains(&index)) => RevealMiss::Filtered,
        Some(_) => RevealMiss::Collapsed,
    }
}

/// A 6 px dot, or a 5 px caret pointing to the end, centered on `center`.
fn paint_mark(painter: &egui::Painter, center: egui::Pos2, caret: bool, color: Color32) {
    if caret {
        let points = vec![
            center + vec2(-2.5, -4.0),
            center + vec2(2.5, 0.0),
            center + vec2(-2.5, 4.0),
        ];
        painter.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
    } else {
        painter.circle_filled(center, 3.0, color);
    }
}

/// What a frame's rows share.
/// The states a tree row shows.
#[derive(Clone, Copy)]
struct RowMarks {
    current: bool,
    selected: bool,
    disabled: bool,
}

struct Pass<'p, 'n> {
    id: Id,
    memory: &'p mut TreeMemory,
    state: &'p mut TreeState,
    response: &'p mut TreeResponse,
    focused: &'p mut Option<usize>,
    stop: Option<&'p str>,
    mixed: &'p BTreeSet<String>,
    /// The visits the filter shows, while there is one.
    shown: Option<&'p BTreeSet<usize>>,
    nodes: &'n [TreeNode],
    /// Whether the rows' menus offer Expand all and Collapse all (RC-TREE-3.10).
    has_branches: bool,
}

impl TreeMemory {
    /// Opens the ancestors of the filter's matches, also of those that arrive later, once each: a
    /// row the reader closes stays closed. Another query starts again (RC-TREE-6.1).
    fn follow_filter(&mut self, filter: &str, matched: Option<&Arc<FilterMatch>>) {
        let Some(matched) = matched else {
            self.filter = None;
            self.filter_expanded.clear();
            self.filter_opened.clear();
            self.filter_match = None;
            return;
        };
        if self.filter.as_deref() != Some(filter) {
            self.filter = Some(filter.to_owned());
            self.filter_expanded.clear();
            self.filter_opened.clear();
            self.filter_match = None;
        }
        if self
            .filter_match
            .as_ref()
            .is_some_and(|last| Arc::ptr_eq(last, matched))
        {
            return;
        }
        for id in &matched.ancestors {
            if self.filter_opened.insert(id.clone()) {
                self.filter_expanded.insert(id.clone());
            }
        }
        self.filter_match = Some(Arc::clone(matched));
    }

    /// Takes in the rows now shown. When the tab stop's row is gone, the stop moves to its closest
    /// shown ancestor, or when the row was removed to the nearest row left, with focus when the
    /// row had it (RC-TREE-3.1).
    fn settle_rows(&mut self, ui: &Ui, tree: Id, visits: &[Visit<'_>], rows: &[usize]) {
        let shown: Vec<&String> = rows
            .iter()
            .filter_map(|row| visits.get(*row))
            .map(|visit| &visit.node.id)
            .collect();
        let lost = self.stop.take_if(|stop| !shown.contains(&&*stop));
        if let Some(lost) = lost {
            let places: HashMap<&str, usize> = shown
                .iter()
                .enumerate()
                .map(|(place, id)| (id.as_str(), place))
                .collect();
            let place = |id: &String| places.get(id.as_str()).copied();
            let usable = |place: usize| {
                rows.get(place)
                    .and_then(|row| visits.get(*row))
                    .is_some_and(|visit| !visit.node.disabled)
            };
            let hidden = visits.iter().find(|visit| visit.node.id == lost);
            let parent = |at: usize| visits.get(at).and_then(|visit| visit.parent);
            let next = hidden
                .and_then(|hidden| {
                    std::iter::successors(hidden.parent, |up| parent(*up))
                        .filter_map(|up| visits.get(up).and_then(|up| place(&up.node.id)))
                        .find(|place| usable(*place))
                })
                .or_else(|| nearest_remaining_by(&self.order, &lost, shown.len(), place, usable))
                .and_then(|place| shown.get(place))
                .map(|id| (*id).clone());
            let row_id = tree.with(("row", &lost));
            let had_focus = (self.focused.as_ref() == Some(&lost) && focus_is_free(ui, row_id))
                || (self.rename.as_ref().is_some_and(|rename| rename.id == lost)
                    && focus_is_free(ui, row_id.with("rename")));
            if had_focus {
                self.pending_focus.clone_from(&next);
            }
            self.stop = next;
        }
        // A rename ends with its row (RC-TREE-7.1).
        self.rename.take_if(|rename| !shown.contains(&&rename.id));
        if self.order.len() != shown.len()
            || self.order.iter().zip(&shown).any(|(id, row)| id != *row)
        {
            self.order = Arc::new(shown.iter().map(|id| (*id).clone()).collect());
        }
    }
}

impl Pass<'_, '_> {
    /// Follows focus to and from a row: a row whose focus was asked for takes it once it is the
    /// tab stop, and assistive technology may focus any row, which becomes the tab stop.
    fn follow_row_focus(
        &mut self,
        ui: &Ui,
        row: &Response,
        node: &TreeNode,
        is_stop: bool,
        index: usize,
    ) {
        let pending = self.memory.pending_focus.as_deref() == Some(node.id.as_str());
        if pending && is_stop {
            ui.memory_mut(|m| m.request_focus(row.id));
        }
        if !node.disabled
            && ui.input(|input| {
                input.has_accesskit_action_request(row.id, egui::accesskit::Action::Focus)
            })
        {
            self.memory.stop = Some(node.id.clone());
            self.memory.pending_focus = Some(node.id.clone());
            ui.ctx().request_repaint();
        }
        if row.has_focus() {
            *self.focused = Some(index);
            if self.memory.pending_focus.as_deref() == Some(node.id.as_str()) {
                self.memory.pending_focus = None;
            }
        }
    }

    fn expanded_set(&self) -> &BTreeSet<String> {
        if self.shown.is_some() {
            &self.memory.filter_expanded
        } else {
            &self.state.expanded
        }
    }

    /// Ends a row's menu with Expand all and Collapse all, each disabled while it would change
    /// nothing (RC-TREE-3.10).
    fn push_expansion_entries(&self, entries: &mut Vec<MenuEntry>) {
        let branches = model::branches(self.nodes);
        let expanded = self.expanded_set();
        let can_expand = branches.loaded.iter().any(|id| !expanded.contains(*id));
        let can_collapse = branches.all.iter().any(|id| expanded.contains(*id));
        if !entries.is_empty() {
            entries.push(MenuEntry::Separator);
        }
        entries.push(
            MenuEntry::item(EXPAND_ALL_KEY, strings::EXPAND_ALL)
                .enabled(can_expand)
                .into(),
        );
        entries.push(
            MenuEntry::item(COLLAPSE_ALL_KEY, strings::COLLAPSE_ALL)
                .enabled(can_collapse)
                .into(),
        );
    }

    /// Runs the tree's own entry; `false` for the owner's keys (RC-TREE-3.10).
    fn run_expansion_entry(&mut self, key: &str) -> bool {
        let open = match key {
            EXPAND_ALL_KEY => true,
            COLLAPSE_ALL_KEY => false,
            _ => return false,
        };
        let branches = model::branches(self.nodes);
        let set = if self.shown.is_some() {
            &mut self.memory.filter_expanded
        } else {
            &mut self.state.expanded
        };
        if open {
            set.extend(branches.loaded.iter().map(|id| (*id).to_owned()));
        } else {
            for id in &branches.all {
                set.remove(*id);
            }
        }
        self.response.expanded_changed = true;
        true
    }

    fn toggle_expanded(&mut self, id: &str, open: bool) {
        let set = if self.shown.is_some() {
            &mut self.memory.filter_expanded
        } else {
            &mut self.state.expanded
        };
        if open {
            set.insert(id.to_owned());
        } else {
            set.remove(id);
        }
        self.response.expanded_changed = true;
    }
}
