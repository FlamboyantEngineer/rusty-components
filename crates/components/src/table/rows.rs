//! The table's pure row work: cell values, their one order, sorting by several columns and the
//! search box's matching (RC-TABLE-2).

use std::cmp::Ordering;

use crate::{
    Date,
    common::sort::positions,
    text_match::{fold_base, text_filter},
};

/// What a cell holds, read from its row by its column (`TableCellValue`).
#[derive(Clone, Debug, Default, PartialEq)]
pub enum CellValue {
    /// Nothing: no value, empty text or `NaN` read as empty.
    #[default]
    Empty,
    /// Text, ordered naturally ignoring case and accents.
    Text(String),
    /// A number.
    Number(f64),
    /// A yes or no, ordered no before yes.
    Bool(bool),
    /// A calendar day.
    Date(Date),
}

impl CellValue {
    /// The text a cell shows and the search box matches: text and numbers only.
    pub fn text(&self) -> Option<String> {
        match self {
            Self::Text(text) => Some(text.clone()),
            Self::Number(number) if !number.is_nan() => Some(format_number(*number)),
            Self::Empty | Self::Number(_) | Self::Bool(_) | Self::Date(_) => None,
        }
    }

    /// The value as plain text whatever the locale: a number as a cell shows it, yes or no as
    /// `true` or `false`, a day in ISO 8601, nothing as empty text.
    pub(crate) fn plain(&self) -> String {
        match self {
            Self::Empty => String::new(),
            Self::Text(text) => text.clone(),
            Self::Number(number) => format_number(*number),
            Self::Bool(yes) => yes.to_string(),
            Self::Date(date) => date.to_string(),
        }
    }

    /// Whether the value is empty, as the sort reads it: no value, empty text or `NaN`.
    pub fn is_empty(&self) -> bool {
        match self {
            Self::Empty => true,
            Self::Text(text) => text.is_empty(),
            Self::Number(number) => number.is_nan(),
            Self::Bool(_) | Self::Date(_) => false,
        }
    }

    /// The number it holds, when that is finite.
    pub(crate) fn finite(&self) -> Option<f64> {
        match self {
            Self::Number(number) => Some(*number).filter(|number| number.is_finite()),
            Self::Empty | Self::Text(_) | Self::Bool(_) | Self::Date(_) => None,
        }
    }
}

/// A number as JavaScript's `String(number)` writes it, for the usual values: negative zero as
/// zero.
pub(super) fn format_number(number: f64) -> String {
    if number.is_nan() {
        "NaN".to_owned()
    } else if number.is_infinite() {
        let sign = if number > 0.0 { "" } else { "-" };
        format!("{sign}Infinity")
    } else {
        (number + 0.0).to_string()
    }
}

impl From<&str> for CellValue {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

impl From<String> for CellValue {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<&String> for CellValue {
    fn from(text: &String) -> Self {
        Self::Text(text.clone())
    }
}

impl From<f64> for CellValue {
    fn from(number: f64) -> Self {
        Self::Number(number)
    }
}

impl From<f32> for CellValue {
    fn from(number: f32) -> Self {
        // Through its shortest text, so 0.1 stays 0.1.
        let shortest = number.to_string().parse();
        Self::Number(shortest.unwrap_or_else(|_| f64::from(number)))
    }
}

impl From<i32> for CellValue {
    fn from(number: i32) -> Self {
        Self::Number(f64::from(number))
    }
}

impl From<u32> for CellValue {
    fn from(number: u32) -> Self {
        Self::Number(f64::from(number))
    }
}

impl From<bool> for CellValue {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<Date> for CellValue {
    fn from(date: Date) -> Self {
        Self::Date(date)
    }
}

impl<T: Into<CellValue>> From<Option<T>> for CellValue {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::Empty, Into::into)
    }
}

/// Which way a column sorts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub enum SortDirection {
    /// Smallest first, empty values before all.
    Ascending,
    /// The ascending order reversed.
    Descending,
}

/// A sorted column and its direction (`SortDescriptor`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct SortDescriptor {
    /// The sorted column's id.
    pub column: String,
    /// Which way it sorts.
    pub direction: SortDirection,
}

impl SortDescriptor {
    /// `column` sorted ascending.
    pub fn ascending(column: impl Into<String>) -> Self {
        Self {
            column: column.into(),
            direction: SortDirection::Ascending,
        }
    }

    /// `column` sorted descending.
    pub fn descending(column: impl Into<String>) -> Self {
        Self {
            column: column.into(),
            direction: SortDirection::Descending,
        }
    }
}

/// A value's place in the one order: its kind's rank and its key within the kind.
pub(super) enum SortKey {
    Empty,
    Text(Vec<Chunk>),
    Number(f64),
}

/// A run of folded text or of digits, compared naturally.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Chunk {
    Text(String),
    /// Digits without leading zeros.
    Digits(String),
}

pub(super) fn sort_key(value: &CellValue) -> SortKey {
    match value {
        CellValue::Empty => SortKey::Empty,
        CellValue::Text(text) if text.is_empty() => SortKey::Empty,
        CellValue::Text(text) => SortKey::Text(natural_chunks(text)),
        CellValue::Number(number) if number.is_nan() => SortKey::Empty,
        CellValue::Number(number) => SortKey::Number(*number),
        CellValue::Bool(value) => SortKey::Number(if *value { 1.0 } else { 0.0 }),
        // Days fit an f64 exactly.
        CellValue::Date(date) => SortKey::Number(date.days() as f64),
    }
}

/// Text folded for collation (case and accents ignored) and split into text and digit runs.
fn natural_chunks(text: &str) -> Vec<Chunk> {
    let folded = fold_base(text);
    let mut chunks = Vec::new();
    let mut run = String::new();
    let mut digits = false;
    let flush = |run: &mut String, digits: bool, chunks: &mut Vec<Chunk>| {
        if run.is_empty() {
            return;
        }
        let taken = std::mem::take(run);
        chunks.push(if digits {
            let trimmed = taken.trim_start_matches('0');
            Chunk::Digits(if trimmed.is_empty() { "0" } else { trimmed }.to_owned())
        } else {
            Chunk::Text(taken)
        });
    };
    for character in folded.chars() {
        let is_digit = character.is_ascii_digit();
        if is_digit != digits {
            flush(&mut run, digits, &mut chunks);
            digits = is_digit;
        }
        run.push(character);
    }
    flush(&mut run, digits, &mut chunks);
    chunks
}

/// How digits stand to `text` in their place: before a letter, after a space or a mark, as a
/// collator places them.
fn digits_before(text: &str) -> Ordering {
    if text.starts_with(char::is_alphabetic) {
        Ordering::Less
    } else {
        Ordering::Greater
    }
}

/// Texts without digits, character by character: marks and spaces before letters, as
/// [`digits_before`] has them on either side of a digit, so that the order has no circles.
fn compare_texts(left: &str, right: &str) -> Ordering {
    let rank = |character: char| (character.is_alphabetic(), character);
    left.chars().map(rank).cmp(right.chars().map(rank))
}

fn compare_chunks(left: &[Chunk], right: &[Chunk]) -> Ordering {
    for (at, (a, b)) in left.iter().zip(right).enumerate() {
        let order = match (a, b) {
            (Chunk::Digits(a), Chunk::Digits(b)) => a.len().cmp(&b.len()).then_with(|| a.cmp(b)),
            (Chunk::Digits(_), Chunk::Text(b)) => digits_before(b),
            (Chunk::Text(a), Chunk::Digits(_)) => digits_before(a).reverse(),
            // Digits after a text stand against what goes on in the other: `Item1`, `Item one`.
            (Chunk::Text(a), Chunk::Text(b)) => {
                match (a.strip_prefix(b.as_str()), b.strip_prefix(a.as_str())) {
                    (None, Some(rest)) if left.len() > at + 1 => digits_before(rest),
                    (Some(rest), None) if right.len() > at + 1 => digits_before(rest).reverse(),
                    _ => compare_texts(a, b),
                }
            }
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    left.len().cmp(&right.len())
}

pub(super) fn compare_keys(left: &SortKey, right: &SortKey) -> Ordering {
    let rank = |key: &SortKey| match key {
        SortKey::Empty => 0,
        SortKey::Text(_) => 1,
        SortKey::Number(_) => 2,
    };
    match (left, right) {
        (SortKey::Text(a), SortKey::Text(b)) => compare_chunks(a, b),
        (SortKey::Number(a), SortKey::Number(b)) => a.partial_cmp(b).unwrap_or(Ordering::Equal),
        _ => rank(left).cmp(&rank(right)),
    }
}

/// Orders two cell values in the table's one order: empty values first, then text naturally
/// ignoring case and accents, then numbers, booleans and dates by value (RC-TABLE-2.2).
pub fn compare_cell_values(left: &CellValue, right: &CellValue) -> Ordering {
    compare_keys(&sort_key(left), &sort_key(right))
}

/// The order of `count` rows sorted by each descriptor in turn, a later one breaking the ties of
/// the earlier ones; `value(row, column)` reads a row's value for a sorted column, or `None` when
/// no such column is known, and the descriptor is skipped. Ties keep their given order, and each
/// value is read once (RC-TABLE-2.2, RC-TABLE-2.6).
pub fn sort_order(
    count: usize,
    sort: &[SortDescriptor],
    mut value: impl FnMut(usize, &str) -> Option<CellValue>,
) -> Vec<usize> {
    let mut keys: Vec<(Vec<SortKey>, SortDirection)> = Vec::new();
    for descriptor in sort {
        let mut column = Vec::with_capacity(count);
        for row in 0..count {
            match value(row, &descriptor.column) {
                Some(value) => column.push(sort_key(&value)),
                None => break,
            }
        }
        if column.len() == count {
            keys.push((column, descriptor.direction));
        }
    }
    positions(count, &mut |a, b| {
        for (column, direction) in &keys {
            let (Some(first), Some(second)) = (column.get(a), column.get(b)) else {
                continue;
            };
            let order = compare_keys(first, second);
            let order = match direction {
                SortDirection::Ascending => order,
                SortDirection::Descending => order.reverse(),
            };
            if order != Ordering::Equal {
                return order;
            }
        }
        Ordering::Equal
    })
}

/// The rows whose text (their text and number values, joined) holds every term of `query`,
/// ignoring case and accents (RC-TABLE-2.5); every row for an empty query.
pub fn filter_order(
    count: usize,
    query: &str,
    mut text: impl FnMut(usize) -> String,
) -> Vec<usize> {
    let Some(holds) = text_filter(query) else {
        return (0..count).collect();
    };
    (0..count).filter(|&row| holds(&text(row))).collect()
}

/// The next sort after a press on `column`'s header: alone it steps that column from unsorted to
/// ascending, descending and unsorted again, dropping the others; with `keep` (Shift, multiple
/// sort) the others stay and the column steps in place or joins last (RC-TABLE-2.1, RC-TABLE-2.6).
pub fn next_sort(sort: &[SortDescriptor], column: &str, keep: bool) -> Vec<SortDescriptor> {
    let current = sort.iter().position(|sorted| sorted.column == column);
    let step = match current
        .and_then(|at| sort.get(at))
        .map(|sorted| sorted.direction)
    {
        None => Some(SortDirection::Ascending),
        Some(SortDirection::Ascending) => Some(SortDirection::Descending),
        Some(SortDirection::Descending) => None,
    };
    if !keep {
        return step
            .map(|direction| SortDescriptor {
                column: column.to_owned(),
                direction,
            })
            .into_iter()
            .collect();
    }
    let mut next = sort.to_vec();
    match (current, step) {
        (Some(at), Some(direction)) => {
            if let Some(sorted) = next.get_mut(at) {
                sorted.direction = direction;
            }
        }
        (Some(at), None) => {
            next.remove(at);
        }
        (None, Some(direction)) => next.push(SortDescriptor {
            column: column.to_owned(),
            direction,
        }),
        (None, None) => {}
    }
    next
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> CellValue {
        CellValue::Text(value.to_owned())
    }

    #[test]
    fn one_order_puts_empty_first_then_text_then_numbers() {
        let values = [
            CellValue::Number(3.0),
            text("item 10"),
            CellValue::Empty,
            text("Item 9"),
            CellValue::Number(f64::NAN),
            text("éclair"),
            CellValue::Bool(true),
            text(""),
            text("apple"),
        ];
        let order = sort_order(values.len(), &[SortDescriptor::ascending("v")], |row, _| {
            Some(values[row].clone())
        });
        assert_eq!(order, vec![2, 4, 7, 8, 5, 3, 1, 6, 0]);
    }

    // RC-TABLE-2.2: a letter with a stroke stands with its base letter, and digits after a space or
    // a mark but before a letter.
    #[test]
    fn text_orders_as_a_collator_for_english_does() {
        for order in [
            &["Lukas", "Łukasz", "Mia", "Zoe"][..],
            &["Oscar", "Øyvind", "Pia", "Zoe"],
            &["Dora", "Đorđe", "Eva", "Zoe"],
            &["Émile", "Erik", "Zoe"],
            &[
                "Item", "Item one", "Item-2", "Item1", "Item2", "Item10", "Itemize",
            ],
        ] {
            for pair in order.windows(2) {
                let before = compare_cell_values(&text(pair[0]), &text(pair[1]));
                assert_eq!(before, Ordering::Less, "{pair:?}");
                let after = compare_cell_values(&text(pair[1]), &text(pair[0]));
                assert_eq!(after, Ordering::Greater, "{pair:?}");
            }
        }
    }

    // RC-TABLE-2.2: marks, digits and letters stand in one order without circles, so a sort by any
    // mix of them ends: pins `1A`, `VCC` and `~OE1` in every place.
    #[test]
    fn marks_digits_and_letters_stand_in_one_order() {
        let order = [
            "+IN",
            "~OE",
            "~OE1",
            "~OE2",
            "\u{2014}",
            "\u{2014} 1",
            "1",
            "1A",
            "1Y",
            "2A",
            "10A",
            "abc",
            "abc ~",
            "abc1",
            "VCC",
            "VCC~",
            "VCC1",
            "VCCA",
        ];
        for (at, first) in order.iter().enumerate() {
            for (other, second) in order.iter().enumerate() {
                let found = compare_cell_values(&text(first), &text(second));
                assert_eq!(found, at.cmp(&other), "{first} {second}");
            }
        }
        for step in [5, 7, 11] {
            let shuffled: Vec<&str> = (0..3 * order.len())
                .map(|at| order[at * step % order.len()])
                .collect();
            let sort = [SortDescriptor::ascending("name")];
            let sorted = sort_order(shuffled.len(), &sort, |row, _| Some(text(shuffled[row])));
            let names: Vec<&str> = sorted.iter().map(|&row| shuffled[row]).collect();
            let expected: Vec<&str> = order.iter().flat_map(|name| [*name; 3]).collect();
            assert_eq!(names, expected);
        }
    }

    #[test]
    fn later_columns_break_ties_and_ties_keep_order() {
        let rows = [("b", 1.0), ("a", 2.0), ("b", 0.0), ("a", 2.0)];
        let sort = [
            SortDescriptor::ascending("name"),
            SortDescriptor::descending("n"),
        ];
        let order = sort_order(rows.len(), &sort, |row, column| {
            Some(match column {
                "name" => text(rows[row].0),
                _ => CellValue::Number(rows[row].1),
            })
        });
        assert_eq!(order, vec![1, 3, 0, 2]);
        let unknown = sort_order(rows.len(), &[SortDescriptor::ascending("x")], |_, _| None);
        assert_eq!(unknown, vec![0, 1, 2, 3]);
    }

    #[test]
    fn search_matches_every_term_ignoring_accents() {
        let rows = ["Café Lisbon", "Cafe Oslo", "Tea Lisbon"];
        assert_eq!(
            filter_order(rows.len(), "cafe lis", |row| rows[row].to_owned()),
            vec![0]
        );
        assert_eq!(
            filter_order(rows.len(), "  ", |row| rows[row].to_owned()).len(),
            3
        );
    }

    #[test]
    fn header_presses_cycle_and_shift_keeps_others() {
        let sort = next_sort(&[], "a", false);
        assert_eq!(sort, vec![SortDescriptor::ascending("a")]);
        let sort = next_sort(&sort, "a", false);
        assert_eq!(sort, vec![SortDescriptor::descending("a")]);
        assert_eq!(next_sort(&sort, "a", false), Vec::<SortDescriptor>::new());
        let both = next_sort(&sort, "b", true);
        assert_eq!(
            both,
            vec![
                SortDescriptor::descending("a"),
                SortDescriptor::ascending("b")
            ]
        );
        assert_eq!(
            next_sort(&both, "a", true),
            vec![SortDescriptor::ascending("b")]
        );
        assert_eq!(
            next_sort(&both, "b", false),
            vec![SortDescriptor::descending("b")]
        );
    }

    #[test]
    fn values_are_plain_text() {
        // RC-TABLE-16.2
        assert_eq!(CellValue::Number(180.0).plain(), "180");
        assert_eq!(CellValue::Number(-0.0).plain(), "0");
        assert_eq!(CellValue::Number(-0.25).plain(), "-0.25");
        assert_eq!(CellValue::Number(f64::INFINITY).plain(), "Infinity");
        assert_eq!(CellValue::Bool(false).plain(), "false");
        assert_eq!(
            CellValue::Date(Date::new(2024, 9, 13).unwrap()).plain(),
            "2024-09-13"
        );
        assert_eq!(CellValue::Empty.plain(), "");
    }
}
