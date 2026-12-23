//! The edits that keep a source's indentation: Enter, Tab, Shift+Tab, Backspace in the leading
//! spaces and a closing bracket on a blank indented line (RC-CODE-EDITOR-6.2 and 6.3). Each
//! returns an [`Edit`] to apply. Everything works in bytes on char boundaries.
//!
//! # Source
//!
//! Brought in from the crate `alumina-code` 0.1.1 (MIT OR Apache-2.0), `src/indent.rs`, lines
//! 1 to 396, with its tests from lines 398 to 583; the crate is no longer a dependency. Each
//! item names the lines it comes from. Changed here: byte ranges read through [`part`] where
//! the crate slices, the tab unit of indentation and the serde support are left out because the
//! editor indents with spaces, and [`Edit::apply`] leaves a text it does not fit untouched where
//! the crate panics. `THIRD-PARTY.md` lists this file and says how to bring it up to date.

use std::ops::Range;
use std::slice::SliceIndex;

/// The bytes `range` of `source`, empty where the range is off a char boundary or past the end.
fn part<R: SliceIndex<str, Output = str>>(source: &str, range: R) -> &str {
    source.get(range).unwrap_or_default()
}

/// The unit of indentation: this many spaces per level, 0 taken as 1 (alumina-code lines 9 to
/// 46, of which only the spaces are kept).
///
/// Columns are counted in chars, a tab in the text as 4, which is how wide egui draws one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Indent(pub(crate) u8);

impl Indent {
    /// One level, as text.
    fn unit(self) -> String {
        " ".repeat(self.width())
    }

    /// The width of a level in columns, for stepping back to a multiple of it.
    fn width(self) -> usize {
        usize::from(self.0.max(1))
    }
}

/// How wide a tab is, in columns (alumina-code line 49).
const TAB: usize = 4;

/// One change to a source: replace a range, then select a range of the result (alumina-code
/// lines 51 to 71).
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
    /// Applies the replacement to `text`, the source the edit was made from. A text the range
    /// does not fit (out of bounds or off a char boundary) stays as it is.
    pub(crate) fn apply(&self, text: &mut String) {
        if text.get(self.replace.clone()).is_some() {
            text.replace_range(self.replace.clone(), &self.with);
        }
    }
}

fn is_blank(c: char) -> bool {
    c == ' ' || c == '\t'
}

/// The columns `text` takes.
fn columns(text: &str) -> usize {
    text.chars().map(|c| if c == '\t' { TAB } else { 1 }).sum()
}

/// The line break the source's first line ends with, `\n` if it has none (alumina-code lines
/// 77 to 83).
fn line_break(source: &str) -> &'static str {
    match source.find('\n') {
        Some(i) if part(source, ..i).ends_with('\r') => "\r\n",
        _ => "\n",
    }
}

/// The byte where the line holding `at` starts (alumina-code lines 85 to 88).
fn line_start(source: &str, at: usize) -> usize {
    part(source, ..at).rfind('\n').map_or(0, |i| i + 1)
}

/// Enter with `selection` selected: the edit that replaces it by a line break and the
/// indentation of its line, one level in after an opener, and with a closer after it (a
/// matching one) moved to a line of its own. A selection out of range, reversed or off a
/// char boundary is clamped (alumina-code lines 90 to 135).
pub(crate) fn newline(source: &str, selection: Range<usize>, indent: Indent) -> Edit {
    let sel = clamp(source, selection);
    let start = line_start(source, sel.start);
    let before = part(source, start..sel.start);
    let base: String = before.chars().take_while(|&c| is_blank(c)).collect();
    let br = line_break(source);

    let opener = before.trim_end_matches(is_blank).chars().next_back();
    let closer = match opener {
        Some('{') => Some('}'),
        Some('[') => Some(']'),
        Some('(') => Some(')'),
        _ => None,
    };
    let after = part(source, sel.end..);
    let rest = after.trim_start_matches(is_blank);
    let skipped = after.len() - rest.len();

    let mut with = String::from(br);
    with.push_str(&base);
    let Some(closer) = closer else {
        let cursor = sel.start + with.len();
        return Edit {
            replace: sel,
            with,
            selection: cursor..cursor,
        };
    };
    with.push_str(&indent.unit());
    let cursor = sel.start + with.len();
    let mut end = sel.end;
    if rest.starts_with(closer) {
        with.push_str(br);
        with.push_str(&base);
        end += skipped;
    }
    Edit {
        replace: sel.start..end,
        with,
        selection: cursor..cursor,
    }
}

/// A closing bracket (`}`, `]` or `)`) typed at `selection`: when nothing is selected and
/// everything before the cursor on its line is a level or more of spaces and tabs, the edit
/// that takes one level off the end of it before the bracket goes in. `None` otherwise, and
/// the editor lets egui type it (alumina-code lines 137 to 175).
pub(crate) fn close(
    source: &str,
    selection: Range<usize>,
    closer: char,
    indent: Indent,
) -> Option<Edit> {
    if !matches!(closer, '}' | ']' | ')') {
        return None;
    }
    let sel = clamp(source, selection);
    if sel.start != sel.end {
        return None;
    }
    let cursor = sel.start;
    let start = line_start(source, cursor);
    let before = part(source, start..cursor);
    if before.is_empty() || !before.chars().all(is_blank) {
        return None;
    }
    let column = columns(before);
    if column < indent.width() {
        return None;
    }
    let removed = if before.ends_with('\t') {
        1
    } else {
        let spaces = before.len() - before.trim_end_matches(' ').len();
        let previous = (column - 1) / indent.width() * indent.width();
        spaces.min(column - previous)
    };
    let from = cursor - removed;
    Some(Edit {
        replace: from..cursor,
        with: closer.to_string(),
        selection: from + 1..from + 1,
    })
}

/// One line of the source: where it starts, where its text ends (before a `\r`) and where
/// the line ends (before its `\n`) (alumina-code lines 177 to 183).
struct Line {
    start: usize,
    text_end: usize,
    end: usize,
}

impl Line {
    /// The line's text, without its break.
    fn text<'s>(&self, source: &'s str) -> &'s str {
        part(source, self.start..self.text_end)
    }
}

/// The lines the selection touches: from the line of its start to the line of its end,
/// leaving out the line of the end when that is at its start and the selection is not empty.
/// There is always one (alumina-code lines 185 to 217).
fn touched_lines(source: &str, sel: &Range<usize>) -> Vec<Line> {
    let first = line_start(source, sel.start);
    let at_start = sel.end > sel.start && part(source, ..sel.end).ends_with('\n');
    let last = if at_start {
        line_start(source, sel.end - 1)
    } else {
        line_start(source, sel.end)
    };
    let mut lines = Vec::new();
    let mut start = first;
    loop {
        let end = part(source, start..)
            .find('\n')
            .map_or(source.len(), |i| start + i);
        let text_end = if part(source, start..end).ends_with('\r') {
            end - 1
        } else {
            end
        };
        lines.push(Line {
            start,
            text_end,
            end,
        });
        if start >= last {
            break;
        }
        start = end + 1;
    }
    lines
}

/// The touched lines joined again with their breaks, each line's new start and text given by
/// `text_of`.
fn rejoined<'s>(
    source: &'s str,
    lines: &[Line],
    mut text_of: impl FnMut(usize, &Line) -> (&'s str, &'s str),
) -> String {
    let mut with = String::new();
    let mut previous: Option<&Line> = None;
    for (i, line) in lines.iter().enumerate() {
        if let Some(previous) = previous {
            with.push_str(part(source, previous.text_end..line.start));
        }
        let (lead, text) = text_of(i, line);
        with.push_str(lead);
        with.push_str(text);
        previous = Some(line);
    }
    if let Some(last) = previous {
        with.push_str(part(source, last.text_end..last.end));
    }
    with
}

/// Tab with `selection` selected: within one line, the spaces up to the next stop replace the
/// selection; when the selection contains a line break, each line it touches that is not
/// blank goes a level in, even if it touches only one. `None` when there is nothing to
/// indent (alumina-code lines 219 to 278).
pub(crate) fn indent(source: &str, selection: Range<usize>, indent: Indent) -> Option<Edit> {
    let sel = clamp(source, selection);
    let lines = touched_lines(source, &sel);
    let (first, last) = (lines.first()?, lines.last()?);
    if lines.len() == 1 && !part(source, sel.clone()).contains('\n') {
        let column = columns(part(source, first.start..sel.start));
        let with = " ".repeat(indent.width() - column % indent.width());
        let cursor = sel.start + with.len();
        return Some(Edit {
            replace: sel,
            with,
            selection: cursor..cursor,
        });
    }
    let unit = indent.unit();
    let indented: Vec<bool> = lines
        .iter()
        .map(|l| !l.text(source).chars().all(is_blank))
        .collect();
    if !indented.contains(&true) {
        return None;
    }
    let with = rejoined(source, &lines, |i, line| {
        let go = indented.get(i).copied().unwrap_or(false);
        (if go { unit.as_str() } else { "" }, line.text(source))
    });
    let shift = |p: usize| {
        let added = lines
            .iter()
            .zip(&indented)
            .filter(|(l, go)| **go && l.start < p)
            .count()
            * unit.len();
        p + added
    };
    Some(Edit {
        replace: first.start..last.end,
        with,
        selection: shift(sel.start)..shift(sel.end),
    })
}

/// How many bytes of indentation Shift+Tab takes off a line with this text (alumina-code lines
/// 280 to 287).
fn outdent_len(text: &str, indent: Indent) -> usize {
    if text.starts_with('\t') {
        return 1;
    }
    let spaces = text.len() - text.trim_start_matches(' ').len();
    spaces.min(indent.width())
}

/// Shift+Tab with `selection` selected: the edit that takes a level off the start of each
/// line it touches. `None` when none of them has indentation (alumina-code lines 289 to 333).
pub(crate) fn outdent(source: &str, selection: Range<usize>, indent: Indent) -> Option<Edit> {
    let sel = clamp(source, selection);
    let lines = touched_lines(source, &sel);
    let (first, last) = (lines.first()?, lines.last()?);
    let removed: Vec<usize> = lines
        .iter()
        .map(|l| outdent_len(l.text(source), indent))
        .collect();
    if removed.iter().all(|&r| r == 0) {
        return None;
    }
    let shift = |p: usize| {
        let mut p_new = p;
        for (l, &r) in lines.iter().zip(&removed) {
            if l.start < p {
                p_new -= r.min(p - l.start);
            }
        }
        p_new
    };
    let selection = shift(sel.start)..shift(sel.end);
    if let ([_], [only]) = (lines.as_slice(), removed.as_slice()) {
        return Some(Edit {
            replace: first.start..first.start + only,
            with: String::new(),
            selection,
        });
    }
    let with = rejoined(source, &lines, |i, line| {
        let r = removed.get(i).copied().unwrap_or(0);
        ("", part(source, line.start + r..line.text_end))
    });
    Some(Edit {
        replace: first.start..last.end,
        with,
        selection,
    })
}

/// Backspace with a cursor in the spaces that start its line: the edit that takes it back
/// to the previous multiple of the level's width. `None` otherwise, and the editor lets egui
/// delete (alumina-code lines 335 to 361).
pub(crate) fn backspace(source: &str, selection: Range<usize>, indent: Indent) -> Option<Edit> {
    let sel = clamp(source, selection);
    if sel.start != sel.end {
        return None;
    }
    let cursor = sel.start;
    let before = part(source, line_start(source, cursor)..cursor);
    if before.is_empty() || !before.chars().all(|c| c == ' ') {
        return None;
    }
    let width = indent.width();
    let back = match before.len() % width {
        0 => width,
        n => n,
    };
    Some(Edit {
        replace: cursor - back..cursor,
        with: String::new(),
        selection: cursor - back..cursor - back,
    })
}

/// Sort, clamp to the text, move onto char boundaries (outwards) and out from between the
/// `\r` and `\n` of a CRLF break, where egui puts the cursor at the end of a line
/// (alumina-code lines 363 to 386).
fn clamp(source: &str, sel: Range<usize>) -> Range<usize> {
    let (a, b) = if sel.start <= sel.end {
        (sel.start, sel.end)
    } else {
        (sel.end, sel.start)
    };
    let mut a = a.min(source.len());
    let mut b = b.min(source.len());
    let point = a == b;
    while !source.is_char_boundary(a) {
        a -= 1;
    }
    if point {
        // A point stays a point.
        let a = out_of_crlf(source, a);
        return a..a;
    }
    while !source.is_char_boundary(b) {
        b += 1;
    }
    out_of_crlf(source, a)..out_of_crlf(source, b)
}

/// `p`, or the start of the CRLF break it is inside (alumina-code lines 388 to 396).
fn out_of_crlf(source: &str, p: usize) -> usize {
    let bytes = source.as_bytes();
    if p > 0 && bytes.get(p - 1) == Some(&b'\r') && bytes.get(p) == Some(&b'\n') {
        p - 1
    } else {
        p
    }
}

/// The tests of alumina-code 0.1.1 (`src/indent.rs`, lines 398 to 583), without those of the
/// tab unit and of serde.
#[cfg(test)]
mod tests {
    use super::*;

    const S4: Indent = Indent(4);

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
    fn a_cursor_inside_a_crlf_break_is_before_it() {
        assert_eq!(newline("a {\r\n}", 4..4, S4), newline("a {\r\n}", 3..3, S4));
        assert_eq!(newline("a {\r\n}", 4..4, S4), ed(3..3, "\r\n    ", 9..9));
        assert_eq!(
            close("{\r\n    \r\n", 7..7, '}', S4),
            Some(ed(3..7, "}", 4..4))
        );
    }

    #[test]
    fn enter_matches_crlf() {
        assert_eq!(newline("x\r\n  y", 6..6, S4), ed(6..6, "\r\n  ", 10..10));
        assert_eq!(
            newline("a {}\r\n", 3..3, S4),
            ed(3..3, "\r\n    \r\n", 9..9)
        );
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
        assert_eq!(close("    ", 4..4, 'x', S4), None);
        // Less than a level of indentation.
        assert_eq!(close(" ", 1..1, '}', S4), None);
        assert_eq!(close("  ", 2..2, '}', S4), None);
    }
    #[test]
    fn spaces_zero_is_one() {
        assert_eq!(close("  ", 2..2, '}', Indent(0)), Some(ed(1..2, "}", 2..2)));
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
            indent("a\n  \nb", 0..6, Indent(1)),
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
    fn tab_over_crlf_lines() {
        assert_eq!(
            indent("a\r\nb", 0..4, S4),
            Some(ed(0..4, "    a\r\n    b", 0..12))
        );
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
        assert_eq!(
            backspace("a\n      ", 8..8, Indent(2)),
            Some(ed(6..8, "", 6..6))
        );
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
