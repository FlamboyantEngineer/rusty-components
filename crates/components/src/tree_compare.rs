//! Tree compare: two hierarchies side by side on one [`Tree`], aligned row by row and marked
//! added, removed, changed or moved (`specs/TREE-COMPARE.md`, after ui-components'
//! `TreeCompare`).

use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap},
    hash::Hash,
    sync::Arc,
};

use egui::{
    Color32, CornerRadius, Id, IdSalt, Key, Margin, Modifiers, Rect, Response, Sense, Stroke,
    StrokeKind, TextWrapMode, Ui, UiBuilder, WidgetInfo, WidgetText, accesskit::Role, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::common::{access::Describe as _, setters};
use crate::{
    Button, CompareTreeNode, ComparedTreeRow, Glyph, Switch, Tree, TreeChange, TreeChangeCounts,
    TreeComparison, TreeNode, TreeRowLabel, TreeState, Variant,
    common::memory::{self, memo},
    compare_trees_with,
    comparison::{Step, change_navigation, paint_filler},
    strings,
};

/// Which tree a cell shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeCompareSide {
    /// The left (old) tree.
    Left,
    /// The right (new) tree.
    Right,
}

/// Draws a row's label in one side's cell (`renderLabel`); the label text by default.
pub type TreeCompareLabel<'r> = &'r mut dyn FnMut(&mut Ui, &ComparedTreeRow, TreeCompareSide);

/// Whether a node on both sides is unchanged (`isEqual`); equal labels by default.
pub type TreeCompareEqual<'e> = &'e dyn Fn(&CompareTreeNode, &CompareTreeNode) -> bool;

/// What [`TreeCompare::show`] reports.
#[derive(Debug)]
pub struct TreeCompareResponse {
    /// The comparison.
    pub response: Response,
    /// The counts of each difference.
    pub counts: TreeChangeCounts,
    /// The expanded rows changed this frame.
    pub expanded_changed: bool,
    /// The row last focused.
    pub current: Option<String>,
}

/// Two hierarchies aligned row by row, as ui-components' `TreeCompare` (RC-TREE-COMPARE).
#[must_use = "show it with `.show(ui)`"]
pub struct TreeCompare<'a> {
    id_salt: IdSalt,
    left: &'a [CompareTreeNode],
    right: &'a [CompareTreeNode],
    left_label: String,
    right_label: String,
    label: String,
    is_equal: Option<TreeCompareEqual<'a>>,
    render_label: Option<TreeCompareLabel<'a>>,
    expanded: Option<&'a mut BTreeSet<String>>,
    changes_only: Option<&'a mut bool>,
    max_height: Option<f32>,
    virtualized: Option<bool>,
}

/// What a comparison keeps between frames, in temp memory.
#[derive(Clone, Default)]
struct Memory {
    /// Names the compared trees.
    key: u64,
    expanded: BTreeSet<String>,
    changes_only: bool,
    /// The row last focused, where steps start.
    current: Option<String>,
    /// A row to reveal and focus.
    reveal: Option<String>,
    /// The tree's id, which names its rows.
    tree: Option<Id>,
    /// The toolbar's step buttons' width last frame, to lay them out from the right.
    steps: f32,
}

/// The shown rows in reading order, with each one's place and parent. It holds paths rather
/// than borrows, so it is kept between frames with the rows it was built from.
#[derive(Default)]
struct RowIndex {
    /// Each row's child positions from the roots down, in reading order.
    order: Vec<Box<[u32]>>,
    position: HashMap<String, usize>,
    /// Each row's parent, by its place in `order`.
    parent: Vec<Option<usize>>,
}

/// The row at `path` in `rows`, if the path leads to one.
fn row_at<'r>(rows: &'r [ComparedTreeRow], path: &[u32]) -> Option<&'r ComparedTreeRow> {
    let (first, rest) = path.split_first()?;
    rest.iter().try_fold(rows.get(*first as usize)?, |row, at| {
        row.children.get(*at as usize)
    })
}

impl RowIndex {
    fn new(rows: &[ComparedTreeRow]) -> Self {
        let mut index = Self::default();
        // (path, parent place), popped in reading order.
        let mut stack: Vec<(Vec<u32>, Option<usize>)> = (0..rows.len() as u32)
            .rev()
            .map(|at| (vec![at], None))
            .collect();
        while let Some((path, parent)) = stack.pop() {
            let Some(row) = row_at(rows, &path) else {
                continue;
            };
            let place = index.order.len();
            index.position.insert(row.id.clone(), place);
            index.parent.push(parent);
            for child in (0..row.children.len() as u32).rev() {
                let mut child_path = path.clone();
                child_path.push(child);
                stack.push((child_path, Some(place)));
            }
            index.order.push(path.into_boxed_slice());
        }
        index
    }

    /// The rows in reading order.
    fn rows<'r>(
        &self,
        rows: &'r [ComparedTreeRow],
    ) -> impl DoubleEndedIterator<Item = &'r ComparedTreeRow> {
        self.order.iter().filter_map(move |path| row_at(rows, path))
    }

    fn row<'r>(&self, rows: &'r [ComparedTreeRow], id: &str) -> Option<&'r ComparedTreeRow> {
        self.position
            .get(id)
            .and_then(|at| row_at(rows, self.order.get(*at)?))
    }

    /// The row with a difference after (`forward`) or before the row `from`, wrapping around
    /// (RC-TREE-COMPARE-4.1).
    fn next_change<'r>(
        &self,
        rows: &'r [ComparedTreeRow],
        from: Option<&str>,
        forward: bool,
    ) -> Option<&'r ComparedTreeRow> {
        let count = self.order.len();
        let start = from.and_then(|id| self.position.get(id).copied());
        // Before any row: one before the first going forward, one past the last going back.
        let mut at = start.unwrap_or(if forward { count.saturating_sub(1) } else { 0 });
        for checked in 0..count {
            at = match (forward, start.is_none() && checked == 0) {
                (true, true) => 0,
                (true, false) => (at + 1) % count,
                (false, true) => count - 1,
                (false, false) => (at + count - 1) % count,
            };
            if let Some(row) = self.order.get(at).and_then(|path| row_at(rows, path))
                && row.change != TreeChange::Unchanged
            {
                return Some(row);
            }
        }
        None
    }

    /// The collapsed rows above a row.
    fn collapsed_above(
        &self,
        rows: &[ComparedTreeRow],
        id: &str,
        expanded: &BTreeSet<String>,
    ) -> Vec<String> {
        let mut hidden = Vec::new();
        let parent_of = |place: usize| self.parent.get(place).copied().flatten();
        let mut at = self.position.get(id).and_then(|place| parent_of(*place));
        while let Some(parent) = at {
            if let Some(row) = self.order.get(parent).and_then(|path| row_at(rows, path))
                && !expanded.contains(&row.id)
            {
                hidden.push(row.id.clone());
            }
            at = parent_of(parent);
        }
        hidden
    }
}

/// What the shown rows give the tree, built when the comparison or the filter changes instead
/// of every frame.
struct Prepared {
    /// The rows that differ and their context, when only differences show.
    filtered: Option<Vec<ComparedTreeRow>>,
    index: RowIndex,
    nodes: Vec<TreeNode>,
}

impl Prepared {
    fn new(comparison: &TreeComparison, changes_only: bool) -> Self {
        let filtered = changes_only.then(|| changed_rows(&comparison.rows));
        let rows = filtered.as_deref().unwrap_or(&comparison.rows);
        let index = RowIndex::new(rows);
        Self {
            nodes: tree_nodes(rows, &index),
            index,
            filtered,
        }
    }
}

impl Drop for Prepared {
    /// Takes the nested nodes apart with a stack, so a deep tree never overflows the thread's
    /// stack.
    fn drop(&mut self) {
        let mut stack = std::mem::take(&mut self.nodes);
        while let Some(mut node) = stack.pop() {
            stack.append(&mut node.children);
        }
    }
}

/// The rows that differ, with the rows above them as context (RC-TREE-COMPARE-3.2).
fn changed_rows(rows: &[ComparedTreeRow]) -> Vec<ComparedTreeRow> {
    let index = RowIndex::new(rows);
    let mut kept: HashMap<&str, ComparedTreeRow> = HashMap::new();
    for row in index.rows(rows).rev() {
        let children: Vec<ComparedTreeRow> = row
            .children
            .iter()
            .filter_map(|child| kept.remove(child.id.as_str()))
            .collect();
        if row.change != TreeChange::Unchanged || !children.is_empty() {
            let mut shown = ComparedTreeRow::clone_shallow(row);
            shown.children = children;
            kept.insert(row.id.as_str(), shown);
        }
    }
    rows.iter()
        .filter_map(|row| kept.remove(row.id.as_str()))
        .collect()
}

/// The ids of the rows with a difference somewhere below them: the rows that start expanded
/// (RC-TREE-COMPARE-3.1).
fn rows_above_changes(rows: &[ComparedTreeRow]) -> BTreeSet<String> {
    let index = RowIndex::new(rows);
    let mut keys = BTreeSet::new();
    let mut changed: BTreeSet<&str> = BTreeSet::new();
    for row in index.rows(rows).rev() {
        let below = row
            .children
            .iter()
            .any(|child| changed.contains(child.id.as_str()));
        if below {
            keys.insert(row.id.clone());
        }
        if below || row.change != TreeChange::Unchanged {
            changed.insert(row.id.as_str());
        }
    }
    keys
}

impl ComparedTreeRow {
    fn clone_shallow(row: &Self) -> Self {
        Self {
            id: row.id.clone(),
            node_id: row.node_id.clone(),
            left: row.left.clone(),
            right: row.right.clone(),
            change: row.change,
            counterpart_id: row.counterpart_id.clone(),
            children: Vec::new(),
        }
    }
}

/// A row's name and typeahead text: its label and how it differs (RC-TREE-COMPARE-2.2).
pub(crate) fn name_row(row: &ComparedTreeRow) -> String {
    let label = row.right.as_deref().or(row.left.as_deref()).unwrap_or("");
    match row.change {
        TreeChange::Unchanged => label.to_owned(),
        TreeChange::Added => strings::tree_row_name(label, "added", None),
        TreeChange::Removed => strings::tree_row_name(label, "removed", None),
        TreeChange::Changed => strings::tree_row_name(
            label,
            "changed",
            row.left.as_deref().filter(|left| *left != label),
        ),
        TreeChange::Moved if row.right.is_some() => {
            strings::tree_row_name(label, "moved here", None)
        }
        TreeChange::Moved => strings::tree_row_name(label, "moved away", None),
    }
}

/// The tree's nodes for the rows: ids, names and children. Built from the last row to the first,
/// children before their parent, without recursion.
fn tree_nodes(rows: &[ComparedTreeRow], index: &RowIndex) -> Vec<TreeNode> {
    let mut roots = Vec::new();
    // The children built so far of each row, last first.
    let mut below: Vec<Vec<TreeNode>> = Vec::new();
    below.resize_with(index.order.len(), Vec::new);
    for (place, path) in index.order.iter().enumerate().rev() {
        let Some(row) = row_at(rows, path) else {
            continue;
        };
        let mut children = below.get_mut(place).map(std::mem::take).unwrap_or_default();
        children.reverse();
        let name = name_row(row);
        let node = TreeNode::new(row.id.clone(), name.clone())
            .text_value(name)
            .children(children);
        match index.parent.get(place).copied().flatten() {
            Some(parent) => {
                if let Some(siblings) = below.get_mut(parent) {
                    siblings.push(node);
                }
            }
            None => roots.push(node),
        }
    }
    roots.reverse();
    roots
}

/// Names two hierarchies by everything a comparison reads of them, walked with a stack.
fn trees_key(left: &[CompareTreeNode], right: &[CompareTreeNode]) -> u64 {
    struct Preorder<'a>(&'a [CompareTreeNode]);
    impl Hash for Preorder<'_> {
        fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
            self.0.len().hash(state);
            let mut stack: Vec<&CompareTreeNode> = self.0.iter().rev().collect();
            while let Some(node) = stack.pop() {
                (&node.id, &node.label, node.children.len()).hash(state);
                stack.extend(node.children.iter().rev());
            }
        }
    }
    egui::util::hash((Preorder(left), Preorder(right)))
}

/// The tone of a difference.
fn tone(theme: &Theme, change: TreeChange) -> Option<Color32> {
    let tokens = theme.tokens;
    match change {
        TreeChange::Unchanged => None,
        TreeChange::Added => Some(tokens.success.color()),
        TreeChange::Removed => Some(tokens.danger.color()),
        TreeChange::Changed => Some(tokens.warning.color()),
        TreeChange::Moved => Some(tokens.info.color()),
    }
}

/// `--ref-tree-compare-marker: 24px`.
const MARKER: f32 = 24.0;
/// `--ref-tree-compare-actions: 28px`.
const ACTIONS: f32 = 28.0;
/// `.ui-tree-compare .ui-tree { --ref-indent: 16px }`.
const INDENT: f32 = 16.0;

impl<'a> TreeCompare<'a> {
    /// Compares `left` with `right`.
    pub fn new(
        id_salt: impl Hash + std::fmt::Debug,
        left: &'a [CompareTreeNode],
        right: &'a [CompareTreeNode],
    ) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            left,
            right,
            left_label: strings::VALUE_BEFORE.to_owned(),
            right_label: strings::VALUE_AFTER.to_owned(),
            label: strings::TREE_COMPARISON.to_owned(),
            is_equal: None,
            render_label: None,
            expanded: None,
            changes_only: None,
            max_height: None,
            virtualized: None,
        }
    }

    /// The column labels; "Before" and "After" by default (RC-TREE-COMPARE-2.1).
    pub fn column_labels(mut self, left: impl Into<String>, right: impl Into<String>) -> Self {
        self.left_label = left.into();
        self.right_label = right.into();
        self
    }

    setters! {
        /// Names the tree; "Comparison" by default (RC-TREE-COMPARE-6.1).
        label(label: impl Into<String>) = label.into();
        /// Whether a node on both sides is unchanged; equal labels by default. Read when the trees
        /// change (RC-TREE-COMPARE-1.1, 3.3).
        is_equal(is_equal: TreeCompareEqual<'a>) = Some(is_equal);
        /// Draws each cell's label (RC-TREE-COMPARE-2.1).
        render_label(render: TreeCompareLabel<'a>) = Some(render);
        /// Holds the expanded rows (`expandedKeys`); without it the comparison keeps its own,
        /// starting with every row above a difference (RC-TREE-COMPARE-3.1).
        expanded(expanded: &'a mut BTreeSet<String>) = Some(expanded);
        /// Holds whether only differences show (`changesOnly`, RC-TREE-COMPARE-3.2).
        changes_only(changes_only: &'a mut bool) = Some(changes_only);
        /// The tree's greatest height before it scrolls.
        max_height(height: f32) = Some(height);
        /// Whether the tree draws only the rows in view, as [`Tree::virtualized`] takes it.
        virtualized(virtualized: Option<bool>) = virtualized;
    }

    /// Draws the comparison.
    pub fn show(mut self, ui: &mut Ui) -> TreeCompareResponse {
        let theme = Theme::of(ui);
        let id = ui.make_persistent_id(("rusty-tree-compare", &self.id_salt));
        let (mut memory, comparison) = self.load(ui, id);
        if let Some(on) = self.changes_only.as_deref() {
            memory.changes_only = *on;
        }
        // The shown rows, their index and the tree's nodes, for the comparison and the filter.
        let filter = (memory.key, memory.changes_only);
        let prepared = memo(ui.ctx(), id.with("prepared"), &filter, || {
            Arc::new(Prepared::new(&comparison, memory.changes_only))
        });
        let rows: &[ComparedTreeRow] = prepared.filtered.as_deref().unwrap_or(&comparison.rows);
        let index = &prepared.index;
        let mut expanded = self
            .expanded
            .as_deref()
            .cloned()
            .unwrap_or_else(|| memory.expanded.clone());
        let counts = comparison.counts;
        // F7 and Shift+F7 in a row step between differences (RC-TREE-COMPARE-4.1).
        let mut step: Option<bool> = None;
        let focused = ui.memory(egui::Memory::focused);
        let in_row = memory
            .tree
            .zip(memory.current.as_ref())
            .is_some_and(|(tree, current)| focused == Some(tree.with(("row", current.as_str()))));
        if in_row {
            ui.input_mut(|input| {
                if input.consume_key(Modifiers::SHIFT, Key::F7) {
                    step = Some(false);
                } else if input.consume_key(Modifiers::NONE, Key::F7) {
                    step = Some(true);
                }
            });
        }
        let mut changes_only = memory.changes_only;
        let root = ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            Self::toolbar(
                ui,
                &theme,
                &mut memory,
                &mut changes_only,
                counts,
                &mut step,
            );
            self.header(ui, &theme);
            if let Some(forward) = step
                && let Some(target) = index.next_change(rows, memory.current.as_deref(), forward)
            {
                memory.reveal = Some(target.id.clone());
            }
            let mut reveal = memory.reveal.take();
            if let Some(target) = &reveal {
                let hidden = index.collapsed_above(rows, target, &expanded);
                expanded.extend(hidden);
                memory.current = Some(target.clone());
            }
            let mut state = TreeState {
                expanded: expanded.clone(),
                selected: BTreeSet::new(),
            };
            let jump: RefCell<Option<String>> = RefCell::new(None);
            let render = &mut self.render_label;
            let mut painter = |ui: &mut Ui, node: &TreeNode, place: TreeRowLabel| {
                if let Some(row) = index.row(rows, &node.id) {
                    paint_row(ui, &theme, row, place, render);
                }
            };
            let frame = egui::Frame::new()
                .inner_margin(Margin::same(4))
                .stroke(Stroke::new(1.0, theme.border()))
                .corner_radius(rusty_theme::radius(theme.tokens.radius))
                .fill(theme.raised());
            let inner = frame.show(ui, |ui| {
                let mut tree = Tree::new(id.with("tree"), self.label.clone())
                    .actions(true)
                    // `.ui-tree-compare__tree { font-size: inherit }`.
                    .inherit_size(theme.tokens.font_size_md)
                    .indent(INDENT)
                    .empty_text(strings::TREE_NO_DIFFERENCES)
                    .virtualized(self.virtualized)
                    .label_painter(&mut painter);
                if let Some(height) = self.max_height {
                    tree = tree.max_height(height);
                }
                if let Some(target) = reveal.take() {
                    tree = tree.reveal(target, true);
                }
                tree.show(ui, &prepared.nodes, &mut state, |ui, node| {
                    let Some(row) = index.row(rows, &node.id) else {
                        return;
                    };
                    let Some(counterpart) = &row.counterpart_id else {
                        return;
                    };
                    // RC-TREE-COMPARE-4.2: a moved row's button goes to its other position.
                    let old_position = row.right.is_none();
                    let (glyph, label) = if old_position {
                        (Glyph::ArrowRight, strings::TREE_GO_TO_NEW_POSITION)
                    } else {
                        (Glyph::ArrowLeft, strings::TREE_GO_TO_OLD_POSITION)
                    };
                    // `.ui-tree-compare__jump { color: var(--ref-info) }`.
                    let info = Theme::of(ui).tokens.info.color();
                    if ui
                        .add(
                            Button::icon(glyph, label)
                                .variant(Variant::Ghost)
                                .size(Size::Xs)
                                .content_color(info),
                        )
                        .clicked()
                    {
                        *jump.borrow_mut() = Some(counterpart.clone());
                    }
                })
            });
            let tree = inner.inner;
            memory.tree = Some(tree.response.id);
            if let Some(focused) = &tree.focused {
                memory.current = Some(focused.clone());
            }
            // A moved row goes to its other position; a row with child rows opens or closes.
            if let Some(action) = &tree.action
                && let Some(row) = index.row(rows, action)
            {
                if let Some(counterpart) = &row.counterpart_id {
                    *jump.borrow_mut() = Some(counterpart.clone());
                } else if !row.children.is_empty() && !state.expanded.remove(action) {
                    state.expanded.insert(action.clone());
                }
            }
            if let Some(target) = jump.into_inner() {
                memory.reveal = Some(target);
                ui.ctx().request_repaint();
            }
            state.expanded
        });
        let new_expanded = root.inner;
        let expanded_changed = new_expanded != expanded
            || self
                .expanded
                .as_deref()
                .is_some_and(|held| *held != new_expanded);
        if let Some(held) = self.expanded.as_deref_mut() {
            held.clone_from(&new_expanded);
        }
        memory.expanded = new_expanded;
        memory.changes_only = changes_only;
        if let Some(held) = self.changes_only.as_deref_mut() {
            *held = changes_only;
        }
        let response = root.response;
        let current = memory.current.clone();
        memory::store(ui.ctx(), id, memory);
        TreeCompareResponse {
            response,
            counts,
            expanded_changed,
            current,
        }
    }

    /// The comparison of these trees, from the shared memo, and the memory for them: last
    /// frame's, or a fresh one when either tree changed, its expansion starting over
    /// (RC-TREE-COMPARE-3.1, 3.3).
    fn load(&self, ui: &Ui, id: Id) -> (Memory, Arc<TreeComparison>) {
        let key = trees_key(self.left, self.right);
        let comparison = memo(ui.ctx(), id.with("comparison"), &key, || {
            Arc::new(match self.is_equal {
                Some(is_equal) => compare_trees_with(self.left, self.right, is_equal),
                None => compare_trees_with(self.left, self.right, |left, right| {
                    left.label == right.label
                }),
            })
        });
        let memory: Option<Memory> = memory::load(ui.ctx(), id);
        let memory = match memory {
            Some(memory) if memory.key == key => memory,
            last => Memory {
                key,
                expanded: rows_above_changes(&comparison.rows),
                changes_only: last.as_ref().is_some_and(|last| last.changes_only),
                steps: last.map_or(64.0, |last| last.steps),
                ..Memory::default()
            },
        };
        (memory, comparison)
    }

    /// `.ui-tree-compare__toolbar`: the summary, the filter switch and the step buttons
    /// (RC-TREE-COMPARE-3.2, 4.1, 5.1).
    fn toolbar(
        ui: &mut Ui,
        theme: &Theme,
        memory: &mut Memory,
        changes_only: &mut bool,
        counts: TreeChangeCounts,
        step: &mut Option<bool>,
    ) {
        let tokens = theme.tokens;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let kinds = [
                ("added", counts.added, tokens.success.color()),
                ("removed", counts.removed, tokens.danger.color()),
                ("changed", counts.changed, tokens.warning.color()),
                ("moved", counts.moved, tokens.info.color()),
            ];
            if counts.any() {
                for (kind, count, color) in kinds {
                    if count > 0 {
                        count_chip(ui, theme, &strings::tree_change_count(kind, count), color);
                    }
                }
            } else {
                ui.label(
                    crate::common::rich(
                        theme,
                        strings::TREE_NO_DIFFERENCES,
                        theme.font(tokens.font_size_md, Weight::Regular),
                    )
                    .color(theme.muted()),
                );
            }
            ui.add_space(8.0);
            ui.add(
                Switch::new(changes_only, strings::TREE_CHANGES_ONLY)
                    .size(Size::Sm)
                    .of_view(),
            );
            let enabled = counts.any();
            if let Some(moved) = change_navigation(
                ui,
                [strings::TREE_PREVIOUS_CHANGE, strings::TREE_NEXT_CHANGE],
                [enabled, enabled],
                &mut memory.steps,
                8.0,
                false,
            ) {
                *step = Some(moved == Step::Next);
            }
        });
    }

    /// `.ui-tree-compare__header`: the two column labels (RC-TREE-COMPARE-2.1).
    fn header(&self, ui: &mut Ui, theme: &Theme) {
        let tokens = theme.tokens;
        let font = theme.font(tokens.font_size_xs, Weight::Strong);
        let height = tokens.font_size_xs * 1.5;
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        // `padding-inline: 5px calc(actions + 5px)`, column labels `padding-inline-start: 24px`.
        let inner = Rect::from_x_y_ranges(
            rect.left() + 5.0..=rect.right() - ACTIONS - 5.0,
            rect.y_range(),
        );
        let cell = (inner.width() - MARKER) / 2.0;
        for (text, x) in [
            (&self.left_label, inner.left()),
            (&self.right_label, inner.left() + cell + MARKER),
        ] {
            let galley =
                ui.painter()
                    .layout_no_wrap(text.to_uppercase(), font.clone(), theme.muted());
            ui.painter().with_clip_rect(rect).galley(
                pos2(x + 24.0, rect.center().y - galley.size().y / 2.0),
                galley,
                theme.muted(),
            );
        }
    }
}

/// One count of the summary: a chip tinted by its kind (`.ui-tree-compare__count`).
fn count_chip(ui: &mut Ui, theme: &Theme, text: &str, tone: Color32) {
    let tokens = theme.tokens;
    let galley = WidgetText::from(crate::common::rich(
        theme,
        text,
        theme.font(tokens.font_size_sm, Weight::Regular),
    ))
    .into_galley(
        ui,
        Some(TextWrapMode::Extend),
        f32::INFINITY,
        egui::TextStyle::Body,
    );
    // `padding: 0 8px; line-height: 1.25rem`.
    let size = vec2(galley.size().x + 16.0, 20.0_f32.max(galley.size().y));
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let corner = rusty_theme::radius(tokens.radius);
    ui.painter().rect(
        rect,
        corner,
        theme.tint(tone, tokens.tint_subtle),
        Stroke::new(1.0, Theme::mix(theme.border(), tone, tokens.tint_border)),
        StrokeKind::Inside,
    );
    let top = rect.center().y - galley.size().y / 2.0;
    ui.painter()
        .galley(pos2(rect.left() + 8.0, top), galley, theme.text());
    let text = text.to_owned();
    response.describe(&|| WidgetInfo::labeled(Role::Label, true, &text));
}

/// `.ui-tree-compare__row`: the left cell, the change marker and the right cell, each side
/// indented on its own (RC-TREE-COMPARE-2.1 to 2.3).
fn paint_row(
    ui: &mut Ui,
    theme: &Theme,
    row: &ComparedTreeRow,
    place: TreeRowLabel,
    render: &mut Option<TreeCompareLabel<'_>>,
) {
    let tokens = theme.tokens;
    let rect = place.rect;
    let inner = Rect::from_x_y_ranges(rect.left()..=rect.right() - ACTIONS, rect.y_range());
    let cell = (inner.width() - MARKER) / 2.0;
    let indent = (place.level as f32 - 1.0) * place.indent;
    let tone = tone(theme, row.change);
    let corner = CornerRadius::from(tokens.radius_sm);
    let sides = [
        (TreeCompareSide::Left, &row.left, inner.left()),
        (
            TreeCompareSide::Right,
            &row.right,
            inner.left() + cell + MARKER,
        ),
    ];
    for (side, label, x) in sides {
        let cell_rect = Rect::from_min_size(pos2(x, rect.top()), vec2(cell, rect.height()));
        let Some(label) = label else {
            paint_filler(ui, theme, cell_rect);
            continue;
        };
        let fill = match (row.change, side) {
            (TreeChange::Removed, TreeCompareSide::Left)
            | (TreeChange::Added, TreeCompareSide::Right)
            | (TreeChange::Moved, _) => tone.map(|tone| theme.tint(tone, tokens.tint_subtle)),
            (TreeChange::Changed, _) => Some(theme.tint(tokens.warning_fill.color(), tokens.tint)),
            _ => None,
        };
        if let Some(fill) = fill {
            ui.painter().rect_filled(cell_rect, corner, fill);
        }
        // The right cell repeats the expand glyph, decoratively.
        if side == TreeCompareSide::Right && !row.children.is_empty() {
            let glyph = if place.expanded {
                Glyph::ChevronDown
            } else {
                Glyph::ChevronRight
            };
            let side_len = tokens.icon_size_sm;
            let at = Rect::from_min_size(
                pos2(x + indent + 4.0, rect.center().y - side_len / 2.0),
                vec2(side_len, side_len),
            );
            glyph.paint(ui.painter(), at, theme.muted());
        }
        // `padding-inline: calc(indent + 24px) 6px`.
        let text_rect = Rect::from_x_y_ranges(
            (x + indent + 24.0).min(cell_rect.right())..=cell_rect.right() - 6.0,
            rect.y_range(),
        );
        if text_rect.width() <= 0.0 {
            continue;
        }
        if let Some(render) = render.as_mut() {
            let mut child = ui.new_child(
                UiBuilder::new()
                    .max_rect(text_rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            child.set_clip_rect(text_rect.intersect(ui.clip_rect()));
            render(&mut child, row, side);
            continue;
        }
        let galley = WidgetText::from(crate::common::rich(
            theme,
            label.as_str(),
            theme.font(tokens.font_size_md, Weight::Regular),
        ))
        .into_galley(
            ui,
            Some(TextWrapMode::Truncate),
            text_rect.width(),
            egui::TextStyle::Body,
        );
        let top = rect.center().y - galley.size().y / 2.0;
        ui.painter()
            .galley(pos2(text_rect.left(), top), galley, theme.text());
    }
    if let Some(tone) = tone {
        let glyph = match row.change {
            TreeChange::Added => Glyph::Plus,
            TreeChange::Removed => Glyph::Minus,
            TreeChange::Changed => Glyph::PencilSquare,
            TreeChange::Unchanged | TreeChange::Moved => Glyph::ArrowsUpDown,
        };
        let side_len = tokens.icon_size_sm;
        let center = pos2(inner.left() + cell + MARKER / 2.0, rect.center().y);
        glyph.paint(
            ui.painter(),
            Rect::from_center_size(center, vec2(side_len, side_len)),
            tone,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compare_trees;

    fn node(id: &str, children: Vec<CompareTreeNode>) -> CompareTreeNode {
        CompareTreeNode::new(id, id.to_uppercase()).children(children)
    }

    // RC-TREE-COMPARE-3.1, 3.2, 4.1: filtering keeps context, expansion opens rows above changes,
    // steps wrap.
    #[test]
    fn filters_expands_and_steps() {
        let left = vec![
            node("a", vec![node("a1", vec![]), node("a2", vec![])]),
            node("b", vec![]),
        ];
        let right = vec![
            node("a", vec![node("a1", vec![]), node("a3", vec![])]),
            node("b", vec![]),
        ];
        let comparison = compare_trees(&left, &right);
        let filtered = changed_rows(&comparison.rows);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].children.len(), 2);
        assert_eq!(
            rows_above_changes(&comparison.rows),
            BTreeSet::from(["a".to_owned()])
        );
        let index = RowIndex::new(&comparison.rows);
        let rows = &comparison.rows;
        let first = index
            .next_change(rows, None, true)
            .map(|row| row.id.as_str());
        assert_eq!(first, Some("a2"));
        let second = index
            .next_change(rows, first, true)
            .map(|row| row.id.as_str());
        assert_eq!(second, Some("a3"));
        assert_eq!(
            index
                .next_change(rows, second, true)
                .map(|row| row.id.as_str()),
            Some("a2")
        );
        assert_eq!(
            index
                .next_change(rows, None, false)
                .map(|row| row.id.as_str()),
            Some("a3")
        );
    }

    // RC-TREE-COMPARE-2.1, 3.2: an idle frame reuses the shown rows, their index and the tree's
    // nodes; switching the filter builds them again.
    #[test]
    fn keeps_prepared_rows_between_frames() {
        let left = vec![node("a", vec![node("a1", vec![])]), node("b", vec![])];
        let right = vec![node("a", vec![node("a2", vec![])]), node("b", vec![])];
        let ctx = egui::Context::default();
        let prepared = |mut changes_only: bool| {
            let mut kept: Option<Arc<Prepared>> = None;
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                let id = ui.make_persistent_id(("rusty-tree-compare", &IdSalt::new("t")));
                let _ = TreeCompare::new("t", &left, &right)
                    .changes_only(&mut changes_only)
                    .show(ui);
                let key = egui::util::hash((left.as_slice(), right.as_slice()));
                kept = Some(memo(
                    ui.ctx(),
                    id.with("prepared"),
                    &(key, changes_only),
                    || unreachable!("the comparison keeps its prepared rows"),
                ));
            });
            output.textures_delta.clear();
            kept.expect("the frame ran")
        };
        let first = prepared(false);
        let second = prepared(false);
        assert!(Arc::ptr_eq(&first, &second));
        assert!(second.filtered.is_none());
        assert_eq!(second.nodes.len(), 2);
        let filtered = prepared(true);
        assert!(!Arc::ptr_eq(&second, &filtered));
        assert!(filtered.filtered.is_some());
        assert_eq!(filtered.nodes.len(), 1);
    }
}
