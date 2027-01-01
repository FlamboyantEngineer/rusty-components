//! The edits that keep a source's indentation: Enter, Tab, Shift+Tab, Backspace in the leading
//! spaces and a closing bracket on a blank indented line (RC-CODE-EDITOR-6.2 and 6.3). Each
//! returns an [`Edit`] to apply. A source is LF text, a selection a sorted byte range on char
//! boundaries, and a level 1 or more spaces or a tab.
//!
//! After `src/indent.rs` of the crate `alumina-code` 0.1.1 (MIT OR Apache-2.0), reduced to LF text
//! and extended by tab characters as a level; `THIRD-PARTY.md` lists this file.

use crate::common::part::str_part;
use std::ops::Range;

/// How wide a tab is, in columns, as egui draws one.
const TAB: usize = 4;

/// One level of indentation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Level {
    /// The columns it takes.
    columns: usize,
    /// It is a tab character rather than spaces.
    tab: bool,
}

impl Level {
    /// A tab character.
    pub(crate) const TAB: Self = Self {
        columns: TAB,
        tab: true,
    };

    /// What moves text from `column` to the next stop.
    fn to_stop(self, column: usize) -> String {
        if self.tab {
            "\t".to_owned()
        } else {
            " ".repeat(self.columns - column % self.columns)
        }
    }
}

impl From<usize> for Level {
    fn from(spaces: usize) -> Self {
        Self {
            columns: spaces.clamp(1, 10),
            tab: false,
        }
    }
}

/// One change to a source: replace a range, then select a range of the result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Edit {
    /// The bytes of the source to replace.
    pub(crate) replace: Range<usize>,
    /// What goes in their place.
    pub(crate) with: String,
    /// The selection afterwards, in the edited text.
    pub(crate) selection: Range<usize>,
}

impl Edit {
    /// Applies the replacement to `text`; a text the range does not fit stays as it is.
    pub(crate) fn apply(&self, text: &mut String) {
        if text.get(self.replace.clone()).is_some() {
            text.replace_range(self.replace.clone(), &self.with);
        }
    }
}

fn is_blank(c: char) -> bool {
    c == ' ' || c == '\t'
}

/// The bytes `range` of `source`, empty where it does not fit.
fn part(source: &str, range: Range<usize>) -> &str {
    str_part(source, range)
}

/// The columns `text` takes.
fn columns(text: &str) -> usize {
    text.chars().map(|c| if c == '\t' { TAB } else { 1 }).sum()
}

/// The byte where the line holding `at` starts.
fn line_start(source: &str, at: usize) -> usize {
    part(source, 0..at).rfind('\n').map_or(0, |i| i + 1)
}

/// Enter: a line break and the line's indentation, one level in after an opener, with a matching
/// closer after the caret on a line of its own.
pub(crate) fn newline(source: &str, sel: Range<usize>, level: impl Into<Level>) -> Edit {
    let before = part(source, line_start(source, sel.start)..sel.start);
    let base = part(
        before,
        0..before.len() - before.trim_start_matches(is_blank).len(),
    );
    let closer = match before.trim_end_matches(is_blank).chars().next_back() {
        Some('{') => Some('}'),
        Some('[') => Some(']'),
        Some('(') => Some(')'),
        _ => None,
    };
    let mut with = format!("\n{base}");
    if closer.is_some() {
        with.push_str(&level.into().to_stop(0));
    }
    let caret = sel.start + with.len();
    let after = part(source, sel.end..source.len());
    let rest = after.trim_start_matches(is_blank);
    let mut end = sel.end;
    if closer.is_some_and(|closer| rest.starts_with(closer)) {
        with.push('\n');
        with.push_str(base);
        end += after.len() - rest.len();
    }
    Edit {
        replace: sel.start..end,
        with,
        selection: caret..caret,
    }
}

/// A closing bracket typed on a line of a level or more of blanks takes a level off first.
pub(crate) fn close(
    source: &str,
    sel: Range<usize>,
    closer: char,
    level: impl Into<Level>,
) -> Option<Edit> {
    let level = level.into().columns;
    let before = part(source, line_start(source, sel.start)..sel.start);
    let column = columns(before);
    if !sel.is_empty() || column < level || !before.chars().all(is_blank) {
        return None;
    }
    let removed = if before.ends_with('\t') {
        1
    } else {
        let spaces = before.len() - before.trim_end_matches(' ').len();
        spaces.min(column - (column - 1) / level * level)
    };
    let from = sel.start - removed;
    Some(Edit {
        replace: from..sel.start,
        with: closer.to_string(),
        selection: from + 1..from + 1,
    })
}

/// Rewrites the lines the selection touches: `change` answers how many bytes a line loses at its
/// start and whether it gains `level` there. `None` when no line changes.
fn shift_lines(
    source: &str,
    sel: &Range<usize>,
    level: Level,
    change: impl Fn(&str) -> (usize, bool),
) -> Option<Edit> {
    let unit = level.to_stop(0);
    // A selection that ends at a line's start leaves that line out.
    let last = if part(source, sel.clone()).ends_with('\n') {
        sel.end - 1
    } else {
        sel.end
    };
    let from = line_start(source, sel.start);
    let to = part(source, last..source.len())
        .find('\n')
        .map_or(source.len(), |i| last + i);
    let (mut with, mut selection, mut start) = (String::new(), sel.clone(), from);
    for line in part(source, from..to).split_inclusive('\n') {
        let (loses, gains) = change(line);
        let gains = if gains { unit.as_str() } else { "" };
        with.push_str(gains);
        with.push_str(part(line, loses..line.len()));
        let moved = |p: usize, new: usize| {
            if start < p {
                new + gains.len() - loses.min(p - start)
            } else {
                new
            }
        };
        selection = moved(sel.start, selection.start)..moved(sel.end, selection.end);
        start += line.len();
    }
    (with != part(source, from..to)).then_some(Edit {
        replace: from..to,
        with,
        selection,
    })
}

/// Tab: a tab, or spaces to the next stop, or every line that is not blank a level in when the selection
/// holds a line break.
pub(crate) fn indent(source: &str, sel: Range<usize>, level: impl Into<Level>) -> Option<Edit> {
    let level = level.into();
    if part(source, sel.clone()).contains('\n') {
        return shift_lines(source, &sel, level, |line| {
            let blank = line.trim_end_matches('\n').chars().all(is_blank);
            (0, !blank)
        });
    }
    let column = columns(part(source, line_start(source, sel.start)..sel.start));
    let with = level.to_stop(column);
    let caret = sel.start + with.len();
    Some(Edit {
        replace: sel,
        with,
        selection: caret..caret,
    })
}

/// Shift+Tab: a tab or up to a level of spaces off each line the selection touches.
pub(crate) fn outdent(source: &str, sel: Range<usize>, level: impl Into<Level>) -> Option<Edit> {
    let level = level.into();
    let found = shift_lines(source, &sel, level, |line| {
        let spaces = line.len() - line.trim_start_matches(' ').len();
        let loses = if line.starts_with('\t') {
            1
        } else {
            spaces.min(level.columns)
        };
        (loses, false)
    })?;
    if part(source, found.replace.clone()).contains('\n') {
        return Some(found);
    }
    // In one line only its indentation goes.
    let from = found.replace.start;
    Some(Edit {
        replace: from..found.replace.end - found.with.len(),
        with: String::new(),
        ..found
    })
}

/// Backspace in the spaces that start a line steps back to the previous stop.
pub(crate) fn backspace(source: &str, sel: Range<usize>, level: impl Into<Level>) -> Option<Edit> {
    let level = level.into().columns;
    let before = part(source, line_start(source, sel.start)..sel.start);
    if !sel.is_empty() || before.is_empty() || !before.chars().all(|c| c == ' ') {
        return None;
    }
    let from = sel.start - ((before.len() - 1) % level + 1);
    Some(Edit {
        replace: from..sel.start,
        with: String::new(),
        selection: from..from,
    })
}

/// The tests of alumina-code 0.1.1 (`src/indent.rs`, lines 398 to 583), without those of the
/// tab unit, of serde, of CRLF text and of a level of no spaces.
#[cfg(test)]
mod tests {
    use super::*;

    const S4: usize = 4;

    fn ed(r: Range<usize>, w: &str, s: Range<usize>) -> Edit {
        Edit {
            replace: r,
            with: w.to_owned(),
            selection: s,
        }
    }

    #[test]
    fn enter_keeps_the_indentation() {
        assert_eq!(
            newline("    let x = 1;", 14..14, S4),
            ed(14..14, "\n    ", 19..19)
        );
    }
    #[test]
    fn enter_inside_the_indentation_keeps_what_is_before_the_cursor() {
        assert_eq!(newline("        x", 4..4, S4), ed(4..4, "\n    ", 9..9));
    }
    #[test]
    fn enter_after_an_opener_goes_in() {
        assert_eq!(newline("fn a() {", 8..8, S4), ed(8..8, "\n    ", 13..13));
        // Spaces after the opener.
        assert_eq!(newline("  x(  ", 6..6, S4), ed(6..6, "\n      ", 13..13));
    }
    #[test]
    fn enter_between_brackets_puts_the_closer_on_its_own_line() {
        assert_eq!(newline("a {}", 3..3, S4), ed(3..3, "\n    \n", 8..8));
        // The spaces between the cursor and the closer go.
        assert_eq!(
            newline("  x(  )", 4..4, S4),
            ed(4..6, "\n      \n  ", 11..11)
        );
        // Not a pair: only the level in.
        assert_eq!(newline("a {)", 3..3, S4), ed(3..3, "\n    ", 8..8));
    }
    #[test]
    fn enter_replaces_the_selection() {
        assert_eq!(newline("ab cd", 2..3, S4), ed(2..3, "\n", 3..3));
    }
    #[test]
    fn enter_counts_bytes_in_japanese() {
        // 10 bytes.
        let s = "  日本 {";
        assert_eq!(newline(s, 10..10, S4), ed(10..10, "\n      ", 17..17));
    }

    #[test]
    fn a_closer_on_a_blank_indented_line_comes_out_a_level() {
        assert_eq!(close("        ", 8..8, '}', S4), Some(ed(4..8, "}", 5..5)));
        // Back to a multiple of 4.
        assert_eq!(close("      ", 6..6, ']', S4), Some(ed(4..6, "]", 5..5)));
        // A tab at the end goes.
        assert_eq!(close("  \t", 3..3, '}', S4), Some(ed(2..3, "}", 3..3)));
        assert_eq!(close("x\n    ", 6..6, '}', S4), Some(ed(2..6, "}", 3..3)));
    }
    #[test]
    fn a_closer_elsewhere_is_typed_by_egui() {
        assert_eq!(close("  x", 3..3, '}', S4), None);
        assert_eq!(close("", 0..0, '}', S4), None);
        assert_eq!(close("    ", 0..4, '}', S4), None);
        // Less than a level of indentation.
        assert_eq!(close(" ", 1..1, '}', S4), None);
        assert_eq!(close("  ", 2..2, '}', S4), None);
    }
    #[test]
    fn tab_inserts_up_to_the_next_stop() {
        assert_eq!(indent("ab", 1..1, S4), Some(ed(1..1, "   ", 4..4)));
        assert_eq!(indent("ab", 0..0, S4), Some(ed(0..0, "    ", 4..4)));
        assert_eq!(indent("日本", 6..6, S4), Some(ed(6..6, "  ", 8..8)));
        // Column 5.
        assert_eq!(indent("\tx", 2..2, S4), Some(ed(2..2, "   ", 5..5)));
        assert_eq!(indent("abc", 1..2, S4), Some(ed(1..2, "   ", 4..4)));
    }
    #[test]
    fn tab_over_lines_indents_each_but_the_blank() {
        assert_eq!(
            indent("a\nb\n\nc", 0..6, S4),
            Some(ed(0..6, "    a\n    b\n\n    c", 0..18))
        );
        assert_eq!(
            indent("a\n  \nb", 0..6, 1),
            Some(ed(0..6, " a\n  \n b", 0..8))
        );
    }
    #[test]
    fn tab_leaves_a_line_the_selection_only_reaches() {
        assert_eq!(
            indent("a\nb\nc", 0..4, S4),
            Some(ed(0..3, "    a\n    b", 0..12))
        );
        assert_eq!(
            indent("a\nb\nc", 1..4, S4),
            Some(ed(0..3, "    a\n    b", 5..12))
        );
    }
    #[test]
    fn tab_over_a_whole_line_selection_indents_it() {
        assert_eq!(indent("a\n", 0..2, S4), Some(ed(0..1, "    a", 0..6)));
        assert_eq!(indent("a\nb", 1..2, S4), Some(ed(0..1, "    a", 5..6)));
    }
    #[test]
    fn tab_over_blank_lines_only_does_nothing() {
        assert_eq!(indent("\n\n", 0..2, S4), None);
    }
    #[test]
    fn shift_tab_takes_a_level_off_each_line() {
        assert_eq!(outdent("    a", 5..5, S4), Some(ed(0..4, "", 1..1)));
        assert_eq!(outdent("  a", 3..3, S4), Some(ed(0..2, "", 1..1)));
        assert_eq!(outdent("      a", 7..7, S4), Some(ed(0..4, "", 3..3)));
        assert_eq!(outdent("\ta", 2..2, S4), Some(ed(0..1, "", 1..1)));
        // Inside the indent.
        assert_eq!(outdent("    a", 2..2, S4), Some(ed(0..4, "", 0..0)));
        assert_eq!(outdent("    a\n", 0..6, S4), Some(ed(0..4, "", 0..2)));
        assert_eq!(
            outdent("    a\n  b\nc", 0..11, S4),
            Some(ed(0..11, "a\nb\nc", 0..5))
        );
        assert_eq!(
            outdent("  日本\n  x", 2..11, S4),
            Some(ed(0..12, "日本\nx", 0..7))
        );
    }
    #[test]
    fn shift_tab_on_unindented_lines_does_nothing() {
        assert_eq!(outdent("a\nb", 0..3, S4), None);
    }
    #[test]
    fn backspace_in_the_indentation_takes_a_level() {
        assert_eq!(backspace("        ", 8..8, S4), Some(ed(4..8, "", 4..4)));
        assert_eq!(backspace("      x", 6..6, S4), Some(ed(4..6, "", 4..4)));
        assert_eq!(backspace("    x", 4..4, S4), Some(ed(0..4, "", 0..0)));
        assert_eq!(backspace(" ", 1..1, S4), Some(ed(0..1, "", 0..0)));
        assert_eq!(backspace("a\n      ", 8..8, 2), Some(ed(6..8, "", 6..6)));
    }
    #[test]
    fn backspace_elsewhere_is_egui_s() {
        assert_eq!(backspace("  a  ", 5..5, S4), None);
        assert_eq!(backspace("\t  ", 3..3, S4), None);
        assert_eq!(backspace("    ", 0..4, S4), None);
        assert_eq!(backspace("    ", 0..0, S4), None);
    }
    #[test]
    fn an_edit_that_does_not_fit_leaves_the_text() {
        let mut text = String::from("日本");
        ed(1..2, "x", 0..0).apply(&mut text);
        ed(4..9, "x", 0..0).apply(&mut text);
        assert_eq!(text, "日本");
        ed(3..6, "x", 0..0).apply(&mut text);
        assert_eq!(text, "日x");
    }
}
