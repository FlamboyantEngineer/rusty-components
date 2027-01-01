//! Pills inserted from outside the composer: a host's queue of requests, each applied once, in
//! order, to the conversation it names (RC-MESSAGE-COMPOSER-4.10).

use std::collections::VecDeque;

use super::message::MessageToken;

/// A request to insert pills at the composer's caret, made by a control outside it, such as a
/// "Mention" command in a directory or a viewer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposerInsertion {
    /// The request's number in its queue, reported back with its outcome.
    pub id: u64,
    /// The conversation it is for: a [`MessageComposer::persist_key`](crate::MessageComposer) or
    /// a [`Chat::conversation`](crate::Chat). `None` inserts into whichever conversation is shown.
    pub conversation: Option<String>,
    /// The pills, inserted one after another, each followed by a space.
    pub tokens: Vec<MessageToken>,
}

/// What became of a [`ComposerInsertion`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InsertOutcome {
    /// The pills are in the draft, the caret after them and focus in the text box.
    Inserted,
    /// Nothing changed: the composer shows another conversation than the one named.
    OtherConversation,
    /// Nothing changed: the composer is disabled.
    Disabled,
    /// Nothing changed: the composer is editing a message.
    Editing,
    /// Nothing changed: a sent message waits for the host's answer.
    Submitting,
    /// Nothing changed: the chat has no composer.
    Unavailable,
    /// Nothing changed: the pills, which cannot be cut, do not all fit under the composer's
    /// `max_length`.
    NoRoom,
}

/// The host's queue of [`ComposerInsertion`]s for one composer or chat. Push requests from any
/// control; the composer takes every request each time it is shown, applies or refuses each once,
/// in order, and reports the outcomes in its response.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// use rusty_components::{ComposerInsertions, MessageComposer, MessageToken, TokenKind};
/// let mut inserts = ComposerInsertions::default();
/// inserts.push(
///     Some("team"),
///     [
///         MessageToken::new(TokenKind::Mention, "u-ada", "Ada Lee"),
///         MessageToken::new(TokenKind::Mention, "u-sam", "Sam Rivera"),
///     ],
/// );
/// let composer = MessageComposer::new("chat")
///     .persist_key("team")
///     .insertions(&mut inserts)
///     .show(ui);
/// for (request, outcome) in composer.insertions {
///     println!("request {request}: {outcome:?}");
/// }
/// # });
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ComposerInsertions {
    next_id: u64,
    waiting: VecDeque<ComposerInsertion>,
}

impl ComposerInsertions {
    /// An empty queue.
    pub fn new() -> Self {
        Self::default()
    }

    /// Queues `tokens` for `conversation` (`None`: the one shown) and returns the request's id.
    /// The composer places each token itself, so their ranges are ignored.
    pub fn push(
        &mut self,
        conversation: Option<&str>,
        tokens: impl IntoIterator<Item = MessageToken>,
    ) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.waiting.push_back(ComposerInsertion {
            id,
            conversation: conversation.map(str::to_owned),
            tokens: tokens.into_iter().collect(),
        });
        id
    }

    /// The requests not taken yet, oldest first.
    pub fn waiting(&self) -> impl Iterator<Item = &ComposerInsertion> {
        self.waiting.iter()
    }

    /// Whether no request waits.
    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    /// Takes every waiting request, oldest first.
    pub(crate) fn take(&mut self) -> Vec<ComposerInsertion> {
        self.waiting.drain(..).collect()
    }
}

/// Why the composer cannot take insertions now, if it cannot.
#[derive(Clone, Copy, Debug)]
pub(crate) struct InsertGate {
    pub enabled: bool,
    pub editing: bool,
    pub submitting: bool,
}

impl InsertGate {
    /// The outcome of `request` for a composer showing `shown`: `None` when it can go in.
    pub(crate) fn refusal(
        self,
        request: &ComposerInsertion,
        shown: Option<&str>,
    ) -> Option<InsertOutcome> {
        if request
            .conversation
            .as_deref()
            .is_some_and(|asked| Some(asked) != shown)
        {
            Some(InsertOutcome::OtherConversation)
        } else if !self.enabled {
            Some(InsertOutcome::Disabled)
        } else if self.editing {
            Some(InsertOutcome::Editing)
        } else if self.submitting {
            Some(InsertOutcome::Submitting)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TokenKind;

    // RC-MESSAGE-COMPOSER-4.10: requests keep their order and ids, and are taken once.
    #[test]
    fn queues_in_order_once() {
        let mut queue = ComposerInsertions::new();
        let a = queue.push(None, [MessageToken::new(TokenKind::Mention, "1", "A")]);
        let b = queue.push(Some("c"), []);
        assert_eq!((a, b), (0, 1));
        let taken = queue.take();
        assert_eq!(taken.iter().map(|r| r.id).collect::<Vec<_>>(), [0, 1]);
        assert_eq!(queue.waiting().count(), 0);
        assert_eq!(queue.take().len(), 0);
    }

    // RC-MESSAGE-COMPOSER-4.10: another conversation comes first, then the composer's state.
    #[test]
    fn refusals() {
        let open = InsertGate {
            enabled: true,
            editing: false,
            submitting: false,
        };
        let mut queue = ComposerInsertions::new();
        queue.push(Some("a"), []);
        queue.push(None, []);
        let [named, any] = <[ComposerInsertion; 2]>::try_from(queue.take()).unwrap();
        assert_eq!(open.refusal(&named, Some("a")), None);
        assert_eq!(open.refusal(&any, Some("a")), None);
        assert_eq!(open.refusal(&any, None), None);
        assert_eq!(
            open.refusal(&named, Some("b")),
            Some(InsertOutcome::OtherConversation)
        );
        assert_eq!(
            open.refusal(&named, None),
            Some(InsertOutcome::OtherConversation)
        );
        let closed = InsertGate {
            enabled: false,
            ..open
        };
        assert_eq!(
            closed.refusal(&named, Some("b")),
            Some(InsertOutcome::OtherConversation)
        );
        assert_eq!(closed.refusal(&any, None), Some(InsertOutcome::Disabled));
        let editing = InsertGate {
            editing: true,
            ..open
        };
        assert_eq!(editing.refusal(&any, None), Some(InsertOutcome::Editing));
        let sending = InsertGate {
            submitting: true,
            ..open
        };
        assert_eq!(sending.refusal(&any, None), Some(InsertOutcome::Submitting));
    }
}
