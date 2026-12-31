//! What the host of a voice session reports through: a mailbox one session owns, which keeps only
//! what the controller still has to know (RC-CHAT-CONTROLLER-7.3).

use std::fmt;
use std::sync::{Arc, Mutex, Weak};

use super::transport::{Wake, lock};
use crate::{ChatVoiceEvent, ChatVoiceState};

/// The most turns and tasks that wait for a poll.
const MOST_WAITING: usize = 1024;

/// The most bytes a turn still being spoken keeps: far more than anyone says at once. Its start
/// goes first; the final text is the host's.
const MOST_PARTIAL: usize = 64 * 1024;

/// Adds `more` to the text of a turn being spoken, and lets its start go once it is too long.
pub(super) fn add_partial(text: &mut String, more: &str) {
    text.push_str(more);
    trim_partial(text);
}

fn trim_partial(text: &mut String) {
    if text.len() > MOST_PARTIAL {
        // Half goes at once, so a long turn is not moved with every word.
        let cut = text.ceil_char_boundary(text.len() - MOST_PARTIAL / 2);
        // A large replacement should not keep its original allocation in the mailbox.
        if text.capacity() > 2 * MOST_PARTIAL {
            *text = text.split_off(cut);
        } else {
            text.drain(..cut);
        }
    }
}

/// Once a delta loses its beginning it replaces the transcript. Appending the suffix to words
/// kept from the previous poll would leave a gap in the middle of the turn.
fn bound_partial(event: &mut ChatVoiceEvent) {
    if let ChatVoiceEvent::TurnDelta { turn, role, text } = event
        && text.len() > MOST_PARTIAL
    {
        *event = ChatVoiceEvent::TurnText {
            turn: std::mem::take(turn),
            role: *role,
            text: std::mem::take(text),
        };
    }
    if let ChatVoiceEvent::TurnText { text, .. } = event {
        trim_partial(text);
    }
}

/// What an event is about: a newer one about the same thing takes the place of an older one.
#[derive(PartialEq, Eq)]
enum About<'e> {
    State,
    Microphone,
    SpeakerMuted,
    Devices,
    Level,
    Activity,
    Turn(&'e str),
    Interrupted,
    Task(&'e str),
    Renewed,
    Error,
    Metrics,
    Camera,
    ScreenShare,
}

fn about(event: &ChatVoiceEvent) -> About<'_> {
    match event {
        ChatVoiceEvent::State(_) => About::State,
        ChatVoiceEvent::Microphone(_) => About::Microphone,
        ChatVoiceEvent::SpeakerMuted(_) => About::SpeakerMuted,
        ChatVoiceEvent::Devices { .. } => About::Devices,
        ChatVoiceEvent::Level { .. } => About::Level,
        ChatVoiceEvent::Activity { .. } => About::Activity,
        ChatVoiceEvent::TurnDelta { turn, .. }
        | ChatVoiceEvent::TurnText { turn, .. }
        | ChatVoiceEvent::TurnFinal { turn, .. }
        | ChatVoiceEvent::TurnDropped { turn } => About::Turn(turn),
        ChatVoiceEvent::Interrupted => About::Interrupted,
        ChatVoiceEvent::Progress { task, .. } => About::Task(task),
        ChatVoiceEvent::Renewed => About::Renewed,
        ChatVoiceEvent::Error { .. } => About::Error,
        ChatVoiceEvent::Metrics(_) => About::Metrics,
        ChatVoiceEvent::Camera(_) => About::Camera,
        ChatVoiceEvent::ScreenShare(_) => About::ScreenShare,
    }
}

/// Whether the event ends its session.
fn ends(event: &ChatVoiceEvent) -> bool {
    match event {
        ChatVoiceEvent::State(state) => !state.is_active(),
        ChatVoiceEvent::Error { fatal, .. } => *fatal,
        ChatVoiceEvent::Microphone(_)
        | ChatVoiceEvent::SpeakerMuted(_)
        | ChatVoiceEvent::Devices { .. }
        | ChatVoiceEvent::Level { .. }
        | ChatVoiceEvent::Activity { .. }
        | ChatVoiceEvent::TurnDelta { .. }
        | ChatVoiceEvent::TurnText { .. }
        | ChatVoiceEvent::TurnFinal { .. }
        | ChatVoiceEvent::TurnDropped { .. }
        | ChatVoiceEvent::Interrupted
        | ChatVoiceEvent::Progress { .. }
        | ChatVoiceEvent::Renewed
        | ChatVoiceEvent::Metrics(_)
        | ChatVoiceEvent::Camera(_)
        | ChatVoiceEvent::ScreenShare(_) => false,
    }
}

/// The events that wait for a poll, coalesced by subject.
#[derive(Default)]
struct Mailbox {
    closed: bool,
    turns_and_tasks: usize,
    waiting: Vec<ChatVoiceEvent>,
}

impl Mailbox {
    /// Keep the last two distinct states. Going away and coming back still clears
    /// an error, while repeating a state must not move it past a newer error.
    fn state(&mut self, event: ChatVoiceEvent) {
        use ChatVoiceEvent::{Renewed, State};
        use ChatVoiceState::{Ending, Live, Reconnecting};

        if ends(&event) {
            self.closed = true;
            self.waiting.push(event);
            return;
        }
        let mut states = self.waiting.iter().enumerate().rev().filter_map(|(i, e)| {
            if let State(state) = e {
                Some((i, *state))
            } else {
                None
            }
        });
        let latest = states.next().map(|(_, state)| state);
        let next = if let State(next) = event {
            next
        } else if latest == Some(Reconnecting) {
            Live
        } else {
            // With no state in this batch the controller decides whether it was reconnecting.
            if latest.is_none() && !self.waiting.contains(&Renewed) {
                self.waiting.push(Renewed);
            }
            return;
        };
        if latest == Some(next) || latest == Some(Ending) {
            return;
        }
        if let Some((older, _)) = states.next() {
            self.waiting.remove(older);
        }
        self.waiting.push(State(next));
    }

    fn take_in(&mut self, event: ChatVoiceEvent) -> bool {
        if self.closed {
            return false;
        }
        if matches!(event, ChatVoiceEvent::State(_) | ChatVoiceEvent::Renewed) {
            self.state(event);
            return true;
        }
        let subject = about(&event);
        let place = self
            .waiting
            .iter()
            .position(|waiting| about(waiting) == subject);
        let by_id = matches!(subject, About::Turn(_) | About::Task(_));
        match place {
            // A turn or a task keeps its place among the others.
            Some(place) if by_id => {
                if let Some(waiting) = self.waiting.get_mut(place) {
                    merge(waiting, event);
                }
            }
            None if by_id => {
                if self.turns_and_tasks >= MOST_WAITING {
                    return false;
                }
                self.turns_and_tasks += 1;
                self.waiting.push(event);
            }
            place => {
                if let Some(place) = place {
                    self.waiting.remove(place);
                }
                self.closed = ends(&event);
                self.waiting.push(event);
            }
        }
        true
    }
}

/// Folds a newer event about the same turn or task into the one that waits.
fn merge(waiting: &mut ChatVoiceEvent, event: ChatVoiceEvent) {
    match (&mut *waiting, event) {
        // A turn that ended says nothing more.
        (ChatVoiceEvent::TurnFinal { .. }, _) => {}
        (
            ChatVoiceEvent::TurnDelta { text, .. } | ChatVoiceEvent::TurnText { text, .. },
            ChatVoiceEvent::TurnDelta { text: more, .. },
        ) => {
            text.push_str(&more);
            bound_partial(waiting);
        }
        // What was dropped is replaced, not gone on with.
        (ChatVoiceEvent::TurnDropped { .. }, ChatVoiceEvent::TurnDelta { turn, role, text }) => {
            *waiting = ChatVoiceEvent::TurnText { turn, role, text };
        }
        (_, event) => *waiting = event,
    }
}

/// One session's mailbox.
pub(super) struct VoiceShared {
    serial: u64,
    mailbox: Mutex<Mailbox>,
    wake: Wake,
}

impl VoiceShared {
    pub(super) fn new(serial: u64, wake: Wake) -> Arc<Self> {
        Arc::new(Self {
            serial,
            mailbox: Mutex::default(),
            wake,
        })
    }

    /// Takes what waits, in order.
    pub(super) fn take(&self) -> Vec<ChatVoiceEvent> {
        let mut mailbox = lock(&self.mailbox);
        mailbox.turns_and_tasks = 0;
        std::mem::take(&mut mailbox.waiting)
    }

    /// Takes nothing more and lets go of what waits: the session is over.
    pub(super) fn close(&self) {
        let mut mailbox = lock(&self.mailbox);
        mailbox.closed = true;
        mailbox.waiting.clear();
    }
}

/// The host's hold on a session: once the last one goes, the interface wakes and sees it end.
pub(super) struct Hold(Wake);

impl Drop for Hold {
    fn drop(&mut self) {
        self.0.wake();
    }
}

/// What the host of a voice session reports through (RC-CHAT-CONTROLLER-7.3): bound to the one
/// session the command it came with is for, `Send + Sync` and cheap to clone, so it works from the
/// thread that plays the sound as well as from the frame loop. Keep a clone for as long as the
/// session lasts: once the last one is gone, the session ends.
#[derive(Clone)]
pub struct ChatVoiceContext {
    shared: Arc<VoiceShared>,
    _hold: Arc<Hold>,
}

impl fmt::Debug for ChatVoiceContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChatVoiceContext")
            .field("session", &self.session())
            .field("current", &self.is_current())
            .finish_non_exhaustive()
    }
}

impl ChatVoiceContext {
    /// A context for the session of `shared`, held as the earlier ones are: `hold` follows it.
    pub(super) fn new(shared: &Arc<VoiceShared>, hold: &mut Weak<Hold>) -> Self {
        let kept = hold
            .upgrade()
            .unwrap_or_else(|| Arc::new(Hold(shared.wake.clone())));
        *hold = Arc::downgrade(&kept);
        Self {
            shared: Arc::clone(shared),
            _hold: kept,
        }
    }

    /// The session's number, the same in [`voice_session`](crate::ChatController::voice_session)
    /// while it is the current one. Each session of a controller has its own; a command outside
    /// any session comes with that of the last one.
    pub fn session(&self) -> u64 {
        self.shared.serial
    }

    /// Reports `event` to the session. `false` when it was not taken: the session has ended or
    /// another one replaced it, or, for a new turn or task, 1024 of them wait for a poll.
    ///
    /// State transitions and the newest level, activity, device list and metrics are kept.
    /// The pieces of a turn are joined, so a host may report as often as it likes.
    pub fn emit(&self, mut event: ChatVoiceEvent) -> bool {
        // Bound the first piece and each replacement too, before other threads need the lock.
        bound_partial(&mut event);
        let taken = lock(&self.shared.mailbox).take_in(event);
        if taken {
            self.shared.wake.wake();
        }
        taken
    }

    /// Whether the session still takes events.
    pub fn is_current(&self) -> bool {
        !lock(&self.shared.mailbox).closed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ChatVoiceRole;

    fn context() -> (Arc<VoiceShared>, ChatVoiceContext) {
        let shared = VoiceShared::new(1, Wake::default());
        let context = ChatVoiceContext::new(&shared, &mut Weak::new());
        (shared, context)
    }

    fn delta(turn: &str, text: &str) -> ChatVoiceEvent {
        ChatVoiceEvent::TurnDelta {
            turn: turn.to_owned(),
            role: ChatVoiceRole::User,
            text: text.to_owned(),
        }
    }

    // RC-CHAT-CONTROLLER-7.3: a controller nobody polls holds one event for each thing.
    #[test]
    fn an_unpolled_mailbox_stays_small() {
        let (shared, context) = context();
        for step in 0..20_000_u16 {
            let input = f32::from(step % 100) / 100.0;
            assert!(context.emit(ChatVoiceEvent::Level { input, output: 0.0 }));
            assert!(context.emit(delta("a", "word ")));
        }
        let waiting = shared.take();
        assert_eq!(waiting.len(), 2);
        let level = ChatVoiceEvent::Level {
            input: 0.99,
            output: 0.0,
        };
        assert!(waiting.contains(&level));
        let text = waiting.iter().find_map(|event| {
            if let ChatVoiceEvent::TurnText { text, .. } = event {
                Some(text.len())
            } else {
                None
            }
        });
        assert!(text.is_some_and(|length| length <= MOST_PARTIAL));
    }

    // RC-CHAT-CONTROLLER-7.3: turns are never dropped in silence.
    #[test]
    fn a_full_mailbox_refuses_new_turns_and_takes_them_after_a_poll() {
        let (shared, context) = context();
        assert!(context.emit(ChatVoiceEvent::State(ChatVoiceState::Live)));
        assert!(context.emit(ChatVoiceEvent::Progress {
            task: "reading".to_owned(),
            text: Some("Reading".to_owned()),
        }));
        for turn in 0..MOST_WAITING - 1 {
            assert!(context.emit(delta(&turn.to_string(), "hi")));
        }
        assert!(!context.emit(delta("late", "hi")));
        assert!(context.emit(delta("0", " again")));
        assert!(context.emit(ChatVoiceEvent::State(ChatVoiceState::Live)));
        assert!(context.is_current());
        assert_eq!(shared.take().len(), MOST_WAITING + 1);
        assert!(context.emit(delta("late", "hi")));
    }

    // RC-CHAT-CONTROLLER-7.3: even a single piece must fit while the host is away.
    #[test]
    fn large_first_and_replacement_transcripts_are_bounded_before_polling() {
        let (shared, context) = context();
        let long = format!("{}end", "é".repeat(MOST_PARTIAL * 2));
        assert!(context.emit(delta("a", &long)));
        assert!(context.emit(delta("b", "first guess")));
        assert!(context.emit(ChatVoiceEvent::TurnText {
            turn: "b".to_owned(),
            role: ChatVoiceRole::User,
            text: long,
        }));
        let waiting = shared.take();
        let [
            ChatVoiceEvent::TurnText { text: first, .. },
            ChatVoiceEvent::TurnText {
                text: replacement, ..
            },
        ] = waiting.as_slice()
        else {
            panic!("the first piece and the replacement should wait separately");
        };
        assert_eq!(first, replacement);
        assert!(first.starts_with('é') && first.ends_with("end"));
        assert!(first.len() <= MOST_PARTIAL);
        assert!(first.capacity() <= MOST_PARTIAL && replacement.capacity() <= MOST_PARTIAL);
    }

    // RC-CHAT-CONTROLLER-7.3: the newest state stands after what came before it, and an end is
    // the last thing taken.
    #[test]
    fn an_end_is_the_last_event_taken() {
        let (shared, context) = context();
        for _ in 0..100 {
            context.emit(ChatVoiceEvent::State(ChatVoiceState::Live));
            context.emit(ChatVoiceEvent::State(ChatVoiceState::Reconnecting));
        }
        context.emit(ChatVoiceEvent::Renewed);
        context.emit(ChatVoiceEvent::State(ChatVoiceState::Off));
        assert!(!context.emit(ChatVoiceEvent::State(ChatVoiceState::Live)));
        assert_eq!(
            shared.take(),
            [
                ChatVoiceEvent::State(ChatVoiceState::Reconnecting),
                ChatVoiceEvent::State(ChatVoiceState::Live),
                ChatVoiceEvent::State(ChatVoiceState::Off)
            ]
        );
    }

    // RC-CHAT-CONTROLLER-7.3: a long turn is cut between letters.
    #[test]
    fn a_long_turn_keeps_its_end() {
        let mut text = "é".repeat(MOST_PARTIAL / 2);
        add_partial(&mut text, "ends");
        assert!(text.len() <= MOST_PARTIAL / 2);
        assert!(text.starts_with('é') && text.ends_with("ends"));
    }
}
