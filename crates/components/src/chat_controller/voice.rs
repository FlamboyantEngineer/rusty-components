//! The voice session a controller keeps beside its text chat: what the reader asks for goes to
//! the host as commands, and what the host reports becomes the session's status and turns
//! (RC-CHAT-CONTROLLER-7). It never stops a reply, and no reply stops it.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Weak};

use super::voice_context::{ChatVoiceContext, Hold, VoiceShared, add_partial};
use super::{ChatController, ChatSendOptions};
use crate::{
    ChatSpokenTurn, ChatVoiceCommand, ChatVoiceEvent, ChatVoiceMetrics, ChatVoiceMicrophone,
    ChatVoiceProgress, ChatVoiceRequest, ChatVoiceRole, ChatVoiceSetup, ChatVoiceState,
    ChatVoiceStatus, ChatVoiceTurn, ChatVoiceView, strings,
};

/// Does what the reader asks of a voice session.
type VoiceHandler = Box<dyn FnMut(ChatVoiceCommand, ChatVoiceContext)>;

/// Only typed messages explicitly handed to the voice session can come back as requests.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TurnState {
    Speaking,
    Blank,
    Finished,
    Typed,
}

/// Where a turn stands in the order the turns began, and how it reached the session.
pub(super) struct TurnPlace {
    pub(super) place: usize,
    pub(super) state: TurnState,
}

/// What a controller keeps for voice.
#[derive(Default)]
pub(super) struct Voice {
    handler: Option<VoiceHandler>,
    setup: ChatVoiceSetup,
    status: ChatVoiceStatus,
    /// The number of the last session; 0 before any.
    pub(super) serial: u64,
    /// The last session's mailbox, closed once the session is over.
    shared: Option<Arc<VoiceShared>>,
    hold: Weak<Hold>,
    /// The turns being spoken, in the order they began.
    pub(super) turns: Vec<ChatVoiceTurn>,
    /// Every turn of the conversation that is a message, and those of the running session.
    pub(super) places: HashMap<String, TurnPlace>,
    /// The place the next turn to begin takes.
    pub(super) next_place: usize,
    /// The turns the host has not taken yet.
    pub(super) spoken: Vec<ChatSpokenTurn>,
    /// The messages [`ChatController::send_spoken`] ran.
    pub(super) ran: HashSet<String>,
    /// Those it runs once nothing holds them any more, in order.
    pub(super) waiting: VecDeque<(String, ChatSendOptions)>,
}

impl Voice {
    /// The turn's place in the order the turns began, given now when it is new.
    pub(super) fn place(&mut self, turn: &str) -> &mut TurnPlace {
        self.places.entry(turn.to_owned()).or_insert_with(|| {
            let place = self.next_place;
            self.next_place += 1;
            TurnPlace {
                place,
                state: TurnState::Speaking,
            }
        })
    }

    /// Forgets what belongs to the conversation.
    fn forget_conversation(&mut self) {
        self.turns.clear();
        self.places.clear();
        self.next_place = 0;
        self.spoken.clear();
        self.ran.clear();
        self.waiting.clear();
    }

    /// The session is over, as `state` says: nothing is captured, heard or half said any more.
    /// What it used and what went wrong stay.
    fn finish(&mut self, state: ChatVoiceState) {
        if let Some(shared) = &self.shared {
            shared.close();
        }
        self.turns.clear();
        // A turn the session left unsaid never ends now: a later session may use its id again.
        self.places
            .retain(|_, known| matches!(known.state, TurnState::Finished | TurnState::Typed));
        self.status = ChatVoiceStatus {
            state,
            metrics: std::mem::take(&mut self.status.metrics),
            error: self.status.error.take(),
            ..ChatVoiceStatus::default()
        };
    }

    fn follow_state(&mut self, state: ChatVoiceState) {
        if !state.is_active() {
            self.finish(state);
        } else if self.status.state != ChatVoiceState::Ending {
            // A session the reader ended does not come back by itself. A new state puts an error
            // away; the same state told again does not.
            if self.status.state != state {
                self.status.error = None;
            }
            self.status.state = state;
        }
    }

    fn follow_progress(&mut self, task: String, text: Option<String>) {
        let progress = &mut self.status.progress;
        let known = progress.iter_mut().find(|known| known.task == task);
        match (known, text) {
            (Some(known), Some(text)) => known.text = text,
            (None, Some(text)) => progress.push(ChatVoiceProgress { task, text }),
            (_, None) => progress.retain(|known| known.task != task),
        }
    }
}

/// A level as the controls draw it: from 0 to 1, and silent when it is no number.
fn level(level: f32) -> f32 {
    if level.is_finite() {
        level.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

impl ChatController {
    /// Offers voice: `handler` does what the reader asks of a session, and reports back through
    /// the context it gets (RC-CHAT-CONTROLLER-7.1). Without it nothing of voice shows. Say what
    /// is on offer with [`ChatController::set_voice_setup`].
    ///
    /// `handler` runs on the thread that applies the reader's action. It should only pass the
    /// command on to whatever owns the microphone and the connection.
    #[must_use]
    pub fn voice(
        mut self,
        handler: impl FnMut(ChatVoiceCommand, ChatVoiceContext) + 'static,
    ) -> Self {
        self.voice.handler = Some(Box::new(handler));
        self
    }

    /// Replaces what the host offers for voice, at any time, also during a session
    /// (RC-CHAT-CONTROLLER-7.2). It sends no command: what a session uses, the host knows.
    pub fn set_voice_setup(&mut self, setup: ChatVoiceSetup) {
        self.voice.setup = setup;
    }

    /// What the host offers for voice, with what the reader chose.
    pub fn voice_setup(&self) -> &ChatVoiceSetup {
        &self.voice.setup
    }

    /// Everything the voice controls show of the session.
    pub fn voice_status(&self) -> &ChatVoiceStatus {
        &self.voice.status
    }

    /// Where the voice session stands.
    pub fn voice_state(&self) -> ChatVoiceState {
        self.voice.status.state
    }

    /// What the microphone does, as the host last reported it.
    pub fn voice_microphone(&self) -> ChatVoiceMicrophone {
        self.voice.status.microphone
    }

    /// What the session used so far, or the last one in the end.
    pub fn voice_metrics(&self) -> &ChatVoiceMetrics {
        &self.voice.status.metrics
    }

    /// The turns being spoken, in the order they began: not messages yet.
    pub fn voice_turns(&self) -> &[ChatVoiceTurn] {
        &self.voice.turns
    }

    /// The number of the running voice session; none without one.
    pub fn voice_session(&self) -> Option<u64> {
        self.is_voice_active().then_some(self.voice.serial)
    }

    /// Whether a voice session exists, from connecting until it has closed.
    pub fn is_voice_active(&self) -> bool {
        self.voice.status.state.is_active()
    }

    /// What [`ChatController::chat`] gives its chat to show voice; none without
    /// [`ChatController::voice`].
    pub fn voice_view(&self) -> Option<ChatVoiceView<'_>> {
        self.voice.handler.as_ref()?;
        Some(ChatVoiceView {
            setup: &self.voice.setup,
            status: &self.voice.status,
            turns: &self.voice.turns,
        })
    }

    /// Hands the host a command with the context of the current session, or of the last one, which
    /// takes no events any more.
    pub(super) fn command_voice(&mut self, command: ChatVoiceCommand) {
        let wake = self.wake.clone();
        let voice = &mut self.voice;
        let shared = voice.shared.get_or_insert_with(|| {
            let shared = VoiceShared::new(0, wake);
            shared.close();
            shared
        });
        let context = ChatVoiceContext::new(shared, &mut voice.hold);
        if let Some(handler) = voice.handler.as_mut() {
            handler(command, context);
        }
    }

    /// Starts a voice session with what is selected (RC-CHAT-CONTROLLER-7.4); one that is ending
    /// gives way to it. `false` without a handler, while voice is unavailable or already on.
    pub fn start_voice(&mut self) -> bool {
        self.drain_voice();
        let state = self.voice.status.state;
        if self.voice.handler.is_none()
            || self.voice.setup.unavailable.is_some()
            || (state.is_active() && state != ChatVoiceState::Ending)
        {
            return false;
        }
        self.voice.finish(ChatVoiceState::Off);
        self.voice.serial += 1;
        self.voice.shared = Some(VoiceShared::new(self.voice.serial, self.wake.clone()));
        self.voice.hold = Weak::new();
        self.voice.status = ChatVoiceStatus {
            state: ChatVoiceState::Connecting,
            ..ChatVoiceStatus::default()
        };
        let setup = &self.voice.setup;
        let command = ChatVoiceCommand::Start {
            provider: setup.providers.selected.clone(),
            model: setup.models.selected.clone(),
            voice: setup.voices.selected.clone(),
            input_device: setup.inputs.selected.clone(),
            output_device: setup.outputs.selected.clone(),
        };
        self.command_voice(command);
        true
    }

    /// Asks the host to end the voice session (RC-CHAT-CONTROLLER-7.4). The session is `Ending`,
    /// and still takes its last turns and figures, until the host reports its end. A running reply,
    /// its calls and its approvals go on. `false` without a session, or when it is ending already.
    pub fn end_voice(&mut self) -> bool {
        self.drain_voice();
        let state = self.voice.status.state;
        if !state.is_active() || state == ChatVoiceState::Ending {
            return false;
        }
        self.voice.status.state = ChatVoiceState::Ending;
        // Only what goes wrong from here on is worth reading once voice is off.
        self.voice.status.error = None;
        self.command_voice(ChatVoiceCommand::End);
        true
    }

    /// Ends the session at once, as when its conversation goes: the host is told, and nothing it
    /// reports arrives any more.
    pub(super) fn abandon_voice(&mut self) {
        if !self.is_voice_active() {
            return;
        }
        let told = self.voice.status.state == ChatVoiceState::Ending;
        self.voice.finish(ChatVoiceState::Off);
        if !told {
            self.command_voice(ChatVoiceCommand::End);
        }
    }

    /// Ends the session with its conversation, whose turns go too.
    pub(super) fn reset_voice(&mut self) {
        self.abandon_voice();
        self.voice.forget_conversation();
        self.voice.status = ChatVoiceStatus::default();
    }

    /// Does what the reader asked for in a voice control (RC-CHAT-CONTROLLER-7.5), if the setup
    /// offers it and the session is there for it. Says whether it did.
    pub fn apply_voice(&mut self, request: &ChatVoiceRequest) -> bool {
        if self.voice.handler.is_none() {
            return false;
        }
        self.drain_voice();
        let offered = &self.voice.setup.capabilities;
        // A session that connects or reconnects can be muted; one that ends is let be.
        let open = self.is_voice_active() && self.voice.status.state != ChatVoiceState::Ending;
        let (allowed, command) = match request {
            ChatVoiceRequest::Start => return self.start_voice(),
            ChatVoiceRequest::End => return self.end_voice(),
            ChatVoiceRequest::Retry => return self.retry_voice(),
            ChatVoiceRequest::DismissError => return self.dismiss_voice_error(),
            ChatVoiceRequest::SelectProvider(id) => return self.select_voice_provider(id),
            ChatVoiceRequest::SelectModel(id) => {
                let chosen = self.voice.setup.models.select(id);
                return chosen && self.restart_voice(ChatVoiceCommand::SelectModel(id.clone()));
            }
            ChatVoiceRequest::SelectVoice(id) => {
                let chosen = self.voice.setup.voices.select(id);
                return chosen && self.restart_voice(ChatVoiceCommand::SelectVoice(id.clone()));
            }
            ChatVoiceRequest::SelectInput(id) => (
                offered.input_devices.is_available() && self.voice.setup.inputs.select(id),
                ChatVoiceCommand::SelectInput(id.clone()),
            ),
            ChatVoiceRequest::SelectOutput(id) => (
                offered.output_devices.is_available() && self.voice.setup.outputs.select(id),
                ChatVoiceCommand::SelectOutput(id.clone()),
            ),
            ChatVoiceRequest::OpenSettings => (
                offered.settings.is_available(),
                ChatVoiceCommand::OpenSettings,
            ),
            ChatVoiceRequest::MuteMicrophone(muted) => (
                open && offered.microphone_mute.is_available(),
                ChatVoiceCommand::MuteMicrophone(*muted),
            ),
            ChatVoiceRequest::MuteSpeaker(muted) => (
                open && offered.speaker_mute.is_available(),
                ChatVoiceCommand::MuteSpeaker(*muted),
            ),
            ChatVoiceRequest::Interrupt => (
                open && offered.interruption.is_available(),
                ChatVoiceCommand::Interrupt,
            ),
            ChatVoiceRequest::Camera(shared) => (
                open && offered.camera.is_available(),
                ChatVoiceCommand::Camera(*shared),
            ),
            ChatVoiceRequest::ScreenShare(shared) => (
                open && offered.screen_share.is_available(),
                ChatVoiceCommand::ScreenShare(*shared),
            ),
        };
        if allowed {
            self.command_voice(command);
        }
        allowed
    }

    /// Tries a lost connection again now, or starts a new session after one that failed.
    fn retry_voice(&mut self) -> bool {
        match self.voice.status.state {
            ChatVoiceState::Reconnecting => {
                self.command_voice(ChatVoiceCommand::Retry);
                true
            }
            ChatVoiceState::Disconnected | ChatVoiceState::Failed => self.start_voice(),
            ChatVoiceState::Off
            | ChatVoiceState::Connecting
            | ChatVoiceState::Live
            | ChatVoiceState::Standby
            | ChatVoiceState::Ending => false,
        }
    }

    /// Puts the error away, and with it a session that ended by one.
    fn dismiss_voice_error(&mut self) -> bool {
        let status = &mut self.voice.status;
        let shown = status.error.take().is_some();
        let ended = !status.state.is_active() && status.state != ChatVoiceState::Off;
        if ended {
            status.state = ChatVoiceState::Off;
        }
        shown || ended
    }

    /// Chooses another provider. Its models and voices are not those listed: the host chooses
    /// until its next setup lists them.
    fn select_voice_provider(&mut self, id: &str) -> bool {
        let setup = &mut self.voice.setup;
        if !setup.providers.select(id) {
            return false;
        }
        setup.models = crate::ChatVoiceChoices::default();
        setup.voices = crate::ChatVoiceChoices::default();
        self.restart_voice(ChatVoiceCommand::SelectProvider(id.to_owned()))
    }

    /// Tells the host of another provider, model or voice. A session never changes over: it ends
    /// and a new one starts (RC-CHAT-CONTROLLER-7.4).
    fn restart_voice(&mut self, chosen: ChatVoiceCommand) -> bool {
        let restarts = self.is_voice_active() && self.voice.status.state != ChatVoiceState::Ending;
        if restarts {
            self.abandon_voice();
        }
        self.command_voice(chosen);
        if restarts {
            self.start_voice();
        }
        true
    }

    /// Follows what the host reported since the last poll. Says whether anything came.
    pub(super) fn drain_voice(&mut self) -> bool {
        if !self.is_voice_active() {
            return false;
        }
        let Some(shared) = &self.voice.shared else {
            return false;
        };
        // Asked before the mailbox is emptied: what the last context reported still counts.
        let abandoned = self.voice.hold.strong_count() == 0;
        let events = shared.take();
        let any = !events.is_empty();
        for event in events {
            self.follow_voice(event);
        }
        if abandoned && self.is_voice_active() {
            let state = if self.voice.status.state == ChatVoiceState::Ending {
                ChatVoiceState::Off
            } else {
                ChatVoiceState::Disconnected
            };
            self.voice.follow_state(state);
            return true;
        }
        any
    }

    /// A host turn cannot reuse a message id, even one still waiting in the queue.
    pub(super) fn turn_id_taken(&self, turn: &str) -> bool {
        self.message(turn).is_some() || self.queue.iter().any(|row| row.id == turn)
    }

    /// Find an ongoing turn without allocating another id for each piece.
    fn turn_mut(&mut self, turn: String, role: ChatVoiceRole) -> Option<&mut ChatVoiceTurn> {
        if let Some(at) = self.voice.turns.iter().position(|known| known.id == turn) {
            return self.voice.turns.get_mut(at);
        }
        if self.turn_id_taken(&turn) || self.voice.place(&turn).state != TurnState::Speaking {
            return None;
        }
        self.voice.turns.push(ChatVoiceTurn {
            id: turn,
            role,
            text: String::new(),
        });
        self.voice.turns.last_mut()
    }

    fn follow_voice(&mut self, event: ChatVoiceEvent) {
        let voice = &mut self.voice;
        let status = &mut voice.status;
        match event {
            ChatVoiceEvent::State(state) => voice.follow_state(state),
            ChatVoiceEvent::Microphone(microphone) => status.microphone = microphone,
            ChatVoiceEvent::SpeakerMuted(muted) => status.speaker_muted = muted,
            ChatVoiceEvent::Devices { inputs, outputs } => {
                voice.setup.inputs = inputs;
                voice.setup.outputs = outputs;
            }
            ChatVoiceEvent::Level { input, output } => {
                status.input_level = level(input);
                status.output_level = level(output);
            }
            ChatVoiceEvent::Activity {
                user_speaking,
                assistant_speaking,
            } => {
                status.user_speaking = user_speaking;
                status.assistant_speaking = assistant_speaking;
            }
            ChatVoiceEvent::TurnDelta { turn, role, text } => {
                if let Some(turn) = self.turn_mut(turn, role) {
                    add_partial(&mut turn.text, &text);
                }
            }
            ChatVoiceEvent::TurnText { turn, role, text } => {
                if let Some(turn) = self.turn_mut(turn, role) {
                    // Replacements were already bounded on the way into the mailbox.
                    turn.text = text;
                }
            }
            ChatVoiceEvent::TurnFinal {
                turn,
                role,
                text,
                interrupted,
            } => self.settle_turn(turn, role, text, interrupted),
            ChatVoiceEvent::TurnDropped { turn } => {
                voice.turns.retain(|known| known.id != turn);
            }
            ChatVoiceEvent::Interrupted => {
                status.assistant_speaking = false;
                status.output_level = 0.0;
            }
            ChatVoiceEvent::Progress { task, text } => voice.follow_progress(task, text),
            ChatVoiceEvent::Renewed => {
                if status.state == ChatVoiceState::Reconnecting {
                    voice.follow_state(ChatVoiceState::Live);
                }
            }
            ChatVoiceEvent::Error { message, fatal } => {
                status.error = Some(if message.trim().is_empty() {
                    strings::VOICE_FAILED.to_owned()
                } else {
                    message
                });
                if fatal {
                    voice.follow_state(ChatVoiceState::Failed);
                }
            }
            ChatVoiceEvent::Metrics(metrics) => status.metrics = metrics,
            ChatVoiceEvent::Camera(shared) => status.camera = shared,
            ChatVoiceEvent::ScreenShare(shared) => status.screen_share = shared,
        }
    }
}
