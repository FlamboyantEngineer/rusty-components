//! Pivot table: records summarized in a grid, rows grouped by row fields in expandable groups,
//! columns by column fields, and cells aggregating value fields, with row and column totals and
//! sortable columns, drawn as a [`Table`] (`specs/PIVOT-TABLE.md`).

mod chooser;
mod columns;
mod fields;
mod pivot;

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use egui::{Id, Response, Ui};
use rusty_theme::Size;

pub use pivot::{
    PivotAggregate, PivotAggregateFn, PivotAggregates, PivotColumn, PivotKey, PivotLayout,
    PivotResult, PivotRow, PivotValue, pivot,
};

use crate::{CellValue, SortDescriptor, SortDirection, Table, TableState};
use columns::{Line, PivotColumns, lines};

type FormatKey<'a> = Box<dyn Fn(&PivotKey) -> String + 'a>;
type FormatNumber<'a> = Box<dyn Fn(f64) -> String + 'a>;

/// A field a [`PivotTable`] offers, by its id in the records (`PivotTableField`).
#[must_use = "pass it to `PivotTable::new`"]
pub struct PivotField<'a> {
    id: String,
    label: String,
    format_key: Option<FormatKey<'a>>,
    format: Option<FormatNumber<'a>>,
    aggregate: PivotAggregate,
}

impl<'a> PivotField<'a> {
    /// The field `id` of the records, named `label` in headers and the field chooser.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            format_key: None,
            format: None,
            aggregate: PivotAggregate::Count,
        }
    }

    /// Writes a key of the field in row and column headers, in place of the key as text
    /// (`formatKey`, RC-PIVOT-TABLE-2.2).
    pub fn format_key(mut self, format: impl Fn(&PivotKey) -> String + 'a) -> Self {
        self.format_key = Some(Box::new(format));
        self
    }

    /// Writes the field's aggregated values, except counts, in place of a plain number with
    /// grouped thousands (`formatOptions`, RC-PIVOT-TABLE-2.3).
    pub fn format(mut self, format: impl Fn(f64) -> String + 'a) -> Self {
        self.format = Some(Box::new(format));
        self
    }

    /// The aggregation the field takes when it moves into the values; `Count` by default
    /// (`aggregate`, RC-PIVOT-TABLE-3.3).
    pub fn aggregate(mut self, aggregate: PivotAggregate) -> Self {
        self.aggregate = aggregate;
        self
    }

    /// The field's id.
    pub fn id(&self) -> &str {
        &self.id
    }
}

/// What a pivot sorts by: the row groups in key order, or a value's aggregates
/// (`PivotSortTarget`, RC-PIVOT-TABLE-2.6).
#[derive(Clone, Debug, PartialEq)]
pub enum PivotSortTarget {
    /// The row groups in the order of their keys.
    Rows,
    /// A value's aggregates.
    Value {
        /// The value's `id`, or its field when it has none; further values of the same name add
        /// their place among them (`boxes`, then `boxes#2`).
        value: String,
        /// The column key path whose aggregates sort, outermost field first. Without column
        /// fields the one value column sorts; with them, `None` sorts by the value's row total.
        column: Option<Vec<PivotKey>>,
    },
}

/// A pivot's sort: what it sorts by and in which direction (`PivotSort`).
#[derive(Clone, Debug, PartialEq)]
pub struct PivotSort {
    /// What it sorts by.
    pub target: PivotSortTarget,
    /// Which way.
    pub direction: SortDirection,
}

/// What a [`PivotTable`] keeps for its owner between passes: the layout, the sort in pivot
/// terms, the expanded row groups and the widths the reader set (`layout`, `sort`,
/// `expandedKeys`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PivotTableState {
    /// The row fields, column fields and values (RC-PIVOT-TABLE-3.1).
    pub layout: PivotLayout,
    /// The sort; one whose column is not drawn yet stays until it is (RC-PIVOT-TABLE-2.6).
    pub sort: Option<PivotSort>,
    /// The expanded row groups' keys (RC-PIVOT-TABLE-2.5).
    pub expanded: BTreeSet<String>,
    /// The widths the reader set by resizing, by table column id.
    pub widths: BTreeMap<String, f32>,
}

impl PivotTableState {
    /// A state pivoting by `layout`.
    pub fn new(layout: PivotLayout) -> Self {
        Self {
            layout,
            ..Self::default()
        }
    }
}

/// What [`PivotTable::show`] reports. The state already holds every change.
#[derive(Debug)]
pub struct PivotTableResponse {
    /// The table.
    pub response: Response,
    /// The sort changed, by a header press or because its column left (`onSortChange`).
    pub sort_changed: bool,
    /// A row group expanded or collapsed (`onExpandedChange`).
    pub expanded_changed: bool,
    /// The field chooser changed the layout (`onLayoutChange`).
    pub layout_changed: bool,
}

type ReadField<'a, T> = Box<dyn Fn(&T, &str) -> CellValue + 'a>;

/// A pivot table of `records`, each field read by `read` (`PivotTable`).
#[must_use = "show it with `pivot_table.show(ui, &mut state)`"]
pub struct PivotTable<'a, T> {
    label: String,
    records: &'a [T],
    read: ReadField<'a, T>,
    fields: &'a [PivotField<'a>],
    size: Size,
    sticky_header: bool,
    max_height: Option<f32>,
    loading: bool,
    empty_text: Option<String>,
    field_chooser: bool,
    revision: Option<u64>,
}

/// A pivot result kept between passes while the owner's revision holds.
struct KeptPivot {
    revision: u64,
    records: usize,
    layout: LayoutPrint,
    result: Arc<PivotResult>,
    /// Counts the results worked out, so the inner table keeps its order only with one.
    generation: u64,
}

/// What a layout pivots by, for a layout without a caller's aggregation (whose function cannot
/// be kept): its fields and each value's field, aggregation, label and id.
#[derive(Clone, PartialEq)]
struct LayoutPrint {
    rows: Vec<String>,
    columns: Vec<String>,
    values: Vec<(String, &'static str, Option<String>, Option<String>)>,
}

impl LayoutPrint {
    fn of(layout: &PivotLayout) -> Option<Self> {
        let values = layout
            .values
            .iter()
            .map(|value| {
                (!matches!(value.aggregate, PivotAggregate::Custom(_))).then(|| {
                    (
                        value.field.clone(),
                        value.aggregate.name(),
                        value.label.clone(),
                        value.id.clone(),
                    )
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            rows: layout.rows.clone(),
            columns: layout.columns.clone(),
            values,
        })
    }
}

impl<'a, T> PivotTable<'a, T> {
    /// A pivot table named `label` of `records`, offering `fields`, where `read(record, field)`
    /// reads a record's value in a field.
    pub fn new(
        label: impl Into<String>,
        records: &'a [T],
        fields: &'a [PivotField<'a>],
        read: impl Fn(&T, &str) -> CellValue + 'a,
    ) -> Self {
        Self {
            label: label.into(),
            records,
            read: Box::new(read),
            fields,
            size: Size::Md,
            sticky_header: false,
            max_height: None,
            loading: false,
            empty_text: None,
            field_chooser: false,
            revision: None,
        }
    }

    /// The owner's revision of the records: a number that changes whenever the records, or
    /// what `read` returns for them, change. While it holds, the pivot is kept between passes
    /// and worked out again only when the revision, the record count or the layout changes;
    /// without it, or while a value uses a caller's aggregation, the records are pivoted on every
    /// pass (RC-PIVOT-TABLE-1.4).
    pub fn revision(mut self, revision: u64) -> Self {
        self.revision = Some(revision);
        self
    }

    /// The row height, as the table's `size` (RC-PIVOT-TABLE-2.7).
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// Keeps the header rows in view while the groups scroll (`stickyHeader`).
    pub fn sticky_header(mut self, sticky: bool) -> Self {
        self.sticky_header = sticky;
        self
    }

    /// Scrolls the groups past this height, drawing only those in view.
    pub fn max_height(mut self, height: f32) -> Self {
        self.max_height = Some(height);
        self
    }

    /// The records are loading: the table says so, and a sort keeps its column meanwhile
    /// (`loadingState`).
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// What the table reads without records (`emptyState`).
    pub fn empty_text(mut self, text: impl Into<String>) -> Self {
        self.empty_text = Some(text.into());
        self
    }

    /// Shows the field chooser above the table, moving fields between the rows, columns and values
    /// and picking each value's aggregation (`fieldChooser`, RC-PIVOT-TABLE-3).
    pub fn field_chooser(mut self, chooser: bool) -> Self {
        self.field_chooser = chooser;
        self
    }

    /// Draws the pivot table and applies the reader's sorting, expanding and layout changes to
    /// `state`.
    pub fn show(self, ui: &mut Ui, state: &mut PivotTableState) -> PivotTableResponse {
        let id = ui.make_persistent_id(("pivot-table", &self.label));
        let layout_changed = self.field_chooser && chooser::show(ui, id, self.fields, state);
        // `.ui-pivot-table { gap: 12px }`.
        if self.field_chooser {
            ui.add_space(12.0);
        }
        let (result, generation) = self.pivoted(ui, id, &state.layout);
        let result = result.as_ref();
        let built = PivotColumns::new(result, &state.layout, self.fields);
        let rows = lines(result, &state.layout);
        let mut table_state = sync_in(ui, id, state);
        let mut sort_changed = release_sort(ui, id, state, &built, self.loading);
        table_state.sort = state
            .sort
            .as_ref()
            .and_then(|sort| built.column_of(sort))
            .into_iter()
            .collect();
        let mut table = Table::new(self.label.as_str(), &rows, &built.columns, Line::key)
            .size(self.size)
            .sticky_header(self.sticky_header)
            .loading(self.loading)
            .column_groups(&built.groups);
        // Only an outer row field's groups hold others to expand (RC-PIVOT-TABLE-2.5).
        if state.layout.rows.len() > 1 {
            table = table.child_rows(|line: &Line<'_>| line.children.as_slice());
        }
        if let Some(height) = self.max_height {
            table = table.max_height(height);
        }
        if let Some(generation) = generation {
            // The totals are worked out already; how a field writes them may change at any time.
            table = table.revision(generation).live_footers();
        }
        if let Some(text) = &self.empty_text {
            table = table.empty_text(text.as_str());
        }
        let shown = table.show(ui, &mut table_state);
        if shown.sort_changed {
            state.sort = table_state
                .sort
                .first()
                .and_then(|sort| built.target_of(sort));
            sort_changed = true;
            remember_drawn(ui, id, state.sort.is_some());
        } else if state.sort.is_some() && !table_state.sort.is_empty() {
            remember_drawn(ui, id, true);
        }
        state.expanded.clone_from(&table_state.expanded);
        state.widths.clone_from(&table_state.widths);
        ui.data_mut(|data| data.insert_temp(id.with("table"), table_state));
        PivotTableResponse {
            response: shown.response,
            sort_changed,
            expanded_changed: shown.expanded_changed,
            layout_changed,
        }
    }
}

impl<T> PivotTable<'_, T> {
    /// The pivot of the records by `layout`: kept from an earlier pass while the owner's
    /// revision, the record count and the layout hold, else worked out now. With a revision it
    /// also gives the generation of the kept result, the inner table's revision. A layout with a
    /// caller's aggregation pivots on every pass.
    fn pivoted(&self, ui: &Ui, id: Id, layout: &PivotLayout) -> (Arc<PivotResult>, Option<u64>) {
        let (Some(revision), Some(print)) = (self.revision, LayoutPrint::of(layout)) else {
            return (Arc::new(pivot(self.records, &self.read, layout)), None);
        };
        let earlier: Option<Arc<KeptPivot>> = ui.data(|data| data.get_temp(id.with("pivot")));
        if let Some(kept) = &earlier
            && kept.revision == revision
            && kept.records == self.records.len()
            && kept.layout == print
        {
            return (Arc::clone(&kept.result), Some(kept.generation));
        }
        let generation = earlier.map_or(1, |kept| kept.generation.wrapping_add(1));
        let result = Arc::new(pivot(self.records, &self.read, layout));
        let kept = Arc::new(KeptPivot {
            revision,
            records: self.records.len(),
            layout: print,
            result: Arc::clone(&result),
            generation,
        });
        ui.data_mut(|data| data.insert_temp(id.with("pivot"), kept));
        (result, Some(generation))
    }
}

/// The table's own state from last pass, with the owner's expanded groups and widths.
fn sync_in(ui: &Ui, id: Id, state: &PivotTableState) -> TableState {
    let mut table: TableState = ui
        .data(|data| data.get_temp(id.with("table")))
        .unwrap_or_default();
    table.expanded.clone_from(&state.expanded);
    table.widths.clone_from(&state.widths);
    table
}

fn remember_drawn(ui: &Ui, id: Id, drawn: bool) {
    ui.data_mut(|data| data.insert_temp(id.with("sort-drawn"), drawn));
}

/// Drops a sort whose column was drawn and has left, unless records are loading; a sort never
/// drawn yet stays (RC-PIVOT-TABLE-2.6). Whether it dropped one.
fn release_sort(
    ui: &Ui,
    id: Id,
    state: &mut PivotTableState,
    built: &PivotColumns<'_>,
    loading: bool,
) -> bool {
    let Some(sort) = &state.sort else {
        return false;
    };
    if built.column_of(sort).is_some() || loading {
        return false;
    }
    let drawn = ui
        .data(|data| data.get_temp::<bool>(id.with("sort-drawn")))
        .unwrap_or(false);
    if !drawn {
        return false;
    }
    state.sort = None;
    remember_drawn(ui, id, false);
    true
}

impl PivotColumns<'_> {
    /// The table sort a pivot sort draws as, when its column is drawn.
    fn column_of(&self, sort: &PivotSort) -> Option<SortDescriptor> {
        self.targets
            .iter()
            .find(|(_, target)| *target == sort.target)
            .map(|(column, _)| SortDescriptor {
                column: column.clone(),
                direction: sort.direction,
            })
    }

    /// The pivot sort a table sort stands for.
    fn target_of(&self, sort: &SortDescriptor) -> Option<PivotSort> {
        self.targets
            .iter()
            .find(|(column, _)| *column == sort.column)
            .map(|(_, target)| PivotSort {
                target: target.clone(),
                direction: sort.direction,
            })
    }
}
