//! What a chat transcript keeps between frames, and the pure parts of its bookkeeping: telling
//! arrivals from older history, the virtual window and grouped announcements.

use std::collections::{HashMap, HashSet};

use super::{ChatOrigin, ChatStatus, EntryKind, TranscriptEntry, glide::Glide};
use crate::scroll_feed::Feed;

/// How the messages changed since last frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Changes {
    /// Messages added above the ones that were there: older history.
    pub(crate) older: usize,
    /// Indices of messages added after the ones that were there.
    pub(crate) arrivals: Vec<usize>,
    /// No message survived: another conversation (RC-CHAT-TRANSCRIPT-3.7).
    pub(crate) fresh: bool,
}

/// The messages of a frame, by key.
pub(crate) type Known = HashMap<String, Seen>;

/// What was last seen of a message: its place among the messages from 0, and its status and error,
/// to announce completions and failures.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Seen {
    pub(crate) place: usize,
    pub(crate) status: ChatStatus,
    pub(crate) error: Option<String>,
}

/// The messages among `entries`, in order.
fn messages_of<'e, 'a>(entries: &'e [TranscriptEntry<'a>]) -> Vec<&'e TranscriptEntry<'a>> {
    entries
        .iter()
        .filter(|entry| matches!(entry.kind, EntryKind::Message(_)))
        .collect()
}

/// The message now in the place of `key`, which left the `known` ones, else the one before it
/// (RC-CHAT-TRANSCRIPT-3.1).
pub(crate) fn neighbour(
    known: &Known,
    entries: &[TranscriptEntry<'_>],
    key: &str,
) -> Option<String> {
    let place = known.get(key)?.place;
    let messages = messages_of(entries);
    let before = messages.iter().rposition(|entry| {
        known
            .get(entry.key.as_ref())
            .is_some_and(|known| known.place < place)
    });
    messages
        .get(before.map_or(0, |before| before + 1))
        .or_else(|| messages.get(before?))
        .map(|entry| entry.key.to_string())
}

/// The message that is the reader's last sent one, `sent`, under a new key, as when the server's
/// id replaces a temporary one (RC-CHAT-TRANSCRIPT-1.5): `sent` left, and an unknown sent message
/// stands in its place with no fewer messages after it. When it was the only message, only a
/// `named` conversation tells that from another one.
pub(crate) fn renamed<'e>(
    known: &Known,
    entries: &'e [TranscriptEntry<'_>],
    sent: &str,
    named: bool,
) -> Option<&'e str> {
    let place = known.get(sent)?.place;
    let messages = messages_of(entries);
    let is_known = |entry: &&TranscriptEntry<'_>| known.contains_key(entry.key.as_ref());
    let same_conversation = if known.len() == 1 {
        named
    } else {
        messages.iter().any(is_known)
    };
    let at = match place.checked_sub(1) {
        None => 0,
        Some(before) => {
            let stands = |entry: &&TranscriptEntry<'_>| {
                known
                    .get(entry.key.as_ref())
                    .is_some_and(|known| known.place == before)
            };
            messages.iter().position(stands)? + 1
        }
    };
    let now = messages.get(at)?;
    let EntryKind::Message(message) = &now.kind else {
        return None;
    };
    let same = same_conversation
        && message.origin == ChatOrigin::Sent
        && !is_known(now)
        && messages.len() - at >= known.len() - place;
    same.then_some(now.key.as_ref())
}

/// The focus that left with the message that held it.
#[derive(Clone, Debug)]
pub(crate) struct LostFocus {
    /// What had it.
    pub(crate) from: Option<egui::Id>,
    /// The message to focus once nothing has it.
    pub(crate) to: String,
    pub(crate) since: f64,
}

/// Tells arrivals from older history and another conversation (RC-CHAT-TRANSCRIPT-3.6, 3.7):
/// only a message that was there before tells them apart; parts never do.
pub(crate) fn classify(known: &Known, entries: &[TranscriptEntry<'_>]) -> Changes {
    let messages = || {
        entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| matches!(entry.kind, EntryKind::Message(_)))
    };
    let first_known = messages().position(|(_, entry)| known.contains_key(entry.key.as_ref()));
    let last_known = messages()
        .filter(|(_, entry)| known.contains_key(entry.key.as_ref()))
        .map(|(index, _)| index)
        .next_back();
    let (Some(first_known), Some(last_known)) = (first_known, last_known) else {
        return Changes {
            older: 0,
            arrivals: Vec::new(),
            fresh: !known.is_empty() || messages().next().is_some(),
        };
    };
    Changes {
        older: first_known,
        arrivals: entries
            .iter()
            .enumerate()
            .skip(last_known + 1)
            .filter(|(_, entry)| entry.message_ref().is_some())
            .map(|(index, _)| index)
            .collect(),
        fresh: false,
    }
}

/// Which rows to draw: those within one view height of the visible range, plus `forced`
/// (RC-CHAT-TRANSCRIPT-1.6). `tops` and `heights` are in content pixels.
pub(crate) fn window(
    tops: &[f32],
    heights: &[f32],
    view: std::ops::Range<f32>,
    forced: impl IntoIterator<Item = usize>,
) -> Vec<bool> {
    let band = view.end - view.start;
    let low = view.start - band;
    let high = view.end + band;
    let mut shown: Vec<bool> = tops
        .iter()
        .zip(heights)
        .map(|(top, height)| top + height >= low && *top <= high)
        .collect();
    for index in forced {
        if let Some(row) = shown.get_mut(index) {
            *row = true;
        }
    }
    shown
}

/// One thing to announce.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Notice {
    /// A new message, read whole when it is alone.
    Message(String),
    /// A failure or a status, such as older messages loading.
    Status(String),
}

/// Groups what arrived since the last announcement into one text: a lone message whole,
/// several as their count, then the statuses (RC-CHAT-TRANSCRIPT-3.6).
pub(crate) fn group_notices(notices: &[Notice]) -> String {
    let messages: Vec<&str> = notices
        .iter()
        .filter_map(|n| match n {
            Notice::Message(text) => Some(text.as_str()),
            Notice::Status(_) => None,
        })
        .collect();
    let mut parts = Vec::new();
    match messages.as_slice() {
        [] => {}
        [one] => parts.push((*one).to_owned()),
        many => parts.push(crate::strings::new_message_count(many.len())),
    }
    parts.extend(notices.iter().filter_map(|n| match n {
        Notice::Status(text) => Some(text.clone()),
        Notice::Message(_) => None,
    }));
    parts.join(". ")
}

/// A request to move focus after Page Up or Page Down, once scrolling pauses.
#[derive(Clone, Debug)]
pub(crate) struct Paging {
    pub(crate) from: String,
    pub(crate) at: f64,
}

/// Everything a transcript keeps between frames.
#[derive(Clone, Debug, Default)]
pub(crate) struct Memory {
    pub(crate) started: bool,
    pub(crate) conversation: Option<u64>,
    /// The messages of last frame, by key.
    pub(crate) seen: Known,
    /// The reader's last sent message.
    pub(crate) sent: Option<String>,
    /// Measured heights by key.
    pub(crate) heights: HashMap<String, f32>,
    pub(crate) feed: Feed,
    /// The glide bringing the anchor to the top, or the end once the reply fills the view.
    pub(crate) glide: Option<Glide>,
    /// The space below the feed: the anchor's reserve, then what the view still shows of it.
    pub(crate) kept_space: f32,
    /// Whether a reply was running last frame, to tell a steer from a new turn.
    pub(crate) was_replying: bool,
    /// The messages from others that arrived while the reader was away.
    pub(crate) unseen: HashSet<String>,
    /// The message holding the tab stop while focus is in the feed.
    pub(crate) focus_key: Option<String>,
    pub(crate) pending_focus: Option<String>,
    /// Bring the pending focus to the top (Home, the unread jump) rather than just into view.
    pub(crate) focus_top: bool,
    /// Scroll the pending focus to the middle (a highlight).
    pub(crate) focus_center: bool,
    pub(crate) last_focused: Option<egui::Id>,
    /// The message that holds focus, itself or in one of its controls, or that opened the overlay
    /// holding it.
    pub(crate) holder: Option<String>,
    pub(crate) lost_focus: Option<LostFocus>,
    pub(crate) highlighted: Option<String>,
    /// A highlighted message scrolled to without taking focus from the text box that had it.
    pub(crate) quiet_focus: Option<String>,
    pub(crate) load_requested: bool,
    pub(crate) was_loading: bool,
    pub(crate) reported: Option<String>,
    pub(crate) candidate: Option<(String, f64)>,
    /// Last frame in which the read candidate was seen. A hidden feed gets no calls at all.
    pub(crate) read_frame: u64,
    pub(crate) notices: Vec<Notice>,
    pub(crate) announced_at: f64,
    pub(crate) paging: Option<Paging>,
}

impl Memory {
    pub(crate) fn fresh(conversation: Option<u64>) -> Self {
        Self {
            started: false,
            conversation,
            feed: Feed {
                following: true,
                ..Feed::default()
            },
            announced_at: f64::NEG_INFINITY,
            ..Self::default()
        }
    }

    /// Takes the message `old` under its new key.
    pub(crate) fn rename(&mut self, old: &str, new: &str) {
        let keys = [
            self.feed.anchor.as_mut(),
            self.focus_key.as_mut(),
            self.pending_focus.as_mut(),
            self.quiet_focus.as_mut(),
            self.reported.as_mut(),
            self.feed.place.as_mut().map(|(key, _)| key),
            self.candidate.as_mut().map(|(key, _)| key),
            self.paging.as_mut().map(|paging| &mut paging.from),
        ];
        for key in keys.into_iter().flatten().filter(|key| *key == old) {
            new.clone_into(key);
        }
        if let Some(seen) = self.seen.remove(old) {
            self.seen.insert(new.to_owned(), seen);
        }
        if let Some(height) = self.heights.remove(old) {
            self.heights.insert(new.to_owned(), height);
        }
    }

    /// Forgets the messages that left `entries`, and their heights: the rows not measured yet are
    /// taken for the average of those still there.
    pub(crate) fn forget_left(&mut self, entries: &[TranscriptEntry<'_>]) {
        let held: HashMap<&str, bool> = entries
            .iter()
            .map(|entry| (entry.key.as_ref(), entry.message_ref().is_some()))
            .collect();
        // A divider can reclaim its preferred key after a message with that key leaves.
        self.seen
            .retain(|key, _| held.get(key.as_str()) == Some(&true));
        self.unseen.retain(|key| self.seen.contains_key(key));
        self.heights
            .retain(|key, _| held.contains_key(key.as_str()));
    }

    /// The height a row not measured yet is taken for: the measured rows' average, in whole
    /// points, so that runs of such rows add up to the same place wherever they are cut.
    pub(crate) fn average_height(&self) -> f32 {
        if self.heights.is_empty() {
            48.0
        } else {
            (self.heights.values().sum::<f32>() / self.heights.len() as f32).round()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat_transcript::TranscriptMessage;

    fn message(key: &str) -> TranscriptEntry<'_> {
        TranscriptEntry::message(key, TranscriptMessage::new(ChatOrigin::Received, "hi"))
    }

    fn known(keys: &[&str]) -> Known {
        let seen = |place| Seen {
            place,
            status: ChatStatus::Complete,
            error: None,
        };
        let keys = keys.iter().enumerate();
        keys.map(|(place, key)| ((*key).to_owned(), seen(place)))
            .collect()
    }

    // RC-CHAT-TRANSCRIPT-1.6: a row not measured yet is taken for the average of the messages
    // still there, not of those that left.
    #[test]
    fn forgets_the_heights_of_messages_that_left() {
        let mut memory = Memory {
            seen: known(&["0", "1"]),
            unseen: ["0".to_owned(), "1".to_owned()].into_iter().collect(),
            ..Memory::default()
        };
        for (key, height) in [("0", 900.0), ("1", 40.0), ("date", 20.0)] {
            memory.heights.insert(key.to_owned(), height);
        }
        assert!((memory.average_height() - 320.0).abs() < 1e-3);
        memory.forget_left(&[TranscriptEntry::part("date"), message("1")]);
        assert_eq!(memory.seen.keys().collect::<Vec<_>>(), ["1"]);
        assert_eq!(memory.unseen.iter().collect::<Vec<_>>(), ["1"]);
        assert!((memory.average_height() - 30.0).abs() < 1e-3);
    }

    // RC-CHAT-TRANSCRIPT-3.6, 3.7: arrivals come after the known messages, older history before
    // them; a shared separator does not tell them apart, and no shared message starts over.
    #[test]
    fn classifies_changes() {
        let entries = [
            TranscriptEntry::part("date-1"),
            message("0"),
            message("1"),
            message("2"),
            message("3"),
        ];
        let changes = classify(&known(&["1", "2"]), &entries);
        assert_eq!(changes.older, 1);
        assert_eq!(changes.arrivals, vec![4]);
        assert!(!changes.fresh);
        let changes = classify(&known(&["9", "date-1"]), &entries);
        assert!(changes.fresh);
    }

    // RC-CHAT-TRANSCRIPT-3.1: focus of a message that left goes to the one now in its place, past
    // others that left with it, else to the one before.
    #[test]
    fn finds_the_neighbour_of_a_message_that_left() {
        let entries = [message("0"), TranscriptEntry::part("date"), message("3")];
        let next = |known_keys: &[&str], key: &str| neighbour(&known(known_keys), &entries, key);
        assert_eq!(next(&["0", "1", "2", "3"], "2").as_deref(), Some("3"));
        assert_eq!(next(&["0", "3", "4"], "4").as_deref(), Some("3"));
        assert_eq!(next(&["x", "0", "3"], "x").as_deref(), Some("0"));
        assert_eq!(next(&["0", "3"], "4"), None);
        assert_eq!(neighbour(&known(&["x"]), &[], "x"), None);
    }

    // RC-CHAT-TRANSCRIPT-1.5: a sent message is known again under a new key where it stood; not
    // when it moved, another author's stands there or messages after it left too.
    #[test]
    fn knows_a_renamed_message_again() {
        let sent =
            |key| TranscriptEntry::message(key, TranscriptMessage::new(ChatOrigin::Sent, "hi"));
        let was = known(&["0", "temp"]);
        let now = [message("0"), sent("srv"), message("1")];
        assert_eq!(renamed(&was, &now, "temp", false), Some("srv"));
        assert_eq!(
            renamed(&was, &[message("0"), message("srv")], "temp", false),
            None
        );
        assert_eq!(renamed(&was, &[sent("srv")], "temp", true), None);
        let longer = known(&["0", "temp", "1"]);
        assert_eq!(renamed(&longer, &now[..2], "temp", false), None);
        let only = known(&["temp"]);
        assert_eq!(renamed(&only, &[sent("srv")], "temp", true), Some("srv"));
        assert_eq!(renamed(&only, &[sent("srv")], "temp", false), None);
    }

    // RC-CHAT-TRANSCRIPT-1.6: the window keeps a view height on either side, and forced rows.
    #[test]
    fn windows_rows() {
        let tops: Vec<f32> = (0..10).map(|i| i as f32 * 100.0).collect();
        let heights = vec![90.0; 10];
        let shown = window(&tops, &heights, 300.0..400.0, [9]);
        let indices: Vec<usize> = shown
            .iter()
            .enumerate()
            .filter_map(|(i, on)| on.then_some(i))
            .collect();
        assert_eq!(indices, vec![2, 3, 4, 5, 9]);
    }

    // RC-CHAT-TRANSCRIPT-3.6: several messages read as their count, with the statuses after.
    #[test]
    fn groups_announcements() {
        assert_eq!(
            group_notices(&[Notice::Message("New message: hi".to_owned())]),
            "New message: hi"
        );
        assert_eq!(
            group_notices(&[
                Notice::Message("a".to_owned()),
                Notice::Status("Loading older messages".to_owned()),
                Notice::Message("b".to_owned()),
            ]),
            "2 new messages. Loading older messages"
        );
    }
}
