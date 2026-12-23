//! The table rows, columns and column groups a pivot result draws as: the row groups' header
//! column, one column per column key and value, and the row totals, with column totals in the
//! summary row (RC-PIVOT-TABLE-2).

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::{
    PivotAggregate, PivotField, PivotKey, PivotLayout, PivotResult, PivotRow, PivotSortTarget,
    PivotValue,
};
use crate::format;
use crate::{CellValue, ColumnAlign, ColumnGroup, TableColumn, strings};

/// A row the table draws: a row group, or the grand total when no field groups the rows.
pub(super) struct Line<'r> {
    group: Option<&'r PivotRow>,
    /// The group's place among its siblings in key order, which the row header column sorts by.
    order: usize,
    pub(super) children: Vec<Line<'r>>,
}

impl Line<'_> {
    /// The row's key: its group's path as JSON, or `total`.
    pub(super) fn key(&self) -> String {
        self.group
            .map_or_else(|| "total".to_owned(), |group| group.key.clone())
    }
}

fn lines_of(rows: &[PivotRow]) -> Vec<Line<'_>> {
    rows.iter()
        .enumerate()
        .map(|(order, group)| Line {
            group: Some(group),
            order,
            children: lines_of(&group.children),
        })
        .collect()
}

/// The rows of a result: its row groups nested, or one total row without row fields
/// (RC-PIVOT-TABLE-2.4). Nesting is as deep as the layout's row fields.
pub(super) fn lines<'r>(result: &'r PivotResult, layout: &PivotLayout) -> Vec<Line<'r>> {
    if layout.rows.is_empty() {
        return vec![Line {
            group: None,
            order: 0,
            children: Vec::new(),
        }];
    }
    lines_of(&result.rows)
}

/// What a value column reads.
#[derive(Clone)]
enum Read {
    /// A value's aggregate under a column key.
    Cell { column: String, value: usize },
    /// A value's row total.
    Total { value: usize },
}

type Format<'r> = Rc<dyn Fn(Option<f64>) -> String + 'r>;

/// The table columns of a pivot, with what each sorts by and how its cells read.
pub(super) struct PivotColumns<'r> {
    pub(super) columns: Vec<TableColumn<'r, Line<'r>>>,
    pub(super) groups: Vec<ColumnGroup>,
    /// Each sortable column's id and pivot target (RC-PIVOT-TABLE-2.6).
    pub(super) targets: Vec<(String, PivotSortTarget)>,
    result: &'r PivotResult,
    fields: &'r [PivotField<'r>],
    has_rows: bool,
}

/// A value's identity, header and number format.
struct ValueSpec<'r> {
    id: String,
    /// What a sort calls it.
    name: String,
    label: String,
    format: Format<'r>,
}

/// Each value's identity: its `id`, else its field, aggregation and label, with its place among
/// values that share those, so its columns keep their sort wherever it moves.
fn value_ids(values: &[PivotValue]) -> Vec<String> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    values
        .iter()
        .map(|value| {
            let base = value.id.as_ref().map_or_else(
                || {
                    format!(
                        "{}|{}|{}",
                        value.field,
                        value.aggregate.name(),
                        value.label.as_deref().unwrap_or_default()
                    )
                },
                |id| format!("id:{id}"),
            );
            let count = seen.entry(base.clone()).or_default();
            *count += 1;
            let count = *count;
            if count == 1 {
                base
            } else {
                format!("{base}#{count}")
            }
        })
        .collect()
}

/// The name a sort gives each value (RC-PIVOT-TABLE-2.6): its `id`, else its field, with its
/// place among the values of that name from the second on.
fn sort_names(values: &[PivotValue]) -> Vec<String> {
    let ids: HashSet<&str> = values
        .iter()
        .filter_map(|value| value.id.as_deref())
        .collect();
    let mut taken: HashSet<String> = HashSet::new();
    values
        .iter()
        .map(|value| {
            let base = value.id.as_deref().unwrap_or(&value.field);
            let free = |name: &String| {
                !taken.contains(name) && (value.id.is_some() || !ids.contains(name.as_str()))
            };
            let numbered = (2..).map(|place| format!("{base}#{place}"));
            let name = std::iter::once(base.to_owned())
                .chain(numbered)
                .find(free)
                .unwrap_or_default();
            taken.insert(name.clone());
            name
        })
        .collect()
}

/// The field a layout names, if offered.
fn field_of<'f, 'r>(fields: &'f [PivotField<'r>], id: &str) -> Option<&'f PivotField<'r>> {
    fields.iter().find(|field| field.id == id)
}

/// A field's label, or its id when not offered (RC-PIVOT-TABLE-3.1).
pub(super) fn field_label<'f>(fields: &'f [PivotField<'_>], id: &'f str) -> &'f str {
    field_of(fields, id).map_or(id, |field| field.label.as_str())
}

/// A key as a field's headers read it: its format, else as text; empty as `(empty)`
/// (RC-PIVOT-TABLE-2.2).
fn key_text(fields: &[PivotField<'_>], field: &str, key: &PivotKey) -> String {
    let Some(text) = key.text() else {
        return strings::PIVOT_EMPTY_KEY.to_owned();
    };
    match field_of(fields, field).and_then(|field| field.format_key.as_ref()) {
        Some(format) => format(key),
        None => text,
    }
}

/// A value's header: its label, else its aggregation and field, else for a function the field.
pub(super) fn value_label(value: &PivotValue, fields: &[PivotField<'_>]) -> String {
    if let Some(label) = &value.label {
        return label.clone();
    }
    let field = field_label(fields, &value.field);
    match &value.aggregate {
        PivotAggregate::Custom(_) => field.to_owned(),
        aggregate @ (PivotAggregate::Sum
        | PivotAggregate::Count
        | PivotAggregate::Min
        | PivotAggregate::Max
        | PivotAggregate::Average) => {
            strings::pivot_value_label(strings::pivot_aggregate(aggregate.name()), field)
        }
    }
}

fn read_of(result: &PivotResult, group: Option<&PivotRow>, read: &Read) -> Option<f64> {
    match read {
        Read::Cell { column, value } => group
            .map_or(result.totals.get(column), |group| group.cells.get(column))
            .and_then(|cells| cells.get(*value).copied().flatten()),
        Read::Total { value } => group
            .map_or(&result.grand_total, |group| &group.total)
            .get(*value)
            .copied()
            .flatten(),
    }
}

fn column_total(result: &PivotResult, read: &Read) -> Option<f64> {
    read_of(result, None, read)
}

impl<'r> PivotColumns<'r> {
    /// The columns of `result` pivoted by `layout`, headed by `fields`' labels.
    pub(super) fn new(
        result: &'r PivotResult,
        layout: &PivotLayout,
        fields: &'r [PivotField<'r>],
    ) -> Self {
        let mut built = Self {
            columns: Vec::new(),
            groups: Vec::new(),
            targets: vec![("row".to_owned(), PivotSortTarget::Rows)],
            result,
            fields,
            has_rows: !layout.rows.is_empty(),
        };
        built.columns.push(built.row_column(layout));
        let ids = value_ids(&layout.values);
        let specs: Vec<ValueSpec<'r>> = layout
            .values
            .iter()
            .zip(ids.into_iter().zip(sort_names(&layout.values)))
            .map(|(value, (id, name))| {
                let custom = field_of(fields, &value.field)
                    .and_then(|field| field.format.as_ref())
                    .filter(|_| value.aggregate != PivotAggregate::Count);
                let format: Format<'r> = match custom {
                    Some(format) => Rc::new(move |number| number.map(format).unwrap_or_default()),
                    None => Rc::new(|number| number.map(format::number).unwrap_or_default()),
                };
                ValueSpec {
                    id,
                    name,
                    label: value_label(value, fields),
                    format,
                }
            })
            .collect();
        built.key_columns(layout, &specs);
        built.total_columns(layout, &specs);
        built
    }

    fn row_column(&self, layout: &PivotLayout) -> TableColumn<'r, Line<'r>> {
        let fields = self.fields;
        let header = if layout.rows.is_empty() {
            strings::PIVOT_ROWS.to_owned()
        } else {
            layout
                .rows
                .iter()
                .map(|id| field_label(fields, id))
                .collect::<Vec<_>>()
                .join(" / ")
        };
        let column = TableColumn::new("row", header, |line: &Line<'_>| {
            CellValue::Number(line.order as f64)
        })
        .row_header(true)
        .sortable(true)
        .strong(|line: &Line<'_>| line.group.is_none())
        .display(move |line: &Line<'_>| match line.group {
            Some(group) => key_text(fields, &group.field, &group.value),
            None => strings::PIVOT_TOTAL.to_owned(),
        });
        if self.has_rows {
            column.footer(|_| strings::PIVOT_TOTAL.to_owned())
        } else {
            column
        }
    }

    /// Adds a value column: its cells and, with row fields, its total in the summary row.
    fn value_column(&mut self, id: &str, header: String, read: &Read, spec: &ValueSpec<'r>) {
        let result = self.result;
        let is_total = matches!(read, Read::Total { .. });
        let value_read = read.clone();
        let text_read = read.clone();
        let format = Rc::clone(&spec.format);
        let mut column = TableColumn::new(id, header, move |line: &Line<'_>| {
            read_of(result, line.group, &value_read).map_or(CellValue::Empty, CellValue::Number)
        })
        .align(ColumnAlign::End)
        .sortable(true)
        .strong(move |line: &Line<'_>| line.group.is_none() || is_total)
        .display(move |line: &Line<'_>| format(read_of(result, line.group, &text_read)));
        if self.has_rows {
            let total = (spec.format)(column_total(result, read));
            column = column.footer(move |_| total.clone());
        }
        self.columns.push(column);
    }

    /// One column per column key and value, grouped under the column key with several values,
    /// or every column key under the one value's header (RC-PIVOT-TABLE-2.2).
    fn key_columns(&mut self, layout: &PivotLayout, specs: &[ValueSpec<'r>]) {
        let grouped = specs.len() > 1;
        let has_columns = !layout.columns.is_empty();
        let first = self.columns.len();
        for column in &self.result.columns {
            let label = column
                .path
                .iter()
                .zip(&layout.columns)
                .map(|(key, field)| key_text(self.fields, field, key))
                .collect::<Vec<_>>()
                .join(" / ");
            let mut ids = Vec::new();
            for (index, spec) in specs.iter().enumerate() {
                let id = format!("value:{}:{}", column.key, spec.id);
                let header = if grouped || label.is_empty() {
                    spec.label.clone()
                } else {
                    label.clone()
                };
                let read = Read::Cell {
                    column: column.key.clone(),
                    value: index,
                };
                self.value_column(&id, header, &read, spec);
                self.targets.push((
                    id.clone(),
                    PivotSortTarget::Value {
                        value: spec.name.clone(),
                        column: has_columns.then(|| column.path.clone()),
                    },
                ));
                ids.push(id);
            }
            if grouped && !label.is_empty() {
                self.groups
                    .push(ColumnGroup::new(format!("key:{}", column.key), label, &ids));
            }
        }
        if let [only] = specs
            && has_columns
            && self.columns.len() > first
        {
            let ids: Vec<&str> = self
                .columns
                .get(first..)
                .unwrap_or_default()
                .iter()
                .map(TableColumn::id)
                .collect();
            self.groups
                .push(ColumnGroup::new("value", only.label.clone(), &ids));
        }
    }

    /// With column fields, one row total column per value, grouped under the total header.
    fn total_columns(&mut self, layout: &PivotLayout, specs: &[ValueSpec<'r>]) {
        if layout.columns.is_empty() {
            return;
        }
        let grouped = specs.len() > 1;
        let mut ids = Vec::new();
        for (index, spec) in specs.iter().enumerate() {
            let id = format!("total:{}", spec.id);
            let header = if grouped {
                spec.label.clone()
            } else {
                strings::PIVOT_TOTAL.to_owned()
            };
            self.value_column(&id, header, &Read::Total { value: index }, spec);
            self.targets.push((
                id.clone(),
                PivotSortTarget::Value {
                    value: spec.name.clone(),
                    column: None,
                },
            ));
            ids.push(id);
        }
        if grouped {
            self.groups
                .push(ColumnGroup::new("total", strings::PIVOT_TOTAL, &ids));
        }
    }
}
