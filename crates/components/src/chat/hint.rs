//! What a send does now and its keys, for a placeholder that names them (`ChatComposerHint`,
//! RC-CHAT-4.10), and the composer's chords with sending with a modifier.

use egui::{Key, KeyboardShortcut, Modifiers};

use super::Chat;
use crate::{ComposerShortcuts, strings};

/// What sending does now (`ChatComposerHint` `action`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChatHintAction {
    /// Sends the message.
    Send,
    /// Queues it while a reply runs.
    Queue,
    /// Stops the reply and sends it at once.
    Steer,
    /// Saves the edit of a message or of a queued message.
    Save,
}

/// The composer's sending mode and its keys in words (`useChatComposerHint`), for
/// [`Chat::placeholder_with`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatComposerHint {
    /// What sending does now.
    pub action: ChatHintAction,
    /// The first chord that does it, such as "Ctrl+Enter"; `None` when no chord sends now.
    pub shortcut: Option<String>,
    /// The first chord that sends at once while a reply runs, when sending now is offered.
    pub send_now_shortcut: Option<String>,
    /// "Enter to queue", or empty without a chord.
    pub text: String,
}

impl ChatComposerHint {
    pub(super) fn new(
        ctx: &egui::Context,
        shortcuts: &ComposerShortcuts,
        action: ChatHintAction,
        blocked: bool,
        sends_now: bool,
    ) -> Self {
        let submit = if matches!(action, ChatHintAction::Queue | ChatHintAction::Steer) {
            &shortcuts.queue
        } else {
            &shortcuts.send
        };
        let format = |chord: Option<&KeyboardShortcut>| chord.map(|c| ctx.format_shortcut(c));
        let shortcut = if blocked {
            None
        } else {
            format(submit.first())
        };
        Self {
            action,
            text: shortcut
                .as_deref()
                .map(|chord| strings::chat_composer_hint(action, chord))
                .unwrap_or_default(),
            shortcut,
            send_now_shortcut: if sends_now {
                format(shortcuts.send_now.first())
            } else {
                None
            },
        }
    }
}

/// The composer's placeholder: a text, or one made from the hint.
pub(super) enum Placeholder<'a> {
    Text(String),
    Hint(Box<dyn Fn(&ChatComposerHint) -> String + 'a>),
}

impl Chat<'_> {
    /// The host's chords, or the composer's; sending with a modifier moves sending and queuing
    /// to Ctrl+Enter and keeps the chords that send now (RC-CHAT-4.7, 4.10).
    pub(super) fn composer_shortcuts(&self, with_modifier: bool) -> ComposerShortcuts {
        let given = self.shortcuts.clone();
        if !with_modifier {
            return given.unwrap_or_default();
        }
        let chord = KeyboardShortcut::new(Modifiers::COMMAND, Key::Enter);
        ComposerShortcuts {
            send: vec![chord],
            queue: vec![chord],
            send_now: given
                .map(|shortcuts| shortcuts.send_now)
                .unwrap_or_default(),
        }
    }
}
