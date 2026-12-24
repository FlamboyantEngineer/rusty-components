//! Inline Text Diff: a change to a text value shown inline, unchanged context, the removed run and
//! the added run in reading order (RC-TEXT-DIFF-4, RC-TEXT-DIFF-5).

use egui::text::{LayoutJob, TextFormat};
use egui::{Response, Sense, Stroke, Ui, WidgetInfo, accesskit::Role};
use rusty_theme::{Theme, Weight};

use crate::common::access::Describe as _;
use crate::diff::{DiffKind, diff_words};

/// What a segment of an inline diff is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InlineSegmentKind {
    /// Unchanged text.
    Text,
    /// Text the change removed.
    Removed,
    /// Text the change added.
    Added,
}

/// A run of an inline diff.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineTextDiffSegment {
    /// What the run is.
    pub kind: InlineSegmentKind,
    /// Its text.
    pub text: String,
}

/// Two values split around their one contiguous change (RC-TEXT-DIFF-4.1).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextDiffParts {
    /// Unchanged text before the change.
    pub prefix: String,
    /// What the change removed.
    pub removed: String,
    /// What the change added.
    pub added: String,
    /// Unchanged text after the change.
    pub suffix: String,
}

/// Splits two values around their one contiguous change, comparing code points: the longest
/// common prefix and the longest common suffix that does not overlap it (RC-TEXT-DIFF-4.1).
pub fn split_text_diff(before: &str, after: &str) -> TextDiffParts {
    let start: usize = before
        .chars()
        .zip(after.chars())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    let end: usize = before
        .get(start..)
        .unwrap_or_default()
        .chars()
        .rev()
        .zip(after.get(start..).unwrap_or_default().chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    TextDiffParts {
        prefix: after.get(..start).unwrap_or_default().to_owned(),
        removed: before
            .get(start..before.len() - end)
            .unwrap_or_default()
            .to_owned(),
        added: after
            .get(start..after.len() - end)
            .unwrap_or_default()
            .to_owned(),
        suffix: after
            .get(after.len() - end..)
            .unwrap_or_default()
            .to_owned(),
    }
}

/// `value` cut to `limit` code points, keeping its start (or its end), the cut marked with `…`.
fn shorten(value: &str, limit: usize, keep_end: bool) -> String {
    if limit == 0 {
        return String::new();
    }
    let count = value.chars().count();
    if count <= limit {
        return value.to_owned();
    }
    if keep_end {
        let kept: String = value.chars().skip(count - limit).collect();
        format!("\u{2026}{kept}")
    } else {
        let kept: String = value.chars().take(limit).collect();
        format!("{kept}\u{2026}")
    }
}

/// Segments for one contiguous change with bounded context (24 code points a side by default)
/// and runs (100), empty segments left out (RC-TEXT-DIFF-4.2).
pub fn inline_text_diff_excerpt(
    before: &str,
    after: &str,
    context: usize,
    run: usize,
) -> Vec<InlineTextDiffSegment> {
    let parts = split_text_diff(before, after);
    [
        (
            InlineSegmentKind::Text,
            shorten(&parts.prefix, context, true),
        ),
        (
            InlineSegmentKind::Removed,
            shorten(&parts.removed, run, false),
        ),
        (InlineSegmentKind::Added, shorten(&parts.added, run, false)),
        (
            InlineSegmentKind::Text,
            shorten(&parts.suffix, context, false),
        ),
    ]
    .into_iter()
    .filter(|(_, text)| !text.is_empty())
    .map(|(kind, text)| InlineTextDiffSegment { kind, text })
    .collect()
}

/// A segment for each hunk of the word diff, in order and uncut (RC-TEXT-DIFF-4.3).
pub fn inline_word_diff(before: &str, after: &str) -> Vec<InlineTextDiffSegment> {
    diff_words(before, after)
        .into_iter()
        .map(|hunk| InlineTextDiffSegment {
            kind: match hunk.kind {
                DiffKind::Equal => InlineSegmentKind::Text,
                DiffKind::Delete => InlineSegmentKind::Removed,
                DiffKind::Insert => InlineSegmentKind::Added,
            },
            text: hunk.text,
        })
        .collect()
}

/// What an inline diff shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum InlineTextDiffView {
    /// The removed and added runs, marked.
    #[default]
    Changes,
    /// The text after the change, unmarked.
    Final,
}

/// A change to a text value, inline (RC-TEXT-DIFF-5).
pub struct InlineTextDiff<'a> {
    segments: &'a [InlineTextDiffSegment],
    view: InlineTextDiffView,
    final_text: Option<&'a str>,
}

impl<'a> InlineTextDiff<'a> {
    /// The diff of `segments`, from `inline_text_diff_excerpt` or `inline_word_diff`.
    pub fn new(segments: &'a [InlineTextDiffSegment]) -> Self {
        Self {
            segments,
            view: InlineTextDiffView::Changes,
            final_text: None,
        }
    }

    /// What the diff shows.
    #[must_use]
    pub fn view(mut self, view: InlineTextDiffView) -> Self {
        self.view = view;
        self
    }

    /// The whole text after the change, for the final view of an excerpt.
    #[must_use]
    pub fn final_text(mut self, text: &'a str) -> Self {
        self.final_text = Some(text);
        self
    }

    /// Draws the diff as wrapping text.
    pub fn show(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let font = theme.font(theme.tokens.font_size_md, Weight::Regular);
        let mut job = LayoutJob::default();
        let plain = TextFormat::simple(font, theme.text());
        let mut reading = String::new();
        if self.view == InlineTextDiffView::Final {
            let text = self.final_text.map_or_else(
                || {
                    self.segments
                        .iter()
                        .filter(|segment| segment.kind != InlineSegmentKind::Removed)
                        .map(|segment| segment.text.as_str())
                        .collect::<String>()
                },
                str::to_owned,
            );
            job.append(&text, 0.0, plain);
            reading = text;
        } else {
            let tokens = theme.tokens;
            for segment in self.segments {
                let format = match segment.kind {
                    InlineSegmentKind::Text => plain.clone(),
                    InlineSegmentKind::Removed => TextFormat {
                        color: tokens.danger.color(),
                        background: theme.tint(tokens.danger.color(), tokens.tint_subtle),
                        strikethrough: Stroke::new(1.0, tokens.danger.color()),
                        ..plain.clone()
                    },
                    InlineSegmentKind::Added => TextFormat {
                        color: tokens.success.color(),
                        background: theme.tint(tokens.success.color(), tokens.tint_subtle),
                        ..plain.clone()
                    },
                };
                job.append(&segment.text, 0.0, format);
                // The change reads in words, as `<del>` and `<ins>` do.
                match segment.kind {
                    InlineSegmentKind::Text => reading.push_str(&segment.text),
                    InlineSegmentKind::Removed => {
                        reading.push_str(" [deleted: ");
                        reading.push_str(&segment.text);
                        reading.push_str("] ");
                    }
                    InlineSegmentKind::Added => {
                        reading.push_str(" [inserted: ");
                        reading.push_str(&segment.text);
                        reading.push_str("] ");
                    }
                }
            }
        }
        job.wrap.max_width = ui.available_width();
        let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
        let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::hover());
        ui.painter().galley(rect.min, galley, theme.text());
        response.describe(&|| WidgetInfo::labeled(Role::Label, true, reading.trim()));
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-TEXT-DIFF-4.1, 4.2: one contiguous change, cut to bounded context.
    #[test]
    fn excerpts_one_change() {
        let parts = split_text_diff("the cat sat", "the dog sat");
        assert_eq!(
            (
                parts.prefix.as_str(),
                parts.removed.as_str(),
                parts.added.as_str(),
                parts.suffix.as_str()
            ),
            ("the ", "cat", "dog", " sat")
        );
        let segments =
            inline_text_diff_excerpt("abcdefgh-x-ijklmnop", "abcdefgh-y-ijklmnop", 3, 100);
        let texts: Vec<_> = segments.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(texts, vec!["\u{2026}gh-", "x", "y", "-ij\u{2026}"]);
        assert_eq!(inline_text_diff_excerpt("", "new", 24, 100).len(), 1);
        assert_eq!(inline_text_diff_excerpt("aé", "aè", 0, 100).len(), 2);
    }

    // RC-TEXT-DIFF-4.3: every changed run of words.
    #[test]
    fn diffs_inline_words() {
        let kinds: Vec<_> = inline_word_diff("a red car", "a blue car")
            .into_iter()
            .map(|s| s.kind)
            .collect();
        assert_eq!(
            kinds,
            vec![
                InlineSegmentKind::Text,
                InlineSegmentKind::Removed,
                InlineSegmentKind::Added,
                InlineSegmentKind::Text
            ]
        );
    }
}
