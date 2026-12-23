//! What a chat transcript keeps between frames, and the pure parts of its bookkeeping: telling
//! arrivals from older history, the virtual window and grouped announcements.

use std::collections::{HashMap, HashSet};

use super::{ChatStatus, EntryKind, TranscriptEntry, glide::Glide};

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

/// The messages of a frame, by key, each with its place among them from 0.
pub(crate) type Known = HashMap<String, usize>;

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
    let place = *known.get(key)?;
    let messages = messages_of(entries);
    let before = messages.iter().rposition(|entry| {
        known
            .get(entry.key.as_ref())
            .is_some_and(|&known| known < place)
    });
    messages
        .get(before.map_or(0, |before| before + 1))
        .or_else(|| messages.get(before?))
        .map(|entry| entry.key.to_string())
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
        arrivals: messages()
            .filter(|(index, entry)| *index > last_known && !known.contains_key(entry.key.as_ref()))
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
    forced: &HashSet<usize>,
) -> Vec<bool> {
    let band = view.end - view.start;
    let low = view.start - band;
    let high = view.end + band;
    tops.iter()
        .zip(heights)
        .enumerate()
        .map(|(index, (top, height))| {
            forced.contains(&index) || (top + height >= low && *top <= high)
        })
        .collect()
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

/// A message's last seen status and error, to announce completions and failures.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Seen {
    pub(crate) status: ChatStatus,
    pub(crate) error: Option<String>,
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
    pub(crate) known: Known,
    pub(crate) seen: HashMap<String, Seen>,
    /// Measured heights by key.
    pub(crate) heights: HashMap<String, f32>,
    /// The scroll offset handed to the scroll area this frame.
    pub(crate) offset: f32,
    pub(crate) following: bool,
    pub(crate) anchor: Option<String>,
    /// The glide bringing the anchor to the top, or the end once the reply fills the view.
    pub(crate) glide: Option<Glide>,
    /// The space below the feed: the anchor's reserve, then what the view still shows of it.
    pub(crate) kept_space: f32,
    /// Whether a reply was running last frame, to tell a steer from a new turn.
    pub(crate) was_replying: bool,
    /// The first message in view and its top's distance below the view's top.
    pub(crate) place: Option<(String, f32)>,
    pub(crate) viewport: f32,
    pub(crate) content: f32,
    pub(crate) unseen: usize,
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
    pub(crate) notices: Vec<Notice>,
    pub(crate) announced_at: f64,
    pub(crate) paging: Option<Paging>,
}

impl Memory {
    pub(crate) fn fresh(conversation: Option<u64>) -> Self {
        Self {
            started: false,
            conversation,
            following: true,
            announced_at: f64::NEG_INFINITY,
            ..Self::default()
        }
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
    use crate::chat_transcript::{ChatOrigin, TranscriptMessage};

    fn message(key: &str) -> TranscriptEntry<'_> {
        TranscriptEntry::message(key, TranscriptMessage::new(ChatOrigin::Received, "hi"))
    }

    fn known(keys: &[&str]) -> Known {
        let keys = keys.iter().enumerate();
        keys.map(|(at, key)| ((*key).to_owned(), at)).collect()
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

    // RC-CHAT-TRANSCRIPT-1.6: the window keeps a view height on either side, and forced rows.
    #[test]
    fn windows_rows() {
        let tops: Vec<f32> = (0..10).map(|i| i as f32 * 100.0).collect();
        let heights = vec![90.0; 10];
        let forced: HashSet<usize> = [9].into_iter().collect();
        let shown = window(&tops, &heights, 300.0..400.0, &forced);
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
