//! A composer's message: its text and the pills in it (RC-MESSAGE-COMPOSER-4.2, 4.3, 4.9), and
//! how an edit of the text moves them.

use std::ops::Range;

use crate::text_mask::MaskEdit;

/// What a pill stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub enum TokenKind {
    /// A person, written `@Label`.
    Mention,
    /// A command for the host to act on, written `/label`.
    Command,
    /// A record the host names, written as its label.
    Reference,
}

impl TokenKind {
    /// The character that starts the pill's text.
    pub fn trigger(self) -> &'static str {
        match self {
            Self::Mention => "@",
            Self::Command => "/",
            Self::Reference => "",
        }
    }
}

/// A pill in a message: its byte range in the text, what it stands for, its id and label
/// (RC-MESSAGE-COMPOSER-4.3).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct MessageToken {
    /// The pill's text (`@Maria Santos`), in bytes of the message's text.
    pub range: Range<usize>,
    /// What it stands for.
    pub kind: TokenKind,
    /// The host's id for it.
    pub id: String,
    /// Its label, without the trigger.
    pub label: String,
    /// The pill's text is its label alone, without the trigger, as for an element of a viewer
    /// mentioned by its path (RC-MESSAGE-COMPOSER-4.10).
    #[cfg_attr(feature = "persistence", serde(default))]
    pub bare: bool,
}

impl MessageToken {
    /// A pill of `kind` for `id`, labelled `label`, placed by the composer.
    pub fn new(kind: TokenKind, id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            range: 0..0,
            kind,
            id: id.into(),
            label: label.into(),
            bare: false,
        }
    }

    /// Shows the pill as its label alone, without its trigger (`schematic:C4:pin2` rather than
    /// `@schematic:C4:pin2`).
    #[must_use]
    pub fn without_trigger(mut self) -> Self {
        self.bare = true;
        self
    }

    /// The text the pill stands as in the message: its trigger and label, or its label alone when
    /// [`MessageToken::bare`].
    pub fn text(&self) -> String {
        if self.bare {
            self.label.clone()
        } else {
            format!("{}{}", self.kind.trigger(), self.label)
        }
    }
}

/// A message: Markdown text with a line per paragraph and the pills in it, in order
/// (RC-MESSAGE-COMPOSER-4.2).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct ComposerMessage {
    /// The text, pills as their text.
    pub text: String,
    /// The pills, by their ranges in the text, in order.
    pub tokens: Vec<MessageToken>,
}

impl ComposerMessage {
    /// A message of plain text.
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            tokens: Vec::new(),
        }
    }

    /// Whether there is nothing to send: blank text and no reference (a message of references
    /// alone is not blank, RC-MESSAGE-COMPOSER-4.9).
    pub fn is_blank(&self) -> bool {
        self.text.trim().is_empty() && !self.tokens.iter().any(|t| t.kind == TokenKind::Reference)
    }

    /// Whether the message is empty.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Empties it.
    pub fn clear(&mut self) {
        self.text.clear();
        self.tokens.clear();
    }

    /// Keeps the pills whose ranges still hold their text, in order.
    pub(crate) fn sanitized(mut self) -> Self {
        let text = &self.text;
        self.tokens
            .retain(|t| text.get(t.range.clone()).is_some_and(|run| run == t.text()));
        self.tokens.sort_by_key(|t| t.range.start);
        let mut end = 0;
        self.tokens.retain(|t| {
            let keep = t.range.start >= end;
            if keep {
                end = t.range.end;
            }
            keep
        });
        self
    }

    /// Inserts `token` at byte `at` (in place of `at..to`), a space after it unless one follows,
    /// and returns the byte after the space.
    pub(crate) fn insert_token(&mut self, at: usize, to: usize, mut token: MessageToken) -> usize {
        let pill = token.text();
        let reuse = self.text[to..].starts_with(' ');
        let inserted = if reuse {
            pill.clone()
        } else {
            format!("{pill} ")
        };
        self.replace(at, to, &inserted);
        token.range = at..at + pill.len();
        let index = self.tokens.partition_point(|t| t.range.start < at);
        self.tokens.insert(index, token);
        at + pill.len() + 1
    }

    /// Replaces `from..to` with `insert`, dropping pills inside and moving those after.
    pub(crate) fn replace(&mut self, from: usize, to: usize, insert: &str) {
        self.text.replace_range(from..to, insert);
        let shift = insert.len().cast_signed() - (to - from).cast_signed();
        self.tokens.retain_mut(|t| {
            if t.range.end <= from {
                true
            } else if t.range.start >= to {
                t.range = shift_range(&t.range, shift);
                true
            } else {
                false
            }
        });
    }

    /// Follows an edit of the text by the text box: pills before it stay, pills after it move,
    /// and pills it touched go.
    pub(crate) fn follow_edit(&mut self, new_text: &str) {
        let edit = MaskEdit::between(&self.text, new_text);
        let from = edit.before.len();
        let to = from + edit.removed.len();
        let shift = edit.inserted.len().cast_signed() - edit.removed.len().cast_signed();
        self.tokens.retain_mut(|t| {
            if t.range.end <= from {
                true
            } else if t.range.start >= to {
                t.range = shift_range(&t.range, shift);
                true
            } else {
                false
            }
        });
        new_text.clone_into(&mut self.text);
    }
}

impl From<&str> for ComposerMessage {
    fn from(text: &str) -> Self {
        Self::plain(text)
    }
}

impl From<String> for ComposerMessage {
    fn from(text: String) -> Self {
        Self::plain(text)
    }
}

fn shift_range(range: &Range<usize>, shift: isize) -> Range<usize> {
    range.start.saturating_add_signed(shift)..range.end.saturating_add_signed(shift)
}

/// A trigger being typed: the byte of its `@` or `/`, its kind and the query after it, when it
/// starts a line or follows a space and the caret is after it on the same line, outside pills
/// (RC-MESSAGE-COMPOSER-4.4).
pub(crate) fn trigger_query(
    message: &ComposerMessage,
    caret: usize,
    kinds: &[TokenKind],
) -> Option<(usize, TokenKind, String)> {
    let text = &message.text;
    let line_start = text[..caret].rfind('\n').map_or(0, |i| i + 1);
    let line = &text[line_start..caret];
    let mut found = None;
    for (i, c) in line.char_indices() {
        let kind = match c {
            '@' => TokenKind::Mention,
            '/' => TokenKind::Command,
            _ => continue,
        };
        if !kinds.contains(&kind) {
            continue;
        }
        let starts = i == 0 || line[..i].ends_with([' ', '\t']);
        let in_pill = message
            .tokens
            .iter()
            .any(|t| t.range.start <= line_start + i && line_start + i < t.range.end);
        if starts && !in_pill {
            found = Some((line_start + i, kind));
        }
    }
    let (at, kind) = found?;
    let query = &text[at + 1..caret];
    // A query runs to the caret over words, but a pill or a double space ends it.
    if query.starts_with(' ')
        || query.contains("  ")
        || message
            .tokens
            .iter()
            .any(|t| t.range.start > at && t.range.start < caret)
    {
        return None;
    }
    Some((at, kind, query.to_owned()))
}

/// Whether `label` matches `query`: every word of the query starts a word of the label, ignoring
/// case (UIC-COMPLETION-LIST-2.1); an empty query matches everything.
pub(crate) fn label_matches(label: &str, query: &str) -> bool {
    let label = label.to_lowercase();
    let words: Vec<&str> = label.split_whitespace().collect();
    query
        .to_lowercase()
        .split_whitespace()
        .all(|q| words.iter().any(|w| w.starts_with(q)) || label.starts_with(q))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_pill() -> ComposerMessage {
        let mut message = ComposerMessage::plain("Hi  there");
        message.insert_token(
            3,
            3,
            MessageToken::new(TokenKind::Mention, "1", "Ana Lopez"),
        );
        message
    }

    // RC-MESSAGE-COMPOSER-4.3: a pill goes in as its text with a space, and edits around it move
    // it.
    #[test]
    fn pills_follow_edits() {
        let mut message = with_pill();
        assert_eq!(message.text, "Hi @Ana Lopez there");
        assert_eq!(&message.text[message.tokens[0].range.clone()], "@Ana Lopez");
        message.follow_edit("Oh, hi @Ana Lopez there");
        assert_eq!(&message.text[message.tokens[0].range.clone()], "@Ana Lopez");
        message.follow_edit("Oh, hi @Ana Lopez there!");
        assert_eq!(message.tokens.len(), 1);
        message.follow_edit("Oh, hi @Ana Lope there!");
        assert_eq!(message.tokens.len(), 0);
    }

    // RC-MESSAGE-COMPOSER-4.4: `@` and `/` start a query at a line's start or after a space.
    #[test]
    fn finds_trigger_queries() {
        let kinds = [TokenKind::Mention, TokenKind::Command];
        let message = ComposerMessage::plain("Ask @an");
        assert_eq!(
            trigger_query(&message, 7, &kinds),
            Some((4, TokenKind::Mention, "an".to_owned()))
        );
        let message = ComposerMessage::plain("/sum");
        assert_eq!(
            trigger_query(&message, 4, &kinds),
            Some((0, TokenKind::Command, "sum".to_owned()))
        );
        let message = ComposerMessage::plain("a/b mail@x");
        assert_eq!(trigger_query(&message, 3, &kinds), None);
        assert_eq!(trigger_query(&message, 10, &kinds), None);
        assert_eq!(trigger_query(&with_pill(), 13, &kinds), None);
    }

    // UIC-COMPLETION-LIST-2.1: words of the query start words of the label.
    #[test]
    fn matches_labels_by_word() {
        assert!(label_matches("Ana Lopez", "lo"));
        assert!(label_matches("Ana Lopez", "ana l"));
        assert!(label_matches("Ana Lopez", ""));
        assert!(!label_matches("Ana Lopez", "pez"));
    }

    // RC-MESSAGE-COMPOSER-4.9: references alone are not blank; stale pills are dropped.
    #[test]
    fn blank_and_sanitized() {
        let mut message = ComposerMessage::default();
        message.insert_token(0, 0, MessageToken::new(TokenKind::Reference, "r", "Report"));
        assert!(!message.is_blank());
        let mut stale = with_pill();
        stale.text = "changed text here".to_owned();
        assert_eq!(stale.sanitized().tokens.len(), 0);
    }
}
