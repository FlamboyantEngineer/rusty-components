//! One pass of a [`Table`]: the rows it presents, the column tracks, and the grid drawn in a
//! windowed scroll area with its header, notice and trailing rows.

use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use egui::{
    Align, Color32, CornerRadius, FontId, Frame, Galley, Id, Key, Layout, Modifiers, Pos2, Rect,
    Response, ScrollArea, Sense, Stroke, Ui, UiBuilder, WidgetInfo, accesskit, pos2,
    text::{LayoutJob, TextFormat, TextWrapping},
    vec2,
};
use rusty_theme::{Size, Theme, Weight};

use super::{
    CellChange, CellWrap, ColumnFilter, RowMark, SortDirection, Table, TableColumn, TableResponse,
    TableSlot, TableState,
    filter::{FIELD_WIDTH, filter_fields, prune, set_options},
    group::{GroupBy, GroupHead, Grouped, Grouping, group_rows},
    history::Step,
    layout::{ColumnPin, ColumnPosition, arrange_columns, group_runs, move_column, step_column},
    order::{OrderCache, order_rows},
    rows::next_sort,
    sizing::{ColumnWidth, Track, track_widths, whole_widths},
    tree::{Forest, Node, NodeKind, RowLayout, RowPin, detail_key},
};
use crate::common::access::Describe as _;
use crate::common::access::accesskit_node;
use crate::common::memory;
use crate::common::part::slice_part;
use crate::common::reveal::RevealingScroll as _;
use crate::{
    ColumnAlign, DragTrigger, DropPosition, DropdownMenu, EmptyState, EmptyVariant, FacetOption,
    Glyph, InlineError, Pagination, Placement, PlacementAlign, Popover, SearchField,
    SelectionBehavior, SelectionMode,
    choice::{CheckMark, paint_checkbox_mark},
    common::{
        auto_scroll::{auto_scroll, auto_scroll_around},
        drag_abandoned, drag_dropped, drop_spot, focus_is_free, focus_visible, lay_out_again,
        memory::{keep_drawn, recall_drawn},
        paint_focus_inset, press,
        selection::{Range, Select, Selecting, between, clear, toggles},
        stop_sense, take_escape_key, touch,
    },
    fit::{TYPEAHEAD_PAUSE, Typeahead, hold_row_keys, one_line},
    strings,
};

mod editing;
mod footer;
mod group;

/// The selection column: `width: 44px`.
const SELECTION_WIDTH: f32 = 44.0;
/// `.ui-table__resizer { width: 8px }`.
const RESIZER_WIDTH: f32 = 8.0;
/// `.ui-table__cell { padding: 0 8px }`.
const PADDING: f32 = 8.0;
/// `[data-wrap] { padding-block: 8px }`.
const WRAP_PADDING: f32 = 8.0;
/// `.ui-table__sort-icon { margin-inline-start: 4px }` beside a glyph.
const SORT_GAP: f32 = 4.0;
/// `.ui-table__column-filter { margin-inline-start: 2px }`.
const FILTER_GAP: f32 = 2.0;
/// `.ui-table__filter { max-width: 280px }`.
const FILTER_WIDTH: f32 = 280.0;
/// `.ui-table { gap: 8px }` between the toolbar, the grid and the pages.
const GAP: f32 = 8.0;
/// `.ui-table__column-group { height: 32px }`.
const GROUP_HEIGHT: f32 = 32.0;
/// A keyboard resize step.
const RESIZE_STEP: f32 = 10.0;
/// Rows drawn past each edge of the view.
const OVERSCAN: usize = 3;

/// A column of the grid as drawn: the selection checkboxes, a data column or the row actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lane {
    Select,
    Data(usize),
    Actions,
}

/// Which row holds focus, by key so it follows its row through sorts and pages.
#[derive(Clone, Debug, PartialEq, Eq)]
enum RowRef {
    Header,
    Body(String),
    Notice,
    /// The summary row (RC-TABLE-12.1).
    Footer,
}

/// The grid's one tab stop.
#[derive(Clone, Debug)]
struct Current {
    row: RowRef,
    /// The focused cell's lane key; `None` focuses the whole body row.
    lane: Option<String>,
    /// The part of a header cell that holds focus.
    part: Part,
    /// Where the row was, so the row now at its place takes over when it goes.
    at: usize,
}

/// A place in the grid: row 0 is the header, rows 1 and on the body (or the notice).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Spot {
    row: usize,
    lane: Option<usize>,
    part: Part,
}

/// A header cell's focusable parts, left to right: the header itself, its filter button
/// (RC-TABLE-2.8) and its resizer (RC-TABLE-4.2). Body cells are always `Cell`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Part {
    #[default]
    Cell,
    Filter,
    Resizer,
    /// A body row's drag handle, in its first data cell (RC-TABLE-5.1).
    Handle,
}

/// A resize under way.
#[derive(Clone, Debug)]
struct Resize {
    column: String,
    start: f32,
    /// The width asked for; a pointer may ask for one outside the column's bounds.
    width: f32,
    /// Where the pointer pressed; none for a keyboard resize.
    origin: Option<f32>,
}

/// A keyboard drag from a row's handle.
#[derive(Clone, Debug)]
struct KeyDrag {
    /// The row whose handle started it, and holds focus while it goes on.
    handle: String,
    /// The rows it moves.
    keys: Vec<String>,
    /// Where it would drop them.
    spot: usize,
}

/// What a table keeps between passes.
#[derive(Clone, Debug, Default)]
struct Memory {
    current: Option<Current>,
    refocus: bool,
    resize: Option<Resize>,
    notice_height: f32,
    /// The error notice's Retry link while it holds focus.
    retry_focus: Option<Id>,
    trailing_height: f32,
    range: Range,
    /// The row the last pointer press toggled, and the selection before it.
    toggled: Option<(String, BTreeSet<String>)>,
    /// The letters typed to find a row.
    typeahead: Typeahead,
    /// The column whose filter dialog is open.
    filter_open: Option<String>,
    /// The options of the set filter whose dialog is open, kept while the owner's revision holds.
    filter_options: Option<(OptionsKey, Arc<Vec<FacetOption>>)>,
    /// The rows a pointer drag moves, and the spot it would drop them at.
    row_drag: Option<Vec<String>>,
    row_drop: Option<usize>,
    /// What is left to scroll the views around the table by, for a row held at their edge.
    owed: f32,
    key_drag: Option<KeyDrag>,
    /// Each detail row's measured height, by its key.
    detail_heights: std::collections::BTreeMap<String, f32>,
    /// The column a header drag moves, and where it would land.
    column_drag: Option<String>,
    column_drop: Option<(String, ColumnPosition)>,
    /// The loader row's measured height (RC-TABLE-12.2).
    loader_height: f32,
    /// The presented row count more rows were last asked for at, while the end stays in view.
    load_asked: Option<usize>,
    /// The cell being edited (RC-TABLE-11).
    editing: Option<editing::Editing>,
    /// The rows' filtered and sorted order, kept while the owner's revision holds.
    order: Option<Arc<OrderCache>>,
    /// The keys of the rows presented in that order.
    reached: Option<Reached>,
    /// The drawn rows of the page in that order.
    page: Option<KeptPage>,
    /// The summary row's texts by column id, worked out under that kept order (RC-TABLE-12.1).
    footers: Option<(Arc<OrderCache>, BTreeMap<String, String>)>,
}

/// The keys of the rows a kept order presents while the rows of `expanded` are open.
#[derive(Clone, Debug)]
struct Reached {
    order: Arc<OrderCache>,
    expanded: BTreeSet<String>,
    keys: ReachedKeys,
}

/// The drawn rows a kept order gives the page of its top-level rows `roots` while the rows of
/// `expanded` are open.
#[derive(Clone, Debug)]
struct KeptPage {
    order: Arc<OrderCache>,
    expanded: BTreeSet<String>,
    roots: std::ops::Range<usize>,
    nodes: Arc<[Node]>,
}

/// The keys of every row the table presents, on any page, in order, and those select all reaches
/// when rows nest: these and the ones under closed rows (RC-TABLE-3.1).
#[derive(Clone, Debug)]
struct ReachedKeys {
    presented: Arc<[String]>,
    selectable: Option<Arc<[String]>>,
}

/// What the measured texts of a page follow while the owner's revision holds, and the galley whose
/// address tells the fonts apart.
struct PageTexts {
    key: u64,
    probe: Arc<Galley>,
}

/// What `measure` reads from the texts of the page, kept under `id` while they and `inputs`
/// stay the same (RC-TABLE-7.4).
fn measured<V: Clone + Send + Sync + 'static>(
    ui: &Ui,
    texts: Option<&PageTexts>,
    id: Id,
    inputs: impl std::hash::Hash,
    measure: impl FnOnce() -> V,
) -> V {
    let Some(texts) = texts else {
        return measure();
    };
    // The probe lives as long as what is kept, so that no other galley takes its address.
    memory::memo(ui.ctx(), id, &(texts.key, inputs), || {
        (measure(), Arc::clone(&texts.probe))
    })
    .0
}

/// What the options of a set filter are listed from: the owner's revision, the number of rows and
/// the column.
type OptionsKey = (u64, usize, String);

/// Records the commits of this pass in the table's edit history, then applies the step it waits
/// for: each change whose row is still among the rows, nested ones included, and enabled, whose
/// column still takes edits and whose cell still holds the value the entry left, or will once the
/// owner applies what was reported, reported back as a change for the owner to apply
/// (RC-TABLE-17.1, RC-TABLE-17.3).
fn step_history<T>(table: &mut Table<'_, T>, changes: &mut Vec<CellChange>) {
    let Some(history) = table.history.as_deref_mut() else {
        return;
    };
    if !history.needs_rows() {
        history.record(changes);
        return;
    }
    let forest = Forest::build(table.rows, table.child_rows.as_ref());
    let rows: BTreeMap<String, &T> = forest
        .rows
        .iter()
        .map(|row| ((table.key)(row), *row))
        .collect();
    let columns = table.columns;
    let disabled = &table.disabled;
    let held = |row: &str, column: &str| {
        let column = columns.iter().find(|known| known.id == column)?;
        Some((column.value)(rows.get(row)?))
    };
    history.settle(held);
    history.record(changes);
    let Some(step) = history.take_pending() else {
        return;
    };
    let writes = |change: &CellChange| {
        !disabled.contains(&change.row)
            && columns
                .iter()
                .any(|column| column.id == change.column && column.editable)
    };
    changes.extend(history.apply(step, writes, held));
}

/// Which notice replaces the rows (RC-TABLE-6.1): an error wins over loading, loading over
/// empty.
#[derive(Clone, Debug, PartialEq)]
enum Notice {
    Error(String),
    Loading(String),
    Empty(String),
}

/// The frame around the grid, which a `frameless` one leaves out.
fn grid_frame(theme: Theme, frameless: bool) -> Frame {
    let frame = Frame::new().fill(theme.canvas());
    if frameless {
        frame
    } else {
        frame
            .stroke(Stroke::new(1.0, theme.border()))
            .corner_radius(rusty_theme::radius(theme.tokens.radius))
    }
}

pub(super) fn show<T>(
    mut table: Table<'_, T>,
    ui: &mut Ui,
    state: &mut TableState,
    mut cell: impl FnMut(&mut Ui, &T, TableSlot<'_>),
) -> TableResponse {
    let id = table.id(ui);
    let mut memory: Memory = crate::common::memory::take_state(ui.ctx(), id);
    // A drag let go while no table drew is over (RC-FOCUS-3.3).
    if crate::common::drag::over(ui) {
        memory.row_drag = None;
        memory.column_drag = None;
        memory.resize.take_if(|resize| resize.origin.is_some());
    }
    let theme = Theme::of(ui);
    let mut query_changed = false;
    let mut layout_changed = false;

    // A sort on a column that left the table is dropped (RC-TABLE-2.2).
    let before = state.sort.len();
    state.sort.retain(|sorted| {
        table
            .columns
            .iter()
            .any(|column| column.id == sorted.column)
    });
    let dropped = state.sort.len() != before;

    let outer = ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = GAP;
        let hideable = table.columns.iter().any(|column| column.hideable);
        if table.filterable || hideable {
            // `.ui-table__toolbar { gap: 8px }`: the search box, then the columns menu at the end.
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                if table.filterable {
                    let label = table
                        .filter_label
                        .clone()
                        .unwrap_or_else(|| strings::FILTER_ROWS.to_owned());
                    let width = FILTER_WIDTH.min(ui.available_width());
                    let search = SearchField::new(label.clone(), &mut state.query)
                        .of_view()
                        .placeholder(label)
                        .width(width)
                        .id_salt(id.with("filter"))
                        .show(ui);
                    query_changed = search.changed;
                }
                if hideable {
                    layout_changed = columns_menu(ui, id, &table, state);
                }
            });
        }

        let presented = present(&table, state, &mut memory);
        let page_count = presented.pages;
        let pages_id = id.with("pagination-height");
        let pages_height: f32 = memory::load(ui.ctx(), pages_id)
            .unwrap_or_else(|| Size::Sm.control_height(theme.tokens));
        if table.fill_height && !table.page_scroll && page_count.is_some() {
            // The pagination stands under the grid, inside the pane both fill.
            let border = grid_frame(theme, table.frameless).total_margin().sum().y;
            let room = (ui.available_height() - border - GAP - pages_height).max(0.0);
            table.max_height = Some(table.max_height.map_or(room, |most| most.min(room)));
        }
        let mut run = Run::new(
            &mut table,
            state,
            &mut memory,
            theme,
            ui,
            id,
            (presented.page, presented.rows),
        );
        run.presented = presented.keys.presented;
        run.selectable = presented.keys.selectable;
        run.footer_rows = presented.top;
        run.groups = presented.groups;
        run.out.sort_changed = dropped;
        run.reveal(&presented.kept, &presented.page_roots);
        let response = run.grid(ui, &mut cell);
        let mut out = run.out;
        step_history(&mut table, &mut out.cells_changed);

        if let Some(count) = page_count {
            // `.ui-table__pagination { align-self: flex-end }`: placed by last pass's width.
            let width_id = id.with("pagination-width");
            let last: f32 = memory::load(ui.ctx(), width_id).unwrap_or(0.0);
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - last).max(0.0));
                // The page asked for stays the owner's; only the page shown is kept in range.
                let before = state.page.min(count);
                let mut page = before;
                let shown = Pagination::new(&mut page, count)
                    .label(strings::pagination_of(&table.label))
                    .show(ui);
                if page != before {
                    state.page = page;
                    out.page_changed = true;
                }
                let size = shown.rect.size();
                crate::common::keep_size(ui, width_id, last, size.x, "a table's pagination");
                crate::common::keep_size(
                    ui,
                    pages_id,
                    pages_height,
                    size.y,
                    "a table's pagination",
                );
            });
        }
        (response, out)
    });
    let (response, mut done) = outer.inner;
    if (done.sort_changed || query_changed || done.filter_changed)
        && table.page_size.is_some()
        && state.page != 1
    {
        // A change through the table's controls returns to the first page (RC-TABLE-10.3).
        state.page = 1;
        done.page_changed = true;
    }
    if memory.refocus {
        ui.ctx().request_repaint();
    }
    crate::common::memory::put_state(ui.ctx(), id, memory);
    done.response = response;
    done.query_changed = query_changed;
    done.layout_changed |= layout_changed;
    done
}

/// The toolbar's columns menu: a checkable item per hideable column, in display order, that
/// hides or shows it and stays open (RC-TABLE-8.1). Says whether the layout changed.
fn columns_menu<T>(ui: &mut Ui, id: Id, table: &Table<'_, T>, state: &mut TableState) -> bool {
    let ids: Vec<&str> = table
        .columns
        .iter()
        .map(|column| column.id.as_str())
        .collect();
    let order = crate::table::layout::ordered_columns(&ids, &state.layout);
    // At the toolbar's end, placed by last pass's width.
    let width_id = id.with("columns-menu-width");
    let last: f32 = memory::load(ui.ctx(), width_id).unwrap_or(0.0);
    ui.add_space((ui.available_width() - last).max(0.0));
    let mut changed = false;
    let (trigger, _) = DropdownMenu::new(strings::COLUMNS)
        .size(Size::Sm)
        .close_on_select(false)
        .show(ui, |menu| {
            for at in order {
                let Some(column) = table.columns.get(at) else {
                    continue;
                };
                if !column.hideable {
                    continue;
                }
                let mut shown = !state.layout.hidden.contains(&column.id);
                if menu.checkbox(&mut shown, column.header.as_str()).clicked() {
                    if shown {
                        state.layout.hidden.remove(&column.id);
                    } else {
                        state.layout.hidden.insert(column.id.clone());
                    }
                    changed = true;
                }
            }
        });
    let width = trigger.rect.width();
    crate::common::keep_size(ui, width_id, last, width, "a table's columns menu");
    changed
}

/// The rows the table presents: searched while the table owns the filter and draws the search
/// box, kept by the column filters while it owns the filter, sorted while it owns the sort, each
/// level among its siblings (RC-TABLE-2.2, RC-TABLE-2.5, RC-TABLE-2.8, RC-TABLE-9.3). Returns the
/// current page's drawn rows, the keys of every presented row on any page, the top-level
/// presented rows on every page (for the summary row, RC-TABLE-12.1), and the page count
/// when the table pages (RC-TABLE-10.1, RC-TABLE-10.2); a page past the last shows the last.
fn present<'a, T>(
    table: &Table<'a, T>,
    state: &mut TableState,
    memory: &mut Memory,
) -> Presented<'a, T> {
    let mut forest = Forest::build(table.rows, table.child_rows.as_ref());
    let (pinned_top, pinned_bottom) = order_rows(table, state, &mut forest, &mut memory.order);
    let roots = forest.roots.as_slice();
    let (shown, pages) = match table.page_size {
        None => (0..roots.len(), None),
        Some(size) => {
            let count = table.row_count.unwrap_or(roots.len());
            let pages = count.div_ceil(size).max(1);
            // Pages count from 1; a page past the last waits for its rows to come back.
            state.page = state.page.max(1);
            let shown = state.page.min(pages);
            if table.row_count.is_some() {
                (0..roots.len(), Some(pages))
            } else {
                let start = (shown - 1) * size;
                let end = (start + size).min(roots.len());
                (start.min(end)..end, Some(pages))
            }
        }
    };
    let page_roots = slice_part(roots, shown.clone());
    let key: &dyn Fn(&T) -> String = &table.key;
    let groupings = resolve_groupings(table, state);
    let mut groups = Vec::new();
    let pinned = [pinned_top.as_slice(), pinned_bottom.as_slice()];
    // Groups' values and `has_detail` may change under the owner's revision.
    let order = memory
        .order
        .clone()
        .filter(|_| groupings.is_empty() && table.has_detail.is_none());
    let earlier = memory.page.take().filter(|kept| {
        let same = |order| Arc::ptr_eq(order, &kept.order);
        order.as_ref().is_some_and(same) && kept.roots == shown && kept.expanded == state.expanded
    });
    let page = match &earlier {
        Some(kept) => Arc::clone(&kept.nodes),
        None => page_nodes(
            table,
            state,
            &forest,
            page_roots,
            pinned,
            &groupings,
            &mut groups,
        ),
    };
    memory.page = earlier.or_else(|| {
        Some(KeptPage {
            order: order?,
            expanded: state.expanded.clone(),
            roots: shown,
            nodes: Arc::clone(&page),
        })
    });
    let (kept, page_root_keys) = if table.reveal.is_some() {
        let kept = forest
            .walk(&forest.roots, |_| true)
            .into_iter()
            .map(|(at, _)| at)
            .chain(pinned_top.iter().copied())
            .chain(pinned_bottom.iter().copied())
            .filter_map(|at| forest.row(at).map(key))
            .collect();
        let page_root_keys = page_roots
            .iter()
            .chain(&pinned_top)
            .chain(&pinned_bottom)
            .filter_map(|at| forest.row(*at).map(key))
            .collect();
        (kept, page_root_keys)
    } else {
        (BTreeSet::new(), BTreeSet::new())
    };
    let keys = reach(table, state, &forest, pinned, memory);
    let top = if table.columns.iter().any(|column| column.footer.is_some()) {
        pinned_top
            .iter()
            .chain(roots)
            .chain(&pinned_bottom)
            .filter_map(|at| forest.row(*at))
            .collect()
    } else {
        Vec::new()
    };
    Presented {
        kept,
        page_roots: page_root_keys,
        page,
        rows: forest.rows,
        keys,
        top,
        pages,
        groups,
    }
}

/// The drawn rows of the page of `page_roots`, between the ones `pinned` at each edge, and the page's
/// `groups`.
fn page_nodes<'a, T>(
    table: &Table<'a, T>,
    state: &TableState,
    forest: &Forest<'a, T>,
    page_roots: &[usize],
    [top, bottom]: [&[usize]; 2],
    groupings: &[Grouping<'_, T>],
    groups: &mut Vec<GroupHead<'a, T>>,
) -> Arc<[Node]> {
    let key: &dyn Fn(&T) -> String = &table.key;
    let has_detail = table.has_detail.as_deref();
    let pinned_nodes = |rows: &[usize], pin| -> Vec<Node> {
        let nodes = rows.iter().filter_map(|at| {
            Some(Node {
                row: Some(*at),
                key: key(forest.row(*at)?),
                level: 1,
                kind: NodeKind::Data,
                expandable: false,
                expanded: false,
                parent: None,
                group: None,
                pin: Some(pin),
            })
        });
        nodes.collect()
    };
    let layout = RowLayout {
        forest,
        key,
        has_detail,
        expanded: &state.expanded,
    };
    let mut nodes = pinned_nodes(top, RowPin::Top);
    if groupings.is_empty() {
        layout.add(page_roots, 0, None, &mut nodes);
    } else {
        // Group keys avoid every row key, drawn or not (RC-TABLE-13.1).
        let mut reserved: BTreeSet<String> = forest.rows.iter().map(|row| key(row)).collect();
        let positioned: Vec<(usize, &'a T)> = page_roots
            .iter()
            .filter_map(|at| Some((*at, forest.row(*at)?)))
            .collect();
        let grouped = group_rows(&positioned, groupings, &mut reserved, groups);
        let depth = groupings.len();
        let mut stack: Vec<(&Grouped, Option<String>)> =
            grouped.iter().rev().map(|item| (item, None)).collect();
        while let Some((item, parent)) = stack.pop() {
            match item {
                Grouped::Group(at, children) => {
                    let Some(head) = groups.get(*at).filter(|head| !head.rows.is_empty()) else {
                        continue;
                    };
                    let open = !state.collapsed_groups.contains(&head.key);
                    nodes.push(Node {
                        row: None,
                        key: head.key.clone(),
                        level: head.level,
                        kind: NodeKind::Group,
                        expandable: true,
                        expanded: open,
                        parent,
                        group: Some(*at),
                        pin: None,
                    });
                    if open {
                        stack.extend(
                            children
                                .iter()
                                .rev()
                                .map(|child| (child, Some(head.key.clone()))),
                        );
                    }
                }
                Grouped::Row(at) => {
                    layout.add(&[*at], depth, parent.as_deref(), &mut nodes);
                }
            }
        }
    }
    nodes.extend(pinned_nodes(bottom, RowPin::Bottom));
    nodes.into()
}

/// The keys the rows of `forest` give between the ones `pinned` at each edge, those of the last pass
/// while the kept order and the open rows are the same.
fn reach<T>(
    table: &Table<'_, T>,
    state: &TableState,
    forest: &Forest<'_, T>,
    [top, bottom]: [&[usize]; 2],
    memory: &mut Memory,
) -> ReachedKeys {
    // Only select all, ranges, kept detail heights and loading more read the keys.
    if table.selection_mode != SelectionMode::Multiple
        && table.has_detail.is_none()
        && !table.load_more
    {
        memory.reached = None;
        return ReachedKeys {
            presented: Arc::default(),
            selectable: None,
        };
    }
    // Select all reaches the rows under closed rows too (RC-TABLE-3.1).
    let nests = table.child_rows.is_some() && table.selection_mode == SelectionMode::Multiple;
    if let (Some(order), Some(reached)) = (&memory.order, &memory.reached)
        && Arc::ptr_eq(order, &reached.order)
        && reached.expanded == state.expanded
        && reached.keys.selectable.is_some() == nests
    {
        return reached.keys.clone();
    }
    let keys_of = |open: &dyn Fn(usize) -> bool| -> Arc<[String]> {
        let walked = forest.walk(&forest.roots, open);
        let drawn = walked.iter().map(|(at, _)| at);
        top.iter()
            .chain(drawn)
            .chain(bottom)
            .filter_map(|at| forest.row(*at).map(&table.key))
            .collect()
    };
    let is_open = |at| {
        forest
            .row(at)
            .is_some_and(|row| state.expanded.contains(&(table.key)(row)))
    };
    let keys = ReachedKeys {
        presented: keys_of(&is_open),
        selectable: nests.then(|| keys_of(&|_| true)),
    };
    memory.reached = memory.order.clone().map(|order| Reached {
        order,
        expanded: state.expanded.clone(),
        keys: keys.clone(),
    });
    keys
}

/// The table's groupings: columns by id with their values and headers, computed groupings as
/// given, each descending while the table sorts its column descending; unknown ids are skipped
/// (RC-TABLE-13.1).
fn resolve_groupings<'g, T>(table: &'g Table<'_, T>, state: &TableState) -> Vec<Grouping<'g, T>> {
    let descending = |id: &str| {
        state
            .sort
            .iter()
            .any(|sorted| sorted.column == id && sorted.direction == SortDirection::Descending)
    };
    table
        .group_by
        .iter()
        .filter_map(|entry| match entry {
            GroupBy::Column(id) => {
                let column = table.columns.iter().find(|column| &column.id == id)?;
                Some(Grouping {
                    id: id.clone(),
                    label: column.header.clone(),
                    value: &*column.value,
                    descending: descending(id),
                })
            }
            GroupBy::Computed { id, label, value } => Some(Grouping {
                id: id.clone(),
                label: label.clone(),
                value: &**value,
                descending: descending(id),
            }),
        })
        .collect()
}

/// What [`present`] gives a pass.
struct Presented<'a, T> {
    /// What a reveal needs, while one is asked for (RC-TABLE-19.2): the keys the search and
    /// filters keep, nested ones included, and the keys of the page's top-level rows.
    kept: BTreeSet<String>,
    page_roots: BTreeSet<String>,
    page: Arc<[Node]>,
    /// Every row given, by the place its nodes name.
    rows: Vec<&'a T>,
    keys: ReachedKeys,
    top: Vec<&'a T>,
    pages: Option<usize>,
    groups: Vec<GroupHead<'a, T>>,
}

pub(super) struct Run<'r, 'a, T> {
    pub(super) table: &'r mut Table<'a, T>,
    state: &'r mut TableState,
    memory: &'r mut Memory,
    theme: Theme,
    pub(super) id: Id,
    lanes: Vec<Lane>,
    /// Each lane's pinned edge.
    pins: Vec<Option<ColumnPin>>,
    /// Each pinned lane's distance from its edge: the widths of the pinned lanes between them.
    pin_offsets: Vec<f32>,
    /// The scroll area's view, in content coordinates, while the grid draws.
    view: Rect,
    /// The grid's top-left corner on screen while it draws.
    origin: Pos2,
    /// Each lane's width, and where it starts from the grid's left edge.
    widths: Vec<f32>,
    lefts: Vec<f32>,
    /// The drawn rows of the current page.
    page: Arc<[Node]>,
    /// Every row given, nested ones included, by the place a node names.
    pub(super) rows: Vec<&'a T>,
    /// The keys of every row the table presents, on any page, in order; empty where nothing reads
    /// them ([`reach`]).
    presented: Arc<[String]>,
    /// [`ReachedKeys::selectable`].
    selectable: Option<Arc<[String]>>,
    /// Each body row's top from the body's start, and the body's end last.
    tops: Vec<f32>,
    row_height: f32,
    notice: Option<Notice>,
    current: Option<Spot>,
    next: Option<Spot>,
    refocus: bool,
    /// Rows in a page of the view, for Page Up and Page Down.
    view_rows: usize,
    out: TableResponse,
    row_header: usize,
    /// The lane holding the expand buttons and the nesting indent, while rows nest or expand.
    tree_lane: Option<usize>,
    /// Whether the rows reorder this pass: asked for, and no sort the table owns (RC-TABLE-5.1).
    reorders: bool,
    /// The lane whose cells start with the drag handles.
    handle_lane: Option<usize>,
    /// The keys of the page's top-level rows, the rows that move and the drop targets.
    order: Vec<String>,
    /// The page index of each key of `order`.
    order_at: Vec<usize>,
    /// Where the body starts on screen while the grid draws.
    body_top: f32,
    /// The top-level rows the table presents on every page, for the summary row.
    footer_rows: Vec<&'a T>,
    /// The page's groups, by their place in the group header rows' nodes (RC-TABLE-13).
    groups: Vec<GroupHead<'a, T>>,
    /// A revealed row (from 0) and lane to scroll into view this pass (RC-TABLE-19.1).
    reveal_at: Option<(usize, Option<usize>)>,
    /// Where a table that scrolls with its page asks the page to scroll to (RC-TABLE-7.7).
    page_target: Cell<Option<Rect>>,
    /// What this pass drew, in order, while the table has a menu (RC-TABLE-20.1).
    pub(super) drawn: Vec<super::menu::Drawn>,
}

impl<'r, 'a, T> Run<'r, 'a, T> {
    fn new(
        table: &'r mut Table<'a, T>,
        state: &'r mut TableState,
        memory: &'r mut Memory,
        theme: Theme,
        ui: &Ui,
        id: Id,
        (page, rows): (Arc<[Node]>, Vec<&'a T>),
    ) -> Self {
        let mut lanes = Vec::new();
        let mut pins = Vec::new();
        let ids: Vec<&str> = table
            .columns
            .iter()
            .map(|column| column.id.as_str())
            .collect();
        let column_pins: Vec<Option<ColumnPin>> =
            table.columns.iter().map(|column| column.pin).collect();
        let drawn = arrange_columns(&ids, &column_pins, &state.layout);
        // Without a drawn data column there is nothing to select or act on (RC-TABLE-8.1).
        let no_columns = drawn.is_empty();
        if !no_columns {
            let pin_of = |at: usize| column_pins.get(at).copied().flatten();
            let pinned = |edge| drawn.iter().any(|&at| pin_of(at) == Some(edge));
            // The selection column pins with the start columns, the actions column with the end
            // columns (RC-TABLE-8.6).
            if table.selection_mode == SelectionMode::Multiple {
                lanes.push(Lane::Select);
                pins.push(pinned(ColumnPin::Start).then_some(ColumnPin::Start));
            }
            for &at in &drawn {
                lanes.push(Lane::Data(at));
                pins.push(pin_of(at));
            }
            if table.row_controls {
                lanes.push(Lane::Actions);
                pins.push(pinned(ColumnPin::End).then_some(ColumnPin::End));
            }
        }
        let notice = if lanes.is_empty() {
            None
        } else if let Some(error) = &table.error {
            Some(Notice::Error(error.clone()))
        } else if table.loading {
            Some(Notice::Loading(
                table
                    .loading_message
                    .clone()
                    .unwrap_or_else(|| strings::LOADING.to_owned()),
            ))
        } else if page.is_empty() && table.loading_more {
            // The loader row stands alone in place of the empty notice (RC-TABLE-12.2).
            None
        } else if page.is_empty() {
            let message = table.empty_text.as_deref().unwrap_or(strings::NO_RESULTS);
            (!message.is_empty()).then(|| Notice::Empty(message.to_owned()))
        } else {
            None
        };
        let row_height = if table.size == Size::Sm { 32.0 } else { 40.0 };
        let row_header = table
            .columns
            .iter()
            .position(|column| column.row_header)
            .unwrap_or(0);
        let mut run = Self {
            table,
            state,
            memory,
            theme,
            id,
            lanes,
            pins,
            pin_offsets: Vec::new(),
            view: Rect::NOTHING,
            origin: Pos2::ZERO,
            widths: Vec::new(),
            lefts: Vec::new(),
            page: if notice.is_some() || no_columns {
                Arc::default()
            } else {
                page
            },
            rows,
            presented: Arc::default(),
            selectable: None,
            tops: Vec::new(),
            row_height,
            notice,
            current: None,
            next: None,
            refocus: false,
            view_rows: 1,
            out: TableResponse::of(ui.response()),
            row_header,
            tree_lane: None,
            reorders: false,
            handle_lane: None,
            order: Vec::new(),
            order_at: Vec::new(),
            body_top: 0.0,
            footer_rows: Vec::new(),
            groups: Vec::new(),
            reveal_at: None,
            page_target: Cell::new(None),
            drawn: Vec::new(),
        };
        // A sort the table owns suspends reordering: it would sort a moved row straight back.
        let grouped = run.page.iter().any(|node| node.kind == NodeKind::Group);
        run.reorders = run.table.reorder.is_some()
            && (run.table.owner_sorts || run.state.sort.is_empty())
            && run.notice.is_none()
            && !grouped;
        if run.reorders {
            run.handle_lane = run.first_data_lane();
            run.order_at = run
                .page
                .iter()
                .enumerate()
                .filter(|(_, node)| {
                    node.level == 1 && node.kind == NodeKind::Data && node.pin.is_none()
                })
                .map(|(at, _)| at)
                .collect();
            run.order = run
                .order_at
                .iter()
                .filter_map(|&at| run.page.get(at).map(|node| node.key.clone()))
                .collect();
        } else {
            run.memory.row_drag = None;
            run.memory.key_drag = None;
        }
        if run.table.child_rows.is_some() || run.table.has_detail.is_some() || grouped {
            let named = run
                .table
                .tree_column
                .as_ref()
                .and_then(|id| run.lane_of(id));
            run.tree_lane = named.or_else(|| run.first_data_lane());
        }
        run.forget_gone_columns();
        let texts = run.page_texts(ui);
        run.layout_columns(ui, texts.as_ref());
        run.layout_rows(ui, texts.as_ref());
        run.resolve_current(ui);
        run.revoke_edit();
        run
    }

    /// Ends the filter dialog, the resize and the drag of a column that is no longer drawn
    /// (RC-TABLE-8.2).
    fn forget_gone_columns(&mut self) {
        let drawn: BTreeSet<&str> = self
            .lanes
            .iter()
            .filter_map(|lane| Some(self.column_of(*lane)?.id.as_str()))
            .collect();
        let gone = |column: &str| !drawn.contains(column);
        let memory = &mut *self.memory;
        memory.filter_open.take_if(|column| gone(column));
        memory.resize.take_if(|resize| gone(&resize.column));
        if memory.column_drag.take_if(|column| gone(column)).is_some() {
            memory.column_drop = None;
        }
        memory.column_drop.take_if(|(column, _)| gone(column));
    }

    fn columns(&self) -> &'a [TableColumn<'a, T>] {
        self.table.columns
    }

    fn lane(&self, lane: usize) -> Option<Lane> {
        self.lanes.get(lane).copied()
    }

    fn node(&self, at: usize) -> Option<&Node> {
        self.page.get(at)
    }

    /// The row `node` draws; none for a group's header.
    fn row_of(&self, node: &Node) -> Option<&'a T> {
        self.rows.get(node.row?).copied()
    }

    /// The row the body row `at` draws.
    fn row_at(&self, at: usize) -> Option<&'a T> {
        self.row_of(self.node(at)?)
    }

    fn column(&self, at: usize) -> Option<&'a TableColumn<'a, T>> {
        self.columns().get(at)
    }

    /// The data column a lane shows; none for the selection and the row actions.
    fn column_of(&self, lane: Lane) -> Option<&'a TableColumn<'a, T>> {
        match lane {
            Lane::Data(at) => self.column(at),
            Lane::Select | Lane::Actions => None,
        }
    }

    /// The data column drawn at `lane`.
    fn data_column(&self, lane: usize) -> Option<&'a TableColumn<'a, T>> {
        self.column_of(self.lane(lane)?)
    }

    fn first_data_lane(&self) -> Option<usize> {
        let mut lanes = self.lanes.iter();
        lanes.position(|lane| matches!(lane, Lane::Data(_)))
    }

    /// The lane that shows the column `id`.
    fn lane_of(&self, id: &str) -> Option<usize> {
        self.lanes
            .iter()
            .position(|lane| self.column_of(*lane).is_some_and(|column| column.id == id))
    }

    /// A body row's top from the body's start; past the last row, the body's end.
    fn row_top(&self, at: usize) -> f32 {
        self.tops
            .get(at)
            .or(self.tops.last())
            .copied()
            .unwrap_or_default()
    }

    /// A body row's height.
    fn row_span(&self, at: usize) -> f32 {
        self.row_top(at + 1) - self.row_top(at)
    }

    fn lane_width(&self, lane: usize) -> f32 {
        self.widths.get(lane).copied().unwrap_or_default()
    }

    /// Where a lane starts from the grid's left edge, pinned or not.
    fn natural_left(&self, lane: usize) -> f32 {
        self.lefts.get(lane).copied().unwrap_or_default()
    }

    fn lane_pin(&self, lane: usize) -> Option<ColumnPin> {
        self.pins.get(lane).copied().flatten()
    }

    fn pin_offset(&self, lane: usize) -> f32 {
        self.pin_offsets.get(lane).copied().unwrap_or_default()
    }

    fn lane_key(&self, lane: Lane) -> &str {
        match lane {
            Lane::Select => "\u{0}select",
            Lane::Actions => "\u{0}actions",
            Lane::Data(_) => self.column_of(lane).map_or("", |column| column.id.as_str()),
        }
    }

    fn wrap_of(&self, column: &TableColumn<'_, T>) -> CellWrap {
        column.wrap.unwrap_or(self.table.wrap)
    }

    /// Whether the rows' heights follow the texts of `column`.
    fn wraps(&self, column: &TableColumn<'_, T>) -> bool {
        self.wrap_of(column) != CellWrap::NoWrap && !column.custom
    }

    /// What the texts measured this pass follow; none without a revision, or where no column takes
    /// its width or the rows' heights from them.
    fn page_texts(&self, ui: &Ui) -> Option<PageTexts> {
        let revision = self.table.revision?;
        let mut columns = self.lanes.iter().filter_map(|lane| self.column_of(*lane));
        if !columns.any(|column| column.width == ColumnWidth::Content || self.wraps(column)) {
            return None;
        }
        let tokens = self.theme.tokens;
        let rows = self.page.iter();
        let rows: Vec<(&str, bool)> = rows
            .map(|node| (node.key.as_str(), node.kind == NodeKind::Data))
            .collect();
        let fonts = [Weight::Regular, Weight::Strong]
            .map(|weight| self.theme.font(tokens.font_size_md, weight));
        let sizes = [tokens.icon_size_sm, ui.ctx().pixels_per_point()].map(f32::to_bits);
        let probe = crate::common::atlas_probe(ui);
        let key = egui::util::hash((revision, rows, fonts, sizes, Arc::as_ptr(&probe).addr()));
        Some(PageTexts { key, probe })
    }

    /// The declared track of a data column, with a kept or previewed width over it.
    fn track(&self, ui: &Ui, texts: Option<&PageTexts>, column: &TableColumn<'_, T>) -> Track {
        let declared = column.declared();
        let (min, max) = declared.bounds();
        let kept = match &self.memory.resize {
            Some(resize) if resize.column == column.id => {
                let (min, max) = declared.resize_bounds();
                Some(resize.width.clamp(min, max))
            }
            _ => self.state.widths.get(&column.id).copied(),
        };
        if let Some(width) = kept.filter(|width| width.is_finite() && *width > 0.0) {
            return Track {
                width: ColumnWidth::Points(width.clamp(min, max)),
                ..declared
            };
        }
        if declared.width == ColumnWidth::Content {
            let id = self.id.with(("content-width", &column.id));
            let inputs = (&column.header, column.sortable);
            let measure = || self.measure_column(ui, column);
            let width: f32 = measured(ui, texts, id, inputs, measure);
            return Track {
                width: ColumnWidth::Points(width.clamp(min, max)),
                ..declared
            };
        }
        declared
    }

    /// The widest header or text cell of a `content` column (RC-TABLE-4.1).
    fn measure_column(&self, ui: &Ui, column: &TableColumn<'_, T>) -> f32 {
        let tokens = self.theme.tokens;
        let header_font = self.theme.font(tokens.font_size_md, Weight::Strong);
        let font = self.theme.font(tokens.font_size_md, Weight::Regular);
        let measure = |text: &str, font: egui::FontId| {
            ui.fonts_mut(|fonts| {
                fonts
                    .layout_no_wrap(text.to_owned(), font, Color32::WHITE)
                    .size()
                    .x
            })
        };
        let mut widest = measure(&column.header, header_font.clone());
        if column.sortable {
            widest += SORT_GAP + tokens.icon_size_sm;
        }
        for node in self.page.iter() {
            if node.kind == NodeKind::Data
                && let Some(row) = self.row_of(node)
                && let Some(text) = column.text_of(row)
            {
                let font = if column.is_strong(row) {
                    header_font.clone()
                } else {
                    font.clone()
                };
                widest = widest.max(measure(&text, font));
            }
        }
        (widest + 2.0 * PADDING).ceil()
    }

    fn layout_columns(&mut self, ui: &Ui, texts: Option<&PageTexts>) {
        // Reserve exactly the border that the grid will draw.
        let margin = grid_frame(self.theme, self.table.frameless)
            .total_margin()
            .sum()
            .x;
        let available = (ui.available_width() - margin).max(0.0).floor();
        let tracks: Vec<Track> = self
            .lanes
            .iter()
            .map(|lane| match lane {
                Lane::Select => Track {
                    width: ColumnWidth::Points(SELECTION_WIDTH),
                    min: None,
                    max: None,
                },
                Lane::Actions => Track {
                    width: ColumnWidth::Points(self.table.actions_width),
                    min: None,
                    max: None,
                },
                Lane::Data(at) => self
                    .column(*at)
                    .map_or_else(Track::default, |column| self.track(ui, texts, column)),
            })
            .collect();
        self.widths = whole_widths(track_widths(&tracks, available));
        let mut left = 0.0;
        self.lefts = self
            .widths
            .iter()
            .map(|width| {
                let start = left;
                left += width;
                start
            })
            .collect();
        let mut start = 0.0;
        let mut offsets = vec![0.0; self.lanes.len()];
        for ((offset, pin), width) in offsets.iter_mut().zip(&self.pins).zip(&self.widths) {
            if *pin == Some(ColumnPin::Start) {
                *offset = start;
                start += width;
            }
        }
        let mut end = 0.0;
        for ((offset, pin), width) in offsets.iter_mut().zip(&self.pins).zip(&self.widths).rev() {
            if *pin == Some(ColumnPin::End) {
                end += width;
                *offset = end;
            }
        }
        self.pin_offsets = offsets;
    }

    /// Where a lane starts from the grid's left edge: its place, or held at its pinned edge of
    /// the view (RC-TABLE-8.6).
    fn lane_left(&self, lane: usize) -> f32 {
        let natural = self.natural_left(lane);
        match self.lane_pin(lane) {
            Some(ColumnPin::Start) => natural.max(self.view.min.x + self.pin_offset(lane)),
            Some(ColumnPin::End) => natural.min(self.view.max.x - self.pin_offset(lane)),
            None => natural,
        }
    }

    /// A lane's cell in a row that starts at `left`.
    fn lane_rect(&self, left: f32, lane: usize, top: f32, height: f32) -> Rect {
        Rect::from_min_size(
            pos2(left + self.lane_left(lane), top),
            vec2(self.lane_width(lane), height),
        )
    }

    /// The lanes in drawing order: pinned lanes last, so they cover the lanes scrolled under them.
    fn draw_order(&self) -> Vec<usize> {
        let lanes = 0..self.lanes.len();
        lanes
            .clone()
            .filter(|lane| self.lane_pin(*lane).is_none())
            .chain(lanes.filter(|lane| self.lane_pin(*lane).is_some()))
            .collect()
    }

    /// Each body row's top: a fixed row height, or, where a cell wraps, its tallest text
    /// (RC-TABLE-1.6).
    fn layout_rows(&mut self, ui: &Ui, texts: Option<&PageTexts>) {
        let wrapping: Vec<(usize, &TableColumn<'_, T>)> = self
            .lanes
            .iter()
            .enumerate()
            .filter_map(|(lane, kind)| Some((lane, self.column_of(*kind)?)))
            .filter(|(_, column)| self.wraps(column))
            .collect();
        let heights: Arc<[f32]> = if wrapping.is_empty() {
            Arc::default()
        } else {
            let widths: Vec<(&str, u32)> = wrapping
                .iter()
                .map(|(lane, column)| (column.id.as_str(), self.lane_width(*lane).to_bits()))
                .collect();
            let measure = || self.text_heights(ui, &wrapping);
            measured(ui, texts, self.id.with("text-heights"), widths, measure)
        };
        let mut tops = Vec::with_capacity(self.page.len() + 1);
        let mut top = 0.0;
        for (at, node) in self.page.iter().enumerate() {
            tops.push(top);
            top += match node.kind {
                // `.ui-table__group-cell { height: 36px }`, 32 in a small table.
                NodeKind::Group if self.table.size == Size::Sm => 32.0,
                NodeKind::Group => 36.0,
                NodeKind::Detail => {
                    let known = self.memory.detail_heights.get(&node.key);
                    known.copied().unwrap_or(self.row_height).ceil()
                }
                NodeKind::Data => {
                    let text = heights.get(at).copied().unwrap_or_default();
                    self.row_height.max(text).ceil()
                }
            };
        }
        tops.push(top);
        self.tops = tops;
    }

    /// The height each row of the page needs for its texts in the `wrapping` lanes; none for a
    /// row without cells.
    fn text_heights(&self, ui: &Ui, wrapping: &[(usize, &TableColumn<'_, T>)]) -> Arc<[f32]> {
        let height = |node: &Node| {
            let texts = wrapping.iter().filter_map(|&(lane, column)| {
                let row = self.row_of(node)?;
                let text = column.text_of(row)?;
                let look = (Color32::WHITE, column.is_strong(row));
                let galley = self.cell_galley(ui, &text, column, lane, look);
                Some(galley.size().y + 2.0 * WRAP_PADDING)
            });
            texts.fold(0.0, f32::max)
        };
        let page = self.page.iter();
        page.map(|node| match node.kind {
            NodeKind::Data => height(node),
            NodeKind::Detail | NodeKind::Group => 0.0,
        })
        .collect()
    }

    /// A cell's text laid out for its column: one line cut with an ellipsis, or wrapped.
    fn cell_galley(
        &self,
        ui: &Ui,
        text: &str,
        column: &TableColumn<'_, T>,
        lane: usize,
        (color, strong): (Color32, bool),
    ) -> Arc<Galley> {
        let tokens = self.theme.tokens;
        let weight = if strong {
            Weight::Strong
        } else {
            Weight::Regular
        };
        let font = self.theme.font(tokens.font_size_md, weight);
        let width = (self.lane_width(lane) - 2.0 * PADDING).max(0.0);
        let wrap = self.wrap_of(column);
        if wrap == CellWrap::NoWrap {
            return one_line(ui, text, font, color, width).0;
        }
        let mut job = LayoutJob::single_section(text.to_owned(), TextFormat::simple(font, color));
        // egui breaks between words, and inside a word only when it fits nowhere else, so
        // both wrapping modes read the same.
        job.wrap = TextWrapping {
            max_width: width,
            break_anywhere: false,
            ..TextWrapping::default()
        };
        job.halign = match column.align {
            ColumnAlign::Start => Align::LEFT,
            ColumnAlign::Center => Align::Center,
            ColumnAlign::End => Align::RIGHT,
        };
        ui.fonts_mut(|fonts| fonts.layout_job(job))
    }

    /// Where focus stands this pass: the remembered row and cell, found again by key.
    fn resolve_current(&mut self, ui: &Ui) {
        if self.lanes.is_empty() {
            return;
        }
        let rows = self.body_count();
        self.take_retry_focus(ui);
        let remembered = self.memory.current.clone().unwrap_or(Current {
            row: if self.notice.is_some() {
                RowRef::Notice
            } else if let Some(first) = self.page.first()
                && rows > 0
            {
                RowRef::Body(first.key.clone())
            } else {
                RowRef::Header
            },
            lane: None,
            part: Part::Cell,
            at: 1,
        });
        let lane = remembered.lane.as_ref().and_then(|key| {
            self.lanes
                .iter()
                .position(|lane| self.lane_key(*lane) == key)
        });
        let row = match &remembered.row {
            RowRef::Header => 0,
            RowRef::Footer if self.has_footer() => self.footer_spot_row(),
            RowRef::Footer => rows,
            RowRef::Notice if self.notice.is_some() => 1,
            RowRef::Notice => rows.min(1),
            RowRef::Body(key) => {
                if self.notice.is_some() {
                    // The notice takes the focus of the row it covers (RC-TABLE-6.1).
                    self.memory.refocus |= self.row_had_focus(ui, key);
                    1
                } else if let Some(at) = self.page.iter().position(|node| &node.key == key) {
                    at + 1
                } else {
                    // The row went: the row now at its place takes focus.
                    self.memory.refocus |= self.row_had_focus(ui, key);
                    remembered.at.clamp(rows.min(1), rows)
                }
            }
        };
        let lane = if row == 0 || self.notice.is_some() && row == 1 {
            if row == 0 {
                Some(lane.unwrap_or(0))
            } else {
                None
            }
        } else {
            lane
        };
        let part = match remembered.part {
            Part::Resizer if row == 0 && lane.is_some_and(|lane| self.resizable(lane)) => {
                Part::Resizer
            }
            Part::Filter if row == 0 && lane.is_some_and(|lane| self.filterable(lane)) => {
                Part::Filter
            }
            Part::Handle if row > 0 && lane.is_some() && lane == self.handle_lane => {
                if self.has_handle(row) {
                    Part::Handle
                } else {
                    Part::Cell
                }
            }
            Part::Cell | Part::Filter | Part::Resizer | Part::Handle => Part::Cell,
        };
        self.current = Some(Spot { row, lane, part });
        let notice = self.notice_id();
        if self.notice.is_none() && ui.memory(|memory| memory.has_focus(notice)) {
            // The rows are back, or came in: the notice hands them its focus.
            self.memory.refocus = true;
        }
        self.refocus = std::mem::take(&mut self.memory.refocus);
        self.end_key_drag(ui);
    }

    /// Takes the focus back from a Retry link that is going with its notice (RC-TABLE-6.1).
    fn take_retry_focus(&mut self, ui: &Ui) {
        let Some(link) = self.memory.retry_focus.take() else {
            return;
        };
        if matches!(self.notice, Some(Notice::Error(_))) && self.table.retry
            || !ui.memory(|memory| memory.has_focus(link))
        {
            return;
        }
        self.memory.refocus = true;
        if let Some(current) = &mut self.memory.current
            && !matches!(current.row, RowRef::Body(_))
        {
            *current = Current {
                row: RowRef::Notice,
                lane: None,
                part: Part::Cell,
                at: 1,
            };
        }
    }

    /// Ends a keyboard drag whose handle lost focus, also to an Escape (RC-TABLE-5.1).
    fn end_key_drag(&mut self, ui: &Ui) {
        let Some(drag) = &self.memory.key_drag else {
            return;
        };
        let on_handle = self.current.is_some_and(|spot| {
            let row = self.page.get(spot.row.wrapping_sub(1));
            spot.part == Part::Handle && row.is_some_and(|node| node.key == drag.handle)
        });
        let id = self.handle_id(&drag.handle);
        let focused = self.refocus || ui.memory(|memory| memory.has_focus(id));
        if !(on_handle && focused) {
            self.memory.key_drag = None;
            // egui drops focus on Escape before the pass: the handle takes it back.
            if on_handle && focus_is_free(ui, id) && take_escape_key(ui) {
                self.refocus = true;
            }
        }
    }

    /// Whether focus is on the row `key`, one of its cells or its handle, drawn now or not.
    fn row_had_focus(&self, ui: &Ui, key: &str) -> bool {
        let Some(focused) = ui.memory(egui::Memory::focused) else {
            return false;
        };
        focused == self.row_id(key)
            || focused == self.handle_id(key)
            || self
                .lanes
                .iter()
                .any(|lane| focused == self.cell_id(key, *lane))
    }

    fn handle_id(&self, key: &str) -> Id {
        self.row_id(key).with("handle")
    }

    /// Body rows, or 1 for the notice row.
    fn body_count(&self) -> usize {
        if self.notice.is_some() {
            1
        } else {
            self.page.len()
        }
    }

    fn resizable(&self, lane: usize) -> bool {
        self.data_column(lane)
            .is_some_and(|column| column.resizable)
    }

    fn filterable(&self, lane: usize) -> bool {
        self.data_column(lane)
            .is_some_and(|column| column.filter.is_some())
    }

    fn notice_id(&self) -> Id {
        self.id.with("notice")
    }

    fn row_id(&self, key: &str) -> Id {
        self.id.with(("row", key))
    }

    fn cell_id(&self, key: &str, lane: Lane) -> Id {
        self.id.with(("cell", key, self.lane_key(lane)))
    }

    fn header_id(&self, lane: Lane) -> Id {
        self.column_header_id(self.lane_key(lane))
    }

    fn column_header_id(&self, key: &str) -> Id {
        self.id.with(("header", key))
    }

    fn resizer_id(&self, lane: Lane) -> Id {
        self.id.with(("resizer", self.lane_key(lane)))
    }

    /// The group row's height: `.ui-table__column-group { height: 32px }`, none without groups.
    fn group_height(&self) -> f32 {
        if self.table.groups.is_empty() {
            0.0
        } else {
            GROUP_HEIGHT
        }
    }

    fn header_height(&self) -> f32 {
        self.group_height() + self.row_height
    }

    fn content_width(&self) -> f32 {
        self.widths.iter().sum()
    }

    /// The height of everything the grid scrolls through.
    fn content_height(&self) -> f32 {
        let body = match self.notice {
            Some(_) => self.memory.notice_height.max(self.row_height),
            None => self.tops.last().copied().unwrap_or(0.0),
        };
        let trailing = if self.table.trailing.is_some() {
            self.memory.trailing_height.max(self.row_height)
        } else {
            0.0
        };
        self.header_height() + body + self.loader_height() + trailing + self.footer_height()
    }

    /// The scroll area with the grid in it.
    fn grid(&mut self, ui: &mut Ui, cell: &mut impl FnMut(&mut Ui, &T, TableSlot<'_>)) -> Response {
        let frame = grid_frame(self.theme, self.table.frameless);
        let content = vec2(self.content_width(), self.content_height());
        let max_height = (self.table.max_height)
            .filter(|_| !self.table.page_scroll)
            .unwrap_or(f32::INFINITY);
        let members = crate::common::access::Members::of(ui);
        // What shows of the page a table without a vertical scroll of its own is on.
        let page = self.table.page_scroll.then(|| ui.clip_rect().y_range());
        let inner = frame.show(ui, |ui| {
            let fill = page.is_none()
                && self.table.fill_height
                && ui.available_height().min(max_height).is_finite();
            let area = ScrollArea::new([true, page.is_none()])
                .id_salt(self.id.with("scroll"))
                .max_height(max_height)
                .stick_to_bottom(self.table.stick_to_bottom && page.is_none())
                .auto_shrink([false, !fill]);
            let area = if fill {
                // Even a pane shorter than the default scroll minimum owns its exact bounds.
                area.min_scrolled_height(0.0)
            } else if page.is_some() {
                area
            } else {
                crate::common::sized_in_page(ui, area, max_height)
            };
            area.show_viewport_revealing(ui, |ui, mut viewport| {
                let origin = ui.max_rect().min;
                if let Some(page) = page {
                    // The header leaves with the last row.
                    let last = (content.y - self.header_height()).max(0.0);
                    viewport.min.y = (page.min - origin.y).clamp(0.0, last);
                    viewport.max.y = (page.max - origin.y).clamp(viewport.min.y, content.y);
                }
                ui.set_min_size(content);
                self.draw(ui, origin, viewport, cell);
            });
        });
        let response = inner.response;
        members.join(&response);
        if let Some(target) = self.page_target.take() {
            // Asked for here, outside the sideways scroll area, which keeps such asks to itself.
            ui.scroll_to_rect(target, None);
        }
        if self.memory.row_drag.is_some() {
            auto_scroll_around(ui, response.rect, &mut self.memory.owed);
        }
        let label = self.table.label.clone();
        let rows = self.body_count() + 1 + usize::from(self.has_footer());
        let columns = self.lanes.len();
        let role = if self.tree_lane.is_some() {
            accesskit::Role::TreeGrid
        } else {
            accesskit::Role::Grid
        };
        accesskit_node(ui.ctx(), response.id, &mut |node| {
            node.set_role(role);
            node.set_label(label.as_str());
            node.set_row_count(rows);
            node.set_column_count(columns);
            if self.table.loading {
                node.set_busy();
            }
        });
        self.show_menu(&response);
        self.finish();
        response
    }

    /// Moves the tab stop where a key or press sent it, remembering it by key.
    fn finish(&mut self) {
        let rows = self.body_count();
        let Some(spot) = self.next.or(self.current) else {
            return;
        };
        if self.next.is_some() {
            self.memory.refocus = true;
        } else if self.notice.is_some() || self.memory.current.is_none() && self.page.is_empty() {
            // A notice stands in for the rows: the tab stop is back on its row, or starts on the
            // first one, once they show (RC-TABLE-3.4).
            return;
        }
        let row = match spot.row {
            0 => RowRef::Header,
            at if at > rows && self.has_footer() => RowRef::Footer,
            _ if self.notice.is_some() => RowRef::Notice,
            at => self
                .node((at - 1).min(rows.saturating_sub(1)))
                .map_or(RowRef::Header, |node| RowRef::Body(node.key.clone())),
        };
        self.memory.current = Some(Current {
            row,
            lane: spot
                .lane
                .and_then(|lane| self.lane(lane))
                .map(|lane| self.lane_key(lane).to_owned()),
            part: spot.part,
            at: spot.row,
        });
    }

    fn draw(
        &mut self,
        ui: &mut Ui,
        origin: Pos2,
        viewport: Rect,
        cell: &mut impl FnMut(&mut Ui, &T, TableSlot<'_>),
    ) {
        self.hold_typed_space(ui);
        self.view = viewport;
        self.origin = origin;
        let header = self.header_height();
        let width = self.content_width();
        let header_top = if self.table.sticky_header {
            origin.y + viewport.min.y
        } else {
            origin.y
        };
        let body_top = origin.y + header;
        // A page is the rows the view shows below the header.
        let view_rows = ((viewport.height() - header) / self.row_height)
            .floor()
            .max(1.0) as usize;
        self.view_rows = view_rows;

        // Assistive technology meets the headings before the rows, which they are drawn over
        // (RC-TABLE-3.5).
        let header_rect = Rect::from_min_size(pos2(origin.x, header_top), vec2(width, header));
        let header_id = self.id.with("header-row");
        let header_row =
            (!self.lanes.is_empty()).then(|| ui.interact(header_rect, header_id, Sense::hover()));
        if let Some(row) = &header_row {
            accesskit_node(ui.ctx(), header_id, &mut |node| {
                node.set_role(accesskit::Role::Row);
                node.set_row_index(0);
            });
            crate::common::access::placed(row);
        }

        let body_end;
        if let Some(notice) = self.notice.clone() {
            let height = self.memory.notice_height.max(self.row_height);
            let rect = Rect::from_min_size(pos2(origin.x, body_top), vec2(width, height));
            let members = crate::common::access::Members::of(ui);
            self.notice_row(ui, &notice, rect);
            members.join_id(ui.ctx(), self.notice_id());
            body_end = body_top + height;
        } else {
            let start = viewport.min.y - header;
            let end = viewport.max.y - header;
            let first = self
                .tops
                .partition_point(|top| *top < start)
                .saturating_sub(1);
            let end_row = self.tops.partition_point(|top| *top < end);
            let range = first.saturating_sub(OVERSCAN)..(end_row + OVERSCAN).min(self.page.len());
            let mut drawn: Vec<usize> = range.collect();
            // The focused row always draws, so focus never leaves the tree.
            if let Some(Spot { row, .. }) = self.current
                && row > 0
                && row <= self.page.len()
                && !drawn.contains(&(row - 1))
            {
                drawn.push(row - 1);
            }
            if let Some((at, lane)) = self.reveal_at.take() {
                self.scroll_to_row(ui, origin, body_top, at, lane);
            }
            drawn.retain(|at| self.node(*at).is_some_and(|node| node.pin.is_none()));
            for at in drawn {
                let top = body_top + self.row_top(at);
                let height = self.row_span(at);
                let rect = Rect::from_min_size(pos2(origin.x, top), vec2(width, height));
                self.body_row(ui, at, rect, cell);
            }
            body_end = body_top + self.tops.last().copied().unwrap_or(0.0);
            self.pinned_rows(ui, origin, viewport, body_top, cell);
            self.body_top = body_top;
            if self.reorders {
                self.drag_feedback(ui, body_end);
            }
        }
        let loader = self.loader_height();
        if loader > 0.0 {
            let rect = Rect::from_min_size(pos2(origin.x, body_end), vec2(width, loader));
            self.loader_row(ui, rect);
        }
        self.ask_for_more(body_end);
        let mut end = body_end + loader;
        if self.table.trailing.is_some() {
            let height = self.memory.trailing_height.max(self.row_height);
            let rect = Rect::from_min_size(pos2(origin.x, end), vec2(width, height));
            self.trailing_row(ui, rect);
            end += height;
        }
        if self.has_footer() {
            // A sticky header's table keeps the summary row at the view's bottom too.
            let height = self.row_height;
            let top = if self.table.sticky_header {
                end.min(origin.y + viewport.max.y - height)
            } else {
                end
            };
            let rect = Rect::from_min_size(pos2(origin.x, top), vec2(width, height));
            let members = crate::common::access::Members::of(ui);
            self.drawn.push((None, rect));
            self.footer_row(ui, rect);
            members.join_id(ui.ctx(), self.id.with("footer"));
        }
        // The header draws last, so it covers the rows scrolled under it (RC-TABLE-7.2).
        let members = crate::common::access::Members::of(ui);
        self.drawn.push((None, header_rect));
        self.header_row(ui, header_rect);
        if let Some(row) = &header_row {
            members.join(row);
        }
    }

    /// Answers [`Table::reveal`]: a row the page draws scrolls into view, with focus when asked;
    /// any other row says why it is not shown (RC-TABLE-19).
    fn reveal(&mut self, kept: &BTreeSet<String>, page_roots: &BTreeSet<String>) {
        let Some((key, column, focus)) = self.table.reveal.clone() else {
            return;
        };
        let found = self
            .page
            .iter()
            .position(|node| node.key == key && node.kind == NodeKind::Data);
        let Some(at) = found.filter(|_| self.notice.is_none()) else {
            self.out.reveal = Some(Err(self.reveal_miss(&key, kept, page_roots)));
            return;
        };
        // A hidden column falls back to the row.
        let lane = column.and_then(|id| self.lane_of(&id));
        if focus {
            self.current = Some(Spot::at(at + 1, lane));
            self.refocus = true;
            self.memory.refocus = true;
        } else {
            self.reveal_at = Some((at, lane));
        }
        self.out.reveal = Some(Ok(()));
    }

    /// Why the row `key` is not on the page: no row has it, the search or a filter hides it, it
    /// is on another page, or a collapsed row or group holds it (RC-TABLE-19.2).
    fn reveal_miss(
        &self,
        key: &str,
        kept: &BTreeSet<String>,
        page_roots: &BTreeSet<String>,
    ) -> super::TableRevealMiss {
        use super::TableRevealMiss as Miss;
        let forest = Forest::build(self.table.rows, self.table.child_rows.as_ref());
        let parents = forest.parents();
        let Some(mut at) = forest
            .rows
            .iter()
            .position(|row| (self.table.key)(row) == key)
        else {
            return Miss::Missing;
        };
        if !kept.contains(key) {
            return Miss::Filtered;
        }
        while let Some(parent) = parents.get(at).copied().flatten() {
            at = parent;
        }
        if forest
            .row(at)
            .is_some_and(|row| page_roots.contains(&(self.table.key)(row)))
        {
            Miss::Collapsed
        } else {
            Miss::Paged
        }
    }

    /// How far a row scrolled into view stays from the view's top and bottom: clear of the
    /// header and the rows pinned at the top, and of the rows pinned at the bottom and a sticky
    /// summary (`scroll-margin` in `labs/reference/table.css`, RC-TABLE-18.4).
    fn clear_margins(&self) -> (f32, f32) {
        let height = |at: usize| self.row_span(at);
        let pinned = |pin| -> f32 {
            (0..self.page.len().min(self.tops.len().saturating_sub(1)))
                .filter(|at| self.node(*at).is_some_and(|node| node.pin == Some(pin)))
                .map(height)
                .sum()
        };
        let footer = if self.table.sticky_header && self.has_footer() {
            self.row_height
        } else {
            0.0
        };
        (
            self.header_height() + pinned(RowPin::Top),
            pinned(RowPin::Bottom) + footer,
        )
    }

    /// Scrolls the row `at` (from 0), or its cell in `lane`, into view clear of the header and
    /// the pinned rows.
    fn scroll_to_row(&self, ui: &Ui, origin: Pos2, body_top: f32, at: usize, lane: Option<usize>) {
        let (left, width) = match lane {
            Some(lane) => (origin.x + self.lane_left(lane), self.lane_width(lane)),
            None => (origin.x, 0.0),
        };
        let (above, below) = self.clear_margins();
        let top = body_top + self.row_top(at);
        let bottom = body_top + self.row_top(at + 1);
        let rect = Rect::from_min_max(pos2(left, top - above), pos2(left + width, bottom + below));
        self.scroll_to(ui, rect);
    }

    /// Scrolls `rect` into view, also on the page of a table that scrolls with it.
    fn scroll_to(&self, ui: &Ui, rect: Rect) {
        ui.scroll_to_rect(rect, None);
        if self.table.page_scroll {
            self.page_target.set(Some(rect));
        }
    }

    /// The pinned rows, drawn always and over the rows scrolling under them, on the surface: each
    /// at its place, kept inside the view past the sticky header or summary and the rows pinned
    /// between it and its edge (RC-TABLE-18.4).
    fn pinned_rows(
        &mut self,
        ui: &mut Ui,
        origin: Pos2,
        viewport: Rect,
        body_top: f32,
        cell: &mut impl FnMut(&mut Ui, &T, TableSlot<'_>),
    ) {
        let width = self.content_width();
        let sticky = self.table.sticky_header;
        let top_edge = origin.y + viewport.min.y + if sticky { self.header_height() } else { 0.0 };
        let footer = if sticky && self.has_footer() {
            self.row_height
        } else {
            0.0
        };
        let bottom_edge = origin.y + viewport.max.y - footer;
        let tops: Vec<usize> = (0..self.page.len())
            .filter(|at| {
                self.node(*at)
                    .is_some_and(|node| node.pin == Some(RowPin::Top))
            })
            .collect();
        let bottoms: Vec<usize> = (0..self.page.len())
            .filter(|at| {
                self.node(*at)
                    .is_some_and(|node| node.pin == Some(RowPin::Bottom))
            })
            .collect();
        let mut places = Vec::new();
        let mut above = 0.0;
        for at in tops {
            let height = self.row_span(at);
            places.push((at, (body_top + self.row_top(at)).max(top_edge + above)));
            above += height;
        }
        let mut below = 0.0;
        for at in bottoms.into_iter().rev() {
            let height = self.row_span(at);
            let top = (body_top + self.row_top(at)).min(bottom_edge - below - height);
            places.push((at, top));
            below += height;
        }
        for (at, top) in places {
            let height = self.row_span(at);
            let rect = Rect::from_min_size(pos2(origin.x, top), vec2(width, height));
            // `.ui-table__row[data-pinned] { background: var(--ref-surface) }`: opaque.
            ui.painter()
                .rect_filled(rect, self.round(rect), self.theme.surface());
            self.body_row(ui, at, rect, cell);
        }
    }

    /// A detail row: one full-width cell under its expanded row, on the surface, filled by the
    /// owner; it takes focus but is never selected or activated (RC-TABLE-9.2).
    fn detail_row(
        &mut self,
        ui: &mut Ui,
        at: usize,
        rect: Rect,
        cell: &mut impl FnMut(&mut Ui, &T, TableSlot<'_>),
    ) {
        let (Some(node), Some(row)) = (self.node(at), self.row_at(at)) else {
            return;
        };
        let key = node.key.clone();
        let level = node.level;
        let spot = Spot::at(at + 1, None);
        let is_current = self.current.is_some_and(|current| current.row == spot.row);
        let id = self.row_id(&key);
        let response = ui.interact(rect, id, stop_sense(is_current));
        let name = self
            .columns()
            .get(self.row_header)
            .and_then(|column| column.text_of(row))
            .unwrap_or_default();
        response.describe(&|| WidgetInfo::labeled(accesskit::Role::Row, true, &name));
        accesskit_node(ui.ctx(), id, &mut |node| {
            node.set_row_index(spot.row);
            crate::common::access::set_level(node, level);
        });
        // `.ui-table__detail-cell { padding: 12px 16px; background: var(--ref-surface) }`.
        self.paint_surface(ui, rect, rect.bottom() - 0.5);
        // The content stays in view while the grid scrolls sideways.
        let left = rect.left().max(self.origin.x + self.view.min.x);
        let right = rect.right().min(self.origin.x + self.view.max.x);
        let inner = Rect::from_x_y_ranges(left..=right, rect.y_range()).shrink2(vec2(16.0, 12.0));
        let mut child = ui.new_child(crate::common::column_in(inner).scope_id(id.with("content")));
        cell(&mut child, row, TableSlot::Detail);
        let height = (child.min_rect().height() + 24.0)
            .ceil()
            .max(self.row_height);
        let known = self.memory.detail_heights.get(&key).copied();
        if (height - known.unwrap_or(0.0)).abs() > 0.5 {
            self.memory.detail_heights.insert(key, height);
            // Forget the heights of rows the table no longer presents, so the map stays bounded.
            if self.memory.detail_heights.len() > self.presented.len() {
                let kept: BTreeSet<String> =
                    self.presented.iter().map(|key| detail_key(key)).collect();
                self.memory
                    .detail_heights
                    .retain(|key, _| kept.contains(key));
            }
            let reason = "a table row's details";
            crate::common::lay_out_again(ui.ctx(), known.is_none(), reason);
        }
        self.hold_or_offer(ui, &response, rect, spot, is_current);
        if response.clicked() && self.current != Some(spot) {
            self.next = Some(spot);
        }
    }

    /// A row's expand button, at its level's indent in the tree column, or the spacer that keeps
    /// its siblings' text in line; returns the room it takes (RC-TABLE-9.1).
    fn expand_button(&mut self, ui: &Ui, at: usize, cell: Rect, start: f32, name: &str) -> f32 {
        let theme = self.theme;
        let tokens = theme.tokens;
        let Some(node) = self.node(at) else {
            return 0.0;
        };
        // `padding-inline-start: calc(8px + (level - 1) * var(--ref-indent))`, then a 20px
        // button or spacer and a 4px gap.
        let indent = (node.level.saturating_sub(1)) as f32 * tokens.indent;
        let size = 20.0;
        if node.expandable {
            let rect = Rect::from_min_size(
                pos2(
                    cell.left() + PADDING + start + indent,
                    cell.center().y - size / 2.0,
                ),
                egui::Vec2::splat(size),
            );
            let expanded = node.expanded;
            let key = node.key.clone();
            let id = self.row_id(&key).with("expand");
            let response = ui.interact(rect, id, Sense::CLICK);
            let label = if expanded {
                strings::collapse_row(name)
            } else {
                strings::expand_row(name)
            };
            response.describe(&|| WidgetInfo::labeled(accesskit::Role::Button, true, &label));
            let hovered = response.hovered();
            let painter = ui.painter().with_clip_rect(cell.intersect(ui.clip_rect()));
            if hovered {
                painter.rect_filled(rect, rusty_theme::radius(tokens.radius_sm), theme.hover());
            }
            let glyph = Glyph::disclosure(expanded);
            glyph.paint(
                &painter,
                Rect::from_center_size(rect.center(), egui::Vec2::splat(tokens.icon_size_sm)),
                if hovered { theme.text() } else { theme.muted() },
            );
            if response.clicked() {
                self.set_expanded(&key, !expanded);
            }
        }
        indent + size + 4.0
    }

    /// The move a drop of `keys` at `spot` reports.
    fn drop_at(&self, keys: &[String], spot: usize) -> Option<super::TableMove> {
        let movable = |key: &str| self.movable(key);
        let (keys, target, position) = drop_spot::drop_at(&self.order, keys, spot, movable)?;
        Some(super::TableMove {
            keys,
            target,
            position,
        })
    }

    /// Whether the row `key` may move: a top-level row of the page, enabled and accepted by
    /// `can_move` (RC-TABLE-5.2).
    fn movable(&self, key: &str) -> bool {
        if !self.reorders || self.is_disabled(key) {
            return false;
        }
        let Some(at) = self.order.iter().position(|known| known == key) else {
            return false;
        };
        let Some(node) = self.order_at.get(at).and_then(|&row| self.node(row)) else {
            return false;
        };
        let can_move = self.table.can_move.as_ref();
        can_move.is_none_or(|can| self.row_of(node).is_some_and(can))
    }

    /// Whether body row `row` (from 1) draws a drag handle: a top-level row while reordering.
    fn has_handle(&self, row: usize) -> bool {
        self.reorders
            && self
                .page
                .get(row.wrapping_sub(1))
                .is_some_and(|node| node.level == 1 && node.kind == NodeKind::Data)
    }

    /// The rows a drag of `key` moves: the selected movable rows when it is selected, else it.
    fn drag_keys(&self, key: &str) -> Vec<String> {
        if self.holds(key) {
            self.order
                .iter()
                .filter(|known| self.holds(known) && self.movable(known))
                .cloned()
                .collect()
        } else {
            vec![key.to_owned()]
        }
    }

    /// Whether the row of `key` is selected.
    fn holds(&self, key: &str) -> bool {
        self.table.selection_mode.holds(&self.state.selected, key)
    }

    fn start_drag(&mut self, key: &str) {
        if self.movable(key) {
            self.memory.row_drag = Some(self.drag_keys(key));
            self.memory.row_drop = None;
        }
    }

    /// A row's drag handle at the start of its first data cell, disabled for a row that cannot
    /// move, or the room of one; returns the room it takes (RC-TABLE-5.1, RC-TABLE-5.3).
    fn handle(&mut self, ui: &Ui, at: usize, cell: Rect, name: &str) -> f32 {
        // `.ui-drag-handle { width: 20px }`, `.ui-table__drag-handle { margin-inline-end: 6px }`.
        let size = 20.0;
        let room = size + 6.0;
        if !self.has_handle(at + 1) {
            return room;
        }
        let theme = self.theme;
        let tokens = theme.tokens;
        let Some(key) = self.node(at).map(|node| node.key.clone()) else {
            return room;
        };
        let enabled = self.movable(&key);
        let rect = Rect::from_min_size(
            pos2(cell.left() + PADDING, cell.center().y - size / 2.0),
            egui::Vec2::splat(size),
        );
        let spot = Spot {
            row: at + 1,
            lane: self.handle_lane,
            part: Part::Handle,
        };
        let is_current = self.current == Some(spot);
        let mut sense = stop_sense(is_current);
        if enabled {
            sense |= Sense::DRAG;
        }
        let id = self.handle_id(&key);
        let response =
            crate::common::drag::primary(crate::common::press::once(ui.interact(rect, id, sense)));
        let label = format!("Drag {name}");
        response.describe(&|| WidgetInfo::labeled(accesskit::Role::Button, enabled, &label));
        let painter = ui.painter().with_clip_rect(cell.intersect(ui.clip_rect()));
        if enabled && (response.hovered() || response.dragged()) {
            painter.rect_filled(rect, rusty_theme::radius(tokens.radius_sm), theme.hover());
        }
        let color = theme.faded(theme.muted(), enabled);
        Glyph::GripVertical.paint(
            &painter,
            Rect::from_center_size(rect.center(), egui::Vec2::splat(tokens.icon_size_md)),
            color,
        );
        if enabled {
            let _ = response.clone().on_hover_cursor(if response.dragged() {
                egui::CursorIcon::Grabbing
            } else {
                egui::CursorIcon::Grab
            });
            if response.drag_started() {
                self.start_drag(&key);
            }
        }
        if is_current {
            self.focus_spot(ui, &response, rect, spot);
            if response.has_focus() {
                if self.memory.key_drag.is_some() {
                    self.key_drag_keys(ui);
                } else {
                    self.keys(ui, spot);
                }
            }
        } else {
            self.offer_focus(ui, &response, spot);
        }
        if response.clicked() && response.has_focus() && keyed(ui) == Some(Key::Enter) && enabled {
            // Enter starts a keyboard drag at the first spot past the row, and drops it there.
            if let Some(drag) = self.memory.key_drag.take() {
                self.out.row_move = self.drop_at(&drag.keys, drag.spot);
            } else {
                let keys = self.drag_keys(&key);
                let from = self
                    .order
                    .iter()
                    .position(|known| *known == key)
                    .unwrap_or(0);
                let spot = drop_spot::next_spot(&self.order, &keys, from, true);
                self.memory.key_drag = Some(KeyDrag {
                    handle: key,
                    keys,
                    spot,
                });
            }
        } else if response.clicked() && self.current != Some(spot) {
            self.next = Some(spot);
        }
        room
    }

    /// The up and down arrows during a keyboard drag step its drop spot.
    fn key_drag_keys(&mut self, ui: &Ui) {
        let (up, down) = ui.input_mut(|input| {
            (
                input.consume_key(Modifiers::NONE, Key::ArrowUp),
                input.consume_key(Modifiers::NONE, Key::ArrowDown),
            )
        });
        if let Some(drag) = self.memory.key_drag.as_mut()
            && (up || down)
        {
            drag.spot = drop_spot::next_spot(&self.order, &drag.keys, drag.spot, down);
        }
    }

    /// While rows drag: the spot under the pointer, the drop when the pointer lets go, and the
    /// accent line where they would land (RC-TABLE-5.1).
    fn drag_feedback(&mut self, ui: &Ui, body_end: f32) {
        if self.memory.row_drag.is_some() && drag_abandoned(ui.ctx()) {
            self.memory.row_drag = None;
            self.memory.row_drop = None;
        }
        if self.memory.row_drag.is_none() && self.memory.key_drag.is_none() {
            return;
        }
        let tops: Vec<(f32, f32)> = self
            .order_at
            .iter()
            .map(|&at| {
                (
                    self.body_top + self.row_top(at),
                    self.body_top + self.row_top(at + 1),
                )
            })
            .collect();
        if let Some(keys) = self.memory.row_drag.clone() {
            if let Some(pointer) = crate::common::layer::latest_pos(ui) {
                let spot = tops
                    .iter()
                    .position(|(top, bottom)| pointer.y < f32::midpoint(*top, *bottom))
                    .unwrap_or(tops.len());
                self.memory.row_drop =
                    drop_spot::spot_allowed(&self.order, &keys, spot).then_some(spot);
            }
            if ui.input(|input| input.pointer.primary_down()) {
                self.scroll_at_edges(ui);
            } else {
                let released = ui.input(|input| input.pointer.primary_released());
                if let Some(spot) = self.memory.row_drop.take().filter(|_| released) {
                    self.out.row_move = self.drop_at(&keys, spot);
                }
                self.memory.row_drag = None;
            }
        }
        let spot = self
            .memory
            .row_drag
            .as_ref()
            .and(self.memory.row_drop)
            .or(self.memory.key_drag.as_ref().map(|drag| drag.spot));
        if let Some(spot) = spot {
            // `.ui-table__drop-indicator[data-drop-target] { outline: 2px solid var(--ref-accent) }`.
            let y = tops.get(spot).map_or(body_end, |(top, _)| *top);
            let left = self.origin.x + self.view.min.x;
            let right = self.origin.x + self.view.max.x.min(self.content_width());
            ui.painter().rect_filled(
                Rect::from_min_max(pos2(left, y - 1.0), pos2(right, y + 1.0)),
                CornerRadius::ZERO,
                self.theme.accent(),
            );
        }
    }

    /// Scrolls the rows under a dragged one held at the edge of those in view.
    fn scroll_at_edges(&self, ui: &Ui) {
        let mut view = ui.clip_rect();
        if self.table.sticky_header {
            view.min.y += self.header_height();
        }
        let size = vec2(self.content_width(), self.content_height());
        if size.y <= self.view.height() + 0.5 {
            // A table as high as its rows leaves the scrolling to the views around it.
            return;
        }
        let mut content = Rect::from_min_size(self.origin, size);
        if self.table.sticky_header {
            content.min.y += self.header_height();
        }
        auto_scroll(ui, view, content, egui::Vec2b::new(false, true));
    }

    /// The corners of a fill at `rect` that meet the grid frame's rounded corners, rounded to
    /// fit inside its border, so square fills never cover it (`.ui-table__grid { border-radius }`).
    fn round(&self, rect: Rect) -> CornerRadius {
        if self.table.frameless {
            return CornerRadius::ZERO;
        }
        let tokens = self.theme.tokens;
        // Inside a 1 point border.
        let inner = rusty_theme::radius((tokens.radius - 1.0).max(0.0)).nw;
        let view = self.view.translate(self.origin.to_vec2());
        let near = |a: f32, b: f32| (a - b).abs() < 1.0;
        let (left, right) = (
            near(rect.left(), view.left()),
            near(rect.right(), view.right()),
        );
        let (top, bottom) = (
            near(rect.top(), view.top()),
            near(rect.bottom(), view.bottom()),
        );
        let corner = |on: bool| if on { inner } else { 0 };
        CornerRadius {
            nw: corner(top && left),
            ne: corner(top && right),
            sw: corner(bottom && left),
            se: corner(bottom && right),
        }
    }

    /// Opens or closes the row `at` as assistive technology asks (RC-FOCUS-2.4).
    fn follow_asked_open(&mut self, ui: &Ui, at: usize, row_id: Id) {
        if let Some(open) = crate::common::access::asked_open(ui.ctx(), row_id)
            && let Some(node) = self.node(at)
            && node.expandable
            && node.expanded != open
        {
            let key = node.key.clone();
            self.set_expanded(&key, open);
        }
    }

    fn set_expanded(&mut self, key: &str, expanded: bool) {
        if self.is_group(key) {
            self.set_group_open(key, expanded);
            return;
        }
        let changed = if expanded {
            self.state.expanded.insert(key.to_owned())
        } else {
            self.state.expanded.remove(key)
        };
        self.out.expanded_changed |= changed;
    }

    fn notice_row(&mut self, ui: &mut Ui, notice: &Notice, rect: Rect) {
        let id = self.notice_id();
        let is_current = self.current.is_some_and(|spot| spot.row == 1);
        let sense = stop_sense(is_current);
        let response = ui.interact(rect, id, sense);
        let text = match notice {
            Notice::Error(text) | Notice::Loading(text) | Notice::Empty(text) => text.clone(),
        };
        response.describe(&|| WidgetInfo::labeled(accesskit::Role::Row, true, &text));
        accesskit_node(ui.ctx(), id, &mut |node| {
            node.set_row_index(1);
        });
        if is_current {
            self.hold_spot(ui, &response, rect, Spot::at(1, None));
        } else if response.clicked() {
            self.next = Some(Spot::at(1, None));
        }
        // `.ui-table__state-cell { padding: 4px 8px }`.
        let inner = rect.shrink2(vec2(PADDING, 4.0));
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::top_down(Align::Center)),
        );
        match notice {
            Notice::Error(message) => {
                let mut error = InlineError::new(message.clone());
                if self.table.retry {
                    error = error.retry();
                }
                self.out.retry |= error.show(&mut child).retry;
                // Beside the row itself, the link is all that takes focus here.
                self.memory.retry_focus =
                    crate::focus::focused_in(&child, inner).filter(|focused| *focused != id);
            }
            Notice::Loading(message) => {
                let _ = EmptyState::new("")
                    .description(message.clone())
                    .variant(EmptyVariant::Loading)
                    .size(Size::Sm)
                    .show(&mut child, |_| {});
            }
            Notice::Empty(message) => {
                let _ = EmptyState::new("")
                    .description(message.clone())
                    .size(Size::Sm)
                    .show(&mut child, |_| {});
            }
        }
        let height = (child.min_rect().height() + 8.0).ceil();
        if (height - self.memory.notice_height).abs() > 0.5 {
            self.memory.notice_height = height;
            ui.ctx().request_repaint();
        }
        if response.has_focus() && focus_visible(&response) {
            paint_focus_inset(ui.painter(), rect, CornerRadius::ZERO, &self.theme);
        }
    }

    fn trailing_row(&mut self, ui: &mut Ui, rect: Rect) {
        let inner = rect.shrink2(vec2(PADDING, 4.0));
        let mut child = ui.new_child(crate::common::row_in(inner));
        if let Some(trailing) = self.table.trailing.as_mut() {
            trailing(&mut child);
        }
        let height = (child.min_rect().height() + 8.0).ceil();
        let known = self.memory.trailing_height;
        if (height - known).abs() > 0.5 {
            self.memory.trailing_height = height;
            let reason = "a table's trailing row";
            crate::common::lay_out_again(ui.ctx(), known <= 0.0, reason);
        }
    }

    fn row_mark(&self, row: &T) -> RowMark {
        self.table
            .row_mark
            .as_ref()
            .map(|mark| mark(row))
            .unwrap_or_default()
    }

    fn is_disabled(&self, key: &str) -> bool {
        self.table.disabled.contains(key)
    }

    /// Paints a row's fills over `rect`: the mark's tint, hover and selection, and the line
    /// under it.
    fn paint_row_fills(&self, painter: &egui::Painter, rect: Rect, fills: RowFills) {
        let theme = self.theme;
        let round = self.round(rect);
        if let Some(tone) = fills.tint {
            // `color-mix(in srgb, var(--ref-success) var(--ref-tint-subtle), transparent)`.
            let tint = tone.fill(&theme).gamma_multiply(theme.tokens.tint_subtle);
            painter.rect_filled(rect, round, tint);
        }
        if fills.hovered {
            painter.rect_filled(rect, round, theme.hover());
        }
        if fills.selected {
            painter.rect_filled(rect, round, theme.selected());
        }
        painter.hline(
            rect.x_range(),
            rect.bottom() - 0.5,
            Stroke::new(1.0, theme.border()),
        );
    }

    fn body_row(
        &mut self,
        ui: &mut Ui,
        at: usize,
        rect: Rect,
        cell: &mut impl FnMut(&mut Ui, &T, TableSlot<'_>),
    ) {
        let Some((kind, id)) = self
            .node(at)
            .map(|node| (node.kind, self.row_id(&node.key)))
        else {
            return;
        };
        if self.table.menu.is_some() {
            let row = self.node(at).and_then(|node| node.row);
            self.drawn.push((row, rect));
        }
        let members = crate::common::access::Members::of(ui);
        match kind {
            NodeKind::Detail => self.detail_row(ui, at, rect, cell),
            NodeKind::Group => self.group_header_row(ui, at, rect),
            NodeKind::Data => self.data_row(ui, at, rect, cell),
        }
        members.join_id(ui.ctx(), id);
    }

    fn data_row(
        &mut self,
        ui: &mut Ui,
        at: usize,
        rect: Rect,
        cell: &mut impl FnMut(&mut Ui, &T, TableSlot<'_>),
    ) {
        let (Some(node), Some(row)) = (self.node(at), self.row_at(at)) else {
            return;
        };
        let key = node.key.clone();
        let spot_row = at + 1;
        let selected = self.holds(&key);
        let disabled = self.is_disabled(&key);
        let mark = self.row_mark(row);
        let theme = self.theme;
        let tokens = theme.tokens;
        let current = self.current.filter(|spot| spot.row == spot_row);
        let drags_by_row =
            self.reorders && self.table.reorder == Some(DragTrigger::Row) && self.movable(&key);

        // The row: focusable when it holds the tab stop with no cell focused.
        let row_id = self.row_id(&key);
        self.follow_asked_open(ui, at, row_id);
        let row_current = current.is_some_and(|spot| spot.lane.is_none());
        let row_response = crate::common::press::once(ui.interact(
            rect,
            row_id,
            crate::common::click_sense(row_current),
        ));
        let name = self
            .columns()
            .get(self.row_header)
            .and_then(|column| column.text_of(row))
            .unwrap_or_else(|| key.clone());
        row_response.describe(&|| WidgetInfo::labeled(accesskit::Role::Row, !disabled, &name));
        let (level, expandable, expanded) = self.node(at).map_or((0, false, false), |node| {
            (node.level, node.expandable, node.expanded)
        });
        let nests = self.tree_lane.is_some();
        accesskit_node(ui.ctx(), row_id, &mut |node| {
            node.set_row_index(spot_row);
            if nests {
                crate::common::access::set_level(node, level);
                if expandable {
                    node.set_expanded(expanded);
                }
            }
            if self.table.selection_mode != SelectionMode::None {
                node.set_selected(selected);
            }
            if disabled {
                node.set_disabled();
            }
        });
        let hovered = crate::common::layer::pointer_over(ui, rect) && !disabled;

        // Fills: the mark's tint, hover and selection over the canvas.
        let fills = RowFills {
            tint: mark.tint,
            hovered,
            selected,
        };
        self.paint_row_fills(ui.painter(), rect, fills);

        let mut pressed: Option<(Spot, bool, Option<Key>, bool)> = None;
        let last_data = self
            .lanes
            .iter()
            .rposition(|lane| matches!(lane, Lane::Data(_)));
        for lane in self.draw_order() {
            let Some(kind) = self.lane(lane) else {
                continue;
            };
            let cell_rect = self.lane_rect(rect.left(), lane, rect.top(), rect.height() - 1.0);
            if self.lane_pin(lane).is_some() {
                // A pinned cell covers what scrolls under it with the row's own fills.
                let full = Rect::from_min_max(cell_rect.min, pos2(cell_rect.max.x, rect.max.y));
                let painter = ui.painter();
                painter.rect_filled(full, self.round(full), theme.canvas());
                self.paint_row_fills(painter, full, fills);
            }
            if !ui.is_rect_visible(cell_rect) && current.is_none_or(|spot| spot.lane != Some(lane))
            {
                continue;
            }
            let spot = Spot::at(spot_row, Some(lane));
            let is_current = current == Some(spot);
            let id = self.cell_id(&key, kind);
            let mut sense = stop_sense(is_current);
            if drags_by_row {
                sense |= touch::drag_sense(ui);
            }
            let response = crate::common::drag::primary(crate::common::press::once(
                ui.interact(cell_rect, id, sense),
            ));
            if drags_by_row && touch::drag_started(ui, &response) {
                self.start_drag(&key);
            }
            self.cell_node(
                ui,
                &response,
                kind,
                (row, &name),
                spot_row,
                lane,
                selected,
                disabled,
            );
            let members = crate::common::access::Members::of(ui);
            if let Some(last) = mark.last_cell
                && Some(lane) == last_data
            {
                ui.painter().rect_filled(
                    cell_rect,
                    self.round(cell_rect),
                    // `color-mix(in srgb, var(--ref-warning-fill) var(--ref-tint), transparent)`.
                    last.fill(&theme).gamma_multiply(tokens.tint),
                );
            }
            let mut room = 0.0;
            if self.reorders && self.handle_lane == Some(lane) {
                room += self.handle(ui, at, cell_rect, &name);
            }
            if self.tree_lane == Some(lane) {
                room += self.expand_button(ui, at, cell_rect, room, &name);
            }
            let content_rect = cell_rect.with_min_x(cell_rect.min.x + room);
            if self.edits(&key, lane) {
                self.cell_editor(ui, at, lane, content_rect, cell);
            } else {
                self.cell_content(
                    ui,
                    id,
                    kind,
                    row,
                    lane,
                    content_rect,
                    mark,
                    disabled,
                    hovered,
                    selected,
                    cell,
                );
            }
            members.join_id(ui.ctx(), id);
            self.hold_or_offer(ui, &response, cell_rect, spot, is_current);
            if response.clicked() || response.double_clicked() {
                let via = if response.has_focus() {
                    keyed(ui)
                } else {
                    None
                };
                pressed = Some((spot, kind == Lane::Select, via, response.double_clicked()));
            }
        }
        let dragging = self
            .memory
            .row_drag
            .as_ref()
            .or(self.memory.key_drag.as_ref().map(|drag| &drag.keys))
            .is_some_and(|keys| keys.contains(&key));
        if dragging {
            // `.ui-table__row[data-dragging] { opacity: var(--ref-dragging-opacity) }`.
            ui.painter().rect_filled(
                rect,
                self.round(rect),
                theme.canvas().gamma_multiply(1.0 - tokens.dragging_opacity),
            );
        }
        let spot = Spot::at(spot_row, None);
        if row_current {
            self.hold_spot(ui, &row_response, rect, spot);
            if row_response.clicked() {
                pressed = Some((spot, false, keyed(ui), false));
            }
        } else {
            self.offer_focus(ui, &row_response, spot);
        }
        match pressed {
            // egui presses a focused widget on Space and Enter: Space selects, Enter acts.
            Some((_, _, Some(Key::Space), _)) => self.toggle(&key),
            // Enter or a double click on an editable cell opens its editor (RC-TABLE-11.1).
            Some((spot, _, Some(Key::Enter), _) | (spot, false, None, true))
                if self.can_edit(&key, spot.lane) =>
            {
                self.untoggle(&key);
                if let Some(lane) = spot.lane {
                    self.open_editor(&key, lane);
                }
            }
            Some((_, _, Some(_), _)) => self.enter(&key),
            Some((spot, checkbox, None, double)) => {
                // A pointer press focuses the row, as React Aria's row focus does.
                let target = Spot { lane: None, ..spot };
                let row_focused = ui.memory(|memory| memory.has_focus(row_id));
                if self.current != Some(target) || !row_focused {
                    self.next = Some(target);
                }
                self.memory.toggled = None;
                if checkbox {
                    self.toggle(&key);
                } else {
                    self.press(ui, &key, double);
                }
            }
            None => {}
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "One cell's place, state and drawing hook"
    )]
    fn cell_node(
        &self,
        ui: &Ui,
        response: &Response,
        kind: Lane,
        (row, name): (&T, &str),
        spot_row: usize,
        lane: usize,
        selected: bool,
        disabled: bool,
    ) {
        let (role, toggled) = match kind {
            Lane::Select => (accesskit::Role::CheckBox, Some(selected)),
            Lane::Data(at) if at == self.row_header => (accesskit::Role::RowHeader, None),
            Lane::Actions | Lane::Data(_) => (accesskit::Role::Cell, None),
        };
        // The name is read only when egui asks for it (a screen reader or an event).
        response.describe(&|| {
            let label = match kind {
                Lane::Select => strings::select_named(name),
                Lane::Data(_) | Lane::Actions => self
                    .column_of(kind)
                    .and_then(|column| column.text_of(row))
                    .unwrap_or_default(),
            };
            WidgetInfo::labeled(role, !disabled, label)
        });
        accesskit_node(ui.ctx(), response.id, &mut |node| {
            node.set_role(role);
            node.set_row_index(spot_row);
            node.set_column_index(lane);
            if let Some(toggled) = toggled {
                node.set_toggled(if toggled {
                    accesskit::Toggled::True
                } else {
                    accesskit::Toggled::False
                });
            }
        });
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "One cell's place, its row's state and the hook"
    )]
    fn cell_content(
        &self,
        ui: &mut Ui,
        id: Id,
        kind: Lane,
        row: &T,
        lane: usize,
        rect: Rect,
        mark: RowMark,
        disabled: bool,
        hovered: bool,
        selected: bool,
        cell: &mut impl FnMut(&mut Ui, &T, TableSlot<'_>),
    ) {
        let theme = self.theme;
        let tokens = theme.tokens;
        match kind {
            Lane::Select => {
                let mark_rect =
                    Rect::from_center_size(rect.center(), egui::Vec2::splat(tokens.mark_size_md));
                let _ = paint_checkbox_mark(
                    ui,
                    mark_rect,
                    CheckMark {
                        checked: selected,
                        hovered,
                        enabled: !disabled,
                        ..CheckMark::default()
                    },
                    &theme,
                );
            }
            Lane::Actions => {
                // `.ui-table__column[data-kind='actions'] { padding: 0 4px }`.
                centred(
                    ui,
                    (id, self.header_id(kind)),
                    rect.shrink2(vec2(4.0, 0.0)),
                    |ui| {
                        cell(ui, row, TableSlot::Actions);
                    },
                );
            }
            Lane::Data(at) => {
                let Some(column) = self.column(at) else {
                    return;
                };
                if column.custom {
                    let inner = rect.shrink2(vec2(PADDING, 0.0));
                    let mut add = |ui: &mut Ui| {
                        ui.set_clip_rect(rect.intersect(ui.clip_rect()));
                        cell(ui, row, TableSlot::Cell(&column.id));
                    };
                    // A left-to-right layout ignores its main alignment, so an end-aligned
                    // cell lays out from the right.
                    let layout = match column.align {
                        ColumnAlign::Start => Layout::left_to_right(Align::Center),
                        ColumnAlign::Center => {
                            return centred(ui, (id, self.header_id(kind)), inner, add);
                        }
                        ColumnAlign::End => Layout::right_to_left(Align::Center),
                    };
                    // The cell's own scope: a control of one name in every row is not one control.
                    let builder = UiBuilder::new()
                        .scope_id(id.with("content"))
                        .max_rect(inner)
                        .layout(layout);
                    add(&mut ui.new_child(builder));
                    return;
                }
                let Some(text) = column.text_of(row) else {
                    return;
                };
                let color = if disabled || mark.muted {
                    theme.muted()
                } else {
                    theme.text()
                };
                let galley =
                    self.cell_galley(ui, &text, column, lane, (color, column.is_strong(row)));
                let size = galley.size();
                let inner = rect.shrink2(vec2(PADDING, 0.0));
                let left = column.align.left(inner, size.x);
                // A wrapped galley aligns its own lines around the place it is painted at.
                let x = if self.wrap_of(column) == CellWrap::NoWrap {
                    left
                } else {
                    column.align.left(inner, 0.0)
                };
                let pos = pos2(x, rect.center().y - size.y / 2.0);
                let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                if mark.struck {
                    let y = rect.center().y;
                    painter.hline(left..=left + size.x, y, Stroke::new(1.0, color));
                }
                painter.galley(pos, galley, color);
            }
        }
    }

    /// Gives the tab stop its focus when a key or press moved it, and draws its ring.
    fn focus_spot(&self, ui: &Ui, response: &Response, rect: Rect, spot: Spot) {
        if self.refocus && self.current == Some(spot) {
            response.request_focus();
            let (above, below) = if spot.row > 0 {
                self.clear_margins()
            } else {
                (0.0, 0.0)
            };
            self.scroll_to(
                ui,
                Rect::from_min_max(rect.min - vec2(0.0, above), rect.max + vec2(0.0, below)),
            );
        }
        if response.has_focus() {
            hold_row_keys(ui, response.id, self.escape_clears(spot));
        }
        if response.has_focus() && focus_visible(response) {
            paint_focus_inset(ui.painter(), rect, CornerRadius::ZERO, &self.theme);
        }
    }

    /// [`Self::focus_spot`], and the grid's keys while it has focus.
    fn hold_spot(&mut self, ui: &Ui, response: &Response, rect: Rect, spot: Spot) {
        self.focus_spot(ui, response, rect, spot);
        if response.has_focus() {
            self.keys(ui, spot);
        }
    }

    /// Lets assistive technology focus `spot`, which is not the tab stop: asked for, it becomes
    /// the tab stop and takes the focus when the grid draws next (RC-TABLE-3.4).
    fn offer_focus(&mut self, ui: &Ui, response: &Response, spot: Spot) {
        let focus = accesskit::Action::Focus;
        accesskit_node(ui.ctx(), response.id, &mut |node| node.add_action(focus));
        if ui.input(|input| input.has_accesskit_action_request(response.id, focus)) {
            self.next = Some(spot);
            ui.ctx().request_repaint();
        }
    }

    /// [`Self::hold_spot`] for the tab stop, [`Self::offer_focus`] for any other place.
    fn hold_or_offer(
        &mut self,
        ui: &Ui,
        response: &Response,
        rect: Rect,
        spot: Spot,
        is_current: bool,
    ) {
        if is_current {
            self.hold_spot(ui, response, rect, spot);
        } else {
            self.offer_focus(ui, response, spot);
        }
    }

    /// Fills `rect` with the surface and draws a border line across it at `line`.
    fn paint_surface(&self, ui: &Ui, rect: Rect, line: f32) {
        let theme = self.theme;
        let painter = ui.painter();
        painter.rect_filled(rect, self.round(rect), theme.surface());
        painter.hline(rect.x_range(), line, Stroke::new(1.0, theme.border()));
    }

    /// A cell of text in the summary row or a group's row, at row and lane `at`.
    fn summary_cell(
        &self,
        ui: &Ui,
        (id, cell): (Id, Rect),
        (row, lane): (usize, usize),
        align: ColumnAlign,
        text: String,
        font: &FontId,
    ) {
        let color = self.theme.text();
        let node = ui.interact(cell, id, Sense::hover());
        node.describe(&|| WidgetInfo::labeled(accesskit::Role::Cell, true, &text));
        accesskit_node(ui.ctx(), node.id, &mut |node| {
            node.set_row_index(row);
            node.set_column_index(lane);
        });
        let inner = cell.shrink2(vec2(PADDING, 0.0));
        let galley = ui.painter().layout_no_wrap(text, font.clone(), color);
        let x = align.left(inner, galley.size().x);
        let y = cell.center().y - galley.size().y / 2.0;
        ui.painter()
            .with_clip_rect(inner.intersect(ui.clip_rect()))
            .galley(pos2(x, y), galley, color);
    }

    /// Whether Escape at `spot` clears the selection: there is one, and nothing else to leave.
    fn escape_clears(&self, spot: Spot) -> bool {
        self.table.selection_mode != SelectionMode::None
            && !self.table.disallow_empty
            && !self.state.selected.is_empty()
            && matches!(spot.part, Part::Cell | Part::Handle)
            && self.memory.key_drag.is_none()
            && self.memory.row_drag.is_none()
            && self.memory.column_drag.is_none()
    }

    fn header_row(&mut self, ui: &Ui, rect: Rect) {
        self.paint_surface(ui, rect, rect.bottom() - 0.5);
        let groups = self.group_height();
        if groups > 0.0 {
            self.group_row(
                ui,
                Rect::from_min_size(rect.min, vec2(rect.width(), groups)),
            );
        }
        let top = rect.top() + groups;
        for lane in self.draw_order() {
            let cell_rect = self.lane_rect(rect.left(), lane, top, self.row_height - 1.0);
            if self.lane_pin(lane).is_some() {
                let full = cell_rect.with_max_y(cell_rect.max.y + 1.0);
                self.paint_surface(ui, full, full.bottom() - 0.5);
            }
            self.header_cell(ui, lane, cell_rect);
        }
    }

    /// The group headers: one over each run of neighbouring columns of a group, and a blank cell
    /// over the others (RC-TABLE-8.7).
    fn group_row(&self, ui: &Ui, rect: Rect) {
        let theme = self.theme;
        let tokens = theme.tokens;
        let lanes: Vec<(Option<usize>, Option<ColumnPin>)> = self
            .lanes
            .iter()
            .zip(&self.pins)
            .map(|(lane, pin)| {
                let group = self.column_of(*lane).and_then(|data| {
                    self.table
                        .groups
                        .iter()
                        .position(|group| group.columns.contains(&data.id))
                });
                (group, *pin)
            })
            .collect();
        let runs = group_runs(&lanes);
        // Pinned runs draw last, over what scrolls under them.
        let order = runs
            .iter()
            .enumerate()
            .filter(|(_, run)| lanes.get(run.1).is_some_and(|(_, pin)| pin.is_none()))
            .chain(
                runs.iter()
                    .enumerate()
                    .filter(|(_, run)| lanes.get(run.1).is_some_and(|(_, pin)| pin.is_some())),
            );
        let line = Stroke::new(1.0, theme.border());
        for (at, &(group, first, count)) in order {
            let left = rect.left() + self.lane_left(first);
            let width: f32 = slice_part(&self.widths, first..first + count).iter().sum();
            let cell = Rect::from_min_size(pos2(left, rect.top()), vec2(width, rect.height()));
            self.paint_surface(ui, cell, cell.bottom() - 0.5);
            // A border between a group and its neighbours.
            let previous = at
                .checked_sub(1)
                .and_then(|before| runs.get(before))
                .map(|run| run.0);
            if previous.is_some() && (group.is_some() || previous.flatten().is_some()) {
                ui.painter().vline(cell.left() + 0.5, cell.y_range(), line);
            }
            let Some(group) = group else {
                continue;
            };
            let Some(header) = self.table.groups.get(group).map(|known| &known.header) else {
                continue;
            };
            let id = self.id.with(("group", group, first));
            let response = ui.interact(cell, id, Sense::hover());
            response.describe(&|| WidgetInfo::labeled(accesskit::Role::ColumnHeader, true, header));
            accesskit_node(ui.ctx(), id, &mut |node| {
                node.set_column_index(first);
                node.set_column_span(count);
            });
            let (galley, _) = one_line(
                ui,
                header,
                theme.font(tokens.font_size_md, Weight::Strong),
                theme.muted(),
                width - 2.0 * PADDING,
            );
            let size = galley.size();
            ui.painter()
                .galley(cell.center() - size / 2.0, galley, theme.muted());
        }
    }

    fn sort_of(&self, column: &str) -> Option<(usize, SortDirection)> {
        self.state
            .sort
            .iter()
            .position(|sorted| sorted.column == column)
            .and_then(|at| Some((at, self.state.sort.get(at)?.direction)))
    }

    fn header_cell(&mut self, ui: &Ui, lane: usize, rect: Rect) {
        let Some(kind) = self.lane(lane) else {
            return;
        };
        let theme = self.theme;
        let tokens = theme.tokens;
        let spot = Spot::at(0, Some(lane));
        let is_current = self.current == Some(spot);
        let id = self.header_id(kind);
        let column = self.column_of(kind);
        let reorderable = column.is_some_and(|column| column.reorderable);
        let mut sense = stop_sense(is_current);
        if reorderable {
            sense |= touch::drag_sense(ui);
        }
        let response =
            crate::common::drag::primary(crate::common::press::once(ui.interact(rect, id, sense)));
        let (label, sort) = match kind {
            Lane::Select => (strings::SELECT_ALL.to_owned(), None),
            Lane::Actions => (strings::ROW_ACTIONS.to_owned(), None),
            Lane::Data(_) => column.map_or((String::new(), None), |column| {
                (column.header.clone(), self.sort_of(&column.id))
            }),
        };
        let sortable = column.is_some_and(|column| column.sortable);
        let role = if kind == Lane::Select {
            accesskit::Role::CheckBox
        } else {
            accesskit::Role::ColumnHeader
        };
        // Only the selection lane reads the select-all state (RC-TABLE-3.1, 3.2).
        let (all, some) = if kind == Lane::Select {
            self.select_all_state()
        } else {
            (false, false)
        };
        let enabled = kind != Lane::Select || self.can_select_all();
        response.describe(&|| WidgetInfo::labeled(role, enabled, &label));
        accesskit_node(ui.ctx(), id, &mut |node| {
            node.set_role(role);
            node.set_row_index(0);
            node.set_column_index(lane);
            if kind == Lane::Select {
                node.set_toggled(if all {
                    accesskit::Toggled::True
                } else if some {
                    accesskit::Toggled::Mixed
                } else {
                    accesskit::Toggled::False
                });
            }
            // ARIA allows one sorted header: the first sorted column (RC-TABLE-2.6).
            match sort {
                Some((0, SortDirection::Ascending)) => {
                    node.set_sort_direction(accesskit::SortDirection::Ascending);
                }
                Some((0, SortDirection::Descending)) => {
                    node.set_sort_direction(accesskit::SortDirection::Descending);
                }
                _ => {}
            }
        });

        let hovered = response.hovered();
        match kind {
            Lane::Select => {
                if self.table.selection_mode == SelectionMode::Multiple {
                    let mark_rect = Rect::from_center_size(
                        rect.center(),
                        egui::Vec2::splat(tokens.mark_size_md),
                    );
                    let _ = paint_checkbox_mark(
                        ui,
                        mark_rect,
                        CheckMark {
                            checked: all,
                            indeterminate: some && !all,
                            hovered: hovered && enabled,
                            enabled,
                            ..CheckMark::default()
                        },
                        &theme,
                    );
                }
            }
            // The actions column's label is visually hidden, as the reference stylesheet hides it.
            Lane::Actions | Lane::Data(_) => {}
        }
        if let Some(column) = column {
            // A cut label shows whole in a tooltip.
            let (cut, filter) = self.paint_header(ui, column, rect, hovered, sort, sortable);
            if cut && hovered {
                response.clone().on_hover_text(&label);
            }
            if reorderable {
                self.column_drag(ui, &response, column, rect);
            }
            if let (Some(button), Some(filter)) = (filter, &column.filter) {
                self.filter_button(ui, spot, column, filter, button);
            }
        }

        self.hold_or_offer(ui, &response, rect, spot, is_current);
        if response.clicked() {
            let via = if response.has_focus() {
                keyed(ui)
            } else {
                None
            };
            if via.is_none() && self.current != Some(spot) {
                self.next = Some(spot);
            }
            // Space ticks the select-all box; Enter and presses sort (RC-TABLE-2.1).
            if via != Some(Key::Space) || kind == Lane::Select {
                self.activate_header(ui, kind);
            }
        }
        if self.resizable(lane) {
            self.resizer(ui, lane, rect);
        }
    }

    /// A header dragged by pointer: where it would land, drawn as a line at that edge of the
    /// target header, and the move when it drops (RC-TABLE-8.4).
    fn column_drag(
        &mut self,
        ui: &Ui,
        response: &Response,
        TableColumn {
            id: column, pin, ..
        }: &TableColumn<'_, T>,
        rect: Rect,
    ) {
        let theme = self.theme;
        if touch::drag_started(ui, response) {
            self.memory.column_drag = Some(column.clone());
            self.memory.column_drop = None;
        }
        let dragging = self.memory.column_drag.as_ref() == Some(column);
        if dragging
            && response.dragged()
            && let Some(pointer) = response.interact_pointer_pos()
        {
            self.memory.column_drop = self.lanes.iter().enumerate().find_map(|(lane, kind)| {
                let target = self.column_of(*kind)?;
                if target.id == *column || target.pin != *pin {
                    return None;
                }
                let left = self.origin.x + self.lane_left(lane);
                let right = left + self.lane_width(lane);
                (left..right).contains(&pointer.x).then(|| {
                    let position = if pointer.x < f32::midpoint(left, right) {
                        ColumnPosition::Before
                    } else {
                        ColumnPosition::After
                    };
                    (target.id.clone(), position)
                })
            });
        }
        if dragging && response.drag_stopped() {
            if let Some((target, position)) = self.memory.column_drop.take()
                && drag_dropped(response)
            {
                self.move_to(column, &target, position);
            }
            self.memory.column_drag = None;
        }
        let painter = ui.painter();
        if self.memory.column_drag.as_ref() == Some(column) {
            // `[data-dragging] { opacity: var(--ref-dragging-opacity) }`.
            painter.rect_filled(
                rect,
                self.round(rect),
                theme
                    .surface()
                    .gamma_multiply(1.0 - theme.tokens.dragging_opacity),
            );
        }
        if let Some((target, position)) = &self.memory.column_drop
            && target == column
            && self.memory.column_drag.is_some()
        {
            // `[data-drop-position] { box-shadow: inset 2px 0 0 var(--ref-accent) }`.
            let x = match position {
                ColumnPosition::Before => rect.left(),
                ColumnPosition::After => rect.right() - 2.0,
            };
            painter.rect_filled(
                Rect::from_min_size(pos2(x, rect.top()), vec2(2.0, rect.height())),
                CornerRadius::ZERO,
                theme.accent(),
            );
        }
    }

    /// A header's filter button, and the dialog it opens with the field of the column's filter
    /// type and Clear filter; each change filters the rows at once (RC-TABLE-2.8).
    fn filter_button(
        &mut self,
        ui: &Ui,
        header: Spot,
        column: &TableColumn<'_, T>,
        kind: &ColumnFilter,
        rect: Rect,
    ) {
        let theme = self.theme;
        let column_id = column.id.clone();
        let title = strings::filter_label(&column.header);
        let spot = Spot {
            part: Part::Filter,
            ..header
        };
        let is_current = self.current == Some(spot);
        let id = self.column_header_id(&column.id).with("filter");
        let response = crate::common::press::once(ui.interact(rect, id, stop_sense(is_current)));
        response.describe(&|| WidgetInfo::labeled(accesskit::Role::Button, true, &title));
        let filtered = self.state.filters.contains_key(&column_id);
        // A dialog left open with its page stays behind with it (RC-OVERLAY-3.6).
        let mut open = self.memory.filter_open.as_deref() == Some(column_id.as_str())
            && !crate::overlay::left_open(ui.ctx(), id);
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        if response.hovered() || open {
            painter.rect_filled(
                rect,
                rusty_theme::radius(theme.tokens.radius_sm),
                theme.hover(),
            );
        }
        // `[data-filtered] .ui-table__column-filter { color: var(--ref-accent-ink) }`.
        let color = if filtered {
            theme.accent_ink()
        } else {
            theme.muted()
        };
        let icon = theme.tokens.icon_size_sm;
        Glyph::Funnel.paint(
            &painter,
            Rect::from_center_size(rect.center(), egui::Vec2::splat(icon)),
            color,
        );
        self.hold_or_offer(ui, &response, rect, spot, is_current);
        if response.clicked() {
            if self.current != Some(spot) {
                self.next = Some(spot);
            }
        } else if !open {
            self.memory.filter_open.take_if(|known| *known == column_id);
            return;
        }
        let options = match kind {
            ColumnFilter::Set(given) => self.filter_options(column, given),
            ColumnFilter::Text | ColumnFilter::Number | ColumnFilter::Date => Arc::default(),
        };
        let opened = response.clicked() && !open;
        let mut value = self.state.filters.get(&column_id).cloned();
        let now = self.table.now;
        let anchor = crate::common::layer::on_screen(ui.ctx(), ui.layer_id(), rect);
        let shown = Popover::new(self.id.with(("filter", &column_id)))
            .title(title)
            .placement(Placement::BOTTOM.align(PlacementAlign::Start))
            .show_open(
                ui.ctx(),
                &mut open,
                Some(&response),
                anchor,
                |ui, _close| {
                    ui.set_min_width(FIELD_WIDTH);
                    let times = (now, opened);
                    filter_fields(ui, &column.header, kind, &options, times, &mut value)
                },
            );
        if shown.inner == Some(true) {
            match value {
                Some(value) => {
                    self.state.filters.insert(column_id.clone(), value);
                }
                None => {
                    self.state.filters.remove(&column_id);
                }
            }
            prune(&mut self.state.filters);
            self.out.filter_changed = true;
        }
        if shown.closed.is_some() && response.enabled() {
            // Focus returns to the button itself, so Enter opens the filter again rather than
            // sorting; egui drops focus on Escape, so the button takes it back.
            self.next = Some(spot);
            self.memory.refocus = true;
        }
        crate::overlay::note_open(ui.ctx(), id, open);
        self.memory.filter_open = open.then_some(column_id);
    }

    /// Moves `column` beside `target` in the layout.
    fn move_to(&mut self, column: &str, target: &str, position: ColumnPosition) {
        let (ids, pins) = self.column_keys();
        if let Some(layout) = move_column(&ids, &pins, &self.state.layout, column, target, position)
        {
            self.state.layout = layout;
            self.out.layout_changed = true;
        }
    }

    fn column_keys(&self) -> (Vec<String>, Vec<Option<ColumnPin>>) {
        (
            self.columns()
                .iter()
                .map(|column| column.id.clone())
                .collect(),
            self.columns().iter().map(|column| column.pin).collect(),
        )
    }

    fn paint_header(
        &self,
        ui: &Ui,
        column: &TableColumn<'_, T>,
        rect: Rect,
        hovered: bool,
        sort: Option<(usize, SortDirection)>,
        sortable: bool,
    ) -> (bool, Option<Rect>) {
        let theme = self.theme;
        let tokens = theme.tokens;
        let color = if hovered || sort.is_some() {
            theme.text()
        } else {
            theme.muted()
        };
        let inner = rect.shrink2(vec2(PADDING, 0.0));
        let icon = tokens.icon_size_sm;
        let priority = sort
            .filter(|_| self.table.multiple_sort)
            .map(|(at, _)| (at + 1).to_string());
        let priority_galley = priority.map(|text| {
            ui.painter().layout_no_wrap(
                text,
                theme.font(tokens.font_size_xs, Weight::Regular),
                theme.accent_ink(),
            )
        });
        let sort_width = if sortable {
            SORT_GAP + icon + priority_galley.as_ref().map_or(0.0, |g| 2.0 + g.size().x)
        } else {
            0.0
        };
        // `.ui-table__column-filter { margin-inline-start: 2px }`, an extra-small icon button.
        let button = tokens.control_height_xs;
        let extra = sort_width
            + if column.filter.is_some() {
                FILTER_GAP + button
            } else {
                0.0
            };
        let (galley, cut) = one_line(
            ui,
            &column.header,
            theme.font(tokens.font_size_md, Weight::Strong),
            color,
            inner.width() - extra,
        );
        let total = galley.size().x + extra;
        let left = column.align.left(inner, total);
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let size = galley.size();
        painter.galley(pos2(left, rect.center().y - size.y / 2.0), galley, color);
        if sortable {
            let (glyph, glyph_color) = match sort {
                None => (Glyph::ArrowsUpDown, theme.muted().gamma_multiply(0.45)),
                Some((_, SortDirection::Ascending)) => (Glyph::ArrowUp, theme.accent_ink()),
                Some((_, SortDirection::Descending)) => (Glyph::ArrowDown, theme.accent_ink()),
            };
            let icon_rect = Rect::from_min_size(
                pos2(left + size.x + SORT_GAP, rect.center().y - icon / 2.0),
                egui::Vec2::splat(icon),
            );
            glyph.paint(&painter, icon_rect, glyph_color);
            if let Some(galley) = priority_galley {
                let at = pos2(
                    icon_rect.right() + 2.0,
                    rect.center().y - galley.size().y / 2.0,
                );
                painter.galley(at, galley, theme.accent_ink());
            }
        }
        let filter = column.filter.is_some().then(|| {
            Rect::from_min_size(
                pos2(
                    left + size.x + sort_width + FILTER_GAP,
                    rect.center().y - button / 2.0,
                ),
                egui::Vec2::splat(button),
            )
        });
        (cut, filter)
    }

    fn resizer(&mut self, ui: &Ui, lane: usize, header: Rect) {
        let (Some(kind), Some(column)) = (self.lane(lane), self.data_column(lane)) else {
            return;
        };
        let theme = self.theme;
        let column_id = column.id.clone();
        let rect = Rect::from_min_max(
            pos2(header.right() - RESIZER_WIDTH, header.top()),
            header.right_bottom(),
        );
        let spot = Spot {
            row: 0,
            lane: Some(lane),
            part: Part::Resizer,
        };
        let is_current = self.current == Some(spot);
        let id = self.resizer_id(kind);
        let response =
            crate::common::press::once(ui.interact(rect, id, stop_sense(is_current) | Sense::DRAG));
        let response = crate::common::drag::primary(response);
        let response = response.on_hover_cursor(egui::CursorIcon::ResizeColumn);
        let width = self.lane_width(lane);
        let name = strings::resize_column(&column.header);
        response.describe(&|| WidgetInfo::labeled(accesskit::Role::Slider, true, &name));
        let declared = column.declared();
        let (min, max) = declared.resize_bounds();
        let reach = crate::common::access::Adjustable {
            min: f64::from(min),
            max: f64::from(max),
            step: f64::from(RESIZE_STEP),
        };
        reach.describe(&response, f64::from(width));
        if let Some(asked) = reach.asked(&response, f64::from(width)) {
            // A width the reader's assistive technology asks for is kept at once.
            self.memory.resize = Some(Resize {
                column: column_id.clone(),
                start: width,
                width: asked as f32,
                origin: None,
            });
            self.end_resize(&column_id, min, max);
        }

        // A pointer drag (RC-TABLE-4.2).
        if response.drag_started() {
            self.memory.resize = Some(Resize {
                column: column_id.clone(),
                start: width,
                width,
                origin: crate::common::drag::origin(&response).map(|at| at.x),
            });
        }
        if (response.dragged() || response.drag_stopped())
            && let Some(resize) = self.memory.resize.as_mut()
            && resize.column == column_id
            && let Some(origin) = resize.origin
            && let Some(pointer) = response.interact_pointer_pos()
        {
            // From where it began, so the edge meets a pointer that ran past its end and back.
            resize.width = resize.start + pointer.x - origin;
        }
        if response.drag_stopped() {
            if response.enabled() {
                self.end_resize(&column_id, min, max);
            } else {
                self.memory
                    .resize
                    .take_if(|resize| resize.column == column_id);
            }
        }
        let resizing = self
            .memory
            .resize
            .as_ref()
            .is_some_and(|resize| resize.column == column_id);

        if response.clicked() && response.has_focus() && keyed(ui).is_some() {
            // Enter starts a keyboard resize; Enter or Space keeps it.
            if self.key_resizing(&column_id) {
                self.end_resize(&column_id, min, max);
            } else if keyed(ui) == Some(Key::Enter) {
                self.memory.resize = Some(Resize {
                    column: column_id.clone(),
                    start: width,
                    width,
                    origin: None,
                });
            }
        }
        if is_current && self.key_resizing(&column_id) && take_escape_key(ui) {
            // Escape returns to the width the resize began at. egui drops focus on Escape
            // before the pass, so the resizer takes it back.
            self.memory.resize = None;
            self.memory.refocus = true;
            self.refocus = true;
        }
        if is_current {
            self.focus_spot(ui, &response, header, spot);
            if response.has_focus() {
                self.resize_keys(ui, spot, &column_id, min, max);
            } else if self.key_resizing(&column_id) {
                // Leaving the resizer keeps the width.
                self.end_resize(&column_id, min, max);
            }
        } else {
            self.offer_focus(ui, &response, spot);
        }

        // `.ui-table__resizer::after`: a 2px line, the full height and accent while in use.
        let active =
            response.hovered() || resizing || response.has_focus() && focus_visible(&response);
        let line_x = rect.right() - 3.0 - 1.0;
        let (top, bottom, color) = if active {
            (rect.top(), rect.bottom(), theme.accent())
        } else {
            (rect.top() + 10.0, rect.bottom() - 10.0, theme.border())
        };
        ui.painter().rect_filled(
            Rect::from_min_max(pos2(line_x - 1.0, top), pos2(line_x + 1.0, bottom)),
            CornerRadius::ZERO,
            color,
        );
    }

    /// Whether the arrow keys resize `column`.
    fn key_resizing(&self, column: &str) -> bool {
        self.memory
            .resize
            .as_ref()
            .is_some_and(|resize| resize.origin.is_none() && resize.column == column)
    }

    /// Ends a resize of `column`, keeping a changed width.
    fn end_resize(&mut self, column: &str, min: f32, max: f32) {
        let Some(resize) = self.memory.resize.take() else {
            return;
        };
        if resize.column != column {
            self.memory.resize = Some(resize);
            return;
        }
        let width = resize.width.clamp(min, max).round();
        if (width - resize.start).abs() >= 0.5 {
            self.state.widths.insert(column.to_owned(), width);
            self.out.widths_changed = true;
        }
    }

    fn resize_keys(&mut self, ui: &Ui, spot: Spot, column: &str, min: f32, max: f32) {
        if !self.key_resizing(column) {
            self.keys(ui, spot);
            return;
        }
        // While a keyboard resize lasts the arrows resize, mirrored right to left.
        let (grow, shrink, keep) = ui.input_mut(|input| {
            let mut take = |key| input.consume_key(Modifiers::NONE, key);
            (
                take(Key::ArrowRight) || take(Key::ArrowUp),
                take(Key::ArrowLeft) || take(Key::ArrowDown),
                take(Key::Tab),
            )
        });
        if let Some(resize) = self.memory.resize.as_mut() {
            if grow {
                resize.width = (resize.width + RESIZE_STEP).clamp(min, max);
            }
            if shrink {
                resize.width = (resize.width - RESIZE_STEP).clamp(min, max);
            }
        }
        if keep {
            self.end_resize(column, min, max);
        }
    }

    /// The enabled rows select all reaches: on every page, and under closed rows.
    fn selectable_keys(&self) -> impl Iterator<Item = &String> {
        let keys = self.selectable.as_ref().unwrap_or(&self.presented);
        keys.iter().filter(|key| !self.is_disabled(key))
    }

    fn select_all_state(&self) -> (bool, bool) {
        if self.state.selected.is_empty() {
            return (false, false);
        }
        let (mut enabled, mut selected) = (0usize, 0usize);
        for key in self.selectable_keys() {
            enabled += 1;
            selected += usize::from(self.state.selected.contains(key));
        }
        (enabled > 0 && selected == enabled, selected > 0)
    }

    fn activate_header(&mut self, ui: &Ui, kind: Lane) {
        match kind {
            Lane::Select if self.can_select_all() => self.toggle_all(),
            Lane::Data(_)
                if let Some(column) = self.column_of(kind).filter(|column| column.sortable) =>
            {
                let keep = self.table.multiple_sort && ui.input(|input| input.modifiers.shift);
                let column = column.id.clone();
                self.state.sort = next_sort(&self.state.sort, &column, keep);
                self.out.sort_changed = true;
            }
            Lane::Data(_) | Lane::Select | Lane::Actions => {}
        }
    }

    /// Whether the header's checkbox has rows to take: enabled ones, and no notice in their place, so
    /// that rows are never selected unseen (RC-TABLE-3.1).
    fn can_select_all(&self) -> bool {
        self.notice.is_none() && self.selectable_keys().next().is_some()
    }

    /// The header checkbox: every enabled row the table presents, on every page, or none.
    fn toggle_all(&mut self) {
        let (all, _) = self.select_all_state();
        let keys: Vec<String> = self.selectable_keys().cloned().collect();
        let keeps = self.table.disallow_empty;
        self.select(|selection| {
            if !all {
                return selection.select_all(keys);
            }
            *selection.range = Range::default();
            let before = selection.selected.len();
            if !keeps {
                for key in &keys {
                    selection.selected.remove(key);
                }
            }
            selection.selected.len() != before
        });
    }

    /// Reports a selection press and what `change` did to the selection.
    fn select(&mut self, change: impl FnOnce(&mut Selecting<'_>) -> bool) {
        let table = &*self.table;
        let (page, presented) = (&self.page, &self.presented);
        // Each page groups its own rows, so only ungrouped pages follow on.
        let follows_on = self.groups.is_empty();
        let changed = change(&mut Selecting {
            mode: table.selection_mode,
            behavior: table.selection_behavior,
            disallow_empty: table.disallow_empty,
            range: &mut self.memory.range,
            selected: &mut self.state.selected,
            // As the page draws the rows, or as the table presents them while one is on another
            // page; none when a page's groups or a closed row hide either (RC-TABLE-3.1).
            between: &|from, to| {
                let drawn = page.iter().filter(|node| node.kind == NodeKind::Data);
                let drawn: Vec<&str> = drawn.map(|node| node.key.as_str()).collect();
                between(&drawn, from, to).or_else(|| {
                    let presented: Vec<&str> = presented.iter().map(String::as_str).collect();
                    follows_on.then(|| between(&presented, from, to))?
                })
            },
            enabled: &|key| !table.disabled.contains(key),
        });
        self.out.selection_pressed = true;
        self.out.selection_changed |= changed;
    }

    fn toggle(&mut self, key: &str) {
        if self.table.selection_mode != SelectionMode::None && !self.is_disabled(key) {
            self.select(|selection| selection.toggle(key));
        }
    }

    /// Takes back the toggle of a double click's first press, once the second opens an editor
    /// (RC-TABLE-11.1).
    fn untoggle(&mut self, key: &str) {
        if let Some((toggled, before)) = self.memory.toggled.take()
            && toggled == key
            && self.state.selected != before
        {
            self.state.selected = before;
            self.out.selection_changed = true;
        }
    }

    /// The selection after a key moved focus to body row `row` (from 1): Shift extends it there,
    /// and where a press replaces the selection, it follows focus. A disabled row takes focus
    /// with no selection (RC-TABLE-3.1).
    fn select_moved(&mut self, row: usize, select: Select) {
        let Some(node) = self.page.get(row.wrapping_sub(1)) else {
            return;
        };
        if node.kind != NodeKind::Data || self.notice.is_some() {
            return;
        }
        let key = node.key.clone();
        let follows = self.table.selection_behavior == SelectionBehavior::Replace;
        let extends =
            select == Select::Extend && self.table.selection_mode == SelectionMode::Multiple;
        if self.table.selection_mode == SelectionMode::None
            || !(extends || follows && select != Select::Keep)
        {
            return;
        }
        if extends || !self.is_disabled(&key) {
            self.select(|selection| selection.moved(select, &key));
        } else if !self.table.disallow_empty && !self.state.selected.is_empty() {
            self.select(clear);
        }
    }

    /// The options of `column`'s set filter: the `given` ones, else the values of every row given,
    /// nested or not, filtered out or not, on any page.
    fn filter_options(
        &mut self,
        column: &TableColumn<'_, T>,
        given: &[String],
    ) -> Arc<Vec<FacetOption>> {
        let listed = |texts: Vec<String>| {
            let options = texts.into_iter();
            Arc::new(
                options
                    .map(|text| FacetOption::new(text.clone(), text))
                    .collect(),
            )
        };
        if !given.is_empty() {
            return listed(given.to_vec());
        }
        let rows = self.table.rows;
        let key = self
            .table
            .revision
            .map(|revision| (revision, rows.len(), column.id.clone()));
        if let Some((of, options)) = &self.memory.filter_options
            && Some(of) == key.as_ref()
        {
            return Arc::clone(options);
        }
        let forest = Forest::build(rows, self.table.child_rows.as_ref());
        let options = listed(set_options(
            forest.rows.iter().map(|row| (column.value)(row)),
        ));
        self.memory.filter_options = key.map(|key| (key, Arc::clone(&options)));
        options
    }

    /// Takes a space typed during a search from the focused row or cell, which it would press
    /// (RC-TABLE-3.4).
    fn hold_typed_space(&self, ui: &Ui) {
        let Some(spot) = self.current.filter(|spot| spot.part == Part::Cell) else {
            return;
        };
        let Some(node) = spot.row.checked_sub(1).and_then(|at| self.node(at)) else {
            return;
        };
        let id = match spot.lane.and_then(|lane| self.lane(lane)) {
            Some(lane) => self.cell_id(&node.key, lane),
            None => self.row_id(&node.key),
        };
        if self.memory.editing.is_none() && ui.memory(|memory| memory.has_focus(id)) {
            self.memory.typeahead.hold_space(ui, TYPEAHEAD_PAUSE);
        }
    }

    /// Letters typed on a row move focus to the next row whose header starts with them
    /// (RC-TABLE-3.4).
    fn find_typed(&mut self, ui: &Ui, at: Spot) {
        let typed = ui.input(|input| {
            let is_text = |event: &egui::Event| matches!(event, egui::Event::Text(_));
            input.events.iter().any(is_text)
        });
        let rows = self.page.len();
        if !typed || self.notice.is_some() || at.row == 0 || at.row > rows {
            return;
        }
        let header = self.columns().get(self.row_header);
        let names: Vec<Option<String>> = self
            .page
            .iter()
            .map(|node| {
                let named = header.filter(|_| node.kind == NodeKind::Data);
                named.and_then(|column| column.text_of(self.row_of(node)?))
            })
            .collect();
        let found = self
            .memory
            .typeahead
            .step(ui, TYPEAHEAD_PAUSE, at.row - 1, rows, |index| {
                names.get(index).and_then(Option::as_deref)
            });
        if let Some(index) = found
            && index + 1 != at.row
        {
            self.next = Some(Spot::at(index + 1, at.lane));
        }
    }

    /// A press on a row by pointer (`double` for a double click) or Enter: an action or a
    /// selection, as React Aria reads it for the selection behaviour (RC-TABLE-3.1,
    /// RC-TABLE-3.2).
    fn press(&mut self, ui: &Ui, key: &str, double: bool) {
        if self.is_disabled(key) {
            return;
        }
        let (mode, behavior) = (self.table.selection_mode, self.table.selection_behavior);
        let selects = match behavior {
            SelectionBehavior::Replace => !double,
            SelectionBehavior::Toggle => !self.table.actions,
        };
        if selects && mode != SelectionMode::None {
            let modifiers = ui.input(|input| input.modifiers);
            // A second press may take back a toggle.
            let before = toggles(mode, behavior, modifiers).then(|| self.state.selected.clone());
            self.select(|selection| selection.press(modifiers, key));
            self.memory.toggled = before.map(|before| (key.to_owned(), before));
        } else if self.table.actions {
            self.out.row_action = Some(key.to_owned());
        }
    }

    /// The keys of the focused row, cell or header (RC-TABLE-3.1, RC-TABLE-4.2).
    fn keys(&mut self, ui: &Ui, at: Spot) {
        if self.escape_clears(at)
            && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
        {
            self.select(clear);
            return;
        }
        let has_history = self.table.history.is_some();
        let pressed = ui.input_mut(|input| {
            let modifiers = input.modifiers;
            if has_history && modifiers.command && !modifiers.alt {
                // Control or Command with Z undoes, with Shift+Z or Y redoes (RC-TABLE-17.2).
                if input.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) {
                    return Some(Press::History(Step::Redo));
                }
                if !modifiers.shift {
                    if input.consume_key(Modifiers::COMMAND, Key::Z) {
                        return Some(Press::History(Step::Undo));
                    }
                    if input.consume_key(Modifiers::COMMAND, Key::Y) {
                        return Some(Press::History(Step::Redo));
                    }
                }
            }
            // The rows a vertical move selects (RC-TABLE-3.1).
            let along = if modifiers.shift {
                Select::Extend
            } else {
                Select::Follow
            };
            if modifiers.command && !modifiers.alt {
                let steps = if modifiers.shift { along } else { Select::Keep };
                let mut take = |key| input.consume_key(Modifiers::COMMAND, key);
                if !modifiers.shift && take(Key::A) {
                    return Some(Press::All);
                }
                return [
                    (Key::Home, Press::Move(Move::Top, along)),
                    (Key::End, Press::Move(Move::Bottom, along)),
                    (Key::ArrowUp, Press::Move(Move::Up, steps)),
                    (Key::ArrowDown, Press::Move(Move::Down, steps)),
                ]
                .into_iter()
                .find(|(key, _)| take(*key))
                .map(|(_, press)| press);
            }
            if modifiers.alt && !modifiers.ctrl && !modifiers.shift && !modifiers.command {
                return [
                    (Key::ArrowLeft, Press::Column(-1)),
                    (Key::ArrowRight, Press::Column(1)),
                    (Key::ArrowUp, Press::Row(-1)),
                    (Key::ArrowDown, Press::Row(1)),
                ]
                .into_iter()
                .find(|(key, _)| input.consume_key(Modifiers::ALT, *key))
                .map(|(_, press)| press);
            }
            if modifiers.alt || modifiers.ctrl || modifiers.command {
                return None;
            }
            let mut take = |key| input.consume_key(Modifiers::NONE, key);
            let rows = [
                (Key::ArrowUp, Press::Move(Move::Up, along)),
                (Key::ArrowDown, Press::Move(Move::Down, along)),
                (Key::PageUp, Press::Move(Move::PageUp, along)),
                (Key::PageDown, Press::Move(Move::PageDown, along)),
            ];
            let others = [
                (Key::ArrowLeft, Press::Move(Move::Left, Select::Keep)),
                (Key::ArrowRight, Press::Move(Move::Right, Select::Keep)),
                (Key::Home, Press::Move(Move::Home, Select::Follow)),
                (Key::End, Press::Move(Move::End, Select::Follow)),
                (Key::F2, Press::Edit),
            ];
            let others = others.into_iter().filter(|_| !modifiers.shift);
            rows.into_iter()
                .chain(others)
                .find(|(key, _)| take(*key))
                .map(|(_, press)| press)
        });
        let Some(pressed) = pressed else {
            self.find_typed(ui, at);
            return;
        };
        match pressed {
            Press::Move(step, _) if self.tree_step(at, step) => {}
            Press::Move(step, select) => {
                let next = self.moved(at, step);
                if next != at {
                    self.next = Some(next);
                    self.select_moved(next.row, select);
                }
            }
            Press::Row(step) => self.step_row(at, step),
            Press::Edit => {
                if at.row > 0
                    && let Some(lane) = at.lane
                    && let Some(node) = self.page.get(at.row - 1)
                    && node.kind == NodeKind::Data
                    && let key = node.key.clone()
                    && self.can_edit(&key, at.lane)
                {
                    self.open_editor(&key, lane);
                }
            }
            Press::Column(step) => {
                // A reorderable header moves within its pinned group, keeping focus
                // (RC-TABLE-8.5).
                if at.row == 0
                    && at.part == Part::Cell
                    && let Some(column) = at.lane.and_then(|lane| self.data_column(lane))
                    && column.reorderable
                {
                    let (ids, pins) = self.column_keys();
                    let id = column.id.clone();
                    if let Some(layout) = step_column(&ids, &pins, &self.state.layout, &id, step) {
                        self.state.layout = layout;
                        self.out.layout_changed = true;
                        self.memory.refocus = true;
                    }
                }
            }
            Press::History(step) => {
                if let Some(history) = self.table.history.as_deref_mut() {
                    match step {
                        Step::Undo => history.undo(),
                        Step::Redo => history.redo(),
                    }
                }
            }
            Press::All => {
                if self.table.selection_mode == SelectionMode::Multiple {
                    self.toggle_all_on();
                }
            }
        }
    }

    /// The right and left arrows on a focused row expand and collapse it, and the left arrow on
    /// a collapsed nested row moves to its row (RC-TABLE-9.1). Says whether it took the key.
    fn tree_step(&mut self, at: Spot, step: Move) -> bool {
        if self.tree_lane.is_none() || at.row == 0 || at.lane.is_some() || self.notice.is_some() {
            return false;
        }
        let Some(node) = self.page.get(at.row - 1) else {
            return false;
        };
        if node.kind == NodeKind::Detail {
            return false;
        }
        let key = node.key.clone();
        match step {
            Move::Right if node.expandable && !node.expanded => {
                self.set_expanded(&key, true);
                true
            }
            Move::Left if node.expanded => {
                self.set_expanded(&key, false);
                true
            }
            Move::Left => {
                let parent = node.parent.clone();
                if let Some(row) =
                    parent.and_then(|parent| self.page.iter().position(|node| node.key == parent))
                {
                    self.next = Some(Spot::at(row + 1, None));
                }
                true
            }
            Move::Up
            | Move::Down
            | Move::Right
            | Move::PageUp
            | Move::PageDown
            | Move::Home
            | Move::End
            | Move::Top
            | Move::Bottom => false,
        }
    }

    /// Alt and the up or down arrow on a movable row: a move before the previous top-level row
    /// or after the next; nothing at either end (RC-TABLE-5.3).
    fn step_row(&mut self, at: Spot, step: isize) {
        if at.row == 0 || !self.reorders {
            return;
        }
        let Some(key) = self.page.get(at.row - 1).map(|node| node.key.clone()) else {
            return;
        };
        if !self.movable(&key) {
            return;
        }
        let Some(from) = self.order.iter().position(|known| *known == key) else {
            return;
        };
        let (target, position) = if step < 0 {
            let Some(before) = from.checked_sub(1) else {
                return;
            };
            let Some(target) = self.order.get(before) else {
                return;
            };
            (target.clone(), DropPosition::Before)
        } else {
            let Some(after) = self.order.get(from + 1) else {
                return;
            };
            (after.clone(), DropPosition::After)
        };
        self.out.row_move = Some(super::TableMove {
            keys: vec![key],
            target,
            position,
        });
    }

    /// Enter on a row: its action, else a selection (RC-TABLE-3.2).
    fn enter(&mut self, key: &str) {
        if self.table.actions {
            if !self.is_disabled(key) {
                self.out.row_action = Some(key.to_owned());
            }
        } else if self.table.selection_behavior == SelectionBehavior::Replace {
            if self.table.selection_mode != SelectionMode::None && !self.is_disabled(key) {
                self.select(|selection| selection.replace(key));
            }
        } else {
            self.toggle(key);
        }
    }

    /// Ctrl+A: every enabled row.
    fn toggle_all_on(&mut self) {
        let (all, _) = self.select_all_state();
        if !all && self.can_select_all() {
            self.toggle_all();
        }
    }

    /// The spot a movement key reaches from `at`.
    fn moved(&self, at: Spot, step: Move) -> Spot {
        let rows = self.body_count();
        let lanes = self.lanes.len();
        let page = self.view_rows.max(1);
        let notice = self.notice.is_some();
        let body = |row: usize, lane: Option<usize>| Spot {
            row,
            lane: if notice
                || row > rows
                || self
                    .page
                    .get(row.wrapping_sub(1))
                    .is_some_and(|node| node.kind != NodeKind::Data)
            {
                None
            } else {
                lane
            },
            part: Part::Cell,
        };
        if at.row == 0 {
            // The header row: cells, their filter buttons and their resizers, left to right.
            let lane = at.lane.unwrap_or(0);
            let header = |lane: usize, part: Part| Spot {
                row: 0,
                lane: Some(lane),
                part,
            };
            let parts = |lane: usize| {
                let mut parts = vec![Part::Cell];
                if self.filterable(lane) {
                    parts.push(Part::Filter);
                }
                if self.resizable(lane) {
                    parts.push(Part::Resizer);
                }
                parts
            };
            let here = parts(lane);
            let place = here.iter().position(|part| *part == at.part).unwrap_or(0);
            return match step {
                Move::Right if let Some(&part) = here.get(place + 1) => header(lane, part),
                Move::Right if lane + 1 < lanes => header(lane + 1, Part::Cell),
                Move::Left
                    if let Some(&part) =
                        place.checked_sub(1).and_then(|before| here.get(before)) =>
                {
                    header(lane, part)
                }
                Move::Left if lane > 0 => header(
                    lane - 1,
                    parts(lane - 1).last().copied().unwrap_or_default(),
                ),
                Move::Home => header(0, Part::Cell),
                Move::End => header(lanes - 1, Part::Cell),
                Move::Down | Move::PageDown if rows > 0 => body(1, Some(lane)),
                Move::Bottom if rows > 0 => body(rows, Some(lane)),
                Move::Up
                | Move::Down
                | Move::Left
                | Move::Right
                | Move::PageUp
                | Move::PageDown
                | Move::Top
                | Move::Bottom => at,
            };
        }
        let last = if self.has_footer() {
            self.footer_spot_row()
        } else {
            rows.max(1)
        };
        if at.row > rows {
            // The summary row: whole-row focus only.
            return match step {
                Move::Up => body(rows, at.lane),
                Move::PageUp => body(at.row.saturating_sub(page).max(1), None),
                Move::Top | Move::Home => body(1, None),
                Move::Down
                | Move::Left
                | Move::Right
                | Move::PageDown
                | Move::End
                | Move::Bottom => at,
            };
        }
        match (step, at.lane) {
            (Move::Up, lane) if at.row == 1 => Spot::at(0, Some(lane.unwrap_or(0))),
            (Move::Up, lane) => body(at.row - 1, lane),
            (Move::Down, lane) => body((at.row + 1).min(last), lane),
            (Move::PageUp, lane) => body(at.row.saturating_sub(page).max(1), lane),
            (Move::PageDown, lane) => body((at.row + page).min(last), lane),
            (Move::Top, lane) => body(1, lane),
            (Move::Bottom, lane) => body(last, lane),
            (Move::Home, None) => body(1, None),
            (Move::End, None) => body(last, None),
            (Move::Home, Some(_)) => body(at.row, Some(0)),
            (Move::End, Some(_)) => body(at.row, Some(lanes - 1)),
            (Move::Right | Move::Left, _) if !notice => {
                // The row, then each cell, the drag handle before its cell.
                let mut stops = vec![(None, Part::Cell)];
                for lane in 0..lanes {
                    if Some(lane) == self.handle_lane && self.has_handle(at.row) {
                        stops.push((Some(lane), Part::Handle));
                    }
                    stops.push((Some(lane), Part::Cell));
                }
                let place = stops
                    .iter()
                    .position(|stop| *stop == (at.lane, at.part))
                    .unwrap_or(0);
                let next = if step == Move::Right {
                    (place + 1).min(stops.len() - 1)
                } else {
                    place.saturating_sub(1)
                };
                let Some(&(lane, part)) = stops.get(next) else {
                    return at;
                };
                let spot = body(at.row, lane);
                if spot.lane == lane {
                    Spot { part, ..spot }
                } else {
                    spot
                }
            }
            _ => at,
        }
    }
}

impl Spot {
    /// The body or header cell of `lane` in `row`, or the whole row.
    const fn at(row: usize, lane: Option<usize>) -> Self {
        Self {
            row,
            lane,
            part: Part::Cell,
        }
    }
}

/// A key the grid takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Press {
    Move(Move, Select),
    All,
    /// Alt and the left or right arrow: a column steps along.
    Column(isize),
    /// Alt and the up or down arrow: a row steps along.
    Row(isize),
    /// F2: the focused cell's editor opens (RC-TABLE-11.1).
    Edit,
    /// Control or Command with Z, Shift+Z or Y: the edit history steps (RC-TABLE-17.2).
    History(Step),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Move {
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
    Top,
    Bottom,
}

/// The key that pressed a focused widget this pass, as egui presses one on Space and Enter.
fn keyed(ui: &Ui) -> Option<Key> {
    ui.input(|input| {
        if press::down(input, Key::Space) {
            Some(Key::Space)
        } else if press::down(input, Key::Enter) {
            Some(Key::Enter)
        } else {
            None
        }
    })
}

/// The fills a body row paints under its cells.
#[derive(Clone, Copy)]
struct RowFills {
    tint: Option<crate::Tone>,
    hovered: bool,
    selected: bool,
}

/// Draws `content` left to right in the middle of `rect`, by the width it took last time under its
/// cell's id, else by what another cell of its column took.
/// The content has a scope of the cell's, as an aligned cell's has.
fn centred(ui: &mut Ui, (cell, column): (Id, Id), rect: Rect, content: impl FnOnce(&mut Ui)) {
    let scope = cell.with("content");
    let [cell, column] = [cell, column].map(|id| id.with("content-width"));
    let ctx = ui.ctx().clone();
    let known: Option<f32> = recall_drawn(&ctx, cell).or_else(|| recall_drawn(&ctx, column));
    let width = known.unwrap_or(rect.width()).min(rect.width());
    let left = rect.center().x - width / 2.0;
    let builder = crate::common::row_in(rect.with_min_x(left)).scope_id(scope);
    let mut child = ui.new_child(builder);
    content(&mut child);
    // Content that fills the room it got, such as a progress bar, takes the whole cell the next time.
    let used = if child.min_rect().right() >= rect.right() - 0.5 {
        rect.width()
    } else {
        child.min_rect().width()
    };
    keep_drawn(&ctx, cell, used);
    keep_drawn(&ctx, column, used);
    if known.is_none_or(|known| (known - used).abs() > 0.5) {
        lay_out_again(&ctx, known.is_none(), "a centred table cell");
    }
}
