//! The one-line snippet that shows a search match in its context (`specs/SEARCH-PANE.md`
//! RC-SEARCH-PANE-3, after ui-components' `buildSearchSnippet`).

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation as _;

/// How much context a snippet keeps around its match, in characters (`SearchSnippetOptions`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnippetContext {
    /// The most characters kept before the match; 40 by default.
    pub before: usize,
    /// The most characters kept after the match; 80 by default.
    pub after: usize,
}

impl Default for SnippetContext {
    fn default() -> Self {
        Self {
            before: 40,
            after: 80,
        }
    }
}

/// One line of text around a match, cut at whole words (`SearchSnippetData`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchSnippet {
    /// The context before the words next to the match, which a narrow row gives up first.
    pub lead: String,
    /// The words immediately before the match.
    pub near: String,
    /// The match.
    pub matched: String,
    /// The context after the match.
    pub after: String,
    /// Text before the snippet was left out.
    pub start_omitted: bool,
    /// Text after the snippet was left out.
    pub end_omitted: bool,
    /// Where the snippet starts in the source, in bytes.
    pub start: usize,
    /// Where the snippet ends in the source, exclusive.
    pub end: usize,
}

impl SearchSnippet {
    /// The snippet's text on one line, without ellipses.
    pub fn text(&self) -> String {
        [self.lead.as_str(), &self.near, &self.matched, &self.after].concat()
    }
}

#[derive(Clone, Copy, Debug)]
struct Segment {
    index: usize,
    end: usize,
    is_space: bool,
    is_word_like: bool,
}

/// Whether a grapheme boundary at `offset` holds however the text around it reads: an end of the
/// text, or two ASCII characters other than CR LF, which no grapheme rule joins.
fn is_safe_boundary(source: &str, offset: usize) -> bool {
    if offset == 0 || offset >= source.len() {
        return true;
    }
    let Some(&[before, after]) = source.as_bytes().get(offset - 1..=offset) else {
        return true;
    };
    before < 0x80 && after < 0x80 && !(before == b'\r' && after == b'\n')
}

/// The byte offset `count` characters before `offset`, or `None` when there are fewer.
fn back_chars(source: &str, offset: usize, count: usize) -> Option<usize> {
    if count == 0 {
        return Some(offset);
    }
    source
        .get(..offset)
        .unwrap_or_default()
        .char_indices()
        .rev()
        .nth(count - 1)
        .map(|(at, _)| at)
}

/// The byte offset `count` characters after `offset`, or `None` when there are fewer.
fn forward_chars(source: &str, offset: usize, count: usize) -> Option<usize> {
    let mut chars = source.get(offset..).unwrap_or_default().char_indices();
    for _ in 0..count {
        chars.next()?;
    }
    Some(chars.next().map_or(source.len(), |(at, _)| offset + at))
}

fn previous_char(source: &str, offset: usize) -> usize {
    source
        .get(..offset)
        .unwrap_or_default()
        .char_indices()
        .next_back()
        .map_or(0, |(at, _)| at)
}

fn next_char(source: &str, offset: usize) -> usize {
    source
        .get(offset..)
        .unwrap_or_default()
        .chars()
        .next()
        .map_or(source.len(), |c| offset + c.len_utf8())
}

/// The window around the match to segment, widened to safe boundaries so its segments match
/// those of the whole source.
fn widen_window(source: &str, from: usize, to: usize) -> Range<usize> {
    let mut from = from;
    let mut to = to;
    while !is_safe_boundary(source, from) {
        from = previous_char(source, from);
    }
    while !is_safe_boundary(source, to) {
        to = next_char(source, to);
    }
    from..to
}

fn segment_words(source: &str, window: &Range<usize>) -> Vec<Segment> {
    source
        .get(window.clone())
        .unwrap_or_default()
        .split_word_bound_indices()
        .map(|(index, segment)| Segment {
            index: window.start + index,
            end: window.start + index + segment.len(),
            is_space: segment.chars().all(char::is_whitespace),
            is_word_like: segment.chars().any(char::is_alphanumeric),
        })
        .collect()
}

/// The grapheme boundary nearest `offset` toward the start or the end, so a cut never splits one.
fn align_to_grapheme(
    source: &str,
    offset: usize,
    toward_start: bool,
    window: &Range<usize>,
) -> usize {
    if offset >= window.end {
        return window.end;
    }
    let mut previous = window.start;
    for (index, _) in source
        .get(window.clone())
        .unwrap_or_default()
        .grapheme_indices(true)
    {
        let boundary = window.start + index;
        if boundary == offset {
            return offset;
        }
        if boundary > offset {
            return if toward_start { previous } else { boundary };
        }
        previous = boundary;
    }
    if toward_start { previous } else { window.end }
}

/// Writes each run of white space as one space, across the parts, so the snippet is one line.
fn collapse_spaces(parts: [&str; 4]) -> [String; 4] {
    let mut after_space = false;
    parts.map(|part| {
        let mut text = String::with_capacity(part.len());
        let mut in_space = false;
        for c in part.chars() {
            if c.is_whitespace() {
                if !in_space {
                    text.push(' ');
                }
                in_space = true;
            } else {
                text.push(c);
                in_space = false;
            }
        }
        if after_space && text.starts_with(' ') {
            text.remove(0);
        }
        if !text.is_empty() {
            after_space = text.ends_with(' ');
        }
        text
    })
}

/// Clamps `offset` into `source` on a character boundary.
fn clamp_offset(source: &str, offset: usize) -> usize {
    let mut offset = offset.min(source.len());
    while !source.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

/// Builds the one-line snippet that shows `matched` (byte offsets into `source`) in its context:
/// whole words before and after it, within `context` characters, every run of white space
/// written as one space, and flags for where text was left out. A word too long to keep whole is
/// cut between graphemes (RC-SEARCH-PANE-3.1).
pub fn build_search_snippet(
    source: &str,
    matched: Range<usize>,
    context: SnippetContext,
) -> SearchSnippet {
    let start = clamp_offset(source, matched.start);
    let end = clamp_offset(source, matched.end).max(start);
    let mut snippet_start = start;
    let mut snippet_end = end;
    let mut near_start = start;
    if context.before > 0 || context.after > 0 {
        let from = back_chars(source, start, context.before.saturating_mul(2)).unwrap_or(0);
        let to =
            forward_chars(source, end, context.after.saturating_mul(2)).unwrap_or(source.len());
        let window = widen_window(source, from, to);
        let segments = segment_words(source, &window);
        snippet_start = if context.before == 0 {
            start
        } else {
            match back_chars(source, start, context.before) {
                None | Some(0) => 0,
                Some(limit) => {
                    // The first segment may begin mid-word, where the window was cut.
                    let word = segments.iter().enumerate().find(|(position, segment)| {
                        *position > 0
                            && !segment.is_space
                            && segment.index >= limit
                            && segment.index < start
                    });
                    word.map_or_else(
                        || align_to_grapheme(source, limit, false, &window),
                        |(_, segment)| segment.index,
                    )
                    .min(start)
                }
            }
        };
        snippet_end = if context.after == 0 {
            end
        } else {
            match forward_chars(source, end, context.after) {
                None => source.len(),
                Some(limit) if limit >= source.len() => source.len(),
                Some(limit) => {
                    let last = segments.len().saturating_sub(1);
                    let word = segments
                        .iter()
                        .enumerate()
                        .rev()
                        .find(|(position, segment)| {
                            *position < last
                                && !segment.is_space
                                && segment.end <= limit
                                && segment.end > end
                        });
                    word.map_or_else(
                        || align_to_grapheme(source, limit, true, &window),
                        |(_, segment)| segment.end,
                    )
                    .max(end)
                }
            }
        };
        near_start = segments
            .iter()
            .rev()
            .find(|segment| {
                segment.is_word_like && segment.index >= snippet_start && segment.end <= start
            })
            .map_or(snippet_start, |segment| segment.index);
    }
    let [lead, near, matched, after] = collapse_spaces([
        source.get(snippet_start..near_start).unwrap_or_default(),
        source.get(near_start..start).unwrap_or_default(),
        source.get(start..end).unwrap_or_default(),
        source.get(end..snippet_end).unwrap_or_default(),
    ]);
    SearchSnippet {
        lead,
        near,
        matched,
        after,
        start_omitted: snippet_start > 0,
        end_omitted: snippet_end < source.len(),
        start: snippet_start,
        end: snippet_end,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snippet(source: &str, word: &str) -> SearchSnippet {
        let start = source.find(word).unwrap_or_default();
        build_search_snippet(source, start..start + word.len(), SnippetContext::default())
    }

    #[test]
    fn keeps_a_short_source_whole() {
        let built = snippet("The quick brown fox jumps.", "fox");
        assert_eq!(built.lead, "The quick ");
        assert_eq!(built.near, "brown ");
        assert_eq!(built.matched, "fox");
        assert_eq!(built.after, " jumps.");
        assert!(!built.start_omitted && !built.end_omitted);
    }

    #[test]
    fn cuts_long_context_at_whole_words() {
        let before = "alpha beta gamma delta epsilon zeta eta theta iota kappa lambda ";
        let source = format!("{before}needle and then a few more words after it");
        let built = snippet(&source, "needle");
        assert!(built.start_omitted);
        assert!(built.lead.chars().count() + built.near.chars().count() <= 40);
        assert!(
            source
                .get(built.start..)
                .unwrap_or_default()
                .starts_with(|c: char| c.is_alphabetic()),
            "starts on a word"
        );
        assert_eq!(built.near, "lambda ");
        assert!(!built.end_omitted);
    }

    #[test]
    fn writes_white_space_as_one_space() {
        let built = snippet("one\n\n  two\tthree", "two");
        assert_eq!(built.text(), "one two three");
    }

    #[test]
    fn never_splits_a_grapheme() {
        let source = format!("{}é{} match", "a".repeat(60), "b".repeat(5));
        let start = source.find("match").unwrap_or_default();
        let built = build_search_snippet(
            &source,
            start..start + 5,
            SnippetContext {
                before: 10,
                after: 0,
            },
        );
        assert!(source.is_char_boundary(built.start));
        assert_eq!(built.matched, "match");
    }

    #[test]
    fn clamps_offsets_into_the_source() {
        let built = build_search_snippet("short", 3..99, SnippetContext::default());
        assert_eq!(built.matched, "rt");
    }
}
