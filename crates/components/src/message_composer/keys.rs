//! The message composer's chords and its recall of earlier messages.

use egui::{Key, KeyboardShortcut, Modifiers};

use super::ComposerMessage;

/// The chords that send, as ui-components' `shortcuts` (RC-MESSAGE-COMPOSER-1.2, 3.10). Each
/// action takes one or more chords; a key press matches a chord exactly, with no other modifier
/// held. `Modifiers::COMMAND` is Command on macOS and Ctrl elsewhere.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposerShortcuts {
    /// Sends while no reply runs, and saves an edit: Enter and Ctrl+Enter by default.
    pub send: Vec<KeyboardShortcut>,
    /// Sends for the host to queue while a reply runs: Enter by default.
    pub queue: Vec<KeyboardShortcut>,
    /// Sends at once while a reply runs: Ctrl+Enter by default.
    pub send_now: Vec<KeyboardShortcut>,
}

impl Default for ComposerShortcuts {
    fn default() -> Self {
        Self {
            send: vec![ENTER, COMMAND_ENTER],
            queue: vec![ENTER],
            send_now: vec![COMMAND_ENTER],
        }
    }
}

const ENTER: KeyboardShortcut = KeyboardShortcut::new(Modifiers::NONE, Key::Enter);
const COMMAND_ENTER: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Enter);

/// What a chord does in the composer's state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Chord {
    /// Send, or save an edit.
    Send,
    /// Send for the host to queue (while a reply runs).
    Queue,
    /// Send at once (while a reply runs).
    SendNow,
}

/// Whether `modifiers` with `key` is exactly `shortcut`.
pub(crate) fn matches(shortcut: KeyboardShortcut, key: Key, modifiers: Modifiers) -> bool {
    shortcut.logical_key == key && modifiers.matches_exact(shortcut.modifiers)
}

impl ComposerShortcuts {
    /// What a key press does: while a reply runs (and no edit), `queue` and `send_now` answer
    /// instead of `send`, and a chord in both queues; on a touch screen a bare Enter only breaks
    /// the line, and `send` without a chord left takes Ctrl+Enter (RC-MESSAGE-COMPOSER-1.7).
    pub(crate) fn chord(
        &self,
        key: Key,
        modifiers: Modifiers,
        replying: bool,
        touch: bool,
    ) -> Option<Chord> {
        let usable = |list: &[KeyboardShortcut]| -> Vec<KeyboardShortcut> {
            list.iter()
                .filter(|s| !(touch && **s == ENTER))
                .copied()
                .collect()
        };
        let hit = |list: &[KeyboardShortcut]| list.iter().any(|s| matches(*s, key, modifiers));
        if replying {
            let queue = usable(&self.queue);
            if hit(&queue) {
                return Some(Chord::Queue);
            }
            let now = usable(&self.send_now);
            if hit(&now) || (touch && now.is_empty() && matches(COMMAND_ENTER, key, modifiers)) {
                return Some(Chord::SendNow);
            }
            return None;
        }
        let send = usable(&self.send);
        if hit(&send) || (touch && send.is_empty() && matches(COMMAND_ENTER, key, modifiers)) {
            return Some(Chord::Send);
        }
        None
    }

    /// The chord the button advertises in its tooltip: the first one of the action the state's
    /// sending uses.
    pub(crate) fn advertised(&self, replying: bool, touch: bool) -> Option<KeyboardShortcut> {
        let list = if replying { &self.queue } else { &self.send };
        list.iter()
            .find(|s| !(touch && **s == ENTER))
            .copied()
            .or_else(|| touch.then_some(COMMAND_ENTER))
    }
}

/// Where recall stands among the reader's earlier messages (RC-MESSAGE-COMPOSER-3.5).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Recall {
    /// The entry shown, counted from the newest (0), and the text it showed.
    pub shown: Option<(usize, ComposerMessage)>,
}

impl Recall {
    /// The text Up or Down shows, if recall answers it: only while the draft is empty or shows
    /// the recalled entry unchanged.
    pub(crate) fn step(
        &mut self,
        history: &[ComposerMessage],
        draft: &ComposerMessage,
        up: bool,
    ) -> Option<ComposerMessage> {
        let unchanged = match &self.shown {
            Some((_, shown)) => shown == draft,
            None => draft.is_empty(),
        };
        if !unchanged || history.is_empty() {
            if !draft.is_empty() {
                self.shown = None;
            }
            return None;
        }
        let newest = history.len() - 1;
        match (self.shown.as_ref().map(|(i, _)| *i), up) {
            (None, true) => Some(self.show(history, Some(0))),
            (None, false) => None,
            (Some(i), true) => Some(self.show(history, Some((i + 1).min(newest)))),
            (Some(i), false) => Some(self.show(history, i.checked_sub(1))),
        }
    }

    /// Shows the entry `back` from the newest; past the newest, or past the oldest of a history
    /// that got shorter meanwhile, recall ends with an empty draft.
    fn show(&mut self, history: &[ComposerMessage], back: Option<usize>) -> ComposerMessage {
        self.shown = back.and_then(|back| Some((back, history.iter().rev().nth(back)?.clone())));
        self.shown
            .as_ref()
            .map(|(_, message)| message.clone())
            .unwrap_or_default()
    }

    /// Forgets the recalled entry once the reader changed it.
    pub(crate) fn edited(&mut self, draft: &ComposerMessage) {
        if self.shown.as_ref().is_some_and(|(_, shown)| shown != draft) {
            self.shown = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-MESSAGE-COMPOSER-1.2, 3.10: Enter and Ctrl+Enter send; while a reply runs Enter
    // queues and Ctrl+Enter sends now; Shift+Enter is no chord.
    #[test]
    fn chords_by_state() {
        let keys = ComposerShortcuts::default();
        let none = Modifiers::NONE;
        assert_eq!(
            keys.chord(Key::Enter, none, false, false),
            Some(Chord::Send)
        );
        assert_eq!(
            keys.chord(Key::Enter, Modifiers::COMMAND, false, false),
            Some(Chord::Send)
        );
        assert_eq!(keys.chord(Key::Enter, Modifiers::SHIFT, false, false), None);
        assert_eq!(
            keys.chord(Key::Enter, none, true, false),
            Some(Chord::Queue)
        );
        assert_eq!(
            keys.chord(Key::Enter, Modifiers::COMMAND, true, false),
            Some(Chord::SendNow)
        );
    }

    // RC-MESSAGE-COMPOSER-1.7: on a touch screen a bare Enter breaks the line.
    #[test]
    fn touch_enter_breaks_the_line() {
        let keys = ComposerShortcuts::default();
        assert_eq!(keys.chord(Key::Enter, Modifiers::NONE, false, true), None);
        assert_eq!(
            keys.chord(Key::Enter, Modifiers::COMMAND, false, true),
            Some(Chord::Send)
        );
        assert_eq!(keys.advertised(false, true), Some(COMMAND_ENTER));
        assert_eq!(keys.advertised(false, false), Some(ENTER));
    }

    // RC-MESSAGE-COMPOSER-3.5: Up walks back from the newest, Down forward and past the newest
    // empties; a change ends recall.
    #[test]
    fn recalls_earlier_messages() {
        let m = ComposerMessage::plain;
        let text = |found: Option<ComposerMessage>| found.map(|m| m.text);
        let history = [m("one"), m("two")];
        let mut recall = Recall::default();
        assert_eq!(
            text(recall.step(&history, &m(""), true)).as_deref(),
            Some("two")
        );
        assert_eq!(
            text(recall.step(&history, &m("two"), true)).as_deref(),
            Some("one")
        );
        assert_eq!(
            text(recall.step(&history, &m("one"), true)).as_deref(),
            Some("one")
        );
        assert_eq!(
            text(recall.step(&history, &m("one"), false)).as_deref(),
            Some("two")
        );
        assert_eq!(
            text(recall.step(&history, &m("two"), false)).as_deref(),
            Some("")
        );
        assert_eq!(recall.step(&history, &m(""), false), None);
        assert_eq!(
            text(recall.step(&history, &m(""), true)).as_deref(),
            Some("two")
        );
        recall.edited(&m("two!"));
        assert_eq!(recall.step(&history, &m("two!"), true), None);
    }
}
