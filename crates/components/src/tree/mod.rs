//! A hierarchy of rows: expansion, selection with checkboxes and propagation, keys, filtering,
//! loading children, renaming, new items, sections and revealing rows (`specs/TREE.md`).

mod draft;
mod model;

use crate::common::keys::take_exact;
use crate::common::part::slice_part;
use crate::common::reveal::RevealingScroll as _;
use crate::common::{memory, setters};
use crate::fit::{Step, Typeahead, nearest_remaining_by, page_target, step_target};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use egui::{
    Color32, CornerRadius, FontSelection, Id, Key, Modifiers, Rect, Response, Role, ScrollArea,
    Sense, Stroke, StrokeKind, TextWrapMode, Ui, UiBuilder, WidgetInfo, WidgetText, pos2,
    text::{CCursor, CCursorRange},
    vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    Glyph, MenuEntry, SelectionBehavior, SelectionMode, StatusDot,
    choice::{CheckMark, row_check},
    common::{
        focus_is_free, focus_visible, galley,
        memory::memo,
        paint_focus_inset, press,
        selection::{Range, Select, Selecting, between, clear},
    },
    feedback::{EmptyState, InlineError},
    menu::{
        context_menu_shortcut, keyed_context_menu, keyed_context_menu_id, pointer_context_menu,
    },
    menu_entries::show_entries,
    strings,
};

pub use draft::{TreeDraft, TreeDraftAction};
pub use model::RevealMiss;
use model::{FilterMatch, Filtered, Visit, filter_shown, indeterminate, preorder, sections};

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
    /// The label and icon are greyed, and the row still works (RC-TREE-3.11).
    pub dimmed: bool,
    /// The row is marked new (RC-TREE-3.7).
    pub new: bool,
    /// A dot at the row's end that says something about it, such as unsaved changes
    /// (RC-TREE-3.12).
    pub status: Option<StatusDot>,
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

    setters! {
        /// Its children.
        #[must_use]
        children(children: Vec<TreeNode>) = children;
        /// A decorative icon before the label.
        #[must_use]
        icon(icon: Glyph) = Some(icon);
        /// Muted text after the label.
        #[must_use]
        meta(meta: impl Into<String>) = Some(meta.into());
        /// Expandable before its children are loaded.
        #[must_use]
        has_children(has: bool) = has;
        /// Cannot be selected, activated or expanded.
        #[must_use]
        disabled(disabled: bool) = disabled;
        /// Greyed, though the row still works.
        #[must_use]
        dimmed(dimmed: bool) = dimmed;
        /// Marked new.
        #[must_use]
        new_mark(new: bool) => new = new;
        /// A dot at the row's end with what it says, or none.
        #[must_use]
        status(status: Option<StatusDot>) = status;
        /// A link row.
        #[must_use]
        link(link: bool) = link;
        /// The text the row is named by and matched with.
        #[must_use]
        text_value(text: impl Into<String>) = Some(text.into());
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
    /// An accent tint.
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
    /// The row the reader double-clicked, whatever its presses do: they are reported as ever
    /// (RC-TREE-3.3).
    pub double_clicked: Option<String>,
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
    /// The reader named the item of [`Tree::draft`], or gave it up (RC-TREE-10).
    pub draft: Option<TreeDraftAction>,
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

/// Draws the menu of the row being acted on.
type MenuDraw<'a> = Box<dyn FnMut(&mut crate::Menu<'_>, &TreeNode) + 'a>;

/// Draws a row's own controls.
type Controls<'a> = Box<dyn FnMut(&mut Ui, &TreeNode) + 'a>;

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
    range: Range,
    rename: Option<Rename>,
    /// The height of the tallest trailing controls that a line of text has no room for.
    actions_height: f32,
    /// The width of the widest leading controls of each level, from 1.
    leading: BTreeMap<usize, f32>,
    draft: Option<draft::DraftMemory>,
}

#[derive(Clone, Debug)]
struct Rename {
    id: String,
    draft: String,
    /// The row's name when the reader last had not typed: a draft that equals it follows the name.
    from: String,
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
    Row {
        visit: usize,
        expanded: bool,
    },
    Loader {
        visit: usize,
    },
    /// The new item's row, which draws its error over the rows after it.
    Draft {
        level: usize,
        error_rows: usize,
    },
    DraftError,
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
    /// The room [`Tree::leading_controls`] take after the expand button on this level.
    pub leading: f32,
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
    label_size: Option<f32>,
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
    menu_draw: std::cell::RefCell<Option<MenuDraw<'a>>>,
    leading: Option<Controls<'a>>,
    draft: Option<&'a mut TreeDraft>,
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
            label_size: None,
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
            menu_draw: std::cell::RefCell::new(None),
            leading: None,
            draft: None,
        }
    }

    setters! {
        /// None (the default), one row or many (RC-TREE-3.2).
        selection_mode(mode: SelectionMode) = mode;
        /// Whether a press toggles a row (the default) or replaces the selection (RC-TREE-3.3).
        selection_behavior(behavior: SelectionBehavior) = behavior;
        /// Draws a selection checkbox in each row (RC-TREE-5.1).
        checkbox_selection(checkboxes: bool) => checkboxes = checkboxes;
        /// Selecting a row selects its descendants, and branches follow their children
        /// (RC-TREE-5.2).
        selection_propagation(propagation: bool) => propagation = propagation;
        /// Rows report activation in `action` (RC-TREE-3.3); otherwise pressing a branch toggles it.
        actions(actions: bool) = actions;
        /// Marks the current row (RC-TREE-3.5).
        current(id: Option<&str>) = id.map(str::to_owned);
    }

    /// How the current and selected rows are marked (RC-TREE-3.7).
    pub fn marks(mut self, current: CurrentMark, selected: SelectedMark) -> Self {
        self.current_mark = current;
        self.selected_mark = selected;
        self
    }

    setters! {
        /// Chevrons (the default) or plus and minus (RC-TREE-1.3).
        expand_glyph(glyph: ExpandGlyph) = glyph;
        /// `Sm` (the default, 23 px rows), `Md` (29) or `Lg` (35) (RC-TREE-4.3).
        size(size: Size) = size;
        /// A tree the reader picks one row from: unavailable rows grey out (RC-TREE-4.3).
        picker(picker: bool) = picker;
        /// Marks the tree busy, with a loading row while it has no items (RC-TREE-4.1).
        loading(loading: bool) = loading;
        /// The notice of a tree without items (RC-TREE-4.2).
        empty_text(text: impl Into<String>) => empty = Some(text.into());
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

    setters! {
        /// F2 renames a row in place (RC-TREE-7.1).
        renamable(renamable: bool) = renamable;
        /// Forces virtualizing on or off; by default past 100 items (RC-TREE-4.5).
        virtualized(virtualized: Option<bool>) = virtualized;
        /// Bounds the tree's height; it scrolls inside.
        max_height(height: f32) = crate::layout::bound(height);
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

    setters! {
        /// A row's context menu with glyphs, disabled commands, groups and submenus.
        /// Secondary click, Shift+F10 or the Menu key opens it. The chosen entry's id
        /// and the row id are reported in [`TreeResponse::menu_action`] (RC-TREE-3.9).
        item_menu_entries(menu: impl Fn(&TreeNode) -> Vec<MenuEntry> + 'a)
            => menu = Some(Box::new(menu));
        /// Whether every row's menu ends with Expand all and Collapse all while the tree has a
        /// branch; on by default, `false` leaves the menu to [`Tree::item_menu_entries`]
        /// (RC-TREE-3.10).
        expansion_menu(on: bool) = on;
        /// The indent of one level; the `indent` token by default, also for one that is negative or
        /// not finite.
        indent(indent: f32) = (indent.is_finite() && indent >= 0.0).then_some(indent);
    }

    /// Draws a row's context menu in place of [`Tree::item_menu_entries`], for rows that entries as
    /// data cannot say, such as checks or a long submenu made only once it opens. The caller acts on
    /// what is chosen; [`TreeResponse::menu_action`] stays empty (RC-TREE-3.13).
    pub fn item_menu_with(self, menu: impl FnMut(&mut crate::Menu<'_>, &TreeNode) + 'a) -> Self {
        *self.menu_draw.borrow_mut() = Some(Box::new(menu));
        self
    }

    setters! {
        /// Draws controls at a row's start, after the expand button and before its icon and label,
        /// such as one that shows or hides what the row is about. The labels of one level stay
        /// aligned, whichever of its rows have controls (RC-TREE-1.5).
        leading_controls(controls: impl FnMut(&mut Ui, &TreeNode) + 'a)
            => leading = Some(Box::new(controls));
        /// Shows a row for a new item that the reader names in place, for as long as there is a
        /// draft; answered in [`TreeResponse::draft`] (RC-TREE-10).
        draft(draft: Option<&'a mut TreeDraft>) = draft;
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

    /// Sets the labels at `size`, as a panel whose text the tree inherits (`font-size: inherit`).
    pub(crate) fn inherit_size(mut self, size: f32) -> Self {
        self.label_size = Some(size);
        self
    }

    fn indent_of(&self, theme: &Theme) -> f32 {
        self.indent.unwrap_or(theme.tokens.indent)
    }

    /// The size of the labels: `--ref-font-size`, unless what holds the tree sets another.
    fn label_size(&self, theme: &Theme) -> f32 {
        self.label_size.unwrap_or(theme.tokens.font_size)
    }

    /// A line of text, or the 20 px expand button where that is taller, between the padding of
    /// `.ui-tree__item { padding-block: 1px }`, 4 and 7 px at md and lg (RC-TREE-1.2).
    fn row_height(&self, theme: &Theme, actions: f32) -> f32 {
        let padding = match self.size {
            Size::Xs | Size::Sm => 1.0,
            Size::Md => 4.0,
            Size::Lg => 7.0,
        };
        theme
            .line_height(self.label_size(theme))
            .max(20.0)
            .max(actions)
            + padding * 2.0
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
        mut self,
        ui: &mut Ui,
        nodes: &[TreeNode],
        state: &mut TreeState,
        actions: &mut dyn FnMut(&mut Ui, &TreeNode),
    ) -> TreeResponse {
        let id = ui.make_persistent_id(self.id_salt);
        let mut memory: TreeMemory = memory::load(ui.ctx(), id).unwrap_or_default();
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
                    filter_shown(&visits, &filter).map(Arc::new)
                })
            })
            .flatten();
        memory.follow_filter(&filter, matched.as_ref());
        let draft = self.draft.take();
        let mut leading = self.leading.take();
        let (draft_place, opened) = memory.follow_draft(
            ui,
            draft.as_deref(),
            &visits,
            matched.is_some().then_some(filter.as_str()),
            state,
        );
        let shown = matched.as_deref().map(|matched| &matched.shown);
        // The way to a new item shows, whatever the filter leaves out (RC-TREE-10.2).
        let way = shown
            .zip(draft_place.and_then(|place| place.parent))
            .map(|(shown, parent)| draft::show_way(shown, &visits, parent));
        let shown = way.as_ref().or(shown);
        // Children that loaded under a selected branch arrive selected (RC-TREE-5.2).
        let arrived = self.propagates() && model::select_descendants(&visits, &mut state.selected);
        let mut response = TreeResponse {
            response: ui.interact(Rect::NOTHING, id, Sense::hover()),
            action: None,
            double_clicked: None,
            expanded_changed: opened,
            selection_changed: arrived,
            load: Vec::new(),
            renamed: None,
            menu_action: None,
            draft: None,
            reveal: None,
            focused: None,
        };
        let lines = self.lines(&visits, shown, state, &memory, draft_place);
        let draft_index = lines
            .iter()
            .position(|line| matches!(line, Line::Draft { .. }));
        if memory.draft_left(draft_index.is_some()) {
            response.draft = Some(TreeDraftAction::Cancel);
        }
        let rows: Vec<usize> = lines
            .iter()
            .filter_map(|line| match line {
                Line::Row { visit, .. } => Some(*visit),
                Line::Heading(_) | Line::Loader { .. } | Line::Draft { .. } | Line::DraftError => {
                    None
                }
            })
            .collect();
        let usable =
            |place: &usize| node_at(&visits, &rows, *place).is_some_and(|node| !node.disabled);
        // The line of the row of `id`.
        let line_of = |id: &str| {
            lines.iter().position(|line| match line {
                Line::Row { visit, .. } => {
                    visits.get(*visit).is_some_and(|visit| visit.node.id == id)
                }
                Line::Heading(_) | Line::Loader { .. } | Line::Draft { .. } | Line::DraftError => {
                    false
                }
            })
        };
        memory.settle_rows(ui, id, &visits, &rows);
        let stop_index = memory
            .stop
            .as_ref()
            .and_then(|stop| place_of(&visits, &rows, stop))
            .or_else(|| {
                let current = self.current.as_ref()?;
                place_of(&visits, &rows, current)
            })
            .or_else(|| (0..rows.len()).find(usable));
        let stop = stop_index
            .and_then(|place| node_at(&visits, &rows, place))
            .map(|node| node.id.clone());
        let mixed = if self.propagates() {
            indeterminate(&visits, &state.selected)
        } else {
            BTreeSet::new()
        };
        let theme = Theme::of(ui);
        let row_height = self.row_height(&theme, memory.actions_height);
        let virtualized = self
            .virtualized
            .unwrap_or(visits.len() > TREE_AUTO_VIRTUALIZE && !self.renamable);
        // Reveal (RC-TREE-9).
        let mut reveal_index = None;
        if let Some((target, focus)) = &self.reveal {
            response.reveal = Some(match line_of(target) {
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
        let pending_index = memory
            .pending_focus
            .as_ref()
            .and_then(|pending| line_of(pending));
        if let Some(stop) = &memory.stop
            && ui.memory(|m| m.has_focus(id.with(("row", stop))))
        {
            memory.typeahead.hold_space(ui, crate::fit::TYPEAHEAD_PAUSE);
        }
        let mut focused_row: Option<usize> = None;
        let mut pass = Pass {
            id,
            memory: &mut memory,
            state,
            response: &mut response,
            focused: &mut focused_row,
            tallest: None,
            leading: leading.as_mut(),
            leading_drawn: BTreeMap::new(),
            draft,
            stop: stop.as_deref(),
            mixed: &mixed,
            shown,
            visits: &visits,
            rows: &rows,
            has_branches: self.expansion_menu && visits.iter().any(|visit| visit.node.expandable()),
        };
        let total = lines.len();
        let empty = nodes.is_empty() && draft_index.is_none();
        let stop_index = stop.as_deref().and_then(line_of);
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
            let row_id = |node: &TreeNode| id.with(("row", &node.id));
            let mut drawn = BTreeSet::new();
            let mut nested = Vec::new();
            let place = |index: usize| {
                Rect::from_min_size(
                    pos2(area.min.x, area.min.y + row_height * index as f32),
                    vec2(width, row_height),
                )
            };
            for index in [reveal_index, pending_index].into_iter().flatten() {
                ui.scroll_to_rect(place(index), None);
            }
            // Of a virtualized tree only the lines in view are looked at, and those that keep or
            // take the focus (RC-TREE-4.5).
            let line_at = |y: f32| ((y - area.min.y) / row_height).max(0.0) as usize;
            let mut in_view: Vec<usize> = if virtualized {
                (line_at(clip.min.y)..line_at(clip.max.y).saturating_add(1).min(total)).collect()
            } else {
                (0..total).collect()
            };
            for kept in [stop_index, pending_index, draft_index]
                .into_iter()
                .flatten()
            {
                if let Err(at) = in_view.binary_search(&kept) {
                    in_view.insert(at, kept);
                }
            }
            for index in in_view {
                let Some(line) = lines.get(index) else {
                    continue;
                };
                let rect = place(index);
                match *line {
                    Line::Heading(ref label) => Self::heading(ui, pass.id, rect, label, &theme),
                    Line::Row { visit, expanded } => {
                        let members = crate::common::access::Members::of(ui);
                        self.row(ui, pass, visit, expanded, rect, &theme, actions);
                        drawn.insert(visit);
                        if let Some(visit) = visits.get(visit) {
                            let item = row_id(visit.node);
                            members.join_id(ui.ctx(), item);
                            let parent = visit.parent.filter(|parent| drawn.contains(parent));
                            nested.extend(
                                parent
                                    .and_then(|parent| visits.get(parent))
                                    .map(|parent| (item, row_id(parent.node))),
                            );
                        }
                    }
                    Line::Loader { visit } => {
                        if let Some(visit) = visits.get(visit) {
                            self.loader(ui, pass, visit, rect);
                        }
                    }
                    Line::Draft { level, error_rows } => {
                        self.draft_row(ui, pass, (level, error_rows), rect, &theme);
                    }
                    Line::DraftError => {}
                }
            }
            crate::common::access::nest(ui, &nested);
        };
        // Bounded by its own height or its container's, the tree scrolls (RC-TREE-4.5).
        let max_height = self.max_height.unwrap_or(f32::INFINITY);
        let area = ScrollArea::vertical()
            .id_salt(id.with("scroll"))
            .max_height(max_height)
            .auto_shrink([false, true]);
        let mut area = crate::common::sized_in_page(ui, area, max_height);
        if !max_height.is_finite() {
            area = crate::scroll_region::grow_in_row(ui, area);
        }
        let members = crate::common::access::Members::of(ui);
        let shown = area.show_revealing(ui, |ui| draw(ui, &mut pass));
        // What lies under a tree shorter than its bound stays in reach (RC-TREE-4.5).
        let rows_end = shown.inner_rect.top() + shown.content_size.y;
        let outer = shown
            .inner_rect
            .with_max_y(shown.inner_rect.bottom().min(rows_end));
        let tallest = pass.tallest;
        let leading_drawn = std::mem::take(&mut pass.leading_drawn);
        // Keys of the focused row (RC-TREE-3.1, 5.2, 6.2, 7.1).
        if let Some(focused) = *pass.focused {
            let view = outer.intersect(ui.clip_rect()).height();
            let page = (view / row_height).floor().max(1.0) as usize;
            self.keys(ui, &mut pass, focused, page);
        }
        memory.focused = focused_row
            .and_then(|focused| visits.get(focused))
            .map(|visit| visit.node.id.clone());
        let shown_row = |key: &String| place_of(&visits, &rows, key).is_some();
        if memory
            .pending_focus
            .as_ref()
            .is_some_and(|pending| !shown_row(pending))
        {
            memory.pending_focus = None;
        }
        // Every row is as tall as the tallest controls need; a tree without any more is not.
        let actions_height = match tallest {
            Some(tall) if tall > row_height + 0.5 => tall,
            None if !virtualized => 0.0,
            Some(_) | None => memory.actions_height,
        };
        if (actions_height - memory.actions_height).abs() > 0.5 {
            let first = memory.actions_height <= 0.0;
            memory.actions_height = actions_height;
            crate::common::lay_out_again(ui.ctx(), first, "the height of a tree row's controls");
        }
        memory.follow_leading(ui, leading_drawn, virtualized && leading.is_some());
        response.focused.clone_from(&memory.focused);
        if focused_row.is_some() && memory.pending_focus.is_none() {
            memory.stop.clone_from(&memory.focused);
        } else if !memory.stop.as_ref().is_some_and(shown_row) {
            memory.stop.clone_from(&stop);
        }
        response.response = ui.interact(outer, id, Sense::hover());
        members.join(&response.response);
        let label = self.label.clone();
        let multiple = self.selection_mode == SelectionMode::Multiple;
        let busy = self.loading && !empty;
        crate::common::access::accesskit_node(ui.ctx(), id, &mut |node| {
            node.set_role(Role::Tree);
            node.set_size_of_set(nodes.len());
            node.set_label(label.as_str());
            if multiple {
                node.set_multiselectable();
            }
            if busy {
                node.set_busy();
            }
        });
        memory::store(ui.ctx(), id, memory);
        response
    }

    /// The lines the tree draws: section headings, rows and loading rows, in reading order.
    fn lines(
        &self,
        visits: &[Visit<'_>],
        shown: Option<&BTreeSet<usize>>,
        state: &TreeState,
        memory: &TreeMemory,
        draft: Option<draft::DraftPlace>,
    ) -> Vec<Line> {
        let expanded_set = if shown.is_some() {
            &memory.filter_expanded
        } else {
            &state.expanded
        };
        let (loose, groups) = sections(visits);
        let mut lines = Vec::new();
        let push_draft = |level: usize, error_rows: usize, lines: &mut Vec<Line>| {
            lines.push(Line::Draft { level, error_rows });
            lines.extend((0..error_rows).map(|_| Line::DraftError));
        };
        if let Some(place) = draft.filter(|place| place.parent.is_none()) {
            push_draft(1, place.error_rows, &mut lines);
        }
        let push_tree = |top: usize, lines: &mut Vec<Line>| {
            // Depth-first over shown, expanded rows from `top`.
            let mut stack = vec![top];
            while let Some(index) = stack.pop() {
                if shown.is_some_and(|shown| !shown.contains(&index)) {
                    continue;
                }
                let Some((node, level)) = visits.get(index).map(|visit| (visit.node, visit.level))
                else {
                    continue;
                };
                // The reader cannot open a disabled branch, but the owner and the filter can.
                let expanded = node.expandable() && expanded_set.contains(&node.id);
                lines.push(Line::Row {
                    visit: index,
                    expanded,
                });
                // The new item comes first under its parent, also under one that has no rows yet.
                if let Some(place) = draft.filter(|place| place.parent == Some(index))
                    && (expanded || !node.expandable())
                {
                    push_draft(level + 1, place.error_rows, lines);
                }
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
            EmptyState::show_small(ui, self.loading, self.empty.as_deref());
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
            crate::common::keyed(ui, ("loader", &visit.node.id))
                .max_rect(inner)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        let id = &visit.node.id;
        if let Some(message) = self.errors.get(id) {
            let shown = InlineError::new(message.as_str()).retry().show(&mut child);
            if shown.retry {
                pass.response.load.push((id.clone(), LoadReason::Retry));
            }
        } else {
            EmptyState::show_loading_line(&mut child);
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
        index: usize,
        expanded: bool,
        rect: Rect,
        theme: &Theme,
        actions: &mut dyn FnMut(&mut Ui, &TreeNode),
    ) {
        let visits = pass.visits;
        let Some(visit) = visits.get(index) else {
            return;
        };
        let node = visit.node;
        let tokens = theme.tokens;
        let row_id = pass.id.with(("row", &node.id));
        let is_stop = pass.stop == Some(node.id.as_str());
        let sense = crate::common::item_sense(!node.disabled || is_stop, is_stop);
        let row = ui.interact(rect, row_id, sense);
        pass.follow_row_focus(ui, &row, node, is_stop, index);
        if let Some(open) = crate::common::access::asked_open(ui.ctx(), row_id)
            && node.expandable()
            && !node.disabled
            && open != expanded
        {
            pass.toggle_expanded(&node.id, open);
        }
        let selected = self.selection_mode.holds(&pass.state.selected, &node.id);
        let current = self.current.as_deref() == Some(node.id.as_str());
        let expandable = node.expandable();
        let name = node.text();
        let selects = self.selects();
        crate::common::access::widget_info(&row, &|| {
            WidgetInfo::labeled(Role::TreeItem, !node.disabled, name)
        });
        let level = visit.level;
        let described: Vec<&str> = node
            .new
            .then_some("New")
            .into_iter()
            .chain(node.meta.as_deref().filter(|meta| !meta.is_empty()))
            .chain(
                node.status
                    .as_ref()
                    .map(|status| status.description.as_str()),
            )
            .collect();
        let link = node.link;
        crate::common::access::accesskit_node(ui.ctx(), row.id, &mut |builder| {
            crate::common::access::set_level(builder, level);
            // Its place among its siblings, and how many children it holds itself (RC-FOCUS-2.5).
            builder.set_position_in_set(visit.place);
            if !node.children.is_empty() {
                builder.set_size_of_set(node.children.len());
            }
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
            if !described.is_empty() {
                builder.set_description(described.join(", "));
            }
        });
        // Paint the row's surface.
        let corner = CornerRadius::from(tokens.radius);
        let painter = ui.painter().clone();
        let opacity = if node.disabled && self.picker {
            theme.disabled_opacity()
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
                    leading: pass.memory.leading.get(&level).copied().unwrap_or(0.0),
                },
            );
        });
        let center = rect.center().y;
        let text_color = if node.dimmed || (node.disabled && !self.picker) {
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
        x += Self::leading_row(ui, pass, node, level, pos2(x, rect.min.y), rect.max.y);
        // Checkbox (RC-TREE-5.1).
        if self.checkboxes && selects {
            let side = tokens.mark_size_sm;
            let mark = Rect::from_min_size(pos2(x, center - side / 2.0), vec2(side, side));
            let state = CheckMark {
                checked: selected,
                indeterminate: pass.mixed.contains(&node.id),
                enabled: !node.disabled,
                ..CheckMark::default()
            };
            if row_check(ui, row_id.with("check"), mark, state, name, theme).clicked() {
                self.toggle_selected(pass, &node.id);
            }
            x += side + 4.0;
        }
        x += self.paint_state_marks(&painter, pos2(x, center), theme, (current, selected));
        if let Some(icon) = node.icon
            && custom.is_none()
        {
            let side = tokens.icon_size_lg;
            icon.paint(
                &painter,
                Rect::from_min_size(pos2(x, center - side / 2.0), vec2(side, side)),
                text_color,
            );
            x += side + 4.0;
        }
        // Trailing actions, measured last frame.
        let trail_key = row_id.with("trail");
        let trail_width: f32 = memory::load(ui.ctx(), trail_key).unwrap_or(0.0);
        let right = rect.max.x - 6.0; // padding-inline-end: 6px
        let trail_rect = Rect::from_min_max(
            pos2(right - trail_width, rect.min.y),
            pos2(right, rect.max.y),
        );
        // The controls lay out from where they ended last frame; the first frame measures them.
        let mut trail = ui.new_child(
            crate::common::keyed(ui, trail_key)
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
        if used > 0.5 {
            // As tall as the row at least: the layout centres in it.
            let tall = trail.min_rect().height();
            pass.tallest = Some(pass.tallest.map_or(tall, |tallest| tallest.max(tall)));
        }
        let reason = "a tree row's trailing width";
        crate::common::keep_size(ui, trail_key, trail_width, measured, reason);
        // What is cut short, for the tooltip.
        let mut cut: Vec<&str> = Vec::new();
        let mut text_right = right - trail_width - if trail_width > 0.0 { 4.0 } else { 0.0 };
        if let Some(status) = &node.status {
            let half = StatusDot::SIDE / 2.0;
            let at = pos2(text_right - half, center);
            status.show(ui, &painter, at, row_id.with("status"));
            text_right -= StatusDot::SIDE + 4.0;
        }
        if custom.is_none() {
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
                    FontSelection::FontId(theme.font(self.label_size(theme), weight)),
                );
                let top = center - text.size().y / 2.0;
                let width = text.size().x;
                cut.extend(text.elided.then_some(node.label.as_str()));
                painter.galley(pos2(x, top), text, text_color);
                if current && self.current_mark == CurrentMark::Underline {
                    let y = top + self.label_size(theme) + 3.0; // text-underline-offset: 3px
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
            {
                let room = (text_right - meta_left).max(0.0);
                let text = WidgetText::from(meta).into_galley(
                    ui,
                    Some(TextWrapMode::Truncate),
                    room,
                    FontSelection::FontId(theme.font(tokens.font_size_sm, Weight::Regular)),
                );
                cut.extend(text.elided.then_some(meta));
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
            self.press(ui, pass, index, expanded);
        }
        if !node.disabled && row.double_clicked() {
            pass.response.double_clicked = Some(node.id.clone());
            if self.replaces() && self.actions {
                pass.response.action = Some(node.id.clone());
            }
        }
        self.row_menu(ui, pass, node, &row);
        // The pointer alone asks for the hint: with the arrows it would cover the row before
        // (RC-TREE-1.6).
        let hinted = row.hovered() && !cut.is_empty();
        crate::tooltip::whole_text(&row, hinted, &cut.join("\n"));
    }

    /// The leading controls of a row from `at` to the row's `bottom`; gives the width they and
    /// those of the other rows of their level take (RC-TREE-1.5).
    fn leading_row(
        ui: &mut Ui,
        pass: &mut Pass<'_, '_>,
        node: &TreeNode,
        level: usize,
        at: egui::Pos2,
        bottom: f32,
    ) -> f32 {
        let Some(controls) = pass.leading.as_mut() else {
            return 0.0;
        };
        let key = pass.id.with(("row", &node.id)).with("lead");
        let mut child = ui.new_child(
            crate::common::keyed(ui, key)
                .max_rect(Rect::from_min_max(at, pos2(at.x + 1000.0, bottom)))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        child.spacing_mut().item_spacing.x = 2.0; // as between the trailing ones
        controls(&mut child, node);
        let used = child.min_rect().size();
        let used_width = if used.x > 0.5 { used.x } else { 0.0 };
        if used_width > 0.0 {
            pass.tallest = Some(pass.tallest.map_or(used.y, |tallest| tallest.max(used.y)));
        }
        let widest = pass.leading_drawn.entry(level).or_insert(0.0);
        *widest = widest.max(used_width);
        let known = pass.memory.leading.get(&level).copied().unwrap_or(0.0);
        let room = known.max(used_width);
        if room > 0.0 { room + 4.0 } else { 0.0 }
    }

    // A context action targets the row without activating it or replacing a selection.
    fn row_menu(&self, ui: &Ui, pass: &mut Pass<'_, '_>, node: &TreeNode, row: &Response) {
        let mut draw = self.menu_draw.borrow_mut();
        if (self.menu.is_none() && draw.is_none() && !pass.has_branches) || node.disabled {
            return;
        }
        let open_keys = context_menu_shortcut(&row.ctx, row.has_focus());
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
            .filter(|_| draw.is_none())
            .map(|menu| menu(node))
            .unwrap_or_default();
        if pass.has_branches {
            pass.push_expansion_entries(&mut entries);
        }
        if entries.is_empty() && draw.is_none() {
            egui::Popup::close_id(ui.ctx(), popup);
            return;
        }
        if opening {
            // Also keeps a virtualized row around while its popup has focus.
            pass.memory.stop = Some(node.id.clone());
            *pass.focused = None;
            // The row takes the focus only once it is the tab stop.
            crate::menu::give_back_to(ui.ctx(), popup, row.id);
        }
        // Read first: the menu takes the key that closes it.
        let escape = ui.input(|input| input.key_pressed(Key::Escape));
        let content = |menu: &mut crate::Menu<'_>| {
            crate::menu::name_menu(menu, strings::ROW_MENU);
            if let Some(draw) = draw.as_mut() {
                draw(menu, node);
                if !entries.is_empty() {
                    menu.separator();
                }
            }
            show_entries(menu, &entries)
        };
        let chosen = if keyed {
            keyed_context_menu(row, open_keys, content)
        } else {
            pointer_context_menu(row, true, content)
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

    /// Reports what `change` did to the selection. In a propagating tree the descendants of the row
    /// pressed or reached, `key`, then follow it, and every branch its children (RC-TREE-5.2).
    fn select(
        &self,
        pass: &mut Pass<'_, '_>,
        key: Option<&str>,
        change: impl FnOnce(&mut Selecting<'_>) -> bool,
    ) {
        let (visits, rows) = (pass.visits, pass.rows);
        let disabled: HashSet<&str> = visits
            .iter()
            .filter(|visit| visit.node.disabled)
            .map(|visit| visit.node.id.as_str())
            .collect();
        let selected = &mut pass.state.selected;
        let before = selected.clone();
        let changed = change(&mut Selecting {
            mode: self.selection_mode,
            behavior: self.selection_behavior,
            disallow_empty: false,
            range: &mut pass.memory.range,
            selected: &mut *selected,
            between: &|from, to| {
                let shown = rows.iter().filter_map(|row| visits.get(*row));
                let shown: Vec<&str> = shown.map(|visit| visit.node.id.as_str()).collect();
                let range = between(&shown, from, to)?;
                if !self.propagates() {
                    return Some(range);
                }
                let mut range = range.into_iter().collect();
                model::select_descendants(visits, &mut range);
                Some(range.into_iter().collect())
            },
            enabled: &|key| !disabled.contains(key),
        });
        if changed && self.propagates() {
            match key {
                Some(key) if !selected.contains(key) => {
                    model::deselect_branch(visits, selected, key);
                }
                Some(_) => {
                    model::select_descendants(visits, selected);
                }
                None => {}
            }
            model::settle_branches(visits, selected);
        }
        pass.response.selection_changed |= before != *selected;
    }

    fn press(&self, ui: &Ui, pass: &mut Pass<'_, '_>, index: usize, expanded: bool) {
        let visits = pass.visits;
        let Some(node) = visits.get(index).map(|visit| visit.node) else {
            return;
        };
        if self.replaces() || (self.selects() && !self.actions) {
            let modifiers = ui.input(|input| input.modifiers);
            self.select(pass, Some(&node.id), |selection| {
                selection.press(modifiers, &node.id)
            });
        } else if self.actions || node.link {
            pass.response.action = Some(node.id.clone());
        } else if node.expandable() {
            pass.toggle_expanded(&node.id, !expanded);
        }
    }

    fn toggle_selected(&self, pass: &mut Pass<'_, '_>, id: &str) {
        self.select(pass, Some(id), |selection| selection.toggle(id));
    }

    fn rename_field(ui: &mut Ui, pass: &mut Pass<'_, '_>, node: &TreeNode, rect: Rect, row_id: Id) {
        let Some(rename) = pass.memory.rename.as_mut() else {
            return;
        };
        let edit_id = row_id.with("rename");
        // An untouched field follows the owner's name, and leaving it renames nothing.
        let follows = rename.draft == rename.from && node.text() != rename.from;
        if follows {
            node.text().clone_into(&mut rename.draft);
            node.text().clone_into(&mut rename.from);
        }
        crate::common::typing::before_edit(ui, edit_id, &rename.draft);
        let field = NameField {
            id: edit_id,
            rect,
            label: "Rename",
            placeholder: "",
            error: None,
        };
        let output = Self::name_field(ui, &field, &mut rename.draft);
        if !rename.focused || (follows && output.has_focus()) {
            if !rename.focused {
                rename.focused = true;
                ui.memory_mut(|m| m.request_focus(edit_id));
            }
            // The name opens selected, so typing replaces it (RC-TREE-7.1).
            select_all(ui.ctx(), edit_id, &rename.draft);
            return;
        }
        let (enter, escape) = ui.input_mut(|input| {
            (
                input.consume_key(Modifiers::NONE, Key::Enter),
                input.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        let has_focus = output.has_focus();
        if escape {
            pass.memory.rename = None;
            ui.memory_mut(|m| m.request_focus(row_id));
        } else if enter || (!has_focus && output.lost_focus()) {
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

    /// A field over a row's label for the name of a row or of a new item.
    fn name_field(ui: &mut Ui, field: &NameField<'_>, text: &mut String) -> Response {
        let theme = Theme::of(ui);
        let rect =
            // `.ui-tree__rename-input { padding: 1px 4px; border: 1px }` round a line of text.
            Rect::from_center_size(
                field.rect.center(),
                vec2(field.rect.width(), (field.rect.height() - 2.0).min(25.0)),
            );
        let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
        crate::common::typing::settle_composition(ui.ctx(), field.id);
        let edit = egui::TextEdit::singleline(text)
            .id(field.id)
            .interactive(ui.is_enabled())
            .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(4, 1)))
            .background_color(theme.canvas())
            .hint_text(egui::RichText::new(field.placeholder).color(theme.muted()))
            .desired_width(rect.width())
            .min_size(rect.size())
            .return_key(None);
        let output = crate::common::text_edit::show_unfloored(&mut child, edit);
        let border = if field.error.is_some() {
            theme.tokens.danger.color()
        } else {
            theme.accent()
        };
        ui.painter().rect_stroke(
            rect,
            CornerRadius::from(theme.tokens.radius_sm),
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
        crate::common::access::widget_info(&output.response, &|| {
            WidgetInfo::labeled(Role::TextInput, ui.is_enabled(), field.label)
        });
        crate::common::access::accesskit_node(ui.ctx(), field.id, &mut |node| {
            if !field.placeholder.is_empty() {
                node.set_placeholder(field.placeholder);
            }
            if let Some(error) = field.error {
                node.set_invalid(egui::accesskit::Invalid::True);
                node.set_description(error);
            }
        });
        output.response.response
    }

    /// Keys on the focused row.
    fn keys(&self, ui: &Ui, pass: &mut Pass<'_, '_>, focused: usize, page: usize) {
        let (visits, rows) = (pass.visits, pass.rows);
        let Some(node) = visits.get(focused).map(|visit| visit.node) else {
            return;
        };
        let row_id = pass.id.with(("row", &node.id));
        let clears = self.selects() && !pass.state.selected.is_empty();
        crate::fit::hold_row_keys(ui, row_id, clears);
        let place = rows.iter().position(|row| *row == focused).unwrap_or(0);
        let pressed = |key| ui.input_mut(|input| take_exact(input, Modifiers::NONE, key));
        let press = |key| ui.input_mut(|input| press::take(input, Modifiers::NONE, key));

        // With Ctrl or Cmd they move focus alone, with Shift they extend the selection
        // (RC-TREE-3.2).
        let moves = |key| {
            ui.input_mut(|input| {
                let (plain, command) = (Modifiers::NONE, Modifiers::COMMAND);
                [plain, Modifiers::SHIFT, command, command | Modifiers::SHIFT]
                    .into_iter()
                    .any(|held| take_exact(input, held, key))
            })
        };
        let expanded = pass.expanded_set().contains(&node.id);
        // Disabled rows are passed over.
        let usable = |place: usize| node_at(visits, rows, place).is_some_and(|node| !node.disabled);
        let to = |step| {
            step_target(step, place, rows.len(), usable).and_then(|place| rows.get(place).copied())
        };
        let mut target = None;
        let mut select = Select::with(ui.input(|input| input.modifiers));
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
                    target = slice_part(rows, place + 1..).iter().copied().find(|next| {
                        visits
                            .get(*next)
                            .is_some_and(|next| next.parent == Some(focused) && !next.node.disabled)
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
        } else if press(Key::Enter) && !node.disabled {
            if self.actions || node.link {
                pass.response.action = Some(node.id.clone());
            } else if self.replaces() {
                self.select(pass, Some(&node.id), |selection| {
                    selection.replace(&node.id)
                });
            } else if self.selects() {
                self.toggle_selected(pass, &node.id);
            } else if node.expandable() {
                pass.toggle_expanded(&node.id, !expanded);
            }
        } else if press(Key::Space) && !node.disabled && self.selects() {
            self.toggle_selected(pass, &node.id);
        } else if pressed(Key::F2) && self.renamable && !node.disabled {
            pass.memory.rename = Some(Rename {
                id: node.id.clone(),
                draft: node.text().to_owned(),
                from: node.text().to_owned(),
                focused: false,
            });
        } else if ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::A))
            && self.selection_mode == SelectionMode::Multiple
        {
            // Every loaded row that is not disabled, open or not; under a filter only those it
            // shows, and each branch then follows its children (RC-TREE-6.2).
            let shown = pass.shown;
            let all = visits.iter().enumerate().filter(|(index, visit)| {
                !visit.node.disabled && shown.is_none_or(|shown| shown.contains(index))
            });
            self.select(pass, None, |selection| {
                selection.select_all(all.map(|(_, visit)| visit.node.id.clone()))
            });
        } else if clears && pressed(Key::Escape) {
            self.select(pass, None, clear);
        } else if let Some(found) = Self::type_ahead(ui, pass, place) {
            // Typing never extends: Shift is part of a capital letter.
            select = Select::Follow;
            target = Some(found);
        }
        if let Some(target) = target {
            let Some(target_id) = visits.get(target).map(|visit| visit.node.id.clone()) else {
                return;
            };
            if self.selects() {
                self.select(pass, Some(&target_id), |selection| {
                    selection.moved(select, &target_id)
                });
            }
            pass.memory.stop = Some(target_id.clone());
            pass.memory.pending_focus = Some(target_id);
            ui.ctx().request_repaint();
        }
    }

    fn type_ahead(ui: &Ui, pass: &mut Pass<'_, '_>, place: usize) -> Option<usize> {
        let (visits, rows) = (pass.visits, pass.rows);
        if pass.memory.rename.is_some() {
            return None;
        }
        pass.memory
            .typeahead
            .step(
                ui,
                crate::fit::TYPEAHEAD_PAUSE,
                place,
                rows.len(),
                |index| {
                    let node = node_at(visits, rows, index)?;
                    (!node.disabled).then(|| node.text())
                },
            )
            .and_then(|index| rows.get(index).copied())
    }
}

/// A field for a name, over a row's label.
struct NameField<'f> {
    id: Id,
    /// The room of the label.
    rect: Rect,
    label: &'f str,
    placeholder: &'f str,
    error: Option<&'f str>,
}

/// Selects the whole `text` of the text edit `id`, so that typing replaces it.
fn select_all(ctx: &egui::Context, id: Id, text: &str) {
    let mut edit = egui::text_edit::TextEditState::default();
    edit.cursor.set_char_range(Some(CCursorRange::two(
        CCursor::new(0),
        CCursor::new(text.chars().count()),
    )));
    edit.store(ctx, id);
}

/// The node of the row at `place` among the `rows` shown.
fn node_at<'a>(visits: &[Visit<'a>], rows: &[usize], place: usize) -> Option<&'a TreeNode> {
    visits.get(*rows.get(place)?).map(|visit| visit.node)
}

/// The place of the row of `id` among the `rows` shown.
fn place_of(visits: &[Visit<'_>], rows: &[usize], id: &str) -> Option<usize> {
    (0..rows.len()).find(|place| node_at(visits, rows, *place).is_some_and(|node| node.id == id))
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

/// The states a tree row shows.
#[derive(Clone, Copy)]
struct RowMarks {
    current: bool,
    selected: bool,
    disabled: bool,
}

/// What a frame's rows share.
struct Pass<'p, 'n> {
    id: Id,
    memory: &'p mut TreeMemory,
    state: &'p mut TreeState,
    response: &'p mut TreeResponse,
    focused: &'p mut Option<usize>,
    /// The height the tallest trailing controls drawn took.
    tallest: Option<f32>,
    leading: Option<&'p mut Controls<'n>>,
    /// The widest leading controls drawn, by level.
    leading_drawn: BTreeMap<usize, f32>,
    draft: Option<&'p mut TreeDraft>,
    stop: Option<&'p str>,
    mixed: &'p BTreeSet<String>,
    /// The visits the filter shows, while there is one.
    shown: Option<&'p BTreeSet<usize>>,
    /// Every node, and the places of those drawn as rows, in order.
    visits: &'p [Visit<'n>],
    rows: &'p [usize],
    /// Whether the rows' menus offer Expand all and Collapse all (RC-TREE-3.10).
    has_branches: bool,
}

impl TreeMemory {
    /// Keeps the room of each level's leading controls. A virtualized tree knows only those in
    /// view, so there the room only grows: labels hold still while it scrolls (RC-TREE-1.5).
    fn follow_leading(&mut self, ui: &Ui, drawn: BTreeMap<usize, f32>, grows: bool) {
        let mut next = if grows {
            self.leading.clone()
        } else {
            BTreeMap::new()
        };
        for (level, width) in drawn {
            let room = next.entry(level).or_insert(0.0);
            *room = room.max(width);
        }
        let room = |of: &BTreeMap<usize, f32>, level: &usize| of.get(level).copied().unwrap_or(0.0);
        let moved = next
            .keys()
            .chain(self.leading.keys())
            .any(|level| (room(&next, level) - room(&self.leading, level)).abs() > 0.5);
        if moved {
            let first = self.leading.is_empty();
            self.leading = next;
            crate::common::lay_out_again(ui.ctx(), first, "a tree's leading controls");
        }
    }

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
        let usable = |place: usize| node_at(visits, rows, place).is_some_and(|node| !node.disabled);
        // A row disabled while it is renamed keeps its name, and takes no focus (RC-TREE-7.1).
        let refused = self.rename.take_if(|rename| {
            let row = shown.iter().position(|id| **id == rename.id);
            row.is_some_and(|row| !usable(row))
        });
        if let Some(Rename { id, .. }) = refused
            && focus_is_free(ui, tree.with(("row", &id)).with("rename"))
        {
            let place = |id: &String| shown.iter().position(|shown| *shown == id);
            let next = nearest_remaining_by(&self.order, &id, shown.len(), place, usable)
                .and_then(|place| shown.get(place))
                .map(|id| (*id).clone());
            self.pending_focus.clone_from(&next);
            self.stop = next;
        }
        let lost = self.stop.take_if(|stop| !shown.contains(&&*stop));
        if let Some(lost) = lost {
            let places: HashMap<&str, usize> = shown
                .iter()
                .enumerate()
                .map(|(place, id)| (id.as_str(), place))
                .collect();
            let place = |id: &String| places.get(id.as_str()).copied();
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
            // A menu entry asked for the focus of the row it hid or removed (RC-TREE-3.9).
            let had_focus = self.pending_focus.as_ref() == Some(&lost)
                || (self.focused.as_ref() == Some(&lost) && focus_is_free(ui, row_id))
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
        if !node.disabled && crate::common::access::asked_focus(ui, row.id) {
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
        let branches = model::branches(self.visits);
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
        let branches = model::branches(self.visits);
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
