//! Math in a comment's text, found before Markdown reads it (`specs/COMMENT-THREAD.md`,
//! RC-COMMENT-THREAD-3.6, after ui-components' `splitCommentMath`): `$…$` inline and `$$…$$`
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
    let run = text.as_bytes()[..at]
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
    text[..end]
        .chars()
        .next_back()
        .is_none_or(char::is_whitespace)
}

/// A line holding only spaces and tabs between two line breaks.
fn has_blank_line(source: &str) -> bool {
    let mut lines = source.split('\n');
    lines.next();
    let mut lines = lines.peekable();
    while let Some(line) = lines.next() {
        if lines.peek().is_some() && line.chars().all(|c| c == ' ' || c == '\t') {
            return true;
        }
    }
    false
}

/// Math may not hold a backtick or a blank line, and is not blank.
fn is_math_source(source: &str) -> bool {
    !source.trim().is_empty() && !source.contains('`') && !has_blank_line(source)
}

/// The end of `$$…$$` opened at `at`, after its closing `$$`.
fn read_display(text: &str, at: usize) -> Option<usize> {
    let mut from = at + 2;
    while let Some(found) = text[from..].find("$$") {
        let close = from + found;
        if is_escaped(text, close) {
            from = close + 1;
            continue;
        }
        return is_math_source(&text[at + 2..close]).then_some(close + 2);
    }
    None
}

/// The end of `$…$` opened at `at`, after its closing `$`.
fn read_inline(text: &str, at: usize) -> Option<usize> {
    if is_space_at(text, Some(at + 1)) || text[at + 1..].starts_with('$') {
        return None;
    }
    let mut from = at + 1;
    while let Some(found) = text[from..].find('$') {
        let close = from + found;
        from = close + 1;
        let source = &text[at + 1..close];
        if source.contains('`') || has_blank_line(source) {
            return None;
        }
        if is_escaped(text, close) || is_space_before(text, close) {
            continue;
        }
        if text[close + 1..].starts_with(|c: char| c.is_ascii_digit()) {
            continue;
        }
        return Some(close + 1);
    }
    None
}

/// Splits a comment's text into text and math, in order. Text with no math is one text part.
pub(crate) fn split_comment_math(text: &str) -> Vec<CommentMathPart<'_>> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut next = text.find('$');
    while let Some(at) = next {
        if is_escaped(text, at) {
            next = text[at + 1..].find('$').map(|i| at + 1 + i);
            continue;
        }
        let display = text[at..].starts_with("$$");
        let end = if display {
            read_display(text, at)
        } else {
            read_inline(text, at)
        };
        let Some(end) = end else {
            let skip = at + if display { 2 } else { 1 };
            next = text[skip..].find('$').map(|i| skip + i);
            continue;
        };
        if at > start {
            parts.push(CommentMathPart::Text(&text[start..at]));
        }
        let raw = &text[at..end];
        let source = if display {
            raw[2..raw.len() - 2].trim()
        } else {
            &raw[1..raw.len() - 1]
        };
        parts.push(CommentMathPart::Math {
            source,
            display,
            raw,
        });
        start = end;
        next = text[end..].find('$').map(|i| end + i);
    }
    if start < text.len() || parts.is_empty() {
        parts.push(CommentMathPart::Text(&text[start..]));
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::{CommentMathPart::*, *};

    fn math(raw: &str) -> CommentMathPart<'_> {
        let display = raw.starts_with("$$");
        let source = if display {
            raw[2..raw.len() - 2].trim()
        } else {
            &raw[1..raw.len() - 1]
        };
        Math {
            source,
            display,
            raw,
        }
    }

    // RC-COMMENT-THREAD-3.6: inline and display math between text.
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

    // RC-COMMENT-THREAD-3.6: prices, escaped dollars and spaced dollars stay text.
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

    // RC-COMMENT-THREAD-3.6: a close followed by a digit is skipped for a later one.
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

    // RC-COMMENT-THREAD-3.6: a spaced dollar inside math, an escaped backslash, display lines.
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
