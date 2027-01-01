//! Web addresses written as plain text (RC-MARKDOWN-2.22): where they stand in a text, what is
//! never taken for one, and how a chip and a Markdown source show them. Finding one opens and
//! fetches nothing.

use std::borrow::Cow;
use std::ops::Range;

use pulldown_cmark::{Event, Options, Parser, Tag};

use crate::common::part::str_part;
use crate::common::sort::OrderOnce as _;
use crate::link_address::misleads;
use crate::{Glyph, MessageReferencePresentation, MessageToken, TokenKind};

/// The address a written web address opens: itself, or with `https://` before one that starts with
/// `www.`; none for what is no web address, names a user or a password, or holds a character that
/// hides or that a browser reads as another.
pub(crate) fn address(written: &str) -> Option<Cow<'_, str>> {
    if (written.chars()).any(|c| misleads(c) || c.is_whitespace() || c == '\\') {
        return None;
    }
    let bare = starts_with(written, "www.");
    let rest = if bare {
        written
    } else {
        let (scheme, rest) = written.split_once("://")?;
        let web = scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http");
        web.then_some(rest)?
    };
    let host = rest.split(['/', '?', '#']).next()?;
    if !names_host(host) || (bare && host.trim_end_matches('.').split('.').count() < 3) {
        return None;
    }
    Some(if bare {
        Cow::Owned(format!("https://{written}"))
    } else {
        Cow::Borrowed(written)
    })
}

/// Whether the part of an address before its path is a host with an optional port, without a user.
fn names_host(authority: &str) -> bool {
    // An IPv6 address stands in brackets, its colons with it.
    let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
        let Some((inside, after)) = rest.split_once(']') else {
            return false;
        };
        let valid = |c: char| c.is_ascii_hexdigit() || matches!(c, ':' | '.');
        if !inside.contains(':') || !inside.chars().all(valid) {
            return false;
        }
        match after.strip_prefix(':') {
            Some(port) => (None, Some(port)),
            None if after.is_empty() => (None, None),
            None => return false,
        }
    } else {
        match authority.split_once(':') {
            Some((host, port)) => (Some(host), Some(port)),
            None => (Some(authority), None),
        }
    };
    let numbered = port.is_none_or(|port| {
        port.is_empty() || (port.bytes().all(|b| b.is_ascii_digit()) && port.parse::<u16>().is_ok())
    });
    numbered
        && host.is_none_or(|host| {
            let host = host.strip_suffix('.').unwrap_or(host);
            host.split('.').all(|label| {
                !label.is_empty()
                    && (label.chars()).all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
            })
        })
}

/// Whether `text` starts with `prefix`, an ASCII one, in any case.
fn starts_with(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
}

/// Where a run that may be a web address ends at the latest: white space, what hides, the marks
/// that stand around an address and the punctuation of scripts that write no space after one.
fn ends(c: char) -> bool {
    c.is_whitespace()
        || misleads(c)
        || matches!(
            c,
            '<' | '>' | '"' | '`' | '|' | '\u{201c}' | '\u{201d}' | '\u{ab}' | '\u{bb}' | '\u{3000}'
                ..='\u{3011}'
                    | '\u{ff01}'
                    | '\u{ff08}'
                    | '\u{ff09}'
                    | '\u{ff0c}'
                    | '\u{ff1a}'
                    | '\u{ff1b}'
                    | '\u{ff1f}'
        )
}

/// How many bytes of `text`, which starts like a web address, belong to it: up to a character that
/// [`ends`] one or a bracket it did not open, without the punctuation of the sentence around it.
fn length(text: &str) -> usize {
    let mut open = Vec::new();
    let mut end = text.len();
    for (at, c) in text.char_indices() {
        let closed = match c {
            '(' => Some(')'),
            '[' => Some(']'),
            '{' => Some('}'),
            _ => None,
        };
        let unopened = matches!(c, ')' | ']' | '}') && open.pop() != Some(c);
        if ends(c) || unopened {
            end = at;
            break;
        }
        open.extend(closed);
    }
    let closing = |c: char| {
        matches!(
            c,
            '.' | ',' | ':' | ';' | '!' | '?' | '\'' | '*' | '_' | '~' | '\u{2019}' | '\u{2026}'
        )
    };
    str_part(text, ..end).trim_end_matches(closing).len()
}

/// The web addresses written in `text`, in order, without regard to Markdown.
fn find(text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut from = 0;
    for (at, c) in text.char_indices() {
        if at < from || !matches!(c, 'h' | 'H' | 'w' | 'W') {
            continue;
        }
        // Inside a word, a path or a mail address nothing starts, nor after a `!`, which would make
        // a link of Markdown an image. A run of `_` that opens emphasis (`_https://…_`, with no
        // word before it) is no part of a word.
        let before = str_part(text, ..at);
        let unscored = before.trim_end_matches('_');
        let inside = |c: char| {
            c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '+' | '@' | '/' | '\\' | '!')
        };
        let opens_emphasis = unscored.len() < before.len()
            && !(unscored.chars().next_back()).is_some_and(|c| inside(c) || c.is_alphanumeric());
        if !opens_emphasis && before.chars().next_back().is_some_and(inside) {
            continue;
        }
        let rest = str_part(text, at..);
        if !["http://", "https://", "www."]
            .iter()
            .any(|start| starts_with(rest, start))
        {
            continue;
        }
        let end = at + length(rest);
        // What is refused is passed whole, so no part of it becomes a link.
        from = end;
        if str_part(text, at..end).len() > 4 && address(str_part(text, at..end)).is_some() {
            found.push(at..end);
        }
    }
    found
}

/// Whether `text` may hold a web address: it spares nearly every text the parsing.
fn may_hold(text: &str) -> bool {
    text.contains("://") || (text.as_bytes().windows(4)).any(|w| w.eq_ignore_ascii_case(b"www."))
}

/// The web addresses written in the Markdown `text` as plain text, in order: not those of its
/// links, images, code, math, HTML and link definitions.
fn find_in_markdown(text: &str) -> Vec<Range<usize>> {
    if !may_hold(text) {
        return Vec::new();
    }
    let mut found = find(text);
    if found.is_empty() {
        return found;
    }
    let options = Options::ENABLE_MATH | Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    let parser = Parser::new_ext(text, options);
    let mut kept_out: Vec<Range<usize>> = (parser.reference_definitions().iter())
        .map(|(_, definition)| definition.span.clone())
        .collect();
    kept_out.extend(parser.into_offset_iter().filter_map(|(event, range)| {
        let own = matches!(
            event,
            Event::Start(Tag::CodeBlock(_) | Tag::Link { .. } | Tag::Image { .. } | Tag::HtmlBlock)
                | Event::Code(_)
                | Event::InlineMath(_)
                | Event::DisplayMath(_)
                | Event::Html(_)
                | Event::InlineHtml(_)
        );
        own.then_some(range)
    }));
    kept_out.order_by_key(|range| range.start);
    // Links hold images, and HTML blocks their lines: only the furthest end counts.
    let mut kept_out = kept_out.into_iter().peekable();
    let mut reached = 0;
    found.retain(|link| {
        while let Some(range) = kept_out.next_if(|range| range.start < link.end) {
            reached = reached.max(range.end);
        }
        reached <= link.start
    });
    found
}

/// The Markdown `text` with each web address written as plain text made a link. The addresses keep
/// their words; an authored link, code, math and HTML stay as written.
pub(crate) fn link_addresses(text: &str) -> Cow<'_, str> {
    let found = find_in_markdown(text);
    if found.is_empty() {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + found.len() * 16);
    let mut from = 0;
    for range in found {
        let written = str_part(text, range.clone());
        out.push_str(str_part(text, from..range.start));
        out.push('[');
        push_escaped(&mut out, written);
        out.push_str("](<");
        push_escaped(&mut out, &address(written).unwrap_or_default());
        out.push_str(">)");
        from = range.end;
    }
    out.push_str(str_part(text, from..));
    Cow::Owned(out)
}

/// `text` with its punctuation escaped, so Markdown reads none of it.
fn push_escaped(out: &mut String, text: &str) {
    for c in text.chars() {
        if c.is_ascii_punctuation() {
            out.push('\\');
        }
        out.push(c);
    }
}

/// The tokens of a text with a reference to each web address written in it that no token covers:
/// its id and its label are the address as written. `markdown` leaves out what Markdown keeps.
pub(crate) fn with_addresses(
    text: &str,
    tokens: &[MessageToken],
    markdown: bool,
) -> Option<Vec<MessageToken>> {
    let mut found = if markdown {
        find_in_markdown(text)
    } else if may_hold(text) {
        find(text)
    } else {
        Vec::new()
    };
    found.retain(|range| {
        !(tokens.iter()).any(|t| t.range.start < range.end && range.start < t.range.end)
    });
    if found.is_empty() {
        return None;
    }
    let mut all = tokens.to_vec();
    all.extend(found.into_iter().map(|range| {
        let written = str_part(text, range.clone());
        MessageToken {
            range,
            ..MessageToken::new(TokenKind::Reference, written, written)
        }
    }));
    all.order_by_key(|token| token.range.start);
    Some(all)
}

/// The address a token that stands for a web address opens: a reference named by the address it
/// shows.
pub(crate) fn token_address(token: &MessageToken) -> Option<Cow<'_, str>> {
    (token.kind == TokenKind::Reference && token.id == token.label)
        .then(|| address(&token.id))
        .flatten()
}

/// How the chip of a web address shows: a globe before the address, which it opens.
pub(crate) fn present(token: &MessageToken) -> Option<MessageReferencePresentation> {
    let href = token_address(token)?.into_owned();
    Some(MessageReferencePresentation {
        icon: Some(Glyph::GlobeAlt),
        href: Some(href),
        ..MessageReferencePresentation::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(text: &str) -> Vec<&str> {
        find_in_markdown(text)
            .into_iter()
            .map(|range| &text[range])
            .collect()
    }

    // RC-MARKDOWN-2.22: the address keeps its query, fragment and balanced brackets, and leaves the
    // sentence its punctuation.
    #[test]
    fn addresses_leave_the_sentence_its_punctuation() {
        let text = "Résumé (https://example.com/a_(b)?a=1&b=2#C4), then www.example.org/test.";
        assert_eq!(
            written(text),
            [
                "https://example.com/a_(b)?a=1&b=2#C4",
                "www.example.org/test"
            ]
        );
        for (text, address) in [
            ("See **https://example.org**, please", "https://example.org"),
            ("'https://example.org/a'?", "https://example.org/a"),
            ("[https://example.org/a]", "https://example.org/a"),
            ("HTTPS://EXAMPLE.ORG!", "HTTPS://EXAMPLE.ORG"),
            ("http://localhost:8080/x", "http://localhost:8080/x"),
            ("http://[::1]:80/x.", "http://[::1]:80/x"),
            ("link=https://example.org", "https://example.org"),
            ("詳細はhttps://example.org/a。次", "https://example.org/a"),
            ("Www.Example.Org", "Www.Example.Org"),
            ("https://münchen.example/ü", "https://münchen.example/ü"),
        ] {
            assert_eq!(written(text), [address], "{text}");
        }
    }

    // RC-MARKDOWN-2.22: authored links, code, math, HTML and what is no safe web address stay as
    // written.
    #[test]
    fn what_is_no_plain_web_address_stays() {
        for text in [
            "notes.txt",
            "javascript:alert(1)",
            "file:///C:/temp/plan",
            "https://user:secret@example.com/",
            "https://user@example.com/",
            "https://user:www.example.com@evil.example/",
            "https://",
            "https:///path",
            "https://example.com:99999/",
            "https://example..com/",
            "https://example.com\\@evil.example/",
            "ftp://www.example.com/a",
            "www.example",
            "www.",
            "xhttps://example.com",
            "Look!https://example.com",
            "a@www.example.com",
            "See [the plan](https://example.com) or <https://example.com>.",
            "[https://example.com](https://example.org)",
            "[plan]\n\n[plan]: https://example.com",
            "[plan]\n\n[plan]: www.example.com",
            "`https://example.org`",
            "```\nhttps://example.org\n```",
            "    https://example.org",
            "$x_{https://example.org}$",
            "$$\nhttps://example.org\n$$",
            "<div>https://example.org</div>",
            "<a href=\"https://example.org\">plan</a>",
            "![preview](https://example.org/plan.png)",
            "a@example.org",
        ] {
            assert_eq!(written(text), Vec::<&str>::new(), "{text}");
            assert_eq!(link_addresses(text), text);
        }
        for refused in [
            "https://example.com\nfile:///a",
            "https://example.com/\u{202e}gpj",
            "https://example.com/\u{0}",
            "javascript:alert(1)",
            " https://example.com",
        ] {
            assert_eq!(address(refused), None, "{refused:?}");
        }
    }

    // RC-MARKDOWN-2.22: Markdown reads each address as a link to it, its own marks included.
    #[test]
    fn addresses_become_links_of_the_same_words() {
        use crate::{MarkdownBlock, MarkdownInline};
        for (written, href) in [
            (
                "https://example.org/a_b_c*d*",
                "https://example.org/a_b_c*d",
            ),
            (
                "www.example.org/_a_?b=1&copy;=2",
                "https://www.example.org/_a_?b=1&copy;=2",
            ),
        ] {
            let source = link_addresses(written);
            let document = crate::parse_markdown(&source);
            let Some(MarkdownBlock::Paragraph(words)) = document.children.first() else {
                unreachable!("{source} reads as a paragraph");
            };
            let Some(MarkdownInline::Link {
                href: to, children, ..
            }) = words.first()
            else {
                unreachable!("{source} starts with a link");
            };
            assert_eq!(to, href);
            let shown = crate::markdown_plain_text(children);
            assert!(href.ends_with(&shown), "{shown}");
        }
    }

    // RC-MESSAGE-COMPOSER-4.15: a token that is there already keeps its text.
    #[test]
    fn addresses_join_the_tokens_of_a_message() {
        let text = "Order 7: https://example.org and www.example.com";
        let mut order = MessageToken::new(TokenKind::Reference, "o-7", "Order 7");
        order.range = 0..7;
        let all = with_addresses(text, std::slice::from_ref(&order), true).unwrap();
        let labels: Vec<_> = all.iter().map(|token| token.label.as_str()).collect();
        assert_eq!(
            labels,
            ["Order 7", "https://example.org", "www.example.com"]
        );
        for token in &all {
            assert_eq!(&text[token.range.clone()], token.label);
        }
        assert_eq!(with_addresses(text, &all, true), None);
    }
}
