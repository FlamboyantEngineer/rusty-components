//! A composer's message: its text and the pills in it (RC-MESSAGE-COMPOSER-4.2, 4.3, 4.8), and
//! how an edit of the text moves them.

use std::ops::Range;

use crate::common::part::str_part;
use crate::common::sort::OrderOnce as _;
use crate::completion::spaced;
use crate::text_mask::MaskEdit;
use crate::token_text::shift_range;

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
    /// An entry of one of the host's own trigger vocabularies, written as the trigger's character
    /// and its label ([`MessageToken::trigger`], RC-MESSAGE-COMPOSER-4.13).
    Trigger,
}

impl TokenKind {
    /// The character that starts the pill's text.
    pub fn trigger(self) -> &'static str {
        match self {
            Self::Mention => "@",
            Self::Command => "/",
            Self::Reference | Self::Trigger => "",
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
    /// The host trigger a [`TokenKind::Trigger`] pill came from (RC-MESSAGE-COMPOSER-4.13).
    #[cfg_attr(feature = "persistence", serde(default))]
    pub trigger: Option<TokenTrigger>,
}

/// The host trigger a pill came from: the vocabulary's id and the character that opened it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct TokenTrigger {
    /// The vocabulary's id ([`ComposerTrigger`](super::ComposerTrigger)'s).
    pub id: String,
    /// The character its text starts with.
    pub character: char,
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
            trigger: None,
        }
    }

    /// A pill for an entry of the host trigger `id` that `character` opens
    /// (RC-MESSAGE-COMPOSER-4.13).
    pub fn from_trigger(
        trigger: impl Into<String>,
        character: char,
        id: impl Into<String>,
        label: impl Into<String>,
    ) -> Self {
        Self {
            trigger: Some(TokenTrigger {
                id: trigger.into(),
                character,
            }),
            ..Self::new(TokenKind::Trigger, id, label)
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
        match &self.trigger {
            _ if self.bare => self.label.clone(),
            Some(trigger) if self.kind == TokenKind::Trigger => {
                format!("{}{}", trigger.character, self.label)
            }
            _ => format!("{}{}", self.kind.trigger(), self.label),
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

    /// The message with a reference pill over each web address written in it as plain text, its id
    /// and label the address as written (RC-MESSAGE-COMPOSER-4.15): not in links, code, math or
    /// HTML of its Markdown, nor under a pill that is there. The text stays as it is.
    #[must_use]
    pub fn with_web_links(mut self) -> Self {
        if let Some(tokens) = crate::web_links::with_addresses(&self.text, &self.tokens, true) {
            self.tokens = tokens;
        }
        self
    }

    /// Whether there is nothing to send: blank text and no reference (a message of references
    /// alone is not blank, RC-MESSAGE-COMPOSER-4.8).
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
        self.tokens.order_by_key(|t| t.range.start);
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
        token.range = at..at + pill.len();
        let end = token.range.end;
        let inserted = spaced(pill, str_part(&self.text, to..));
        self.replace(at, to, &inserted);
        let index = self.tokens.partition_point(|t| t.range.start < at);
        self.tokens.insert(index, token);
        end + 1
    }

    /// Replaces `from..to` with `fragment`, whose pills lie in its own text, and returns the byte
    /// after it. Fragment pills that do not hold their text, or overlap, are dropped
    /// (RC-MESSAGE-COMPOSER-4.12).
    pub(crate) fn replace_with(&mut self, from: usize, to: usize, fragment: &Self) -> usize {
        let fragment = fragment.clone().sanitized();
        self.replace(from, to, &fragment.text);
        let index = self.tokens.partition_point(|t| t.range.start < from);
        let moved = fragment.tokens.into_iter().map(|mut token| {
            token.range = token.range.start + from..token.range.end + from;
            token
        });
        self.tokens.splice(index..index, moved);
        from + fragment.text.len()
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
    /// and pills it touched go. `caret`, the byte offset in `new_text` of the collapsed caret
    /// after the edit, places it in a run of equal characters, so typing a pill's first character
    /// just before it keeps the pill.
    pub(crate) fn follow_edit(&mut self, new_text: &str, caret: Option<usize>) {
        let edit = MaskEdit::around(&self.text, new_text, caret);
        let from = edit.before.len();
        let to = from + edit.removed.len();
        let end = from + edit.inserted.len();
        self.replace(from, to, str_part(new_text, from..end));
    }

    /// Gives back the pills an edit from `before` put back in one piece, such as an undo: those
    /// of the latest of `earlier` messages with this text (RC-MESSAGE-COMPOSER-4.3). Text typed
    /// out letter by letter stays text.
    pub(crate) fn restore_pills(&mut self, before: &str, earlier: &[Self]) {
        let edit = MaskEdit::between(before, &self.text);
        let put_back = edit.before.len()..edit.before.len() + edit.inserted.len();
        let Some(earlier) = earlier.iter().rev().find(|m| m.text == self.text) else {
            return;
        };
        for token in &earlier.tokens {
            let whole = put_back.start <= token.range.start && token.range.end <= put_back.end;
            let free = !self
                .tokens
                .iter()
                .any(|t| t.range.start < token.range.end && token.range.start < t.range.end);
            if whole && free {
                self.tokens.push(token.clone());
            }
        }
        self.tokens.order_by_key(|t| t.range.start);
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

/// A trigger being typed: the byte of its character, the index of its opener in `openers`
/// (each a character and whether its query may hold single spaces) and the query after it, when
/// it starts a line or follows a space and the caret is after it on the same line, outside pills
/// (RC-MESSAGE-COMPOSER-4.4, 4.13).
pub(crate) fn trigger_query(
    message: &ComposerMessage,
    caret: usize,
    openers: &[(char, bool)],
) -> Option<(usize, usize, String)> {
    let text = &message.text;
    let line_start = str_part(text, ..caret).rfind('\n').map_or(0, |i| i + 1);
    let line = str_part(text, line_start..caret);
    let mut found = None;
    for (i, c) in line.char_indices() {
        let Some(opener) = openers.iter().position(|(o, _)| *o == c) else {
            continue;
        };
        let starts = i == 0 || str_part(line, ..i).ends_with([' ', '\t']);
        let in_pill = message
            .tokens
            .iter()
            .any(|t| t.range.start <= line_start + i && line_start + i < t.range.end);
        if starts && !in_pill {
            found = Some((line_start + i, opener, c.len_utf8()));
        }
    }
    let (at, opener, width) = found?;
    let query = str_part(text, at + width..caret);
    let &(_, spaces) = openers.get(opener)?;
    // A query runs to the caret over words, but a pill or a double space ends it, and any space
    // when its opener takes none.
    if query.starts_with(' ')
        || query.contains("  ")
        || (!spaces && query.contains(' '))
        || message
            .tokens
            .iter()
            .any(|t| t.range.start > at && t.range.start < caret)
    {
        return None;
    }
    Some((at, opener, query.to_owned()))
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
        assert_eq!(
            str_part(&message.text, message.tokens[0].range.clone()),
            "@Ana Lopez"
        );
        message.follow_edit("Oh, hi @Ana Lopez there", None);
        assert_eq!(
            str_part(&message.text, message.tokens[0].range.clone()),
            "@Ana Lopez"
        );
        message.follow_edit("Oh, hi @Ana Lopez there!", None);
        assert_eq!(message.tokens.len(), 1);
        message.follow_edit("Oh, hi @Ana Lope there!", None);
        assert_eq!(message.tokens.len(), 0);
    }

    // RC-MESSAGE-COMPOSER-4.4: `@` and `/` start a query at a line's start or after a space.
    #[test]
    fn finds_trigger_queries() {
        let kinds = [('@', true), ('/', true)];
        let message = ComposerMessage::plain("Ask @an");
        assert_eq!(
            trigger_query(&message, 7, &kinds),
            Some((4, 0, "an".to_owned()))
        );
        let message = ComposerMessage::plain("/sum");
        assert_eq!(
            trigger_query(&message, 4, &kinds),
            Some((0, 1, "sum".to_owned()))
        );
        let message = ComposerMessage::plain("a/b mail@x");
        assert_eq!(trigger_query(&message, 3, &kinds), None);
        assert_eq!(trigger_query(&message, 10, &kinds), None);
        assert_eq!(trigger_query(&with_pill(), 13, &kinds), None);
    }

    // RC-MESSAGE-COMPOSER-4.13: a host trigger's query ends at a space unless it takes spaces.
    #[test]
    fn host_trigger_queries() {
        let openers = [('%', false), ('#', true)];
        let message = ComposerMessage::plain("Near %rib");
        assert_eq!(
            trigger_query(&message, 9, &openers),
            Some((5, 0, "rib".to_owned()))
        );
        let message = ComposerMessage::plain("%rib x");
        assert_eq!(trigger_query(&message, 6, &openers), None);
        let message = ComposerMessage::plain("#two words");
        assert_eq!(
            trigger_query(&message, 10, &openers),
            Some((0, 1, "two words".to_owned()))
        );
        let token = MessageToken::from_trigger("places", '%', "foz", "Foz");
        assert_eq!(token.text(), "%Foz");
    }

    // RC-MESSAGE-COMPOSER-4.12: a fragment goes in with its pills moved to where it lands.
    #[test]
    fn replaces_with_a_fragment() {
        let mut message = with_pill();
        let label = "Trip: porto";
        let fragment = ComposerMessage {
            text: label.to_owned(),
            tokens: vec![MessageToken {
                range: 0..label.len(),
                ..MessageToken::new(TokenKind::Reference, "porto", label)
            }],
        };
        let end = message.replace_with(0, 2, &fragment);
        assert_eq!(message.text, "Trip: porto @Ana Lopez there");
        assert_eq!(end, label.len());
        assert_eq!(message.tokens.len(), 2);
        assert_eq!(
            str_part(&message.text, message.tokens[1].range.clone()),
            "@Ana Lopez"
        );
    }

    // UIC-COMPLETION-LIST-2.1: words of the query start words of the label.
    #[test]
    fn matches_labels_by_word() {
        assert!(label_matches("Ana Lopez", "lo"));
        assert!(label_matches("Ana Lopez", "ana l"));
        assert!(label_matches("Ana Lopez", ""));
        assert!(!label_matches("Ana Lopez", "pez"));
    }

    // RC-MESSAGE-COMPOSER-4.2, 4.8: references alone are not blank; stale pills are dropped.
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
