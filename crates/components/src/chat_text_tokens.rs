//! Mention and command tokens in a chat text part: listed, split out of plain text, and carried
//! through Markdown as markers that its text turns back into pills (`specs/CHAT-PARTS.md`,
//! after ui-components' `chat-text-tokens.ts`).

use egui::{Color32, Margin, text::TextFormat};
use rusty_theme::{Theme, Weight};

use crate::common::part::str_part;
use crate::common::sort::OrderOnce as _;
use crate::{MessageToken, TokenKind};

// A marker is an interlinear annotation anchor, a key, a separator, the token's position and a
// terminator, which Markdown reads as ordinary text (ui-components' `chat-text-tokens.ts`). Text
// may hold anchors too, so the key is one that follows no anchor in the text, as written or with
// its character codes decoded: text cannot spell a marker's opening, and an anchor beside one
// cannot join it, since the opening holds only the one anchor. The key is the smallest number
// free, so it stays short however many anchors the text holds.
const ANCHOR: char = '\u{FFF9}';
const SEPARATOR: char = '\u{FFFA}';
const END: char = '\u{FFFB}';

/// The opening every marker of one text shares: the anchor, the text's key and the separator.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TokenMarker(String);

impl TokenMarker {
    /// The marker no part of `text` spells, as written or as Markdown decodes its character codes
    /// (RC-CHAT-PARTS-2.3).
    pub(crate) fn of(text: &str) -> Self {
        let mut keys = Vec::new();
        collect_keys(text, &mut keys);
        if text.contains("&#") {
            collect_keys(&decode_codes(text), &mut keys);
        }
        // One of the numbers up to the count of keys is free.
        let key = (0..=keys.len())
            .map(|key| key.to_string())
            .find(|key| !keys.contains(key))
            .unwrap_or_default();
        Self(format!("{ANCHOR}{key}{SEPARATOR}"))
    }
}

/// Adds the key of each anchor in `text` that a key and a separator follow.
fn collect_keys(text: &str, keys: &mut Vec<String>) {
    for (at, _) in text.match_indices(ANCHOR) {
        let after = str_part(text, at + ANCHOR.len_utf8()..);
        let digits = after.trim_start_matches(|c: char| c.is_ascii_digit());
        if digits.starts_with(SEPARATOR) {
            let key = str_part(after, ..after.len() - digits.len());
            keys.push(key.to_owned());
        }
    }
}

/// `text` with its character codes (`&#65529;`, `&#xFFF9;`) decoded, as Markdown reads them in
/// text and code alike; more than Markdown decodes, which can only rule out more keys.
fn decode_codes(text: &str) -> String {
    let mut decoded = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("&#") {
        decoded.push_str(str_part(rest, ..at));
        let code = str_part(rest, at..);
        let closed = code
            .find(';')
            .filter(|end| *end <= 12)
            .and_then(|end| Some((character_code(str_part(code, ..=end))?, end)));
        if let Some((character, end)) = closed {
            decoded.push(character);
            rest = str_part(code, end + 1..);
        } else {
            decoded.push_str("&#");
            rest = str_part(code, 2..);
        }
    }
    decoded.push_str(rest);
    decoded
}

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
            pieces.push(TokenPiece::Text(str_part(text, from..token.range.start)));
        }
        pieces.push(TokenPiece::Token(index));
        from = token.range.end;
    }
    if from < text.len() {
        pieces.push(TokenPiece::Text(str_part(text, from..)));
    }
    pieces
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

/// The Markdown source with each listed token replaced by its marker, the rest of the text as
/// written.
pub(crate) fn write_token_source(
    text: &str,
    listed: &[&MessageToken],
    marker: &TokenMarker,
) -> String {
    let mut source = String::with_capacity(text.len() + listed.len() * 8);
    for piece in split_text_tokens(text, listed) {
        match piece {
            TokenPiece::Text(run) => source.push_str(run),
            TokenPiece::Token(index) => {
                source.push_str(&marker.0);
                source.push_str(&index.to_string());
                source.push(END);
            }
        }
    }
    source
}

/// Splits drawn text at its token markers; a marker of a token beyond `count` stays text.
pub(crate) fn split_token_markers<'t>(
    text: &'t str,
    count: usize,
    marker: &TokenMarker,
) -> Vec<TokenPiece<'t>> {
    let opening = marker.0.as_str();
    let mut pieces = Vec::new();
    let mut from = 0;
    let mut at = 0;
    while let Some(start) = str_part(text, at..).find(opening).map(|offset| at + offset) {
        let digits_start = start + opening.len();
        let digits = str_part(text, digits_start..)
            .find(|c: char| !c.is_ascii_digit())
            .map_or(text.len(), |offset| digits_start + offset);
        let closed = str_part(text, digits..).starts_with(END);
        let index = str_part(text, digits_start..digits).parse::<usize>().ok();
        match index {
            Some(index) if closed && index < count => {
                if start > from {
                    pieces.push(TokenPiece::Text(str_part(text, from..start)));
                }
                pieces.push(TokenPiece::Token(index));
                from = digits + END.len_utf8();
                at = from;
            }
            _ => at = digits_start,
        }
    }
    if from < text.len() {
        pieces.push(TokenPiece::Text(str_part(text, from..)));
    }
    pieces
}

/// The text with its markers written back as the tokens' labels, for code, which shows no pills.
pub(crate) fn restore_token_labels(text: &str, labels: &[String], marker: &TokenMarker) -> String {
    split_token_markers(text, labels.len(), marker)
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
        TokenMarker, TokenPiece, decode_codes, list_text_tokens, restore_token_labels,
        split_token_markers, write_token_source,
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
        let marker = TokenMarker::of(text);
        let source = write_token_source(text, &listed, &marker);
        assert!(!source.contains("@Ana"));
        let pieces = split_token_markers(&source, 2, &marker);
        assert_eq!(pieces[0], TokenPiece::Text("Ask "));
        assert_eq!(pieces[1], TokenPiece::Token(0));
        assert_eq!(pieces[3], TokenPiece::Token(1));
        assert_eq!(pieces[4], TokenPiece::Text("\u{FFF9}."));
        let labels = vec!["@Ana".to_owned(), "@Ben".to_owned()];
        assert_eq!(
            restore_token_labels(&source, &labels, &marker),
            "Ask @Ana and @Ben\u{FFF9}."
        );
        assert_eq!(split_token_markers(&source, 1, &marker).len(), 3);
    }

    // RC-CHAT-PARTS-2.3: the key is the smallest that follows no anchor in the text, as written or
    // as its character codes decode; the text stays as written.
    #[test]
    fn the_key_is_one_the_text_does_not_spell() {
        for (text, key) in [
            ("plain", "0"),
            ("\u{FFF9}0\u{FFFA}", "1"),
            ("&#xFFF9;0&#65530; \u{FFF9}1\u{FFFA}", "2"),
            ("\u{FFF9}01\u{FFFA} \u{FFF9}\u{FFFA}", "0"),
        ] {
            let opening = format!("\u{FFF9}{key}\u{FFFA}");
            assert_eq!(TokenMarker::of(text), TokenMarker(opening), "{text:?}");
        }
        assert_eq!(
            decode_codes("a&#65529;b&#x41;&#65;c&#;&#xZZ;"),
            "a\u{FFF9}bAAc&#;&#xZZ;"
        );
        let text = "`&#xFFF9;` \u{FFFB} @Ana";
        let listed = [token(text.len() - 4..text.len(), "Ana")];
        let listed: Vec<&MessageToken> = listed.iter().collect();
        let source = write_token_source(text, &listed, &TokenMarker::of(text));
        assert!(source.starts_with("`&#xFFF9;` \u{FFFB} "), "{source:?}");
    }
}
