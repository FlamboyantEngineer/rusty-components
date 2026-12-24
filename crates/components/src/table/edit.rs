//! Cell editing's pure parts: the change a commit reports, the handle a custom editor commits
//! through, and how the default editor's text reads back as a value (RC-TABLE-11).

use std::cell::RefCell;

use super::{CellValue, rows::unsigned_zero};

/// One cell's new value, reported by an editor's commit or an edit history's undo or redo
/// (`onCellsChange`, `TableCellChange`, RC-TABLE-11.2, RC-TABLE-17.1). The table never changes its
/// rows itself: the owner applies it.
#[derive(Clone, Debug, PartialEq)]
pub struct CellChange {
    /// The row's key.
    pub row: String,
    /// The column's id.
    pub column: String,
    /// The value the cell held before.
    pub before: CellValue,
    /// The cell's new value.
    pub value: CellValue,
}

/// How an editor ended.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum EditEnd {
    Commit(CellValue),
    Cancel,
}

/// The handle a custom editor ([`super::TableColumn::custom_editor`]) commits or cancels through
/// (`TableCellEditor`, RC-TABLE-11.3). It belongs to one pass of one opening: calls after the
/// editor ended do nothing.
pub struct CellEditor<'c> {
    pub(super) row: String,
    pub(super) column: String,
    pub(super) value: CellValue,
    pub(super) label: String,
    pub(super) opening: bool,
    pub(super) check: &'c dyn Fn(&CellValue) -> Option<String>,
    pub(super) end: RefCell<Option<EditEnd>>,
}

impl CellEditor<'_> {
    /// The cell's value when editing started.
    pub fn value(&self) -> &CellValue {
        &self.value
    }

    /// The column's name, for the editor's label.
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Whether the editor opened this pass: the editor focuses its control then.
    pub fn opening(&self) -> bool {
        self.opening
    }

    /// Ends editing and reports `value` as the cell's new value, unless the column's
    /// [`super::TableColumn::validate`] refuses it: then editing stays open and the message is
    /// returned for the editor to show.
    pub fn commit(&self, value: CellValue) -> Option<String> {
        if self.end.borrow().is_some() {
            return None;
        }
        let message = (self.check)(&value);
        if message.is_none() {
            *self.end.borrow_mut() = Some(EditEnd::Commit(value));
        }
        message
    }

    /// Ends editing without a change.
    pub fn cancel(&self) {
        let mut end = self.end.borrow_mut();
        if end.is_none() {
            *end = Some(EditEnd::Cancel);
        }
    }
}

impl std::fmt::Debug for CellEditor<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CellEditor")
            .field("row", &self.row)
            .field("column", &self.column)
            .field("value", &self.value)
            .finish_non_exhaustive()
    }
}

impl PartialEq for CellEditor<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.row == other.row && self.column == other.column
    }
}

impl Eq for CellEditor<'_> {}

/// The default editor's starting text: the text, the number, `true` or `false`, the ISO day, and
/// nothing for an empty cell (RC-TABLE-11.2).
pub(super) fn editor_text(value: &CellValue) -> String {
    match value {
        CellValue::Empty => String::new(),
        CellValue::Text(text) => text.clone(),
        CellValue::Number(number) if number.is_nan() => String::new(),
        CellValue::Number(number) => unsigned_zero(*number).to_string(),
        CellValue::Bool(yes) => yes.to_string(),
        CellValue::Date(date) => date.to_string(),
    }
}

/// `Number.MAX_SAFE_INTEGER`: larger whole numbers would lose digits.
const MAX_SAFE: f64 = 9_007_199_254_740_991.0;

/// Typed text read as a cell's value: a number when the cell held a number and the text is plain
/// decimal text (a sign, digits and a fraction) no larger than the largest safe integer, else the
/// text, so no digit is lost (RC-TABLE-11.2).
pub fn read_cell_text(held: &CellValue, text: &str) -> CellValue {
    if matches!(held, CellValue::Number(_))
        && is_plain_decimal(text)
        && let Ok(number) = text.parse::<f64>()
        && number.abs() <= MAX_SAFE
    {
        return CellValue::Number(number);
    }
    CellValue::Text(text.to_owned())
}

/// A sign, digits and a fraction, with at least one digit: no exponent, no other base
/// (`^[+-]?(?:\d+\.?\d*|\.\d+)$`).
pub(super) fn is_plain_decimal(text: &str) -> bool {
    let body = text.strip_prefix(['+', '-']).unwrap_or(text);
    let (whole, fraction) = body.split_once('.').unwrap_or((body, ""));
    let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    !(whole.is_empty() && fraction.is_empty()) && digits(whole) && digits(fraction)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Date;

    /// RC-TABLE-11.2: numbers stay numbers only as plain decimal text in the safe range.
    #[test]
    fn typed_text_reads_by_the_held_value() {
        let number = CellValue::Number(3.0);
        assert_eq!(read_cell_text(&number, "-12.5"), CellValue::Number(-12.5));
        assert_eq!(read_cell_text(&number, ".5"), CellValue::Number(0.5));
        for text in ["0x10", "1e3", "12a", "", ".", "9007199254740993"] {
            assert_eq!(
                read_cell_text(&number, text),
                CellValue::Text(text.to_owned()),
                "{text}"
            );
        }
        assert_eq!(
            read_cell_text(&CellValue::Text("a".into()), "12"),
            CellValue::Text("12".into())
        );
    }

    /// RC-TABLE-11.2: the starting text of each kind of value.
    #[test]
    fn editor_text_of_each_kind() {
        assert_eq!(editor_text(&CellValue::Empty), "");
        assert_eq!(editor_text(&CellValue::Number(1.5)), "1.5");
        assert_eq!(editor_text(&CellValue::Bool(true)), "true");
        assert_eq!(
            editor_text(&CellValue::Date(Date::new(2026, 3, 4).unwrap())),
            "2026-03-04"
        );
    }
}
