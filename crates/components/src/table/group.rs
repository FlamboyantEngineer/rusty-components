//! Row groups' pure parts: what the rows group by, the groups' keys and order, and the built-in
//! aggregates (RC-TABLE-13).

use std::{
    cmp::Ordering,
    collections::{BTreeSet, HashMap},
};

use super::{
    CellValue,
    rows::{SortKey, compare_keys, format_number, sort_key, unsigned_zero},
};
use crate::strings;

/// One grouping of [`super::Table::group_by`] (`groupBy` entries).
pub enum GroupBy<'a, T> {
    /// The values of the column with this id, hidden or not; an unknown id is skipped.
    Column(String),
    /// A computed grouping: its id, its name, and each row's value.
    Computed {
        /// The grouping's id, in group keys.
        id: String,
        /// The grouping's name, in group headings.
        label: String,
        /// Each row's group value.
        value: Box<dyn Fn(&T) -> CellValue + 'a>,
    },
}

impl<'a, T> GroupBy<'a, T> {
    /// Groups by the values of the column `id`.
    pub fn column(id: impl Into<String>) -> Self {
        Self::Column(id.into())
    }

    /// Groups by a computed value, named `label`.
    pub fn computed(
        id: impl Into<String>,
        label: impl Into<String>,
        value: impl Fn(&T) -> CellValue + 'a,
    ) -> Self {
        Self::Computed {
            id: id.into(),
            label: label.into(),
            value: Box::new(value),
        }
    }
}

/// A column's cell in group header rows (`aggregate`, RC-TABLE-13.3).
pub enum Aggregate<'a, T> {
    /// The number of values that are not empty.
    Count,
    /// The sum of the finite numbers; nothing without any.
    Sum,
    /// The least finite number; nothing without any.
    Min,
    /// The greatest finite number; nothing without any.
    Max,
    /// The cell's text from the group's rows.
    Custom(AggregateOf<'a, T>),
}

/// A custom aggregate: the cell's text from the group's rows.
pub type AggregateOf<'a, T> = Box<dyn Fn(&[&T]) -> String + 'a>;

/// Rows by their position, with the row.
type Placed<'a, T> = Vec<(usize, &'a T)>;

/// Rows of one value: the value, its place in the order, its kind, its key text and the rows.
struct Bucket<'a, T> {
    value: CellValue,
    order: SortKey,
    kind: Kind,
    text: String,
    rows: Placed<'a, T>,
}

/// Rows waiting to be grouped: the rows, the grouping depth, the key prefix and the path of group
/// positions to the list they go in.
struct Pending<'a, T> {
    rows: Placed<'a, T>,
    depth: usize,
    prefix: String,
    path: Vec<usize>,
}

/// A grouping resolved against the columns and the sort.
pub(super) struct Grouping<'g, T> {
    pub id: String,
    pub label: String,
    pub value: &'g dyn Fn(&T) -> CellValue,
    pub descending: bool,
}

/// A group header row's group.
pub(super) struct GroupHead<'a, T> {
    pub key: String,
    /// The grouping's name and the group's value, as the heading reads them.
    pub heading: String,
    pub rows: Vec<&'a T>,
    /// From 1 for a group of the first grouping.
    pub level: usize,
}

/// A grouped list: a group holding its groups or rows, or a row by its position.
pub(super) enum Grouped {
    Group(usize, Vec<Grouped>),
    Row(usize),
}

/// The kinds of value that never share a group, in the order equal-looking groups follow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Kind {
    Text,
    Number,
    Bool,
    Date,
    Empty,
}

fn kind_of(value: &CellValue) -> Kind {
    match value {
        _ if value.is_empty() => Kind::Empty,
        CellValue::Text(_) => Kind::Text,
        CellValue::Number(_) => Kind::Number,
        CellValue::Bool(_) => Kind::Bool,
        CellValue::Date(_) => Kind::Date,
        CellValue::Empty => Kind::Empty,
    }
}

/// A value as group key text: dates as their ISO day, empty values as nothing.
fn key_text(value: &CellValue) -> String {
    match value {
        _ if value.is_empty() => String::new(),
        CellValue::Text(text) => text.clone(),
        CellValue::Number(number) => unsigned_zero(*number).to_string(),
        CellValue::Bool(yes) => yes.to_string(),
        CellValue::Date(date) => date.to_string(),
        CellValue::Empty => String::new(),
    }
}

/// A value as a heading shows it: `Empty`, a day as `Mar 4, 2026`, numbers as the cells show them.
fn heading_text(value: &CellValue) -> String {
    match value {
        _ if value.is_empty() => strings::EMPTY_VALUE.to_owned(),
        CellValue::Date(date) => date.medium(),
        CellValue::Number(number) => format_number(*number),
        other @ (CellValue::Empty | CellValue::Text(_) | CellValue::Bool(_)) => key_text(other),
    }
}

/// `%`, `/`, `=` and `:` escaped, as `encodeURIComponent` escapes them.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for char in text.chars() {
        match char {
            '%' => out.push_str("%25"),
            '/' => out.push_str("%2F"),
            '=' => out.push_str("%3D"),
            ':' => out.push_str("%3A"),
            other => out.push(other),
        }
    }
    out
}

/// The prefix of every group key.
const GROUP_PREFIX: &str = "ui-table-group:";

/// Groups `rows` (positions with their row) under one group per value of the first grouping,
/// each holding the groups of the next, and so on (RC-TABLE-13.1). Rows keep their order inside a
/// group; groups follow their values' order, descending when their column sorts descending, those
/// of no value last. Keys are typed paths of grouping ids and values that avoid `reserved` (every
/// row key) and each other.
pub(super) fn group_rows<'a, T>(
    rows: &[(usize, &'a T)],
    groupings: &[Grouping<'_, T>],
    reserved: &mut BTreeSet<String>,
    heads: &mut Vec<GroupHead<'a, T>>,
) -> Vec<Grouped> {
    let mut top = Vec::new();
    // An explicit work list instead of recursion: each entry groups its rows into `out`.
    let mut pending = vec![Pending {
        rows: rows.to_vec(),
        depth: 0,
        prefix: GROUP_PREFIX.to_owned(),
        path: Vec::new(),
    }];
    while let Some(Pending {
        rows,
        depth,
        prefix,
        path,
    }) = pending.pop()
    {
        let out = slot(&mut top, &path);
        let Some(grouping) = groupings.get(depth) else {
            out.extend(rows.iter().map(|(at, _)| Grouped::Row(*at)));
            continue;
        };
        let mut buckets: Vec<Bucket<'a, T>> = Vec::new();
        let mut known: HashMap<(Kind, String), usize> = HashMap::new();
        for &(at, row) in &rows {
            let value = (grouping.value)(row);
            let kind = kind_of(&value);
            let text = key_text(&value);
            let place = *known.entry((kind, text.clone())).or_insert(buckets.len());
            match buckets.get_mut(place) {
                Some(bucket) => bucket.rows.push((at, row)),
                None => buckets.push(Bucket {
                    order: sort_key(&value),
                    value,
                    kind,
                    text,
                    rows: vec![(at, row)],
                }),
            }
        }
        buckets.sort_by(|left, right| {
            let empty = (left.kind == Kind::Empty).cmp(&(right.kind == Kind::Empty));
            if empty != Ordering::Equal {
                return empty;
            }
            let compared = compare_keys(&left.order, &right.order);
            let compared = if grouping.descending {
                compared.reverse()
            } else {
                compared
            };
            compared.then(left.kind.cmp(&right.kind))
        });
        let start = out.len();
        let mut next = Vec::new();
        for (offset, bucket) in buckets.into_iter().enumerate() {
            let Bucket {
                value,
                kind,
                text,
                rows: members,
                ..
            } = bucket;
            let marker = match kind {
                Kind::Text | Kind::Empty => "",
                Kind::Number => ":number",
                Kind::Bool => ":boolean",
                Kind::Date => ":date",
            };
            let base = format!("{prefix}{}={}{marker}", escape(&grouping.id), escape(&text));
            let mut key = base.clone();
            let mut suffix = 0;
            while reserved.contains(&key) {
                suffix += 1;
                key = format!("{base}:{suffix}");
            }
            reserved.insert(key.clone());
            heads.push(GroupHead {
                key: key.clone(),
                heading: strings::group_heading(&grouping.label, &heading_text(&value)),
                rows: members.iter().map(|(_, row)| *row).collect(),
                level: depth + 1,
            });
            out.push(Grouped::Group(heads.len() - 1, Vec::new()));
            let mut child_path = path.clone();
            child_path.push(start + offset);
            next.push(Pending {
                rows: members,
                depth: depth + 1,
                prefix: format!("{key}/"),
                path: child_path,
            });
        }
        // Later groups first, so the work list settles them in reading order of their keys.
        pending.extend(next.into_iter().rev());
    }
    top
}

/// The list a path of group positions reaches.
#[expect(
    clippy::indexing_slicing,
    reason = "paths come from group_rows' own walk, so each step names a group it placed"
)]
fn slot<'v>(top: &'v mut Vec<Grouped>, path: &[usize]) -> &'v mut Vec<Grouped> {
    let mut list = top;
    for &at in path {
        let Grouped::Group(_, children) = &mut list[at] else {
            unreachable!("a path only passes through groups");
        };
        list = children;
    }
    list
}

/// A built-in aggregate of a group's values: `Count` counts the values that are not empty;
/// `Sum`, `Min` and `Max` take the finite numbers, and give nothing without any (RC-TABLE-13.3).
pub(super) fn aggregate_values<T>(values: &[CellValue], aggregate: &Aggregate<'_, T>) -> String {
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
    let result = match aggregate {
        Aggregate::Count => Some(values.iter().filter(|value| !value.is_empty()).count() as f64),
        Aggregate::Sum => numbers().reduce(|sum, number| sum + number),
        Aggregate::Min => numbers().reduce(f64::min),
        Aggregate::Max => numbers().reduce(f64::max),
        Aggregate::Custom(_) => None,
    };
    result.map(format_number).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn by_value(value: &dyn Fn(&CellValue) -> CellValue) -> Grouping<'_, CellValue> {
        Grouping {
            id: "kind".to_owned(),
            label: "Kind".to_owned(),
            value,
            descending: false,
        }
    }

    /// RC-TABLE-13.1: kinds stay apart, text before numbers, empty values last, keys typed,
    /// escaped and clear of reserved row keys.
    #[test]
    fn values_group_by_kind_with_typed_keys() {
        let rows = [
            CellValue::Text("1".into()),
            CellValue::Number(1.0),
            CellValue::Empty,
            CellValue::Text("a/b".into()),
            CellValue::Bool(true),
            CellValue::Text(String::new()),
            CellValue::Number(1.0),
        ];
        let positioned: Vec<(usize, &CellValue)> = rows.iter().enumerate().collect();
        let value = |row: &CellValue| row.clone();
        let mut reserved: BTreeSet<String> = ["ui-table-group:kind=1".to_owned()].into();
        let mut heads = Vec::new();
        let grouped = group_rows(&positioned, &[by_value(&value)], &mut reserved, &mut heads);
        let keys: Vec<&str> = grouped
            .iter()
            .map(|group| match group {
                Grouped::Group(at, _) => heads[*at].key.as_str(),
                Grouped::Row(_) => "",
            })
            .collect();
        assert_eq!(
            keys,
            [
                "ui-table-group:kind=1:1",
                "ui-table-group:kind=a%2Fb",
                "ui-table-group:kind=1:number",
                "ui-table-group:kind=true:boolean",
                "ui-table-group:kind=",
            ]
        );
        assert_eq!(heads[2].rows.len(), 2);
        assert_eq!(heads[4].heading, "Kind: Empty");
        assert_eq!(heads[4].rows.len(), 2);
    }

    /// RC-TABLE-13.3: the built-in aggregates over finite numbers and present values.
    #[test]
    fn aggregates_read_finite_numbers() {
        let values = [
            CellValue::Number(4.0),
            CellValue::Number(f64::NAN),
            CellValue::Text("x".into()),
            CellValue::Number(-1.5),
            CellValue::Empty,
        ];
        let of = |aggregate| aggregate_values::<()>(&values, &aggregate);
        assert_eq!(of(Aggregate::Count), "3");
        assert_eq!(of(Aggregate::Sum), "2.5");
        assert_eq!(of(Aggregate::Min), "-1.5");
        assert_eq!(of(Aggregate::Max), "4");
        assert_eq!(
            aggregate_values::<()>(&[CellValue::Empty], &Aggregate::Sum),
            ""
        );
    }
}
