//! Diagnostics (RC-CODE-EDITOR-3): what a caller reports about the source, the ranges they mark,
//! their wavy underlines and the order F8 steps through them (`code-ranges.ts`).

use std::{collections::HashMap, ops::Range};

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2};

use crate::Severity;
use crate::common::sort::OrderOnce as _;

/// A problem in the source, as the caller reports it (`CodeDiagnostic`). Lines are numbered as
/// the gutter numbers them (from `first_line_number`); columns count characters from 1.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CodeDiagnostic {
    /// The line it is on.
    pub line: usize,
    /// The column it starts at; without one it marks the line's text without its indentation.
    pub column: Option<usize>,
    /// The line it ends on; `line` by default.
    pub end_line: Option<usize>,
    /// The column it ends before; without one it marks the word at `column`.
    pub end_column: Option<usize>,
    /// What it says.
    pub message: String,
    /// How serious it is: an error by default.
    pub severity: Severity,
}

impl CodeDiagnostic {
    /// An error on `line`.
    pub fn error(line: usize, message: impl Into<String>) -> Self {
        Self {
            line,
            column: None,
            end_line: None,
            end_column: None,
            message: message.into(),
            severity: Severity::Error,
        }
    }

    /// A warning on `line`.
    pub fn warning(line: usize, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Warning,
            ..Self::error(line, message)
        }
    }

    /// Starts it at `column`.
    #[must_use]
    pub fn column(mut self, column: usize) -> Self {
        self.column = Some(column);
        self
    }

    /// Ends it before `column` of `line`.
    #[must_use]
    pub fn end(mut self, line: usize, column: usize) -> Self {
        self.end_line = Some(line);
        self.end_column = Some(column);
        self
    }

    /// How the list reads it: `line:column message`, or `line message`.
    pub fn text(&self) -> String {
        match self.column {
            Some(column) => format!("{}:{column} {}", self.line, self.message),
            None => format!("{} {}", self.line, self.message),
        }
    }
}

/// A range of the source a diagnostic marks, in bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Mark {
    pub range: Range<usize>,
    /// The same range in characters.
    pub chars: Range<usize>,
    pub severity: Severity,
    /// The diagnostic's index.
    pub index: usize,
}

/// The byte ranges of the source's lines, without their line breaks.
pub(crate) fn line_ranges(source: &str) -> Vec<Range<usize>> {
    let mut lines = Vec::new();
    let mut start = 0;
    for (at, _) in source.match_indices('\n') {
        lines.push(start..at);
        start = at + 1;
    }
    lines.push(start..source.len());
    lines
}

/// The byte of `column` (from 1) on `line`, at most its end.
fn column_byte(source: &str, line: &Range<usize>, column: usize) -> usize {
    source
        .get(line.clone())
        .unwrap_or_default()
        .char_indices()
        .nth(column.saturating_sub(1))
        .map_or(line.end, |(at, _)| line.start + at)
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// The ranges the diagnostics mark (RC-CODE-EDITOR-3.4), in source order: from `column` to
/// `end_line`/`end_column`; else the word at `column` (at least one character, the one before the
/// line's end when the column is past it); else the line's text without its indentation. A
/// diagnostic naming a line outside the source marks nothing.
pub(crate) fn marks(source: &str, diagnostics: &[CodeDiagnostic], first_line: usize) -> Vec<Mark> {
    let lines = line_ranges(source);
    let line_of = |number: usize| {
        number
            .checked_sub(first_line)
            .and_then(|index| lines.get(index))
    };
    let mut marks: Vec<Mark> = diagnostics
        .iter()
        .enumerate()
        .filter_map(|(index, diagnostic)| {
            let line = line_of(diagnostic.line)?;
            let range = match (diagnostic.column, diagnostic.end_column) {
                (Some(column), Some(end_column)) => {
                    let start = column_byte(source, line, column);
                    let end_line =
                        line_of(diagnostic.end_line.unwrap_or(diagnostic.line)).unwrap_or(line);
                    let end = column_byte(source, end_line, end_column);
                    start..end.max(start)
                }
                (Some(column), None) => {
                    let text = source.get(line.clone()).unwrap_or_default();
                    let mut start = column_byte(source, line, column);
                    if start >= line.end {
                        // Past the end: the character before it.
                        start = text
                            .char_indices()
                            .next_back()
                            .map_or(line.end, |(at, _)| line.start + at);
                    }
                    let at_word = source
                        .get(start..line.end)
                        .unwrap_or_default()
                        .chars()
                        .next()
                        .is_some_and(is_word);
                    if at_word {
                        let begin = source
                            .get(line.start..start)
                            .unwrap_or_default()
                            .char_indices()
                            .rev()
                            .take_while(|(_, c)| is_word(*c))
                            .last()
                            .map_or(start, |(at, _)| line.start + at);
                        let end = source
                            .get(start..line.end)
                            .unwrap_or_default()
                            .char_indices()
                            .find(|(_, c)| !is_word(*c))
                            .map_or(line.end, |(at, _)| start + at);
                        begin..end
                    } else {
                        let len = source
                            .get(start..line.end)
                            .unwrap_or_default()
                            .chars()
                            .next()
                            .map_or(0, char::len_utf8);
                        start..start + len
                    }
                }
                (None, _) => {
                    let text = source.get(line.clone()).unwrap_or_default();
                    let indent = text.len() - text.trim_start().len();
                    line.start + indent..line.end
                }
            };
            Some(Mark {
                range,
                chars: 0..0,
                severity: diagnostic.severity,
                index,
            })
        })
        .collect();
    marks.order_by_key(|mark| (mark.range.start, mark.range.end));
    // The marks come in order, so each is counted from the one before.
    let (mut at, mut chars) = (0, 0);
    for mark in &mut marks {
        chars += source
            .get(at..mark.range.start)
            .unwrap_or_default()
            .chars()
            .count();
        at = mark.range.start;
        mark.chars = chars
            ..chars
                + source
                    .get(mark.range.clone())
                    .unwrap_or_default()
                    .chars()
                    .count();
    }
    marks
}

/// The worst severity reported on each line index of the source that has any (RC-CODE-EDITOR-3.3),
/// read once a frame, not once a line.
pub(crate) fn line_severities(
    diagnostics: &[CodeDiagnostic],
    first_line: usize,
) -> HashMap<usize, Severity> {
    let mut lines = HashMap::new();
    for diagnostic in diagnostics {
        let Some(line) = diagnostic.line.checked_sub(first_line) else {
            continue;
        };
        let worst = lines.entry(line).or_insert(diagnostic.severity);
        if diagnostic.severity == Severity::Error {
            *worst = Severity::Error;
        }
    }
    lines
}

/// The mark F8 (`forward`) or Shift+F8 selects from a selection starting at `caret`, wrapping.
pub(crate) fn step(marks: &[Mark], selection: &Range<usize>, forward: bool) -> Option<usize> {
    if marks.is_empty() {
        return None;
    }
    if forward {
        let after = marks.iter().position(|mark| {
            mark.range.start > selection.start
                || (mark.range.start == selection.start && selection.is_empty())
        });
        Some(after.unwrap_or(0))
    } else {
        let before = marks
            .iter()
            .rposition(|mark| mark.range.start < selection.start);
        Some(before.unwrap_or(marks.len() - 1))
    }
}

/// A wavy underline along the bottom of `rect` (`text-decoration: wavy underline`).
pub(crate) fn squiggle(painter: &Painter, rect: Rect, color: Color32) {
    let y = rect.bottom() - 1.5;
    let mut points: Vec<Pos2> = Vec::new();
    let mut x = rect.left();
    let mut up = false;
    while x <= rect.right() {
        points.push(pos2(x, if up { y - 1.5 } else { y }));
        up = !up;
        x += 2.0;
    }
    if points.len() == 1 {
        points.push(pos2(rect.right() + 2.0, y - 1.5));
    }
    painter.add(Shape::line(points, Stroke::new(1.0, color)));
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-CODE-EDITOR-3.3: a line takes its worst severity, whichever comes first.
    #[test]
    fn a_line_takes_its_worst_severity() {
        let warning = |line| CodeDiagnostic {
            severity: Severity::Warning,
            ..CodeDiagnostic::error(line, "w")
        };
        let error = |line| CodeDiagnostic::error(line, "e");
        let found = [
            warning(12),
            error(12),
            error(13),
            warning(13),
            warning(14),
            error(3),
        ];
        let lines = line_severities(&found, 10);
        assert_eq!(
            lines,
            HashMap::from([
                (2, Severity::Error),
                (3, Severity::Error),
                (4, Severity::Warning),
            ])
        );
    }

    fn marked(source: &str, diagnostic: CodeDiagnostic) -> String {
        let marks = marks(source, &[diagnostic], 1);
        marks
            .first()
            .map(|mark| {
                source
                    .get(mark.range.clone())
                    .unwrap_or_default()
                    .to_owned()
            })
            .unwrap_or_default()
    }

    #[test]
    fn marks_follow_the_spec() {
        let source = "let alpha = 1;\n  beta();";
        assert_eq!(
            marked(source, CodeDiagnostic::error(1, "x").column(6)),
            "alpha"
        );
        assert_eq!(
            marked(source, CodeDiagnostic::error(1, "x").column(11)),
            "="
        );
        assert_eq!(
            marked(source, CodeDiagnostic::error(1, "x").column(40)),
            ";"
        );
        assert_eq!(marked(source, CodeDiagnostic::error(2, "x")), "beta();");
        assert_eq!(
            marked(source, CodeDiagnostic::error(1, "x").column(5).end(2, 5)),
            "alpha = 1;\n  be"
        );
        assert_eq!(
            marks(source, &[CodeDiagnostic::error(9, "x")], 1),
            Vec::<Mark>::new()
        );
        assert_eq!(
            marks(source, &[CodeDiagnostic::error(41, "x")], 40).len(),
            1
        );
    }

    #[test]
    fn f8_wraps() {
        let marks = marks(
            "a b c",
            &[
                CodeDiagnostic::error(1, "x").column(1),
                CodeDiagnostic::error(1, "y").column(5),
            ],
            1,
        );
        assert_eq!(step(&marks, &(0..0), true), Some(0));
        assert_eq!(step(&marks, &(0..1), true), Some(1));
        assert_eq!(step(&marks, &(4..5), true), Some(0));
        assert_eq!(step(&marks, &(0..1), false), Some(1));
    }
}
