//! Text in formatted runs with plain text between them.

use std::ops::Range;

use egui::text::{LayoutJob, TextFormat};

/// Cuts `text` into the `runs`, sorted ranges with their formats, and the `plain` pieces between
/// them. The ranges count from `base`, the place of `text` in a longer text. Runs of the text of a
/// moment ago may cut a character or overlap: a character goes with the run that holds its start,
/// and each run starts where the one before it ended.
pub(crate) fn pieces(
    text: &str,
    base: usize,
    runs: impl IntoIterator<Item = (Range<usize>, TextFormat)>,
    plain: &TextFormat,
) -> Vec<(Range<usize>, TextFormat)> {
    let mut pieces = Vec::new();
    let mut at = 0;
    let place = |offset: usize| text.floor_char_boundary(offset.saturating_sub(base));
    for (range, format) in runs {
        let (start, end) = (place(range.start).max(at), place(range.end));
        if start >= end {
            continue;
        }
        if start > at {
            pieces.push((at..start, plain.clone()));
        }
        pieces.push((start..end, format));
        at = end;
    }
    // An empty text still has a piece, for its row height.
    if at < text.len() || pieces.is_empty() {
        pieces.push((at..text.len(), plain.clone()));
    }
    pieces
}

/// The layout of `text` with its `runs` in their formats and the rest `plain`, unwrapped.
pub(crate) fn job(
    text: &str,
    runs: impl IntoIterator<Item = (Range<usize>, TextFormat)>,
    plain: &TextFormat,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (range, format) in pieces(text, 0, runs, plain) {
        job.append(text.get(range).unwrap_or_default(), 0.0, format);
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut(text: &str, base: usize, runs: &[Range<usize>]) -> Vec<(String, bool)> {
        let marked = TextFormat {
            italics: true,
            ..TextFormat::default()
        };
        let runs = runs.iter().map(|range| (range.clone(), marked.clone()));
        pieces(text, base, runs, &TextFormat::default())
            .into_iter()
            .map(|(range, format)| {
                (
                    text.get(range).unwrap_or_default().to_owned(),
                    format.italics,
                )
            })
            .collect()
    }

    fn named(pieces: &[(&str, bool)]) -> Vec<(String, bool)> {
        pieces
            .iter()
            .map(|(text, run)| ((*text).to_owned(), *run))
            .collect()
    }

    #[test]
    fn plain_text_fills_the_gaps() {
        assert_eq!(
            cut("let a = 1;", 0, &[0..3, 8..9]),
            named(&[("let", true), (" a = ", false), ("1", true), (";", false)])
        );
        assert_eq!(cut("", 0, &[]), named(&[("", false)]));
        // A run that starts before the text and one past it.
        assert_eq!(
            cut("b c", 10, &[8..11, 13..20]),
            named(&[("b", true), (" c", false)])
        );
    }

    // RC-CODE-BLOCK-1.4: runs made for an earlier text leave none of it out.
    #[test]
    fn runs_that_no_longer_fit_are_rounded() {
        assert_eq!(
            cut("naïve", 0, &[0..3, 3..99]),
            named(&[("na", true), ("ïve", true)])
        );
        assert_eq!(
            cut("abc", 0, &[0..2, 1..3]),
            named(&[("ab", true), ("c", true)])
        );
    }
}
