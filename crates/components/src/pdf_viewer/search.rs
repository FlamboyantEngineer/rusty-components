//! The find: every occurrence of a query in the pages' text, in page order, as ui-components'
//! `pdf-search.ts` finds it (RC-PDF-VIEWER-5.1, 5.7).

use unicode_general_category::{GeneralCategory, get_general_category};
use unicode_normalization::UnicodeNormalization as _;
use unicode_normalization::char::is_combining_mark;

use super::text::PageText;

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

/// A character as its base letter when it decomposes to one letter and marks, else itself, so an
/// offset in a folded text is the same offset in the text.
pub(crate) fn fold(character: char) -> char {
    let mut base = std::iter::once(character)
        .nfd()
        .filter(|c| !is_combining_mark(*c));
    match (base.next(), base.next()) {
        (Some(letter), None) => letter,
        _ => character,
    }
}

/// A piece of the query.
#[derive(Debug)]
enum Atom {
    /// One character, then any combining marks when accents are ignored.
    Char(char),
    /// A composed character (such as a Hangul syllable) or its decomposed letters.
    Either { composed: char, letters: Vec<char> },
    /// Any run of whitespace, line breaks included.
    Space,
}

fn compile(query: &str, ignore_accents: bool) -> Vec<Atom> {
    let text: String = if ignore_accents {
        query.nfc().filter(|c| !is_combining_mark(*c)).collect()
    } else {
        query.to_owned()
    };
    let mut atoms = Vec::new();
    for word in text.split_whitespace() {
        if !atoms.is_empty() {
            atoms.push(Atom::Space);
        }
        for character in word.chars() {
            if !ignore_accents || character.is_ascii() {
                atoms.push(Atom::Char(character));
                continue;
            }
            let letters: Vec<char> = std::iter::once(character)
                .nfd()
                .filter(|c| !is_combining_mark(*c))
                .collect();
            match letters.as_slice() {
                [letter] => atoms.push(Atom::Char(*letter)),
                _ => atoms.push(Atom::Either {
                    composed: character,
                    letters,
                }),
            }
        }
    }
    atoms
}

/// A letter, mark, digit or underscore: on either side of a match it makes the match part of a
/// longer word.
fn is_word(character: char) -> bool {
    character.is_alphanumeric()
        || character == '_'
        || matches!(
            get_general_category(character),
            GeneralCategory::NonspacingMark
                | GeneralCategory::SpacingMark
                | GeneralCategory::EnclosingMark
        )
}

struct Matcher<'q> {
    atoms: &'q [Atom],
    options: PdfSearchOptions,
}

impl Matcher<'_> {
    fn same(&self, a: char, b: char) -> bool {
        if a == b {
            return true;
        }
        if self.options.match_case {
            return false;
        }
        if a.is_ascii() && b.is_ascii() {
            return a.eq_ignore_ascii_case(&b);
        }
        let mut lower_a = a.to_lowercase();
        let mut lower_b = b.to_lowercase();
        loop {
            match (lower_a.next(), lower_b.next()) {
                (None, None) => return true,
                (Some(x), Some(y)) if x == y => {}
                _ => return false,
            }
        }
    }

    /// Steps past one character equal to `wanted`, and its marks when accents are ignored.
    fn take(&self, hay: &[char], at: usize, wanted: char) -> Option<usize> {
        let found = hay.get(at).is_some_and(|c| self.same(*c, wanted));
        found.then(|| self.skip_marks(hay, at + 1))
    }

    fn skip_marks(&self, hay: &[char], mut at: usize) -> usize {
        if self.options.ignore_accents {
            while hay.get(at).is_some_and(|c| is_combining_mark(*c)) {
                at += 1;
            }
        }
        at
    }

    /// Where a match starting at `start` ends, if one starts there.
    fn match_at(&self, hay: &[char], start: usize) -> Option<usize> {
        let mut at = start;
        for atom in self.atoms {
            at = match atom {
                Atom::Char(wanted) => self.take(hay, at, *wanted)?,
                Atom::Either { composed, letters } => {
                    self.take(hay, at, *composed).or_else(|| {
                        letters
                            .iter()
                            .try_fold(at, |at, letter| self.take(hay, at, *letter))
                    })?
                }
                Atom::Space => {
                    let spaces = hay
                        .get(at.min(hay.len())..)
                        .unwrap_or_default()
                        .iter()
                        .take_while(|c| c.is_whitespace())
                        .count();
                    if spaces == 0 {
                        return None;
                    }
                    at + spaces
                }
            };
        }
        if self.options.whole_words {
            let before = start.checked_sub(1).and_then(|at| hay.get(at));
            if before.is_some_and(|c| is_word(*c)) || hay.get(at).is_some_and(|c| is_word(*c)) {
                return None;
            }
        }
        Some(at)
    }
}

/// Every occurrence of `query` in `pages`, in page order, ignoring case unless `match_case`.
/// Whitespace in the query matches any run of whitespace, a line break included, so a phrase is
/// found across lines (RC-PDF-VIEWER-5.1).
pub(crate) fn find_matches<'p>(
    pages: impl IntoIterator<Item = (usize, &'p PageText)>,
    query: &str,
    options: PdfSearchOptions,
) -> Vec<PdfMatch> {
    let atoms = compile(query, options.ignore_accents);
    if atoms.is_empty() {
        return Vec::new();
    }
    let finder = Matcher {
        atoms: &atoms,
        options,
    };
    let mut matches = Vec::new();
    for (page, text) in pages {
        let hay = if options.ignore_accents {
            &text.folded
        } else {
            &text.chars
        };
        let mut start = 0;
        while start < hay.len() {
            match finder.match_at(hay, start) {
                Some(end) if end > start => {
                    matches.push(PdfMatch { page, start, end });
                    start = end;
                }
                _ => start += 1,
            }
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
