//! Mention and command tokens in a chat text part: listed, split out of plain text, and carried
//! through Markdown as markers that its text turns back into pills (`specs/CHAT-PARTS.md`,
//! after ui-components' `chat-text-tokens.ts`).

use egui::{Color32, Margin, text::TextFormat};
use rusty_theme::{Theme, Weight};

use crate::common::sort::OrderOnce as _;
use crate::{MessageToken, TokenKind};

// A marker is an interlinear annotation anchor, a separator, the token's position and a
// terminator, which Markdown reads as ordinary text. The text's own annotation characters are
// dropped first, so its text cannot spell a marker.
const ANCHOR: char = '\u{FFF9}';
const SEPARATOR: char = '\u{FFFA}';
const END: char = '\u{FFFB}';

/// A run of text, or a token by its position among the listed tokens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TokenPiece<'t> {
    Text(&'t str),
    Token(usize),
}

/// The tokens that lie within `text` on character boundaries, in order of their start, without
/// any that overlaps another (RC-CHAT-PARTS-2.3).
pub(crate) fn list_text_tokens<'t>(
    text: &str,
    tokens: &'t [MessageToken],
) -> Vec<&'t MessageToken> {
    let mut sorted: Vec<&MessageToken> = tokens
        .iter()
        .filter(|token| {
            let range = &token.range;
            range.start < range.end
                && range.end <= text.len()
                && text.is_char_boundary(range.start)
                && text.is_char_boundary(range.end)
        })
        .collect();
    sorted.order_by_key(|token| token.range.start);
    let mut listed: Vec<&MessageToken> = Vec::new();
    for token in sorted {
        if listed
            .last()
            .is_none_or(|previous| token.range.start >= previous.range.end)
        {
            listed.push(token);
        }
    }
    listed
}

/// Splits `text` at the listed tokens, each token by its position in `listed`.
pub(crate) fn split_text_tokens<'t>(
    text: &'t str,
    listed: &[&MessageToken],
) -> Vec<TokenPiece<'t>> {
    let mut pieces = Vec::new();
    let mut from = 0;
    for (index, token) in listed.iter().enumerate() {
        if token.range.start > from {
            pieces.push(TokenPiece::Text(
                text.get(from..token.range.start).unwrap_or_default(),
            ));
        }
        pieces.push(TokenPiece::Token(index));
        from = token.range.end;
    }
    if from < text.len() {
        pieces.push(TokenPiece::Text(text.get(from..).unwrap_or_default()));
    }
    pieces
}

/// `run` without the marker characters, written as themselves or as character codes, which
/// Markdown would decode into them (RC-CHAT-PARTS-2.3).
fn without_markers(run: &str) -> String {
    let marker = |c: char| matches!(c, ANCHOR | SEPARATOR | END);
    let mut kept = String::with_capacity(run.len());
    for c in run.chars().filter(|c| !marker(*c)) {
        kept.push(c);
        // Checked as each code closes, so what is left around one spells no other.
        if c == ';'
            && let Some(at) = code_start(&kept)
            && character_code(kept.get(at..).unwrap_or_default()).is_some_and(marker)
        {
            kept.truncate(at);
        }
    }
    kept
}

/// Where the character code that ends `kept` starts. Only the characters a code can hold are
/// looked over, not the text before them: code is full of `;`.
fn code_start(kept: &str) -> Option<usize> {
    let body = kept.strip_suffix(';')?;
    let head = body.trim_end_matches(|c: char| c.is_ascii_alphanumeric());
    head.strip_suffix("&#").map(str::len)
}

/// The character `&#65529;` or `&#xFFF9;` stands for.
fn character_code(code: &str) -> Option<char> {
    let digits = code.strip_prefix("&#")?.strip_suffix(';')?;
    let value = match digits.strip_prefix(['x', 'X']) {
        Some(hex) => u32::from_str_radix(hex, 16),
        None => digits.parse(),
    };
    value.ok().and_then(char::from_u32)
}

/// The Markdown source with each listed token replaced by its marker.
pub(crate) fn write_token_source(text: &str, listed: &[&MessageToken]) -> String {
    let mut source = String::with_capacity(text.len() + listed.len() * 8);
    for piece in split_text_tokens(text, listed) {
        match piece {
            TokenPiece::Text(run) => source.push_str(&without_markers(run)),
            TokenPiece::Token(index) => {
                source.push(ANCHOR);
                source.push(SEPARATOR);
                source.push_str(&index.to_string());
                source.push(END);
            }
        }
    }
    source
}

/// Splits drawn text at its token markers; a marker of a token beyond `count` stays text.
pub(crate) fn split_token_markers(text: &str, count: usize) -> Vec<TokenPiece<'_>> {
    let opening: String = [ANCHOR, SEPARATOR].iter().collect();
    let mut pieces = Vec::new();
    let mut from = 0;
    let mut at = 0;
    while let Some(start) = text
        .get(at..)
        .unwrap_or_default()
        .find(&opening)
        .map(|offset| at + offset)
    {
        let digits_start = start + opening.len();
        let digits = text
            .get(digits_start..)
            .unwrap_or_default()
            .find(|c: char| !c.is_ascii_digit())
            .map_or(text.len(), |offset| digits_start + offset);
        let closed = text.get(digits..).unwrap_or_default().starts_with(END);
        let index = text
            .get(digits_start..digits)
            .unwrap_or_default()
            .parse::<usize>()
            .ok();
        match index {
            Some(index) if closed && index < count => {
                if start > from {
                    pieces.push(TokenPiece::Text(text.get(from..start).unwrap_or_default()));
                }
                pieces.push(TokenPiece::Token(index));
                from = digits + END.len_utf8();
                at = from;
            }
            _ => at = digits_start,
        }
    }
    if from < text.len() {
        pieces.push(TokenPiece::Text(text.get(from..).unwrap_or_default()));
    }
    pieces
}

/// The text with its markers written back as the tokens' labels, for code, which shows no pills.
pub(crate) fn restore_token_labels(text: &str, labels: &[String]) -> String {
    split_token_markers(text, labels.len())
        .into_iter()
        .map(|piece| match piece {
            TokenPiece::Text(run) => run,
            TokenPiece::Token(index) => labels.get(index).map_or("", String::as_str),
        })
        .collect()
}

/// A token's pill text: its trigger and label, or its label alone when bare.
pub(crate) fn token_label(token: &MessageToken) -> String {
    token.text()
}

/// A pill tinted from the text it sits in: `.ui-chat-parts__token { padding: 0 4px;
/// border-radius: sm; background: accent at --ref-tint; font-weight: medium }`; a command is
/// tinted from category 2 in the monospace face.
pub(crate) fn token_format(theme: &Theme, kind: TokenKind, mut format: TextFormat) -> TextFormat {
    let tokens = theme.tokens;
    let size = format.font_id.size;
    let (tint, font) = match kind {
        TokenKind::Command => (tokens.category_2.color(), theme.mono(size)),
        TokenKind::Mention | TokenKind::Reference | TokenKind::Trigger => {
            (theme.accent(), theme.font(size, Weight::Medium))
        }
    };
    format.font_id = font;
    format.background = Theme::mix(Color32::TRANSPARENT, tint, tokens.tint);
    format.background_margin = Margin::symmetric(4, 0);
    format.background_corner_radius = rusty_theme::radius(tokens.radius_sm);
    format.expand_bg = 0.0;
    format
}

#[cfg(test)]
mod tests {
    use super::{
        TokenPiece, code_start, list_text_tokens, restore_token_labels, split_token_markers,
        without_markers, write_token_source,
    };
    use crate::{MessageToken, TokenKind};

    fn token(range: std::ops::Range<usize>, label: &str) -> MessageToken {
        let mut token = MessageToken::new(TokenKind::Mention, label, label);
        token.range = range;
        token
    }

    // RC-CHAT-PARTS-2.3
    #[test]
    fn markers_round_trip_through_text() {
        let text = "Ask @Ana and @Ben\u{FFF9}.";
        let tokens = [
            token(13..17, "Ben"),
            token(4..8, "Ana"),
            token(5..9, "overlap"),
        ];
        let listed = list_text_tokens(text, &tokens);
        assert_eq!(listed.len(), 2);
        let source = write_token_source(text, &listed);
        assert!(!source.contains("@Ana"));
        let pieces = split_token_markers(&source, 2);
        assert_eq!(pieces[0], TokenPiece::Text("Ask "));
        assert_eq!(pieces[1], TokenPiece::Token(0));
        assert_eq!(pieces[3], TokenPiece::Token(1));
        assert_eq!(pieces[4], TokenPiece::Text("."));
        let labels = vec!["@Ana".to_owned(), "@Ben".to_owned()];
        assert_eq!(restore_token_labels(&source, &labels), "Ask @Ana and @Ben.");
        assert_eq!(split_token_markers(&source, 1).len(), 3);
    }

    // RC-CHAT-PARTS-2.3: a marker's code goes however it is split or nested, other codes stay, and
    // a `;` is matched with a code right before it only.
    #[test]
    fn drops_the_codes_of_markers_only() {
        for (run, kept) in [
            ("a&#65529;b", "ab"),
            ("a&#xFFF9;b", "ab"),
            ("a&#65\u{FFF9}529;b", "ab"),
            ("a&#65&#xFFF9;529;b", "ab"),
            ("a&#65;b", "a&#65;b"),
            ("&#65529 = 1;", "&#65529 = 1;"),
            ("let a = 1;", "let a = 1;"),
        ] {
            assert_eq!(without_markers(run), kept, "{run:?}");
        }
        assert_eq!(code_start("&# x = 1;"), None);
        assert_eq!(code_start("a&#65;"), Some(1));
    }
}
