//! The pure pivot of records: groups by row and column fields and aggregates value fields per
//! group, with row, column and grand totals computed from the records (RC-PIVOT-TABLE-1).

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt;
use std::rc::Rc;

use crate::{CellValue, compare_cell_values};

/// The value a group's records share in a row or column field (`PivotKey`).
#[derive(Clone, Debug, PartialEq)]
pub enum PivotKey {
    /// A finite number.
    Number(f64),
    /// Text, also standing for any value that is no number, text or yes or no (a day, `NaN`).
    Text(String),
    /// A yes or no.
    Bool(bool),
    /// No value: an empty cell or empty text.
    Empty,
}

impl PivotKey {
    /// The key a record's value in a field reads as (RC-PIVOT-TABLE-1.1).
    pub fn of(value: &CellValue) -> Self {
        match value {
            CellValue::Empty => Self::Empty,
            CellValue::Text(text) if text.is_empty() => Self::Empty,
            CellValue::Text(text) => Self::Text(text.clone()),
            CellValue::Number(number) if number.is_finite() => Self::Number(*number),
            CellValue::Number(number) => Self::Text(if number.is_nan() {
                "NaN".to_owned()
            } else if *number > 0.0 {
                "Infinity".to_owned()
            } else {
                "-Infinity".to_owned()
            }),
            CellValue::Bool(value) => Self::Bool(*value),
            CellValue::Date(date) => Self::Text(date.to_string()),
        }
    }

    /// The key as text, as a header reads it without a field format; `None` when empty.
    pub fn text(&self) -> Option<String> {
        match self {
            Self::Number(number) => CellValue::Number(*number).text(),
            Self::Text(text) => Some(text.clone()),
            Self::Bool(value) => Some(value.to_string()),
            Self::Empty => None,
        }
    }

    /// Writes the key as JSON, the way a path names a group or a column.
    fn write_json(&self, out: &mut String) {
        match self {
            // JSON writes no negative zero.
            Self::Number(number) => out.push_str(&(number + 0.0).to_string()),
            Self::Text(text) => write_json_text(text, out),
            Self::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
            Self::Empty => out.push_str("null"),
        }
    }

    /// The rank of the key's kind: numbers, text, booleans, then empty.
    fn rank(&self) -> u8 {
        match self {
            Self::Number(_) => 0,
            Self::Text(_) => 1,
            Self::Bool(_) => 2,
            Self::Empty => 3,
        }
    }
}

fn write_json_text(text: &str, out: &mut String) {
    out.push('"');
    for char in text.chars() {
        match char {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            char if u32::from(char) < 0x20 => {
                // Writing to a String cannot fail.
                crate::common::append(out, format_args!("\\u{:04x}", u32::from(char)));
            }
            char => out.push(char),
        }
    }
    out.push('"');
}

/// A path of keys as JSON, outermost first: how groups and columns are keyed.
pub fn pivot_path_key(path: &[PivotKey]) -> String {
    let mut out = String::from("[");
    for (index, key) in path.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        key.write_json(&mut out);
    }
    out.push(']');
    out
}

/// Orders keys: numbers by value, then text naturally ignoring case, then no before yes, then
/// empty (RC-PIVOT-TABLE-1.1).
pub fn compare_pivot_keys(left: &PivotKey, right: &PivotKey) -> Ordering {
    match (left, right) {
        (PivotKey::Number(a), PivotKey::Number(b)) => a.total_cmp(b),
        (PivotKey::Text(a), PivotKey::Text(b)) => {
            compare_cell_values(&CellValue::Text(a.clone()), &CellValue::Text(b.clone()))
        }
        (PivotKey::Bool(a), PivotKey::Bool(b)) => a.cmp(b),
        _ => left.rank().cmp(&right.rank()),
    }
}

/// A caller's aggregation: every value of the field in a group (empty ones included) to one
/// number, or `None`.
pub type PivotAggregateFn = Rc<dyn Fn(&[CellValue]) -> Option<f64>>;

/// How a value field's values aggregate (`PivotAggregateName` or a function).
#[derive(Clone, Default)]
pub enum PivotAggregate {
    /// The sum of the finite numbers. The default.
    #[default]
    Sum,
    /// The count of the non-empty values.
    Count,
    /// The smallest finite number.
    Min,
    /// The largest finite number.
    Max,
    /// The mean of the finite numbers.
    Average,
    /// A caller's function.
    Custom(PivotAggregateFn),
}

impl PivotAggregate {
    /// The five built-in aggregations, in the order a picker offers them.
    pub const BUILT_IN: [Self; 5] = [Self::Sum, Self::Count, Self::Min, Self::Max, Self::Average];

    /// The aggregation's name in an id, `custom` for a function.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Sum => "sum",
            Self::Count => "count",
            Self::Min => "min",
            Self::Max => "max",
            Self::Average => "average",
            Self::Custom(_) => "custom",
        }
    }
}

impl fmt::Debug for PivotAggregate {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

impl PartialEq for PivotAggregate {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Custom(a), Self::Custom(b)) => Rc::ptr_eq(a, b),
            _ => self.name() == other.name(),
        }
    }
}

/// A value field of a pivot and how its values aggregate (`PivotValue`).
#[derive(Clone, Debug, PartialEq)]
pub struct PivotValue {
    /// The field whose values aggregate.
    pub field: String,
    /// How they aggregate.
    pub aggregate: PivotAggregate,
    /// The value's header, instead of the aggregation and the field's label.
    pub label: Option<String>,
    /// The value's identity among the layout's values, which keeps its columns' sort as values
    /// move; defaults to its field, aggregation and label.
    pub id: Option<String>,
}

impl PivotValue {
    /// A value aggregating `field` by `aggregate`.
    pub fn new(field: impl Into<String>, aggregate: PivotAggregate) -> Self {
        Self {
            field: field.into(),
            aggregate,
            label: None,
            id: None,
        }
    }

    /// Heads the value's columns with `label`.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Names the value `id`.
    #[must_use]
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }
}

/// Which fields group the rows, which group the columns, and which aggregate (`PivotLayout`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PivotLayout {
    /// Fields that group the rows, outermost first.
    pub rows: Vec<String>,
    /// Fields that group the columns, outermost first.
    pub columns: Vec<String>,
    /// The values each cell aggregates, in order.
    pub values: Vec<PivotValue>,
}

/// Aggregates in layout value order; `None` where a value has nothing to aggregate.
pub type PivotAggregates = Vec<Option<f64>>;

/// A column of a pivot: one combination of the column fields' keys (`PivotColumn`).
#[derive(Clone, Debug, PartialEq)]
pub struct PivotColumn {
    /// Identifies the column: its path as JSON.
    pub key: String,
    /// Its key in each column field, outermost first.
    pub path: Vec<PivotKey>,
}

/// A row group of a pivot, with its cells, its total and the groups of the next row field.
#[derive(Clone, Debug, PartialEq)]
pub struct PivotRow {
    /// Identifies the group: its path as JSON.
    pub key: String,
    /// The row field this group's level groups by.
    pub field: String,
    /// The group's key in that field.
    pub value: PivotKey,
    /// Its key in each row field down to its own, outermost first.
    pub path: Vec<PivotKey>,
    /// The aggregates of the group's records in each column, by column key; absent without
    /// records.
    pub cells: BTreeMap<String, PivotAggregates>,
    /// The aggregates of all the group's records.
    pub total: PivotAggregates,
    /// The groups of the next row field within this one; none at the last row field.
    pub children: Vec<PivotRow>,
}

/// The result of [`pivot`] (`PivotResult`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PivotResult {
    /// The row groups of the first row field.
    pub rows: Vec<PivotRow>,
    /// The columns, in key order.
    pub columns: Vec<PivotColumn>,
    /// The aggregates of every record in each column, by column key.
    pub totals: BTreeMap<String, PivotAggregates>,
    /// The aggregates of every record.
    pub grand_total: PivotAggregates,
}

/// A level of the row groups being built: the groups still to build, the rows built so far and
/// the group they belong in.
struct Level<'t> {
    pending: std::vec::IntoIter<(PivotKey, Vec<&'t Fact>)>,
    built: Vec<PivotRow>,
    parent: Option<PivotRow>,
}

/// What the layout uses of a record: its key in each row field and in each column field, the key of
/// the column it falls in, and what each value aggregates.
struct Fact {
    rows: Vec<PivotKey>,
    columns: Vec<PivotKey>,
    column: String,
    values: Vec<CellValue>,
}

impl Fact {
    /// Reads each field `layout` uses once.
    fn new(layout: &PivotLayout, read: impl Fn(&str) -> CellValue) -> Self {
        let mut known: BTreeMap<&str, CellValue> = BTreeMap::new();
        for field in layout.rows.iter().chain(&layout.columns) {
            known.entry(field).or_insert_with(|| read(field));
        }
        for value in &layout.values {
            let field = value.field.as_str();
            known.entry(field).or_insert_with(|| read(field));
        }
        let keys = |fields: &[String]| -> Vec<PivotKey> {
            let values = fields.iter().filter_map(|field| known.get(field.as_str()));
            values.map(PivotKey::of).collect()
        };
        let columns = keys(&layout.columns);
        Self {
            rows: keys(&layout.rows),
            column: pivot_path_key(&columns),
            columns,
            values: layout
                .values
                .iter()
                .filter_map(|value| known.get(value.field.as_str()).cloned())
                .collect(),
        }
    }
}

/// The layout the records are pivoted by.
struct Pivoting<'r> {
    layout: &'r PivotLayout,
}

impl Pivoting<'_> {
    /// The records grouped by the `key` each has, groups in key order.
    fn group<'t>(
        records: &[&'t Fact],
        key: impl Fn(&'t Fact) -> Option<&'t PivotKey>,
    ) -> Vec<(PivotKey, Vec<&'t Fact>)> {
        let mut groups: Vec<(PivotKey, Vec<&'t Fact>)> = Vec::new();
        let mut index: BTreeMap<String, usize> = BTreeMap::new();
        for &record in records {
            let Some(key) = key(record) else {
                continue;
            };
            let mut json = String::new();
            key.write_json(&mut json);
            let at = *index.entry(json).or_insert_with(|| {
                groups.push((key.clone(), Vec::new()));
                groups.len() - 1
            });
            if let Some((_, members)) = groups.get_mut(at) {
                members.push(record);
            }
        }
        groups.sort_by(|a, b| compare_pivot_keys(&a.0, &b.0));
        groups
    }

    fn aggregate_all(&self, records: &[&Fact]) -> PivotAggregates {
        self.layout
            .values
            .iter()
            .enumerate()
            .map(|(at, value)| {
                let values: Vec<&CellValue> = records
                    .iter()
                    .filter_map(|record| record.values.get(at))
                    .collect();
                aggregate_values(&values, &value.aggregate)
            })
            .collect()
    }

    /// The aggregates of records in each column they fall in, by column key.
    fn aggregate_columns(&self, records: &[&Fact]) -> BTreeMap<String, PivotAggregates> {
        let mut by_column: BTreeMap<&str, Vec<&Fact>> = BTreeMap::new();
        for &record in records {
            by_column.entry(&record.column).or_default().push(record);
        }
        by_column
            .into_iter()
            .map(|(key, members)| (key.to_owned(), self.aggregate_all(&members)))
            .collect()
    }

    /// Every combination of column keys the records hold, walked with a stack.
    fn columns(&self, records: &[&Fact]) -> Vec<PivotColumn> {
        let mut columns = Vec::new();
        let mut stack: Vec<(Vec<PivotKey>, Vec<&Fact>)> = vec![(Vec::new(), records.to_vec())];
        while let Some((path, members)) = stack.pop() {
            let depth = path.len();
            if depth >= self.layout.columns.len() {
                columns.push(PivotColumn {
                    key: pivot_path_key(&path),
                    path,
                });
                continue;
            }
            let groups = Self::group(&members, |record| record.columns.get(depth));
            for (key, group) in groups.into_iter().rev() {
                let mut next = path.clone();
                next.push(key);
                stack.push((next, group));
            }
        }
        columns
    }

    /// The row groups under `parent`, nested, built with an explicit stack of levels.
    fn rows(&self, records: &[&Fact]) -> Vec<PivotRow> {
        if self.layout.rows.is_empty() {
            return Vec::new();
        }
        let mut levels = vec![Level {
            pending: Self::group(records, |record| record.rows.first()).into_iter(),
            built: Vec::new(),
            parent: None,
        }];
        loop {
            let depth = levels.len().saturating_sub(1);
            let Some(level) = levels.last_mut() else {
                return Vec::new();
            };
            if let Some((key, members)) = level.pending.next() {
                let mut path = level
                    .parent
                    .as_ref()
                    .map_or_else(Vec::new, |parent| parent.path.clone());
                path.push(key.clone());
                let row = PivotRow {
                    key: pivot_path_key(&path),
                    field: self.layout.rows.get(depth).cloned().unwrap_or_default(),
                    value: key,
                    path,
                    cells: self.aggregate_columns(&members),
                    total: self.aggregate_all(&members),
                    children: Vec::new(),
                };
                if depth + 1 < self.layout.rows.len() {
                    let groups = Self::group(&members, |record| record.rows.get(depth + 1));
                    levels.push(Level {
                        pending: groups.into_iter(),
                        built: Vec::new(),
                        parent: Some(row),
                    });
                } else {
                    level.built.push(row);
                }
                continue;
            }
            let Some(done) = levels.pop() else {
                return Vec::new();
            };
            match (done.parent, levels.last_mut()) {
                (Some(mut parent), Some(outer)) => {
                    parent.children = done.built;
                    outer.built.push(parent);
                }
                _ => return done.built,
            }
        }
    }
}

/// A summary of the finite numbers among values.
fn aggregate_values(values: &[&CellValue], aggregate: &PivotAggregate) -> Option<f64> {
    let numbers = || {
        values.iter().filter_map(|value| match value {
            CellValue::Number(number) if number.is_finite() => Some(*number),
            CellValue::Empty
            | CellValue::Text(_)
            | CellValue::Number(_)
            | CellValue::Bool(_)
            | CellValue::Date(_) => None,
        })
    };
    match aggregate {
        PivotAggregate::Custom(function) => {
            let values: Vec<CellValue> = values.iter().map(|&value| value.clone()).collect();
            function(&values)
        }
        PivotAggregate::Count => {
            Some(values.iter().filter(|value| !is_empty(value)).count() as f64)
        }
        PivotAggregate::Sum => numbers().reduce(|a, b| a + b),
        PivotAggregate::Min => numbers().reduce(f64::min),
        PivotAggregate::Max => numbers().reduce(f64::max),
        PivotAggregate::Average => average(numbers()),
    }
}

/// A count's notion of empty: no value or empty text; `NaN` still counts as a value.
fn is_empty(value: &CellValue) -> bool {
    matches!(value, CellValue::Empty) || matches!(value, CellValue::Text(text) if text.is_empty())
}

/// The mean, kept finite when adding finite numbers overflows (RC-PIVOT-TABLE-1.2).
fn average(numbers: impl Iterator<Item = f64> + Clone) -> Option<f64> {
    let (count, sum, scale) = numbers
        .clone()
        .fold((0_u32, 0.0, 0.0_f64), |(n, sum, scale), x| {
            (n + 1, sum + x, scale.max(x.abs()))
        });
    if count == 0 {
        return None;
    }
    let count = f64::from(count);
    if sum.is_finite() {
        return Some(sum / count);
    }
    let scaled: f64 = numbers.map(|x| x / scale).sum();
    Some(scaled / count * scale)
}

/// Pivots `records`: rows grouped by the layout's row fields (nested, outermost first) and
/// columns by its column fields, every cell and total aggregating the values over the records
/// it covers; `read(record, field)` reads a record's value in a field, once for each field the
/// layout uses (`pivot`, RC-PIVOT-TABLE-1).
pub fn pivot<T>(
    records: &[T],
    read: impl Fn(&T, &str) -> CellValue,
    layout: &PivotLayout,
) -> PivotResult {
    let facts: Vec<Fact> = records
        .iter()
        .map(|record| Fact::new(layout, |field| read(record, field)))
        .collect();
    let at = Pivoting { layout };
    let all: Vec<&Fact> = facts.iter().collect();
    PivotResult {
        rows: at.rows(&all),
        columns: at.columns(&all),
        totals: at.aggregate_columns(&all),
        grand_total: at.aggregate_all(&all),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Record(Vec<(&'static str, CellValue)>);

    fn read(record: &Record, field: &str) -> CellValue {
        record
            .0
            .iter()
            .find(|(name, _)| *name == field)
            .map_or(CellValue::Empty, |(_, value)| value.clone())
    }

    fn record(key: CellValue, amount: f64) -> Record {
        Record(vec![("key", key), ("amount", CellValue::Number(amount))])
    }

    fn layout(rows: &[&str], columns: &[&str], values: Vec<PivotValue>) -> PivotLayout {
        PivotLayout {
            rows: rows.iter().map(|&field| field.to_owned()).collect(),
            columns: columns.iter().map(|&field| field.to_owned()).collect(),
            values,
        }
    }

    #[test]
    fn keys_order_numbers_text_booleans_then_empty() {
        // RC-PIVOT-TABLE-1.1
        let records = [
            record(CellValue::Text("b".into()), 1.0),
            record(CellValue::Bool(true), 1.0),
            record(CellValue::Empty, 1.0),
            record(CellValue::Text("A10".into()), 1.0),
            record(CellValue::Number(3.0), 1.0),
            record(CellValue::Text("a2".into()), 1.0),
            record(CellValue::Bool(false), 1.0),
            record(CellValue::Text(String::new()), 1.0),
            record(CellValue::Number(-1.0), 1.0),
            record(CellValue::Number(f64::NAN), 1.0),
        ];
        let result = pivot(
            &records,
            read,
            &layout(
                &["key"],
                &[],
                vec![PivotValue::new("amount", PivotAggregate::Count)],
            ),
        );
        let keys: Vec<&str> = result.rows.iter().map(|row| row.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "[-1]",
                "[3]",
                "[\"a2\"]",
                "[\"A10\"]",
                "[\"b\"]",
                "[\"NaN\"]",
                "[false]",
                "[true]",
                "[null]"
            ]
        );
        // Empty text and no value share the empty group.
        assert_eq!(result.rows[8].total, vec![Some(2.0)]);
        assert_eq!(
            result.columns,
            vec![PivotColumn {
                key: "[]".into(),
                path: vec![]
            }]
        );
    }

    #[test]
    fn values_aggregate_by_their_aggregation() {
        // RC-PIVOT-TABLE-1.2
        let records = [
            record(CellValue::Text("a".into()), 4.0),
            record(CellValue::Text("a".into()), 1.0),
            Record(vec![
                ("key", CellValue::Text("a".into())),
                ("amount", CellValue::Text("x".into())),
            ]),
            Record(vec![("key", CellValue::Text("b".into()))]),
        ];
        let custom: PivotAggregateFn = Rc::new(|values: &[CellValue]| Some(values.len() as f64));
        let values = vec![
            PivotValue::new("amount", PivotAggregate::Sum),
            PivotValue::new("amount", PivotAggregate::Count),
            PivotValue::new("amount", PivotAggregate::Min),
            PivotValue::new("amount", PivotAggregate::Max),
            PivotValue::new("amount", PivotAggregate::Average),
            PivotValue::new("amount", PivotAggregate::Custom(custom)),
        ];
        let result = pivot(&records, read, &layout(&["key"], &[], values));
        assert_eq!(
            result.rows[0].total,
            vec![
                Some(5.0),
                Some(3.0),
                Some(1.0),
                Some(4.0),
                Some(2.5),
                Some(3.0)
            ]
        );
        // Without a number, the numeric aggregates give nothing; the custom one sees the gap.
        assert_eq!(
            result.rows[1].total,
            vec![None, Some(0.0), None, None, None, Some(1.0)]
        );
    }

    #[test]
    fn an_average_stays_finite_when_the_sum_overflows() {
        // RC-PIVOT-TABLE-1.2
        let records = [
            record(CellValue::Empty, f64::MAX),
            record(CellValue::Empty, f64::MAX),
        ];
        let result = pivot(
            &records,
            read,
            &layout(
                &[],
                &[],
                vec![PivotValue::new("amount", PivotAggregate::Average)],
            ),
        );
        assert_eq!(result.grand_total, vec![Some(f64::MAX)]);
    }

    #[test]
    fn totals_aggregate_the_records_they_cover() {
        // RC-PIVOT-TABLE-1.3
        let records = [
            Record(vec![
                ("key", CellValue::Text("a".into())),
                ("side", CellValue::Text("left".into())),
                ("amount", CellValue::Number(1.0)),
            ]),
            Record(vec![
                ("key", CellValue::Text("a".into())),
                ("side", CellValue::Text("left".into())),
                ("amount", CellValue::Number(3.0)),
            ]),
            Record(vec![
                ("key", CellValue::Text("b".into())),
                ("side", CellValue::Text("right".into())),
                ("amount", CellValue::Number(8.0)),
            ]),
        ];
        let result = pivot(
            &records,
            read,
            &layout(
                &["key"],
                &["side"],
                vec![PivotValue::new("amount", PivotAggregate::Average)],
            ),
        );
        let keys: Vec<&str> = result
            .columns
            .iter()
            .map(|column| column.key.as_str())
            .collect();
        assert_eq!(keys, ["[\"left\"]", "[\"right\"]"]);
        assert_eq!(
            result.rows[0].cells.get("[\"left\"]"),
            Some(&vec![Some(2.0)])
        );
        assert_eq!(result.rows[0].cells.get("[\"right\"]"), None);
        // The grand average is of the three records, not of the groups' averages.
        assert_eq!(result.grand_total, vec![Some(4.0)]);
        assert_eq!(result.totals.get("[\"right\"]"), Some(&vec![Some(8.0)]));
    }

    #[test]
    fn row_groups_nest_by_the_row_fields() {
        // RC-PIVOT-TABLE-1.1
        let records = [
            Record(vec![
                ("outer", CellValue::Text("x".into())),
                ("inner", CellValue::Number(2.0)),
                ("amount", CellValue::Number(1.0)),
            ]),
            Record(vec![
                ("outer", CellValue::Text("x".into())),
                ("inner", CellValue::Number(1.0)),
                ("amount", CellValue::Number(2.0)),
            ]),
        ];
        let result = pivot(
            &records,
            read,
            &layout(
                &["outer", "inner"],
                &[],
                vec![PivotValue::new("amount", PivotAggregate::Sum)],
            ),
        );
        let outer = &result.rows[0];
        assert_eq!(outer.total, vec![Some(3.0)]);
        let inner: Vec<(&str, &str)> = outer
            .children
            .iter()
            .map(|row| (row.key.as_str(), row.field.as_str()))
            .collect();
        assert_eq!(inner, [("[\"x\",1]", "inner"), ("[\"x\",2]", "inner")]);
        assert_eq!(
            pivot_path_key(&[PivotKey::Text("a\"b".into())]),
            "[\"a\\\"b\"]"
        );
    }

    #[test]
    fn each_field_of_a_record_is_read_once() {
        // RC-PIVOT-TABLE-1.1
        let records = [
            record(CellValue::Text("a".into()), 1.0),
            record(CellValue::Text("b".into()), 2.0),
        ];
        let reads = std::cell::Cell::new(0);
        let result = pivot(
            &records,
            |record: &Record, field: &str| {
                reads.set(reads.get() + 1);
                read(record, field)
            },
            &layout(
                &["key"],
                &["side"],
                vec![
                    PivotValue::new("amount", PivotAggregate::Sum),
                    PivotValue::new("amount", PivotAggregate::Count),
                ],
            ),
        );
        assert_eq!(result.grand_total, vec![Some(3.0), Some(2.0)]);
        assert_eq!(reads.get(), 2 * 3, "two records of three fields");
    }
}
