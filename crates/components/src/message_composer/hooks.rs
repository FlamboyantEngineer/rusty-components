//! The host's hooks into the composer's text box: pastes it sees first
//! (RC-MESSAGE-COMPOSER-4.12) and its own trigger vocabularies (RC-MESSAGE-COMPOSER-4.13).

use std::ops::Range;

use super::{ComposerMessage, ComposerSuggestion};

/// Text pasted into the composer, before it goes in (`onPaste`, RC-MESSAGE-COMPOSER-4.12).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposerPaste {
    /// The pasted text.
    pub text: String,
    /// The range of the shown message's text it replaces, in bytes: the selection, or the caret.
    pub range: Range<usize>,
}

/// What the host answers to a paste.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PasteAnswer {
    /// The composer pastes the plain text itself (`undefined`).
    Plain,
    /// The paste is refused and nothing changes (`null`).
    Refuse,
    /// This fragment, whose pills lie in its own text, replaces the range.
    Replace(ComposerMessage),
}

/// A closure answering pastes.
pub(crate) type PasteHook<'a> = Box<dyn FnMut(&ComposerPaste) -> PasteAnswer + 'a>;

/// What a host trigger's source answers for a query, asked each frame the list is wanted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TriggerAnswer {
    /// The answer is on its way: the list shows "Loading".
    Loading,
    /// The entries for the query, already filtered; none shows "No results".
    Ready(Vec<ComposerSuggestion>),
    /// The source failed: the list shows "Action failed".
    Failed,
}

/// A closure answering a trigger's query.
type Completions<'a> = Box<dyn FnMut(&str) -> TriggerAnswer + 'a>;

/// A host's own trigger: a character that opens its vocabulary, as `@` opens the mentions
/// (`triggers`, RC-MESSAGE-COMPOSER-4.13).
#[must_use]
pub struct ComposerTrigger<'a> {
    /// The vocabulary's stable identity, carried by its pills.
    pub(crate) id: String,
    /// The one character that opens it at a line's start or after a space.
    pub(crate) character: char,
    /// Names the list; "Suggestions" otherwise.
    pub(crate) label: Option<String>,
    /// The query may hold spaces, as a full name does.
    pub(crate) allows_spaces: bool,
    /// Its entries become reference pills, whose label keeps the character.
    pub(crate) inserts_references: bool,
    pub(crate) completions: Completions<'a>,
}

impl<'a> ComposerTrigger<'a> {
    /// A trigger `id` that `character` opens, whose entries for a query `completions` answers.
    /// The composer asks each frame the list is wanted, so a host answering later keeps its
    /// answers by query and returns [`TriggerAnswer::Loading`] until it has one.
    pub fn new(
        id: impl Into<String>,
        character: char,
        completions: impl FnMut(&str) -> TriggerAnswer + 'a,
    ) -> Self {
        Self {
            id: id.into(),
            character,
            label: None,
            allows_spaces: false,
            inserts_references: false,
            completions: Box::new(completions),
        }
    }

    /// Names the list for assistive technology.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Lets the query hold spaces.
    pub fn allows_spaces(mut self, allows: bool) -> Self {
        self.allows_spaces = allows;
        self
    }

    /// Inserts each chosen entry as a [`TokenKind::Reference`](crate::TokenKind::Reference) pill
    /// whose label keeps the character (`%Bonfim`), still carrying the trigger, so a transcript
    /// resolves it as a record reference (RC-MESSAGE-COMPOSER-4.14). Off by default: entries
    /// become [`TokenKind::Trigger`](crate::TokenKind::Trigger) pills.
    pub fn inserts_references(mut self, inserts: bool) -> Self {
        self.inserts_references = inserts;
        self
    }
}
