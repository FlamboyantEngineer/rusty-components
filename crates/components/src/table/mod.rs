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

use crate::{ColumnAlign, DragTrigger, SelectionBehavior, SelectionMode, Tone};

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

    /// Where the header and cells place their content (`align`, RC-TABLE-1.2).
    pub fn align(mut self, align: ColumnAlign) -> Self {
        self.align = align;
        self
    }

    /// How wide the column is (`width`, RC-TABLE-4.1); a share of 1 by default.
    pub fn width(mut self, width: ColumnWidth) -> Self {
        self.width = width;
        self
    }

    /// The narrowest the column gets (`minWidth`).
    pub fn min_width(mut self, width: f32) -> Self {
        self.min_width = Some(width);
        self
    }

    /// The widest the column gets (`maxWidth`).
    pub fn max_width(mut self, width: f32) -> Self {
        self.max_width = Some(width);
        self
    }

    /// Lets a press on the header sort by the column (`allowsSorting`, RC-TABLE-2.1).
    pub fn sortable(mut self, sortable: bool) -> Self {
        self.sortable = sortable;
        self
    }

    /// Draws a resizer at the header's end (`allowsResizing`, RC-TABLE-4.2).
    pub fn resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    /// Names each row by this column's text (`isRowHeader`, RC-TABLE-1.1); the first column
    /// does when none is marked.
    pub fn row_header(mut self, row_header: bool) -> Self {
        self.row_header = row_header;
        self
    }

    /// How the column's cells wrap, over the table's own setting (`cellWrap`, RC-TABLE-1.6).
    pub fn wrap(mut self, wrap: CellWrap) -> Self {
        self.wrap = Some(wrap);
        self
    }

    /// Draws the column's cells with the closure of [`Table::show_with`] (`renderCell`); its
    /// value still sorts and searches.
    pub fn custom(mut self, custom: bool) -> Self {
        self.custom = custom;
        self
    }

    /// Lists the column in the toolbar's columns menu, which hides and shows it
    /// (`allowsHiding`, RC-TABLE-8.1).
    pub fn hideable(mut self, hideable: bool) -> Self {
        self.hideable = hideable;
        self
    }

    /// Lets the reader move the column by dragging its header or with Alt and the arrows
    /// (`allowsReordering`, RC-TABLE-8.4, RC-TABLE-8.5).
    pub fn reorderable(mut self, reorderable: bool) -> Self {
        self.reorderable = reorderable;
        self
    }

    /// Holds the column at an edge while the table scrolls sideways (`pin`, RC-TABLE-8.6).
    pub fn pin(mut self, pin: ColumnPin) -> Self {
        self.pin = Some(pin);
        self
    }

    /// Draws a filter button in the header that opens the field of this filter's type
    /// (`filter`, RC-TABLE-2.8).
    pub fn filter(mut self, filter: ColumnFilter) -> Self {
        self.filter = Some(filter);
        self
    }

    /// Lets the reader edit the column's cells: F2, Enter or a double click opens an editor
    /// (`allowsEditing`, RC-TABLE-11.1). A commit is reported in
    /// [`TableResponse::cells_changed`].
    pub fn editable(mut self, editable: bool) -> Self {
        self.editable = editable;
        self
    }

    /// Draws the cell's editor in [`Table::show_with`] as [`TableSlot::Editor`], instead of the
    /// default text input (`renderEditor`, RC-TABLE-11.3).
    pub fn custom_editor(mut self, custom: bool) -> Self {
        self.custom_editor = custom;
        self
    }

    /// Reads the default editor's text as the cell's value, instead of [`read_cell_text`]
    /// (`parseValue`, RC-TABLE-11.2).
    pub fn parse(mut self, parse: impl Fn(&str, &T) -> CellValue + 'a) -> Self {
        self.parse = Some(Box::new(parse));
        self
    }

    /// Checks a cell's new value: a message refuses it and editing stays open showing it
    /// (`validateValue`, RC-TABLE-11.2, RC-TABLE-11.3).
    pub fn validate(mut self, validate: impl Fn(&CellValue, &T) -> Option<String> + 'a) -> Self {
        self.validate = Some(Box::new(validate));
        self
    }

    /// The column's cell in a summary row under the rows, from every top-level row the table
    /// presents across pages (`renderFooter`, RC-TABLE-12.1).
    pub fn footer(mut self, footer: impl Fn(&[&T]) -> String + 'a) -> Self {
        self.footer = Some(Box::new(footer));
        self
    }

    /// The column's cell in group header rows, from the group's rows (`aggregate`,
    /// RC-TABLE-13.3); the first data column holds the group's heading instead.
    pub fn aggregate(mut self, aggregate: Aggregate<'a, T>) -> Self {
        self.aggregate = Some(aggregate);
        self
    }

    /// The text a cell shows, is named by and searched by, in place of its value's text, which
    /// still sorts: a formatted number or a day, say (`renderCell` with plain text).
    pub fn display(mut self, display: impl Fn(&T) -> String + 'a) -> Self {
        self.display = Some(Box::new(display));
        self
    }

    /// Draws the cells of the rows it holds for in strong text, as totals stand out
    /// (`renderCell` with strong text).
    pub fn strong(mut self, strong: impl Fn(&T) -> bool + 'a) -> Self {
        self.strong = Some(Box::new(strong));
        self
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
        }
    }

    /// The row height: 40 points at `Md` (the default), 32 at `Sm` (`size`, RC-TABLE-7.1).
    pub fn size(mut self, size: Size) -> Self {
        self.size = if size == Size::Sm { Size::Sm } else { Size::Md };
        self
    }

    /// How every column's cells wrap unless the column says otherwise (`cellWrap`).
    pub fn wrap(mut self, wrap: CellWrap) -> Self {
        self.wrap = wrap;
        self
    }

    /// How many rows the reader may select (`selectionMode`, RC-TABLE-3.1); multiple selection
    /// adds a checkbox column.
    pub fn selection_mode(mut self, mode: SelectionMode) -> Self {
        self.selection_mode = mode;
        self
    }

    /// How presses select (`selectionBehavior`).
    pub fn selection_behavior(mut self, behavior: SelectionBehavior) -> Self {
        self.selection_behavior = behavior;
        self
    }

    /// Rows that cannot be selected or activated (`disabledKeys`).
    pub fn disabled_keys<S: AsRef<str>>(mut self, keys: &[S]) -> Self {
        self.disabled = keys.iter().map(|key| key.as_ref().to_owned()).collect();
        self
    }

    /// Keeps at least one row selected (`disallowEmptySelection`).
    pub fn disallow_empty_selection(mut self, disallow: bool) -> Self {
        self.disallow_empty = disallow;
        self
    }

    /// Reports activated rows in [`TableResponse::row_action`] (`onRowAction`, RC-TABLE-3.2).
    pub fn row_actions(mut self, actions: bool) -> Self {
        self.actions = actions;
        self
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

    /// Lets Shift add columns to the sort (`sortDescriptors`, RC-TABLE-2.6).
    pub fn multiple_sort(mut self, multiple: bool) -> Self {
        self.multiple_sort = multiple;
        self
    }

    /// The owner orders `rows` itself; the table only shows the sort on its headers
    /// (`sortDescriptor` given, RC-TABLE-2.3).
    pub fn sorted_by_owner(mut self, owner: bool) -> Self {
        self.owner_sorts = owner;
        self
    }

    /// The owner filters `rows` itself; the search box and the column filters only edit
    /// [`TableState`] (`filter` given, RC-TABLE-2.7).
    pub fn filtered_by_owner(mut self, owner: bool) -> Self {
        self.owner_filters = owner;
        self
    }

    /// Draws a search box over the grid that keeps the rows holding every term
    /// (`isFilterable`, RC-TABLE-2.5).
    pub fn filterable(mut self, filterable: bool) -> Self {
        self.filterable = filterable;
        self
    }

    /// Names the search box (`filterLabel`); `Filter rows` by default.
    pub fn filter_label(mut self, label: impl Into<String>) -> Self {
        self.filter_label = Some(label.into());
        self
    }

    /// Replaces the rows with a loading notice (`loadingState="loading"`, RC-TABLE-6.2).
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// Draws the current page's rows under group header rows, one per value of the first
    /// grouping, holding the groups of the next, and so on (`groupBy`, RC-TABLE-13.1).
    pub fn group_by(mut self, groupings: Vec<GroupBy<'a, T>>) -> Self {
        self.group_by = groupings;
        self
    }

    /// Records each commit's [`TableResponse::cells_changed`] as one entry of `history`, and
    /// reports its undo and redo there too: Control or Command with Z undoes, and with Shift+Z or
    /// Y redoes, on a focused row or cell (`editHistory`, RC-TABLE-17).
    pub fn edit_history(mut self, history: &'a mut EditHistory) -> Self {
        self.history = Some(history);
        self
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

    /// Asks for more rows when the end of the rows scrolls into view, in
    /// [`TableResponse::load_more`] (`onLoadMore`, RC-TABLE-12.2).
    pub fn load_more(mut self, load_more: bool) -> Self {
        self.load_more = load_more;
        self
    }

    /// Shows a loader row reading the loading message after the rows while more rows load
    /// (`loadingState="loadingMore"`, RC-TABLE-12.2).
    pub fn loading_more(mut self, loading: bool) -> Self {
        self.loading_more = loading;
        self
    }

    /// What the loading notice reads (`loadingMessage`); `Loading` by default.
    pub fn loading_message(mut self, message: impl Into<String>) -> Self {
        self.loading_message = Some(message.into());
        self
    }

    /// What the empty notice reads (`emptyState`); `No results` by default (RC-TABLE-6.3).
    pub fn empty_text(mut self, text: impl Into<String>) -> Self {
        self.empty_text = Some(text.into());
        self
    }

    /// Replaces the rows with an error notice reading `message` (`errorMessage`,
    /// RC-TABLE-6.4); with `retry`, it offers Retry, reported in [`TableResponse::retry`].
    pub fn error(mut self, message: impl Into<String>, retry: bool) -> Self {
        self.error = Some(message.into());
        self.retry = retry;
        self
    }

    /// Keeps the header in view while the rows scroll (`stickyHeader`, RC-TABLE-7.2).
    pub fn sticky_header(mut self, sticky: bool) -> Self {
        self.sticky_header = sticky;
        self
    }

    /// Bounds the scroll area's height; the table grows to its rows without it.
    pub fn max_height(mut self, height: f32) -> Self {
        self.max_height = Some(height);
        self
    }

    /// The owner's revision of the rows: a number that changes whenever the rows, or what the
    /// columns' closures return for them, change. While it holds, the table keeps the rows'
    /// filtered and sorted order between passes instead of working it out on every frame;
    /// without it the table works it out on every frame.
    pub fn revision(mut self, revision: u64) -> Self {
        self.revision = Some(revision);
        self
    }

    /// Asks each column's `footer` in every pass, also while the revision holds: for footers that
    /// only write what is worked out already.
    pub(crate) fn live_footers(mut self) -> Self {
        self.live_footers = true;
        self
    }

    /// The clock, in seconds since 1970 on the local wall clock, for date filters: their
    /// calendars open on today's month, mark today and offer it ([`crate::DateTimeField::now`]).
    pub fn now(mut self, now: f64) -> Self {
        self.now = Some(now);
        self
    }

    /// Shows the rows `size` at a time under a pagination (`pagination.pageSize`,
    /// RC-TABLE-10.1).
    pub fn page_size(mut self, size: usize) -> Self {
        self.page_size = (size > 0).then_some(size);
        self
    }

    /// `rows` is the current page of `count` rows in all (`pagination.rowCount`,
    /// RC-TABLE-10.2).
    pub fn row_count(mut self, count: usize) -> Self {
        self.row_count = Some(count);
        self
    }

    /// Ordinary controls in one full-width final row (`trailingContent`, RC-TABLE-1.7).
    pub fn trailing(mut self, trailing: impl FnMut(&mut Ui) + 'a) -> Self {
        self.trailing = Some(Box::new(trailing));
        self
    }

    /// Draws a row of group headers over the column headers, one over each run of neighbouring
    /// columns of a group (`columnGroups`, RC-TABLE-8.7).
    pub fn column_groups(mut self, groups: &'a [ColumnGroup]) -> Self {
        self.groups = groups;
        self
    }

    /// Nests the rows `children` returns under each row, drawn under it while it is expanded
    /// (`getChildRows`, RC-TABLE-9.1).
    pub fn child_rows(mut self, children: impl Fn(&'a T) -> &'a [T] + 'a) -> Self {
        self.child_rows = Some(Box::new(children));
        self
    }

    /// Makes the rows `has` accepts expandable, drawing a full-width detail row under each while
    /// it is expanded, filled by [`TableSlot::Detail`] in [`Table::show_with`]
    /// (`renderRowDetail`, RC-TABLE-9.2).
    pub fn row_details(mut self, has: impl Fn(&T) -> bool + 'a) -> Self {
        self.has_detail = Some(Box::new(has));
        self
    }

    /// The column that holds the expand buttons and the nesting indent; the first drawn data
    /// column by default (`treeColumn`, RC-TABLE-9.1).
    pub fn tree_column(mut self, column: impl Into<String>) -> Self {
        self.tree_column = Some(column.into());
        self
    }

    /// Lets the reader reorder the top-level rows of the page by drag and drop or Alt and the up
    /// and down arrows, a pointer drag started by `trigger`; reported in
    /// [`TableResponse::row_move`]. `None`, the default, turns it off (`reorder`, RC-TABLE-5.1).
    pub fn reorder(mut self, trigger: Option<DragTrigger>) -> Self {
        self.reorder = trigger;
        self
    }

    /// Which rows may move; the others keep their place (`reorder.canMove`, RC-TABLE-5.2).
    pub fn can_move(mut self, can: impl Fn(&T) -> bool + 'a) -> Self {
        self.can_move = Some(Box::new(can));
        self
    }

    /// How each row stands out (`getRowAttributes`, RC-TABLE-1.5).
    pub fn row_mark(mut self, mark: impl Fn(&T) -> RowMark + 'a) -> Self {
        self.row_mark = Some(Box::new(mark));
        self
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
        ui.make_persistent_id(("table", &self.label))
    }
}
