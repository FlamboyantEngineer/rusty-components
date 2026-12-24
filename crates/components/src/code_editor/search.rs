//! Find and replace in the source (RC-CODE-EDITOR-7): the places a literal query occurs, ignoring
//! case, and the edits that replace them.

use std::ops::Range;

use super::indent::Edit;

use super::edit::edit;

/// Where a match of `needle` (lowercase) starting at `start` ends, if one does.
fn match_end(source: &str, start: usize, needle: &[char]) -> Option<usize> {
    let mut matched = 0;
    for (at, c) in source.get(start..).unwrap_or_default().char_indices() {
        for lower in c.to_lowercase() {
            if needle.get(matched) != Some(&lower) {
                return None;
            }
            matched += 1;
        }
        if matched == needle.len() {
            return Some(start + at + c.len_utf8());
        }
    }
    None
}

/// The places `query` occurs in `source`, ignoring case (Unicode lowercase), without overlaps, as
/// byte ranges of the original source (RC-CODE-EDITOR-7.2).
pub(crate) fn find_matches(source: &str, query: &str) -> Vec<Range<usize>> {
    let needle: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    let mut matches = Vec::new();
    if needle.is_empty() {
        return matches;
    }
    let mut at = 0;
    while at < source.len() {
        if let Some(end) = match_end(source, at, &needle) {
            matches.push(at..end);
            at = end;
        } else {
            at += source
                .get(at..)
                .unwrap_or_default()
                .chars()
                .next()
                .map_or(1, char::len_utf8);
        }
    }
    matches
}

/// The match at or after `caret`, else the first.
pub(crate) fn first_from(matches: &[Range<usize>], caret: usize) -> Option<usize> {
    if matches.is_empty() {
        return None;
    }
    Some(
        matches
            .iter()
            .position(|range| range.start >= caret)
            .unwrap_or(0),
    )
}

/// Replaces every match in one edit, selecting nothing new: the caret goes after the last one.
pub(crate) fn replace_all(source: &str, matches: &[Range<usize>], with: &str) -> Option<Edit> {
    let first = matches.first()?.start;
    let last = matches.last()?.end;
    let mut text = String::new();
    let mut at = first;
    for range in matches {
        text.push_str(source.get(at..range.start).unwrap_or_default());
        text.push_str(with);
        at = range.end;
    }
    let caret = first + text.len();
    Some(edit(first..last, text, caret..caret))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_ignore_case_without_overlaps() {
        assert_eq!(find_matches("Aa aA aaa", "aa"), [0..2, 3..5, 6..8]);
        assert_eq!(find_matches("ÉTÉ été", "été"), [0..5, 6..11]);
        assert_eq!(find_matches("abc", ""), Vec::<Range<usize>>::new());
        assert_eq!(find_matches("İx", "i̇x"), [0..3, 3..3][..1]);
    }

    // RC-CODE-EDITOR-7.2: frames with the same source and query share one search.
    #[test]
    fn a_source_is_searched_once_per_query() {
        let mut search = crate::code_editor::SearchMemory {
            query: "a".to_owned(),
            ..Default::default()
        };
        let first = search.matches("a b a");
        assert_eq!(*first, [0..1, 4..5]);
        assert!(std::sync::Arc::ptr_eq(&first, &search.matches("a b a")));
        assert_eq!(*search.matches("b a"), vec![2..3; 1], "another source");
        search.query = "b".to_owned();
        assert_eq!(*search.matches("b a"), vec![0..1; 1], "another query");
    }

    #[test]
    fn replace_all_is_one_edit() {
        let source = "a b a";
        let edit = replace_all(source, &find_matches(source, "a"), "xy").unwrap();
        let mut text = source.to_owned();
        edit.apply(&mut text);
        assert_eq!(text, "xy b xy");
    }
}
