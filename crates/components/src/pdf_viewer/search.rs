//! The find: every occurrence of a query in the pages' text, in page order, as ui-components'
//! `pdf-search.ts` finds it (RC-PDF-VIEWER-5.1, 5.7).

use std::ops::Range;
use std::sync::OnceLock;

use unicode_normalization::UnicodeNormalization as _;
use unicode_normalization::char::is_combining_mark;

use super::text::PageText;
use crate::common::letters::is_mark;
use crate::common::part::str_part;
use crate::text_match::Folded;

/// How the find matches the query (RC-PDF-VIEWER-5.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PdfSearchOptions {
    /// Highlights every match, not only the current one. On by default.
    pub highlight_all: bool,
    /// Tells upper and lower case apart.
    pub match_case: bool,
    /// Folds accented letters to their base letter, so `cafe` finds `café`.
    pub ignore_accents: bool,
    /// Finds the query only where it is a whole word or words.
    pub whole_words: bool,
}

impl Default for PdfSearchOptions {
    fn default() -> Self {
        Self {
            highlight_all: true,
            match_case: false,
            ignore_accents: false,
            whole_words: false,
        }
    }
}

impl PdfSearchOptions {
    /// The options that change which text matches: all but `highlight_all`.
    pub(crate) fn matching(self) -> (bool, bool, bool) {
        (self.match_case, self.ignore_accents, self.whole_words)
    }
}

/// One occurrence of the query, as character offsets into its page's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PdfMatch {
    /// The page, zero-based.
    pub page: usize,
    /// The first character.
    pub start: usize,
    /// The character after the last.
    pub end: usize,
}

/// A page's text folded for each way of comparing it, by [`fold_index`].
#[derive(Clone, Debug, Default)]
pub(crate) struct Folds([OnceLock<Folded>; 4]);

const fn fold_index(options: PdfSearchOptions) -> usize {
    (options.match_case as usize) * 2 + (options.ignore_accents as usize)
}

/// Appends a letter and its marks composed, or as its base letter alone when accents are ignored,
/// in lower case unless the case counts.
fn fold(cluster: &str, options: PdfSearchOptions, out: &mut String) {
    let mut push = |c: char| match c {
        _ if options.match_case => out.push(c),
        'ς' => out.push('σ'),
        _ => out.extend(c.to_lowercase()),
    };
    if let [byte] = cluster.as_bytes() {
        push(char::from(*byte));
    } else if options.ignore_accents {
        let letters = cluster.nfd().filter(|c| !is_combining_mark(*c));
        letters
            .nfc()
            .map(|c| if c == 'ı' { 'i' } else { c })
            .for_each(push);
    } else {
        cluster.nfc().for_each(push);
    }
}

fn folded(text: &str, options: PdfSearchOptions) -> Folded {
    Folded::by(text, |cluster, out| fold(cluster, options, out))
}

/// A letter, mark, digit or underscore: on either side of a match it makes the match part of a
/// longer word.
fn is_word(character: char) -> bool {
    character.is_alphanumeric() || character == '_' || is_mark(character)
}

/// Where the words from the byte `start` of `text` end, any white space between them.
fn words_end(text: &str, start: usize, words: &[&str]) -> Option<usize> {
    let mut rest = str_part(text, start..);
    for (at, word) in words.iter().enumerate() {
        if at > 0 {
            let next = rest.trim_start();
            if next.len() == rest.len() {
                return None;
            }
            rest = next;
        }
        rest = rest.strip_prefix(word)?;
    }
    Some(text.len() - rest.len())
}

/// Every occurrence of `query` in `pages`, in page order, ignoring case unless `match_case`,
/// whatever the composition of either text; a match covers whole letters with their marks.
/// Whitespace in the query matches any run of whitespace, a line break included, so a phrase is
/// found across lines (RC-PDF-VIEWER-5.1).
pub(crate) fn find_matches<'p>(
    pages: impl IntoIterator<Item = (usize, &'p PageText)>,
    query: &str,
    options: PdfSearchOptions,
) -> Vec<PdfMatch> {
    let query = folded(query, options).text;
    let words: Vec<&str> = query.split_whitespace().collect();
    let Some(first) = words.first() else {
        return Vec::new();
    };
    let mut matches = Vec::new();
    for (page, text) in pages {
        let original: String = text.chars.iter().collect();
        let Some(fold) = text.folds.0.get(fold_index(options)) else {
            continue;
        };
        let fold = fold.get_or_init(|| folded(&original, options));
        let whole = |found: &Range<usize>| {
            let before = str_part(&original, ..found.start).chars().next_back();
            let after = str_part(&original, found.end..).chars().next();
            !options.whole_words || !(before.is_some_and(is_word) || after.is_some_and(is_word))
        };
        // The characters before the byte the last match ended at.
        let (mut byte, mut character) = (0, 0);
        let mut from = 0;
        while let Some(offset) = str_part(&fold.text, from..).find(first) {
            let start = from + offset;
            let found = words_end(&fold.text, start, &words)
                .and_then(|end| Some((end, fold.original(start, end)?)))
                .filter(|(_, found)| whole(found));
            let Some((end, found)) = found else {
                let letter = str_part(&fold.text, start..).chars().next();
                from = start + letter.map_or(1, char::len_utf8);
                continue;
            };
            let start = character + str_part(&original, byte..found.start).chars().count();
            character = start + str_part(&original, found.clone()).chars().count();
            byte = found.end;
            matches.push(PdfMatch {
                page,
                start,
                end: character,
            });
            from = end;
        }
    }
    matches
}

/// The first match on `page` or after it, wrapping to the first match (RC-PDF-VIEWER-5.3).
pub(crate) fn match_from(matches: &[PdfMatch], page: usize) -> usize {
    matches
        .iter()
        .position(|found| found.page >= page)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use egui::{Rect, pos2};

    use super::{PdfMatch, PdfSearchOptions, find_matches, match_from};
    use crate::pdf_viewer::text::PageText;

    fn page(lines: &[&str]) -> PageText {
        let mut glyphs = Vec::new();
        for (row, line) in lines.iter().enumerate() {
            for (column, character) in line.chars().enumerate() {
                if character == ' ' {
                    continue;
                }
                let at = pos2(column as f32 * 6.0, row as f32 * 20.0);
                glyphs.push((
                    character.to_string(),
                    Rect::from_min_size(at, egui::vec2(6.0, 10.0)),
                ));
            }
        }
        PageText::from_glyphs(glyphs)
    }

    fn found(pages: &[PageText], query: &str, options: PdfSearchOptions) -> Vec<(usize, String)> {
        find_matches(pages.iter().enumerate(), query, options)
            .into_iter()
            .map(|PdfMatch { page, start, end }| (page, pages[page].slice(start..end)))
            .collect()
    }

    #[test]
    fn rc_pdf_viewer_5_1_ignores_case_and_spans_lines() {
        let pages = [page(&["Orchard yields", "rose again"]), page(&["orchard"])];
        let options = PdfSearchOptions::default();
        assert_eq!(
            found(&pages, "ORCHARD", options),
            [(0, "Orchard".to_owned()), (1, "orchard".to_owned())]
        );
        assert_eq!(
            found(&pages, "yields  rose", options),
            [(0, "yields\nrose".to_owned())]
        );
        assert_eq!(found(&pages, "   ", options), []);
    }

    #[test]
    fn rc_pdf_viewer_5_7_options_change_what_matches() {
        let pages = [page(&["Café cafe CAFE cafes"])];
        let case = PdfSearchOptions {
            match_case: true,
            ..PdfSearchOptions::default()
        };
        assert_eq!(found(&pages, "cafe", case).len(), 2);
        let accents = PdfSearchOptions {
            ignore_accents: true,
            ..PdfSearchOptions::default()
        };
        assert_eq!(found(&pages, "cafe", accents).len(), 4);
        assert_eq!(found(&pages, "cafe", PdfSearchOptions::default()).len(), 3);
        let words = PdfSearchOptions {
            whole_words: true,
            ignore_accents: true,
            ..PdfSearchOptions::default()
        };
        assert_eq!(found(&pages, "café", words).len(), 3);
        let decomposed = [page(&["cafe\u{301}"])];
        assert_eq!(found(&decomposed, "café", accents).len(), 1);
        let hangul = [page(&["한", "\u{1112}\u{1161}\u{11ab}"])];
        assert_eq!(found(&hangul, "한", accents).len(), 2);
    }

    // RC-PDF-VIEWER-5.1: whatever the composition of either text, a match covers whole letters with
    // their marks.
    #[test]
    fn rc_pdf_viewer_5_1_letters_match_in_any_composition() {
        let options = PdfSearchOptions::default();
        for (text, query, expected) in [
            ("Le cafe\u{301} noir", "café", Some("cafe\u{301}")),
            ("Le café noir", "cafe\u{301}", Some("café")),
            ("Le cafe\u{301} noir", "cafe", None),
            ("skc\u{327}", "c", None),
            ("Aς", "Σ", Some("ς")),
            ("ein x\u{301} mal", "x", None),
        ] {
            let matches = found(&[page(&[text])], query, options);
            let expected: Vec<_> = expected
                .map(|part| (0, part.to_owned()))
                .into_iter()
                .collect();
            assert_eq!(matches, expected, "{query} in {text}");
        }
        let accents = PdfSearchOptions {
            ignore_accents: true,
            ..options
        };
        let decomposed = [page(&["un cafe\u{301} et un cafe"])];
        let whole = [(0, "cafe\u{301}".to_owned()), (0, "cafe".to_owned())];
        assert_eq!(found(&decomposed, "cafe", accents), whole);
    }

    #[test]
    fn rc_pdf_viewer_5_3_starts_on_the_current_page() {
        let matches = [
            PdfMatch {
                page: 0,
                start: 0,
                end: 1,
            },
            PdfMatch {
                page: 3,
                start: 0,
                end: 1,
            },
        ];
        assert_eq!(match_from(&matches, 2), 1);
        assert_eq!(match_from(&matches, 4), 0);
    }
}
