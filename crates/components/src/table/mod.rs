//! Table: records a reader scans, sorts, searches, selects and acts on, as a grid of columns and
//! rows with resizable columns, notices, pages and windowed rows (`specs/TABLE.md`).

mod csv;
mod draw;
mod edit;
mod erase;
mod filter;
mod group;
mod history;
mod layout;
mod menu;
mod order;
mod reorder;
mod rows;
mod sizing;
mod tree;

use std::collections::{BTreeMap, BTreeSet};

use egui::{Id, Response, Ui};
use rusty_theme::Size;

pub use csv::{CSV_BYTE_ORDER_MARK, CsvOptions, InvalidDelimiter, format_csv, format_table_csv};
pub use edit::{CellChange, CellEditor, read_cell_text};
pub use filter::{ColumnFilter, ColumnFilterValue, column_filter_matches, filter_set_text};
pub use group::{Aggregate, AggregateOf, GroupBy};
pub use history::EditHistory;
pub use layout::{
    ColumnGroup, ColumnLayout, ColumnPin, ColumnPosition, arrange_columns, move_column,
    ordered_columns, step_column,
};
pub use reorder::{TableMove, apply_table_move};
pub use rows::{
    CellValue, SortDescriptor, SortDirection, compare_cell_values, filter_order, next_sort,
    sort_order,
};
pub use sizing::ColumnWidth;

use crate::{ColumnAlign, DragTrigger, SelectionBehavior, SelectionMode, Tone, common::setters};

/// How a column's cells wrap their text (`cellWrap`, RC-TABLE-1.6).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CellWrap {
    /// One line, cut with an ellipsis. The default.
    #[default]
    NoWrap,
    /// Breaks between words.
    Wrap,
    /// Also breaks inside long unspaced values, such as identifiers.
    Anywhere,
}

/// A column of a [`Table`] over rows of `T` (`TableColumn`).
#[must_use = "pass it to `Table::new`"]
pub struct TableColumn<'a, T> {
    id: String,
    header: String,
    value: Box<dyn Fn(&T) -> CellValue + 'a>,
    align: ColumnAlign,
    width: ColumnWidth,
    min_width: Option<f32>,
    max_width: Option<f32>,
    sortable: bool,
    resizable: bool,
    row_header: bool,
    wrap: Option<CellWrap>,
    custom: bool,
    hideable: bool,
    reorderable: bool,
    pin: Option<ColumnPin>,
    filter: Option<ColumnFilter>,
    editable: bool,
    custom_editor: bool,
    parse: Option<ParseText<'a, T>>,
    validate: Option<Validate<'a, T>>,
    footer: Option<FooterOf<'a, T>>,
    aggregate: Option<Aggregate<'a, T>>,
    export_text: Option<ExportText<'a, T>>,
    display: Option<ExportText<'a, T>>,
    strong: Option<RowTest<'a, T>>,
}

type ParseText<'a, T> = Box<dyn Fn(&str, &T) -> CellValue + 'a>;
type ExportText<'a, T> = Box<dyn Fn(&T) -> String + 'a>;
type FooterOf<'a, T> = Box<dyn Fn(&[&T]) -> String + 'a>;
type Validate<'a, T> = Box<dyn Fn(&CellValue, &T) -> Option<String> + 'a>;

/// `width` if a column can be this wide: a bound that is no length leaves the column without one.
fn length(width: f32) -> Option<f32> {
    (0.0..f32::INFINITY).contains(&width).then_some(width)
}

impl<'a, T> TableColumn<'a, T> {
    /// A column `id` headed `header`, whose cells read `value` from their row.
    pub fn new(
        id: impl Into<String>,
        header: impl Into<String>,
        value: impl Fn(&T) -> CellValue + 'a,
    ) -> Self {
        Self {
            id: id.into(),
            header: header.into(),
            value: Box::new(value),
            align: ColumnAlign::Start,
            width: ColumnWidth::default(),
            min_width: None,
            max_width: None,
            sortable: false,
            resizable: false,
            row_header: false,
            wrap: None,
            custom: false,
            hideable: false,
            reorderable: false,
            pin: None,
            filter: None,
            editable: false,
            custom_editor: false,
            parse: None,
            validate: None,
            footer: None,
            aggregate: None,
            export_text: None,
            display: None,
            strong: None,
        }
    }

    setters! {
        /// Where the header and cells place their content (`align`, RC-TABLE-1.2).
        align(align: ColumnAlign) = align;
        /// How wide the column is (`width`, RC-TABLE-4.1); a share of 1 by default.
        width(width: ColumnWidth) = width;
        /// The narrowest the column gets (`minWidth`).
        min_width(width: f32) = length(width);
        /// The widest the column gets (`maxWidth`).
        max_width(width: f32) = length(width);
        /// Lets a press on the header sort by the column (`allowsSorting`, RC-TABLE-2.1).
        sortable(sortable: bool) = sortable;
        /// Draws a resizer at the header's end (`allowsResizing`, RC-TABLE-4.2).
        resizable(resizable: bool) = resizable;
        /// Names each row by this column's text (`isRowHeader`, RC-TABLE-1.1); the first column
        /// does when none is marked.
        row_header(row_header: bool) = row_header;
        /// How the column's cells wrap, over the table's own setting (`cellWrap`, RC-TABLE-1.6).
        wrap(wrap: CellWrap) = Some(wrap);
        /// Draws the column's cells with the closure of [`Table::show_with`] (`renderCell`); its
        /// value still sorts and searches.
        custom(custom: bool) = custom;
        /// Lists the column in the toolbar's columns menu, which hides and shows it
        /// (`allowsHiding`, RC-TABLE-8.1).
        hideable(hideable: bool) = hideable;
        /// Lets the reader move the column by dragging its header or with Alt and the arrows
        /// (`allowsReordering`, RC-TABLE-8.4, RC-TABLE-8.5).
        reorderable(reorderable: bool) = reorderable;
        /// Holds the column at an edge while the table scrolls sideways (`pin`, RC-TABLE-8.6).
        pin(pin: ColumnPin) = Some(pin);
        /// Draws a filter button in the header that opens the field of this filter's type
        /// (`filter`, RC-TABLE-2.8).
        filter(filter: ColumnFilter) = Some(filter);
        /// Lets the reader edit the column's cells: F2, Enter or a double click opens an editor
        /// (`allowsEditing`, RC-TABLE-11.1). A commit is reported in
        /// [`TableResponse::cells_changed`].
        editable(editable: bool) = editable;
        /// Draws the cell's editor in [`Table::show_with`] as [`TableSlot::Editor`], instead of the
        /// default text input (`renderEditor`, RC-TABLE-11.3).
        custom_editor(custom: bool) = custom;
        /// Reads the default editor's text as the cell's value, instead of [`read_cell_text`]
        /// (`parseValue`, RC-TABLE-11.2).
        parse(parse: impl Fn(&str, &T) -> CellValue + 'a) = Some(Box::new(parse));
        /// Checks a cell's new value: a message refuses it and editing stays open showing it
        /// (`validateValue`, RC-TABLE-11.2, RC-TABLE-11.3).
        validate(validate: impl Fn(&CellValue, &T) -> Option<String> + 'a)
            = Some(Box::new(validate));
        /// The column's cell in a summary row under the rows, from every top-level row the table
        /// presents across pages (`renderFooter`, RC-TABLE-12.1).
        footer(footer: impl Fn(&[&T]) -> String + 'a) = Some(Box::new(footer));
        /// The column's cell in group header rows, from the group's rows (`aggregate`,
        /// RC-TABLE-13.3); the first data column holds the group's heading instead.
        aggregate(aggregate: Aggregate<'a, T>) = Some(aggregate);
        /// The text a cell shows, is named by and searched by, in place of its value's text, which
        /// still sorts: a formatted number or a day, say (`renderCell` with plain text).
        display(display: impl Fn(&T) -> String + 'a) = Some(Box::new(display));
        /// Draws the cells of the rows it holds for in strong text, as totals stand out
        /// (`renderCell` with strong text).
        strong(strong: impl Fn(&T) -> bool + 'a) = Some(Box::new(strong));
    }

    /// Whether the row's cell draws strong.
    pub(crate) fn is_strong(&self, row: &T) -> bool {
        self.strong.as_ref().is_some_and(|strong| strong(row))
    }

    /// The text a cell shows: [`TableColumn::display`], else its value's text.
    pub(crate) fn text_of(&self, row: &T) -> Option<String> {
        match &self.display {
            Some(display) => Some(display(row)),
            None => (self.value)(row).text(),
        }
    }

    /// The cell's text in [`format_table_csv`], in place of its value as plain text, such as a
    /// locale's formatting (`getExportText`, RC-TABLE-16.2).
    pub fn export_text(mut self, export: impl Fn(&T) -> String + 'a) -> Self {
        self.export_text = Some(Box::new(export));
        self
    }

    /// The column's id.
    pub fn id(&self) -> &str {
        &self.id
    }
}

/// How a row stands out, the egui reading of caller row attributes (`getRowAttributes`,
/// RC-TABLE-1.5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RowMark {
    /// Tints the whole row in the tone, as an added row is marked.
    pub tint: Option<Tone>,
    /// Draws the row's text muted.
    pub muted: bool,
    /// Strikes the row's text through.
    pub struck: bool,
    /// Tints the row's last data cell in the tone, as a low value is marked.
    pub last_cell: Option<Tone>,
}

/// What a [`Table`] keeps for its owner between passes: the sort, the search query, the page,
/// the selection and the widths the reader set. Start one with `TableState::default()` or with a
/// sort, query, page or selection already set (`defaultSortDescriptor`, `defaultFilter`, ...).
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct TableState {
    /// The sorted columns in priority order (RC-TABLE-2.6).
    pub sort: Vec<SortDescriptor>,
    /// The search box's query (RC-TABLE-2.5).
    pub query: String,
    /// The current page, from 1 (RC-TABLE-10.1).
    pub page: usize,
    /// The selected rows' keys (RC-TABLE-3.1).
    pub selected: BTreeSet<String>,
    /// The widths the reader set by resizing, by column id (RC-TABLE-4.3).
    pub widths: BTreeMap<String, f32>,
    /// The column order and hidden columns the reader set (RC-TABLE-8.2).
    pub layout: ColumnLayout,
    /// The column filters' values by column id; only filtering values are kept (RC-TABLE-2.7).
    pub filters: BTreeMap<String, ColumnFilterValue>,
    /// The expanded rows' keys (`expandedKeys`, RC-TABLE-9.1).
    pub expanded: BTreeSet<String>,
    /// The collapsed groups' keys (`collapsedGroups`, RC-TABLE-13.4); groups not drawn now keep
    /// theirs.
    pub collapsed_groups: BTreeSet<String>,
}

/// What a custom cell draws, in [`Table::show_with`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableSlot<'c> {
    /// The cell of the [`TableColumn::custom`] column with this id.
    Cell(&'c str),
    /// The row's trailing actions cell (`renderRowActions`, RC-TABLE-3.3).
    Actions,
    /// The row's detail row, under it while it is expanded (`renderRowDetail`, RC-TABLE-9.2).
    Detail,
    /// The editor of a [`TableColumn::custom_editor`] column's cell being edited
    /// (`renderEditor`, RC-TABLE-11.3).
    Editor(&'c CellEditor<'c>),
}

/// What [`Table::show`] reports. The state already holds every change.
#[derive(Debug)]
pub struct TableResponse {
    /// The grid.
    pub response: Response,
    /// The sort changed (`onSortChange`, `onSortDescriptorsChange`).
    pub sort_changed: bool,
    /// The search query changed (`onFilterChange`).
    pub query_changed: bool,
    /// The page changed (`onPageChange`).
    pub page_changed: bool,
    /// The selection changed (`onSelectionChange`).
    pub selection_changed: bool,
    /// A selection press, even when it changed nothing (`allowDuplicateSelectionEvents`).
    pub selection_pressed: bool,
    /// The key of the row the reader activated (`onRowAction`, RC-TABLE-3.2).
    pub row_action: Option<String>,
    /// A resize ended with a new width in [`TableState::widths`] (`onColumnLayoutChange`).
    pub widths_changed: bool,
    /// A column moved, hid or showed in [`TableState::layout`] (`onColumnLayoutChange`).
    pub layout_changed: bool,
    /// A column filter changed in [`TableState::filters`] (`onFilterChange`, RC-TABLE-2.8).
    pub filter_changed: bool,
    /// Rows dropped somewhere else (`reorder.onMove`, RC-TABLE-5.1); the owner applies it.
    pub row_move: Option<TableMove>,
    /// A group collapsed or expanded in [`TableState::collapsed_groups`]
    /// (`onCollapsedGroupsChange`, RC-TABLE-13.4).
    pub groups_changed: bool,
    /// A row expanded or collapsed in [`TableState::expanded`] (`onExpandedChange`).
    pub expanded_changed: bool,
    /// The end of the rows scrolled into view while no loading is under way (`onLoadMore`,
    /// RC-TABLE-12.2): the owner fetches more rows and sets [`Table::loading_more`].
    pub load_more: bool,
    /// The cells an editor committed new values to (`onCellsChange`, RC-TABLE-11.2); the owner
    /// applies them.
    pub cells_changed: Vec<CellChange>,
    /// The answer to [`Table::reveal`]: `Ok` once the row is drawn and scrolled into view
    /// (RC-TABLE-19).
    pub reveal: Option<Result<(), TableRevealMiss>>,
    /// The error notice's Retry was activated (`onRetry`, RC-TABLE-6.4).
    pub retry: bool,
}

impl TableResponse {
    /// Nothing happened in the grid of `response`.
    fn of(response: Response) -> Self {
        Self {
            response,
            sort_changed: false,
            query_changed: false,
            page_changed: false,
            selection_changed: false,
            selection_pressed: false,
            row_action: None,
            widths_changed: false,
            layout_changed: false,
            filter_changed: false,
            row_move: None,
            groups_changed: false,
            expanded_changed: false,
            load_more: false,
            cells_changed: Vec::new(),
            reveal: None,
            retry: false,
        }
    }
}

/// Why [`Table::reveal`] found no row to show (RC-TABLE-19.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableRevealMiss {
    /// No row or nested row has the key.
    Missing,
    /// The search box or a column filter hides it.
    Filtered,
    /// It is on another page.
    Paged,
    /// A collapsed row or row group holds it.
    Collapsed,
}

type Trailing<'a> = Box<dyn FnMut(&mut Ui) + 'a>;
type MarkOf<'a, T> = Box<dyn Fn(&T) -> RowMark + 'a>;
type RowTest<'a, T> = Box<dyn Fn(&T) -> bool + 'a>;

/// A table of `rows` in `columns`, keyed by `key` (`Table`).
#[must_use = "show it with `table.show(ui, &mut state)`"]
pub struct Table<'a, T> {
    label: String,
    rows: &'a [T],
    columns: &'a [TableColumn<'a, T>],
    key: Box<dyn Fn(&T) -> String + 'a>,
    size: Size,
    wrap: CellWrap,
    selection_mode: SelectionMode,
    selection_behavior: SelectionBehavior,
    disabled: BTreeSet<String>,
    disallow_empty: bool,
    actions: bool,
    row_controls: bool,
    actions_width: f32,
    multiple_sort: bool,
    owner_sorts: bool,
    owner_filters: bool,
    filterable: bool,
    filter_label: Option<String>,
    loading: bool,
    load_more: bool,
    loading_more: bool,
    group_by: Vec<GroupBy<'a, T>>,
    history: Option<&'a mut EditHistory>,
    pinned_top: Vec<String>,
    pinned_bottom: Vec<String>,
    reveal: Option<(String, Option<String>, bool)>,
    loading_message: Option<String>,
    empty_text: Option<String>,
    error: Option<String>,
    retry: bool,
    sticky_header: bool,
    fill_height: bool,
    frameless: bool,
    page_scroll: bool,
    stick_to_bottom: bool,
    max_height: Option<f32>,
    page_size: Option<usize>,
    row_count: Option<usize>,
    trailing: Option<Trailing<'a>>,
    row_mark: Option<MarkOf<'a, T>>,
    groups: &'a [ColumnGroup],
    child_rows: Option<tree::ChildRows<'a, T>>,
    has_detail: Option<RowTest<'a, T>>,
    tree_column: Option<String>,
    reorder: Option<DragTrigger>,
    can_move: Option<RowTest<'a, T>>,
    revision: Option<u64>,
    live_footers: bool,
    now: Option<f64>,
    menu: Option<menu::TableMenu<'a, T>>,
}

impl<'a, T> Table<'a, T> {
    /// A table named `label` of `rows` in `columns`, each row keyed by `key`.
    pub fn new(
        label: impl Into<String>,
        rows: &'a [T],
        columns: &'a [TableColumn<'a, T>],
        key: impl Fn(&T) -> String + 'a,
    ) -> Self {
        Self {
            label: label.into(),
            rows,
            columns,
            key: Box::new(key),
            size: Size::Md,
            wrap: CellWrap::NoWrap,
            selection_mode: SelectionMode::None,
            selection_behavior: SelectionBehavior::Toggle,
            disabled: BTreeSet::new(),
            disallow_empty: false,
            actions: false,
            row_controls: false,
            actions_width: 44.0,
            multiple_sort: false,
            owner_sorts: false,
            owner_filters: false,
            filterable: false,
            filter_label: None,
            loading: false,
            load_more: false,
            loading_more: false,
            group_by: Vec::new(),
            history: None,
            pinned_top: Vec::new(),
            pinned_bottom: Vec::new(),
            reveal: None,
            loading_message: None,
            empty_text: None,
            error: None,
            retry: false,
            sticky_header: false,
            fill_height: false,
            frameless: false,
            page_scroll: false,
            stick_to_bottom: false,
            max_height: None,
            page_size: None,
            row_count: None,
            trailing: None,
            row_mark: None,
            groups: &[],
            child_rows: None,
            has_detail: None,
            tree_column: None,
            reorder: None,
            can_move: None,
            revision: None,
            live_footers: false,
            now: None,
            menu: None,
        }
    }

    setters! {
        /// The row height: 40 points at `Md` (the default), 32 at `Sm` (`size`, RC-TABLE-7.1).
        size(size: Size) = if size == Size::Sm { Size::Sm } else { Size::Md };
        /// How every column's cells wrap unless the column says otherwise (`cellWrap`).
        wrap(wrap: CellWrap) = wrap;
        /// How many rows the reader may select (`selectionMode`, RC-TABLE-3.1); multiple selection
        /// adds a checkbox column.
        selection_mode(mode: SelectionMode) = mode;
        /// How presses select (`selectionBehavior`).
        selection_behavior(behavior: SelectionBehavior) = behavior;
    }

    /// Rows that cannot be selected or activated (`disabledKeys`).
    pub fn disabled_keys<S: AsRef<str>>(mut self, keys: &[S]) -> Self {
        self.disabled = keys.iter().map(|key| key.as_ref().to_owned()).collect();
        self
    }

    setters! {
        /// Keeps at least one row selected (`disallowEmptySelection`).
        disallow_empty_selection(disallow: bool) => disallow_empty = disallow;
        /// Reports activated rows in [`TableResponse::row_action`] (`onRowAction`, RC-TABLE-3.2).
        row_actions(actions: bool) => actions = actions;
    }

    /// Adds a trailing actions cell to each row, drawn by [`Table::show_with`] with
    /// [`TableSlot::Actions`] in a column `width` points wide (`renderRowActions`, 44 by
    /// default; RC-TABLE-3.3).
    pub fn row_controls(mut self, width: f32) -> Self {
        self.row_controls = true;
        if width > 0.0 {
            self.actions_width = width;
        }
        self
    }

    setters! {
        /// Lets Shift add columns to the sort (`sortDescriptors`, RC-TABLE-2.6).
        multiple_sort(multiple: bool) = multiple;
        /// The owner orders `rows` itself; the table only shows the sort on its headers
        /// (`sortDescriptor` given, RC-TABLE-2.3).
        sorted_by_owner(owner: bool) => owner_sorts = owner;
        /// The owner filters `rows` itself; the search box and the column filters only edit
        /// [`TableState`] (`filter` given, RC-TABLE-2.7).
        filtered_by_owner(owner: bool) => owner_filters = owner;
        /// Draws a search box over the grid that keeps the rows holding every term
        /// (`isFilterable`, RC-TABLE-2.5).
        filterable(filterable: bool) = filterable;
        /// Names the search box (`filterLabel`); `Filter rows` by default.
        filter_label(label: impl Into<String>) = Some(label.into());
        /// Replaces the rows with a loading notice (`loadingState="loading"`, RC-TABLE-6.2).
        loading(loading: bool) = loading;
        /// Draws the current page's rows under group header rows, one per value of the first
        /// grouping, holding the groups of the next, and so on (`groupBy`, RC-TABLE-13.1).
        group_by(groupings: Vec<GroupBy<'a, T>>) = groupings;
        /// Records each commit's [`TableResponse::cells_changed`] as one entry of `history`, and
        /// reports its undo and redo there too: Control or Command with Z undoes, and with Shift+Z or
        /// Y redoes, on a focused row or cell (`editHistory`, RC-TABLE-17).
        edit_history(history: &'a mut EditHistory) => history = Some(history);
    }

    /// Scrolls the row keyed `key` into view, or its cell in `column` when given and shown, and
    /// with `focus` focuses it; answered in [`TableResponse::reveal`]. It never expands, filters,
    /// pages or asks for rows: the owner does and reveals again (`TableHandle.revealKey` and
    /// `focusKey`, RC-TABLE-19).
    pub fn reveal(mut self, key: impl Into<String>, column: Option<&str>, focus: bool) -> Self {
        self.reveal = Some((key.into(), column.map(str::to_owned), focus));
        self
    }

    /// Draws the top-level rows keyed `top` first and those keyed `bottom` last, in each list's
    /// order, outside the search, filters, sort, pages and groups; in a bounded table they stick
    /// to their edge of the view (`pinnedRows`, RC-TABLE-18).
    pub fn pinned_rows<S: AsRef<str>>(mut self, top: &[S], bottom: &[S]) -> Self {
        let owned = |keys: &[S]| keys.iter().map(|key| key.as_ref().to_owned()).collect();
        self.pinned_top = owned(top);
        self.pinned_bottom = owned(bottom);
        self
    }

    setters! {
        /// Asks for more rows when the end of the rows scrolls into view, in
        /// [`TableResponse::load_more`] (`onLoadMore`, RC-TABLE-12.2).
        load_more(load_more: bool) = load_more;
        /// Shows a loader row reading the loading message after the rows while more rows load
        /// (`loadingState="loadingMore"`, RC-TABLE-12.2).
        loading_more(loading: bool) = loading;
        /// What the loading notice reads (`loadingMessage`); `Loading` by default.
        loading_message(message: impl Into<String>) = Some(message.into());
        /// What the empty notice reads (`emptyState`); `No results` by default (RC-TABLE-6.3).
        /// Pass an empty string to keep just the header when there are no rows.
        empty_text(text: impl Into<String>) = Some(text.into());
    }

    /// Replaces the rows with an error notice reading `message` (`errorMessage`,
    /// RC-TABLE-6.4); with `retry`, it offers Retry, reported in [`TableResponse::retry`].
    pub fn error(mut self, message: impl Into<String>, retry: bool) -> Self {
        self.error = Some(message.into());
        self.retry = retry;
        self
    }

    setters! {
        /// Keeps the header in view while the rows scroll (`stickyHeader`, RC-TABLE-7.2).
        sticky_header(sticky: bool) = sticky;
        /// Fills the available finite height up to [`Self::max_height`], even with no rows.
        fill_height(fill: bool) = fill;
        /// Omits the outer border and rounded corners when the parent provides the frame.
        frameless(frameless: bool) = frameless;
        /// Grows to its rows and scrolls up and down with the scroll area around it, so that a long
        /// table is a part of its page. The header of [`Self::sticky_header`] stays at the top of
        /// that area, only the rows in view are drawn and a revealed row scrolls the page.
        /// [`Self::max_height`], [`Self::fill_height`] and [`Self::stick_to_bottom`] have no effect
        /// then (RC-TABLE-7.7).
        page_scroll(page_scroll: bool) = page_scroll;
        /// Follows appended rows until the user scrolls up. Resumes at the bottom.
        stick_to_bottom(stick: bool) = stick;
        /// Bounds the scroll area's height. By default the table grows to its rows.
        max_height(height: f32) = crate::layout::bound(height);
        /// The owner's revision of the rows: a number that changes whenever the rows, or what the
        /// columns' closures return for them, change. While it holds, the table keeps the rows'
        /// filtered and sorted order and the measures of their texts between passes; without it
        /// the table works them out on every frame.
        revision(revision: u64) = Some(revision);
    }

    /// Asks each column's `footer` in every pass, also while the revision holds: for footers that
    /// only write what is worked out already.
    pub(crate) fn live_footers(mut self) -> Self {
        self.live_footers = true;
        self
    }

    setters! {
        /// The clock, in seconds since 1970 on the local wall clock, for date filters: their
        /// calendars open on today's month, mark today and offer it ([`crate::DateTimeField::now`]).
        now(now: f64) = Some(now);
        /// Shows the rows `size` at a time under a pagination (`pagination.pageSize`,
        /// RC-TABLE-10.1).
        page_size(size: usize) = (size > 0).then_some(size);
        /// `rows` is the current page of `count` rows in all (`pagination.rowCount`,
        /// RC-TABLE-10.2).
        row_count(count: usize) = Some(count);
        /// Ordinary controls in one full-width final row (`trailingContent`, RC-TABLE-1.7).
        trailing(trailing: impl FnMut(&mut Ui) + 'a) = Some(Box::new(trailing));
        /// Draws a row of group headers over the column headers, one over each run of neighbouring
        /// columns of a group (`columnGroups`, RC-TABLE-8.7).
        column_groups(groups: &'a [ColumnGroup]) => groups = groups;
        /// Nests the rows `children` returns under each row, drawn under it while it is expanded
        /// (`getChildRows`, RC-TABLE-9.1).
        child_rows(children: impl Fn(&'a T) -> &'a [T] + 'a) = Some(Box::new(children));
        /// Makes the rows `has` accepts expandable, drawing a full-width detail row under each while
        /// it is expanded, filled by [`TableSlot::Detail`] in [`Table::show_with`]
        /// (`renderRowDetail`, RC-TABLE-9.2).
        row_details(has: impl Fn(&T) -> bool + 'a) => has_detail = Some(Box::new(has));
        /// The column that holds the expand buttons and the nesting indent; the first drawn data
        /// column by default (`treeColumn`, RC-TABLE-9.1).
        tree_column(column: impl Into<String>) = Some(column.into());
        /// Lets the reader reorder the top-level rows of the page by drag and drop or Alt and the up
        /// and down arrows, a pointer drag started by `trigger`; reported in
        /// [`TableResponse::row_move`]. `None`, the default, turns it off (`reorder`, RC-TABLE-5.1).
        reorder(trigger: Option<DragTrigger>) = trigger;
        /// Which rows may move; the others keep their place (`reorder.canMove`, RC-TABLE-5.2).
        can_move(can: impl Fn(&T) -> bool + 'a) = Some(Box::new(can));
        /// One context menu for the whole table: a secondary click anywhere on the grid opens it at
        /// the pointer, and Shift+F10 or the Menu key below the row or cell with the focus. `menu`
        /// draws its rows, given the row it was opened on, or `None` on the header, a group's
        /// header, a notice, the summary or the space below the rows. The cells' own controls must
        /// have no context menu then (RC-TABLE-20).
        menu(menu: impl FnMut(&mut crate::Menu<'_>, Option<&T>) + 'a) = Some(Box::new(menu));
        /// How each row stands out (`getRowAttributes`, RC-TABLE-1.5).
        row_mark(mark: impl Fn(&T) -> RowMark + 'a) = Some(Box::new(mark));
    }

    /// Shows the table; columns marked [`TableColumn::custom`] draw their value as text.
    pub fn show(self, ui: &mut Ui, state: &mut TableState) -> TableResponse {
        self.show_with(ui, state, |_, _, _| {})
    }

    /// Shows the table, drawing custom cells and the row actions with `cell(ui, row, slot)`.
    pub fn show_with(
        self,
        ui: &mut Ui,
        state: &mut TableState,
        mut cell: impl FnMut(&mut Ui, &T, TableSlot<'_>),
    ) -> TableResponse {
        // Drawn by row number, so one compiled table serves every row type.
        erase::show(self, ui, state, &mut cell)
    }
}

impl<T> Table<'_, T> {
    fn id(&self, ui: &Ui) -> Id {
        crate::common::memory::own_id(ui, ("table", &self.label))
    }
}
