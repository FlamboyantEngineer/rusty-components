//! The edits a code editor makes for its keys (RC-CODE-EDITOR-6): line breaks, Tab, Shift+Tab and
//! Backspace are in `indent.rs`, brought in from alumina-code; bracket and quote pairs are
//! ui-components' own (`code-editing.ts`). Every edit works on byte offsets of LF text.

use std::ops::Range;

use egui::{Id, Ui, text_edit::TextEditState};

use super::indent::{Edit, Indent};

/// The pairs an opener starts.
fn partner(opener: char) -> Option<char> {
    match opener {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        '"' | '\'' | '`' => Some(opener),
        _ => None,
    }
}

fn is_quote(c: char) -> bool {
    matches!(c, '"' | '\'' | '`')
}

/// Whether `c` closes a bracket.
pub(crate) fn is_closer(c: char) -> bool {
    matches!(c, ')' | ']' | '}')
}

/// The indentation unit: `size` spaces (`indent`, 2 by default).
pub(crate) fn unit(size: usize) -> Indent {
    Indent(size.clamp(1, 10) as u8)
}

/// An edit that replaces `range` with `text`, then selects `selection`.
pub(crate) fn edit(range: Range<usize>, text: impl Into<String>, selection: Range<usize>) -> Edit {
    Edit {
        replace: range,
        with: text.into(),
        selection,
    }
}

/// Whether a pair goes in at a caret before `rest`: the end, white space, a closer, `,`, `;` or
/// `:` (`pairFollower`).
fn pair_follows(rest: &str) -> bool {
    rest.chars()
        .next()
        .is_none_or(|c| c.is_whitespace() || matches!(c, ')' | ']' | '}' | ',' | ';' | ':'))
}

/// Whether the text before `at` ends with a word character: a letter, a decimal digit, `_` or
/// `$`, after any combining marks (`afterWordCharacter`).
fn after_word(source: &str, at: usize) -> bool {
    let mut before = source.get(..at).unwrap_or_default().chars().rev();
    let mut c = before.next();
    while let Some(mark) = c
        && is_mark(mark)
    {
        c = before.next();
    }
    c.is_some_and(|c| c.is_alphabetic() || c.is_numeric() || c == '_' || c == '$')
}

/// Whether `c` is a combining mark.
fn is_mark(c: char) -> bool {
    use unicode_general_category::GeneralCategory as G;
    matches!(
        unicode_general_category::get_general_category(c),
        G::NonspacingMark | G::SpacingMark | G::EnclosingMark
    )
}

/// An opener or quote typed (RC-CODE-EDITOR-6.4): over a selection it wraps it; at a caret before
/// the end, space, a closer, `,`, `;` or `:` it goes in with its partner, the caret between them
/// (a quote not right after a word character). `None` lets the character in alone.
pub(crate) fn insert_pair(source: &str, selection: Range<usize>, typed: char) -> Option<Edit> {
    let closer = partner(typed)?;
    let selected = source.get(selection.clone()).unwrap_or_default();
    if selected.is_empty()
        && (!pair_follows(source.get(selection.end..).unwrap_or_default())
            || (is_quote(typed) && after_word(source, selection.start)))
    {
        return None;
    }
    let start = selection.start + typed.len_utf8();
    Some(edit(
        selection,
        format!("{typed}{selected}{closer}"),
        start..start + selected.len(),
    ))
}

/// A closer typed right before the same closer the editor inserted steps over it.
pub(crate) fn skip_closer(source: &str, caret: usize, typed: char) -> Option<Edit> {
    (source.get(caret..).unwrap_or_default().starts_with(typed)
        && (is_closer(typed) || is_quote(typed)))
    .then(|| {
        let after = caret + typed.len_utf8();
        edit(after..after, "", after..after)
    })
}

/// Backspace between an empty pair deletes both characters.
pub(crate) fn delete_pair(source: &str, selection: Range<usize>) -> Option<Edit> {
    if !selection.is_empty() || selection.start == 0 {
        return None;
    }
    let caret = selection.start;
    let before = source
        .get(..caret)
        .unwrap_or_default()
        .chars()
        .next_back()?;
    let closer = partner(before)?;
    source
        .get(caret..)
        .unwrap_or_default()
        .starts_with(closer)
        .then(|| {
            let start = caret - before.len_utf8();
            edit(start..caret + closer.len_utf8(), "", start..start)
        })
}

/// Text with CRLF and CR as LF, as a native text area reads it (RC-CODE-EDITOR-1.1).
pub(crate) fn normalize_line_breaks(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// The byte offset of char `index` in `text`; past the end, its length.
pub(crate) fn char_to_byte(text: &str, index: usize) -> usize {
    text.char_indices()
        .nth(index)
        .map_or(text.len(), |(at, _)| at)
}

/// The selection of the text area `id`, in bytes of `text`; `None` before it has one.
pub(crate) fn selection(ui: &Ui, id: Id, text: &str) -> Option<Range<usize>> {
    let range = TextEditState::load(ui.ctx(), id)?.cursor.char_range()?;
    Some(byte_range(text, &range))
}

/// The chars `range` selects, in bytes of `text`, counted from its start once.
pub(crate) fn byte_range(text: &str, range: &egui::text::CCursorRange) -> Range<usize> {
    let [start, end] = range.sorted_cursors();
    let from = char_to_byte(text, start.index.0);
    let rest = text.get(from..).unwrap_or_default();
    from..from + char_to_byte(rest, end.index.0 - start.index.0)
}

/// The char index of byte `at` in `text`; of the character it lies in when it is inside one, so an
/// offset into the text of a moment ago never ends the application (RC-CODE-EDITOR-1.11).
pub(crate) fn byte_to_char(text: &str, at: usize) -> usize {
    text.get(..text.floor_char_boundary(at))
        .unwrap_or_default()
        .chars()
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(source: &str, edit: &Edit) -> (String, Range<usize>) {
        let mut text = source.to_owned();
        edit.apply(&mut text);
        (text, edit.selection.clone())
    }

    #[test]
    fn pairs_go_in_before_space_or_closers_only() {
        let (text, caret) = apply("f()", &insert_pair("f()", 2..2, '[').unwrap());
        assert_eq!((text.as_str(), caret), ("f([])", 3..3));
        assert!(insert_pair("ab", 0..0, '(').is_none());
        assert!(insert_pair("it", 2..2, '\'').is_none());
        assert!(insert_pair("é\u{301}", 4..4, '"').is_none());
        let (text, selection) = apply("a b", &insert_pair("a b", 0..1, '"').unwrap());
        assert_eq!((text.as_str(), selection), ("\"a\" b", 1..2));
    }

    // RC-CODE-EDITOR-1.11: an offset inside a character counts as the character's start.
    #[test]
    fn an_offset_inside_a_character_is_its_start() {
        assert_eq!(byte_to_char("aé日", 2), 1);
        assert_eq!(byte_to_char("aé日", 5), 2);
        assert_eq!(byte_to_char("aé日", 99), 3);
    }

    #[test]
    fn a_selection_is_the_same_place_in_bytes() {
        use egui::text::{CCursor, CCursorRange};
        let range = |from, to| {
            let range = CCursorRange::two(CCursor::new(from), CCursor::new(to));
            byte_range("aé日b", &range)
        };
        assert_eq!(range(1, 3), 1..6);
        assert_eq!(range(3, 1), 1..6);
        assert_eq!(range(2, 2), 3..3);
        assert_eq!(range(3, 99), 6..7);
    }

    #[test]
    fn empty_pairs_delete_together() {
        let (text, caret) = apply("x()", &delete_pair("x()", 2..2).unwrap());
        assert_eq!((text.as_str(), caret), ("x", 1..1));
        assert!(delete_pair("x(a)", 2..2).is_none());
    }

    #[test]
    fn closers_step_over() {
        let (text, caret) = apply("()", &skip_closer("()", 1, ')').unwrap());
        assert_eq!((text.as_str(), caret), ("()", 2..2));
        assert!(skip_closer("()", 1, ']').is_none());
    }
}
