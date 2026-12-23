//! Comma-separated values by RFC 4180 (RC-TABLE-16): Windows line breaks between rows, and a cell
//! holding the delimiter, a quote or a line break wrapped in quotes with its quotes doubled.

use super::{CellValue, TableColumn, rows::unsigned_zero};

/// The byte order mark that tells spreadsheet applications a file is UTF-8
/// (`CSV_BYTE_ORDER_MARK`). [`format_csv`] never writes it; a file may start with it.
pub const CSV_BYTE_ORDER_MARK: char = '\u{feff}';

/// How [`format_csv`] writes its text (`CsvOptions`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CsvOptions {
    /// The cell delimiter: a comma by default.
    pub delimiter: char,
    /// Prefixes an apostrophe to text a spreadsheet would read as a formula: text starting with
    /// `=`, `+`, `-`, `@`, a tab or a carriage return, except a plain number. On by default.
    pub escape_formulas: bool,
}

impl Default for CsvOptions {
    fn default() -> Self {
        Self {
            delimiter: ',',
            escape_formulas: true,
        }
    }
}

/// A delimiter [`format_csv`] cannot write with: a quote or a line break.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidDelimiter(pub char);

impl std::fmt::Display for InvalidDelimiter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "a CSV delimiter is one character other than a quote or a line break, not '{}'",
            self.0.escape_debug()
        )
    }
}

impl std::error::Error for InvalidDelimiter {}

/// Plain decimal text: a sign, digits and a fraction (`^[+-]?(?:\d+\.?\d*|\.\d+)$`).
fn is_plain_number(text: &str) -> bool {
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    let all_digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    (!whole.is_empty() || !fraction.is_empty())
        && all_digits(whole)
        && all_digits(fraction)
        && (!whole.is_empty() || digits.starts_with('.'))
}

fn guard_formula(text: &str) -> String {
    let formula = text.starts_with(['=', '+', '-', '@', '\t', '\r']);
    if formula && !is_plain_number(text) {
        format!("'{text}")
    } else {
        text.to_owned()
    }
}

fn quote_cell(text: &str, delimiter: char) -> String {
    if text.contains(delimiter) || text.contains(['"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

/// Rows of cell text as comma-separated values: cells joined by the delimiter, rows by Windows
/// line breaks, with no final line break and no byte order mark (`formatCsv`, RC-TABLE-16.1).
///
/// # Errors
///
/// [`InvalidDelimiter`] when the delimiter is a quote or a line break.
pub fn format_csv<R: AsRef<[String]>>(
    rows: &[R],
    options: CsvOptions,
) -> Result<String, InvalidDelimiter> {
    let CsvOptions {
        delimiter,
        escape_formulas,
    } = options;
    if matches!(delimiter, '"' | '\n' | '\r') {
        return Err(InvalidDelimiter(delimiter));
    }
    let separator = delimiter.to_string();
    let lines: Vec<String> = rows
        .iter()
        .map(|cells| {
            cells
                .as_ref()
                .iter()
                .map(|cell| {
                    let text = if escape_formulas {
                        guard_formula(cell)
                    } else {
                        cell.clone()
                    };
                    quote_cell(&text, delimiter)
                })
                .collect::<Vec<_>>()
                .join(&separator)
        })
        .collect();
    Ok(lines.join("\r\n"))
}

/// A value as plain text whatever the locale: numbers as JavaScript's `String` writes the usual
/// ones, yes or no as `true` or `false`, dates in ISO 8601, nothing as empty text.
fn plain_text(value: &CellValue) -> String {
    match value {
        CellValue::Empty => String::new(),
        CellValue::Text(text) => text.clone(),
        CellValue::Number(number) if number.is_nan() => "NaN".to_owned(),
        CellValue::Number(number) if number.is_infinite() => {
            if number.is_sign_positive() {
                "Infinity".to_owned()
            } else {
                "-Infinity".to_owned()
            }
        }
        CellValue::Number(number) => unsigned_zero(*number).to_string(),
        CellValue::Bool(yes) => yes.to_string(),
        CellValue::Date(date) => date.to_string(),
    }
}

/// `rows`, in order, as CSV under a header row of the columns' headers (`formatTableCsv`,
/// RC-TABLE-16.2). Each cell is the column's [`TableColumn::export_text`], else its value as
/// plain text; drawn content is never read, and the rows and columns are only read.
///
/// # Errors
///
/// [`InvalidDelimiter`] when the delimiter is a quote or a line break.
pub fn format_table_csv<T>(
    rows: &[T],
    columns: &[TableColumn<'_, T>],
    options: CsvOptions,
) -> Result<String, InvalidDelimiter> {
    let header: Vec<String> = columns.iter().map(|column| column.header.clone()).collect();
    let mut lines = vec![header];
    lines.extend(rows.iter().map(|row| {
        columns
            .iter()
            .map(|column| match &column.export_text {
                Some(export) => export(row),
                None => plain_text(&(column.value)(row)),
            })
            .collect::<Vec<_>>()
    }));
    format_csv(&lines, options)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(cells: &[&[&str]]) -> Vec<Vec<String>> {
        cells
            .iter()
            .map(|row| row.iter().map(|cell| (*cell).to_owned()).collect())
            .collect()
    }

    #[test]
    fn quotes_cells_that_need_it_and_joins_with_windows_breaks() {
        // RC-TABLE-16.1
        let text = format_csv(
            &rows(&[&["a,b", "say \"hi\"", "two\nlines"], &["plain", "", "x"]]),
            CsvOptions::default(),
        );
        assert_eq!(
            text.as_deref(),
            Ok("\"a,b\",\"say \"\"hi\"\"\",\"two\nlines\"\r\nplain,,x")
        );
    }

    #[test]
    fn guards_formulas_but_not_plain_numbers() {
        // RC-TABLE-16.1
        let cells = rows(&[&["=SUM(A1)", "-12.5", "+3", "@who", "-x", ".5", "-."]]);
        assert_eq!(
            format_csv(&cells, CsvOptions::default()).as_deref(),
            Ok("'=SUM(A1),-12.5,+3,'@who,'-x,.5,'-.")
        );
        let options = CsvOptions {
            escape_formulas: false,
            ..CsvOptions::default()
        };
        assert_eq!(
            format_csv(&rows(&[&["=1+1"]]), options).as_deref(),
            Ok("=1+1")
        );
    }

    #[test]
    fn takes_any_delimiter_but_a_quote_or_a_line_break() {
        // RC-TABLE-16.1
        let options = |delimiter| CsvOptions {
            delimiter,
            ..CsvOptions::default()
        };
        assert_eq!(
            format_csv(&rows(&[&["a;b", "c"]]), options(';')).as_deref(),
            Ok("\"a;b\";c")
        );
        assert_eq!(
            format_csv(&rows(&[&["a"]]), options('"')),
            Err(InvalidDelimiter('"'))
        );
        assert_eq!(
            format_csv(&rows(&[&["a"]]), options('\n')),
            Err(InvalidDelimiter('\n'))
        );
    }

    #[test]
    fn values_are_plain_text() {
        // RC-TABLE-16.2
        assert_eq!(plain_text(&CellValue::Number(180.0)), "180");
        assert_eq!(plain_text(&CellValue::Number(-0.0)), "0");
        assert_eq!(plain_text(&CellValue::Number(-0.25)), "-0.25");
        assert_eq!(plain_text(&CellValue::Number(f64::INFINITY)), "Infinity");
        assert_eq!(plain_text(&CellValue::Bool(false)), "false");
        assert_eq!(
            plain_text(&CellValue::Date(crate::Date::new(2024, 9, 13).unwrap())),
            "2024-09-13"
        );
        assert_eq!(plain_text(&CellValue::Empty), "");
    }
}
