//! Math in a comment's text, found before Markdown reads it (`specs/COMMENT-THREAD.md`,
//! RC-COMMENT-THREAD-3.7, after ui-components' `splitCommentMath`): `$…$` inline and `$$…$$`
//! display. The rules keep prices and other dollar signs text: an inline span opens on a `$`
//! followed by a non-space and closes on a `$` after a non-space that no digit follows. A `$`
//! after an odd run of backslashes is escaped. Math holds no backtick and no blank line, so code
//! spans and paragraphs keep their bounds.

/// A piece of a comment's text: plain text, or math with its source as written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CommentMathPart<'t> {
    /// Text with no math.
    Text(&'t str),
    /// Math: its LaTeX source, whether it is display math, and the text as written.
    Math {
        source: &'t str,
        display: bool,
        raw: &'t str,
    },
}

fn is_escaped(text: &str, at: usize) -> bool {
    let run = text
        .as_bytes()
        .get(..at)
        .unwrap_or_default()
        .iter()
        .rev()
        .take_while(|byte| **byte == b'\\')
        .count();
    run % 2 == 1
}

/// Whether the character at byte `at` is whitespace, or past either end.
fn is_space_at(text: &str, at: Option<usize>) -> bool {
    at.and_then(|at| text.get(at..))
        .and_then(|rest| rest.chars().next())
        .is_none_or(char::is_whitespace)
}

/// Whether the character ending at byte `end` (the one before it) is whitespace.
fn is_space_before(text: &str, end: usize) -> bool {
    text.get(..end)
        .unwrap_or_default()
        .chars()
        .next_back()
        .is_none_or(char::is_whitespace)
}

/// The first line at or after `from` that holds only spaces and tabs between two line breaks:
/// where those breaks are.
fn find_blank_line(text: &str, from: usize) -> Option<(usize, usize)> {
    let mut last: Option<usize> = None;
    for (at, byte) in text.bytes().enumerate().skip(from) {
        match (byte, last) {
            (b'\n', Some(start)) => return Some((start, at)),
            (b'\n', None) => last = Some(at),
            (b' ' | b'\t', _) => {}
            _ => last = None,
        }
    }
    None
}

/// Math may not hold a backtick or a blank line, and is not blank.
fn is_math_source(source: &str) -> bool {
    !source.trim().is_empty() && !source.contains('`') && find_blank_line(source, 0).is_none()
}

/// The end of `$$…$$` opened at `at`, after its closing `$$`.
fn read_display(text: &str, at: usize) -> Option<usize> {
    let mut from = at + 2;
    while let Some(found) = text.get(from..).unwrap_or_default().find("$$") {
        let close = from + found;
        if is_escaped(text, close) {
            from = close + 1;
            continue;
        }
        return is_math_source(text.get(at + 2..close).unwrap_or_default()).then_some(close + 2);
    }
    None
}

/// Where the next inline math may close and what cancels it before that. Neither depends on the
/// opening `$`, and both only move forward through the text, so any number of `$` costs one walk
/// of the text and not one each.
struct InlineEnds<'t> {
    text: &'t str,
    /// The first `$` at or after the opener that can close: not escaped, after a non-space and
    /// before no digit. `usize::MAX` once the text has no more, as below.
    close: usize,
    /// The first backtick.
    backtick: usize,
    /// The first blank line: the line breaks before and after it.
    blank: (usize, usize),
}

impl<'t> InlineEnds<'t> {
    fn new(text: &'t str) -> Self {
        let mut ends = Self {
            text,
            close: 0,
            backtick: 0,
            blank: (0, 0),
        };
        ends.advance(0);
        ends
    }

    /// Moves each end to the first at or after `from`; one that is further already stays.
    fn advance(&mut self, from: usize) {
        let text = self.text;
        if self.close <= from {
            self.close = text
                .get(from..)
                .unwrap_or_default()
                .match_indices('$')
                .map(|(at, _)| from + at)
                .find(|&at| {
                    !is_escaped(text, at)
                        && !is_space_before(text, at)
                        && !text
                            .get(at + 1..)
                            .unwrap_or_default()
                            .starts_with(|c: char| c.is_ascii_digit())
                })
                .unwrap_or(usize::MAX);
        }
        if self.backtick <= from {
            self.backtick = text
                .get(from..)
                .unwrap_or_default()
                .find('`')
                .map_or(usize::MAX, |at| from + at);
        }
        if self.blank.0 <= from {
            self.blank = find_blank_line(text, from).unwrap_or((usize::MAX, usize::MAX));
        }
    }

    /// The end of `$…$` opened at `at`, after its closing `$`.
    fn read(&mut self, at: usize) -> Option<usize> {
        if is_space_at(self.text, Some(at + 1))
            || self.text.get(at + 1..).unwrap_or_default().starts_with('$')
        {
            return None;
        }
        self.advance(at + 1);
        let open =
            self.close != usize::MAX && self.close < self.backtick && self.close <= self.blank.1;
        open.then(|| self.close + 1)
    }
}

/// Splits a comment's text into text and math, in order. Text with no math is one text part.
pub(crate) fn split_comment_math(text: &str) -> Vec<CommentMathPart<'_>> {
    let mut parts = Vec::new();
    let mut inline = InlineEnds::new(text);
    let mut start = 0;
    let mut next = text.find('$');
    while let Some(at) = next {
        if is_escaped(text, at) {
            next = text
                .get(at + 1..)
                .unwrap_or_default()
                .find('$')
                .map(|i| at + 1 + i);
            continue;
        }
        let display = text.get(at..).unwrap_or_default().starts_with("$$");
        let end = if display {
            read_display(text, at)
        } else {
            inline.read(at)
        };
        let Some(end) = end else {
            let skip = at + if display { 2 } else { 1 };
            next = text
                .get(skip..)
                .unwrap_or_default()
                .find('$')
                .map(|i| skip + i);
            continue;
        };
        if at > start {
            parts.push(CommentMathPart::Text(
                text.get(start..at).unwrap_or_default(),
            ));
        }
        let raw = text.get(at..end).unwrap_or_default();
        let source = if display {
            raw.get(2..raw.len() - 2).unwrap_or_default().trim()
        } else {
            raw.get(1..raw.len() - 1).unwrap_or_default()
        };
        parts.push(CommentMathPart::Math {
            source,
            display,
            raw,
        });
        start = end;
        next = text
            .get(end..)
            .unwrap_or_default()
            .find('$')
            .map(|i| end + i);
    }
    if start < text.len() || parts.is_empty() {
        parts.push(CommentMathPart::Text(text.get(start..).unwrap_or_default()));
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::{CommentMathPart::*, *};

    fn math(raw: &str) -> CommentMathPart<'_> {
        let display = raw.starts_with("$$");
        let source = if display {
            raw.get(2..raw.len() - 2).unwrap_or_default().trim()
        } else {
            raw.get(1..raw.len() - 1).unwrap_or_default()
        };
        Math {
            source,
            display,
            raw,
        }
    }

    // RC-COMMENT-THREAD-3.7: inline and display math between text.
    #[test]
    fn splits_inline_and_display_math() {
        assert_eq!(
            split_comment_math("Area $x^2$ and $$ \\frac{a}{b} $$ end"),
            vec![
                Text("Area "),
                math("$x^2$"),
                Text(" and "),
                math("$$ \\frac{a}{b} $$"),
                Text(" end"),
            ]
        );
    }

    // RC-COMMENT-THREAD-3.7: prices, escaped dollars and spaced dollars stay text.
    #[test]
    fn keeps_dollar_signs_that_are_not_math() {
        for text in [
            "It costs $5 and $10 today",
            "Pay $ 5 or $5 later",
            "Escaped \\$x\\$ stays",
            "No close $x",
            "Spaced $x $ close",
            "$$ $$",
            "Code $`x`$",
            "Two $a\n\nb$ paragraphs",
            "Empty $$",
        ] {
            assert_eq!(split_comment_math(text), vec![Text(text)], "{text}");
        }
    }

    // RC-COMMENT-THREAD-3.7: a close followed by a digit is skipped for a later one.
    #[test]
    fn skips_a_close_before_a_digit() {
        assert_eq!(
            split_comment_math("$a$1 b$ c"),
            vec![math("$a$1 b$"), Text(" c")]
        );
        assert_eq!(
            split_comment_math("é $é$ é"),
            vec![Text("é "), math("$é$"), Text(" é")]
        );
        assert_eq!(
            split_comment_math("Closing $x$5 b"),
            vec![Text("Closing $x$5 b")]
        );
    }

    // RC-COMMENT-THREAD-3.7: math ends before a backtick or a blank line, and what canceled one
    // `$` does not cancel a later one.
    #[test]
    fn a_canceled_opener_leaves_the_next_math() {
        assert_eq!(
            split_comment_math("$a `b` $c$"),
            vec![Text("$a `b` "), math("$c$")]
        );
        assert_eq!(
            split_comment_math("$a\n \t\n$b$ `$c$`"),
            vec![
                Text("$a\n \t\n"),
                math("$b$"),
                Text(" `"),
                math("$c$"),
                Text("`")
            ]
        );
        assert_eq!(split_comment_math("$a\nb$"), vec![math("$a\nb$")]);
        assert_eq!(split_comment_math("$a\n$\n"), vec![Text("$a\n$\n")]);
    }

    // RC-COMMENT-THREAD-3.7: the text is walked once however many `$` never close; these would
    // not finish if each `$` read the text again.
    #[test]
    fn unclosed_dollars_cost_one_walk() {
        let table = "| R1 | $0.10 | $1.00 | $12.50 |\n".repeat(20_000);
        assert_eq!(split_comment_math(&table), vec![Text(&table)]);
        let open = "$a ".repeat(200_000);
        assert_eq!(split_comment_math(&open), vec![Text(&open)]);
        let ticks = "$a` ".repeat(200_000);
        assert_eq!(split_comment_math(&ticks), vec![Text(&ticks)]);
    }

    // RC-COMMENT-THREAD-3.7: a spaced dollar inside math, an escaped backslash, display lines.
    #[test]
    fn reads_math_as_ui_components_does() {
        assert_eq!(
            split_comment_math("From $a $ to $b$"),
            vec![Text("From "), math("$a $ to $b$")]
        );
        assert_eq!(
            split_comment_math("Escaped \\\\$y$ reads"),
            vec![Text("Escaped \\\\"), math("$y$"), Text(" reads")]
        );
        let parts = split_comment_math("$$\na + b\n$$");
        assert!(matches!(
            parts.as_slice(),
            [Math {
                source: "a + b",
                display: true,
                ..
            }]
        ));
    }
}
