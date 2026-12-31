//! The chat voice lab: live voice beside a chat over a controller, with two invented providers
//! that differ in what they can do and in how their connections live, and the voice controls
//! alone. Nothing is recorded, played or sent: the lab's frame loop plays both sides.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use egui::Ui;
use rusty_components::{
    Button, ChatController, ChatMessageData, ChatPart, ChatParticipant, ChatPreset,
    ChatSendOptions, ChatVoiceBar, ChatVoiceCapabilities, ChatVoiceChoices, ChatVoiceCommand,
    ChatVoiceContext, ChatVoiceCost, ChatVoiceEvent, ChatVoiceMetrics, ChatVoiceMicrophone,
    ChatVoiceOption, ChatVoiceProgress, ChatVoiceRequest, ChatVoiceRole, ChatVoiceSetup,
    ChatVoiceStart, ChatVoiceState, ChatVoiceStatus, ChatVoiceSupport, ChatVoiceView, Switch,
    theme::Size,
};

use crate::chat_controller_lab::{LAB_START, script};
use crate::chat_lab::agent::ScriptedAgent;
use crate::section::{caption, column, log, row, section};

/// A word is said every so many seconds.
const WORD: f64 = 0.18;
/// The resting provider rests after this much silence.
const REST_AFTER: f64 = 8.0;
/// The renewing provider's connection lasts this long.
const CONNECTION: f64 = 20.0;

/// The two invented providers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Provider {
    /// One long connection that rests in silence, tells its times and an estimate, and sends its
    /// transcript a piece at a time.
    Aurora,
    /// Short connections it renews, tokens and no estimate, text it takes while live, and a
    /// transcript it guesses first and settles later.
    Brook,
}

impl Provider {
    fn of(id: Option<&str>) -> Self {
        if id == Some("brook") {
            Self::Brook
        } else {
            Self::Aurora
        }
    }

    fn setup(self) -> ChatVoiceSetup {
        let yes = || ChatVoiceSupport::Available;
        let option = ChatVoiceOption::new;
        let shared = ChatVoiceCapabilities {
            microphone_mute: yes(),
            interruption: yes(),
            input_devices: yes(),
            task_progress: yes(),
            settings: yes(),
            ..ChatVoiceCapabilities::default()
        };
        let (capabilities, id, models, voices) = match self {
            Self::Aurora => (
                ChatVoiceCapabilities {
                    speaker_mute: yes(),
                    output_devices: yes(),
                    input_activity: yes(),
                    output_activity: yes(),
                    standby: yes(),
                    screen_share: yes(),
                    ..shared
                },
                "aurora",
                vec![
                    option("aurora-1", "Aurora 1"),
                    option("aurora-2", "Aurora 2"),
                ],
                vec![option("fern", "Fern"), option("moss", "Moss")],
            ),
            Self::Brook => (
                ChatVoiceCapabilities {
                    speaker_mute: ChatVoiceSupport::Disabled(
                        "Use your headset's volume with Brook".to_owned(),
                    ),
                    output_devices: ChatVoiceSupport::Disabled(
                        "Brook speaks through the system's speaker".to_owned(),
                    ),
                    text_steering: yes(),
                    renewal: yes(),
                    ..shared
                },
                "brook",
                vec![option("brook-stream", "Brook Stream")],
                vec![
                    option("reed", "Reed"),
                    option("wren", "Wren").disabled("Not in your region"),
                ],
            ),
        };
        let first = |options: &[ChatVoiceOption]| options.first().map(|option| option.id.clone());
        let choose = |options: Vec<ChatVoiceOption>| ChatVoiceChoices {
            selected: first(&options),
            options,
        };
        ChatVoiceSetup {
            capabilities,
            providers: ChatVoiceChoices::new(
                vec![option("aurora", "Aurora"), option("brook", "Brook")],
                Some(id),
            ),
            models: choose(models),
            voices: choose(voices),
            inputs: choose(vec![
                option("desk", "Desk microphone"),
                option("headset", "Headset"),
            ]),
            outputs: choose(vec![
                option("speakers", "Speakers"),
                option("headset", "Headset"),
            ]),
            unavailable: None,
            privacy_note: Some("The lab only pretends to listen. Nothing is recorded.".to_owned()),
        }
    }
}

/// What a provider does at a time.
enum Beat {
    Report(ChatVoiceEvent),
    /// Someone says this from now on.
    Say(Speech),
    /// The spoken turn asks for work: the chat's assistant does it.
    HandOn(String),
}

/// Something being said.
struct Speech {
    turn: String,
    role: ChatVoiceRole,
    words: Vec<String>,
    since: f64,
    told: usize,
}

impl Speech {
    fn new(turn: String, role: ChatVoiceRole, text: &str) -> Self {
        Self {
            turn,
            role,
            words: text.split_inclusive(' ').map(str::to_owned).collect(),
            since: 0.0,
            told: 0,
        }
    }

    fn said(&self) -> String {
        self.words
            .iter()
            .take(self.told)
            .map(String::as_str)
            .collect()
    }
}

/// The session's connection, as the provider keeps it.
struct Session {
    context: ChatVoiceContext,
    provider: Provider,
    beats: Vec<(f64, Beat)>,
    speech: Vec<Speech>,
    muted: bool,
    speaker_muted: bool,
    live: bool,
    resting: bool,
    /// When anyone last spoke, and when the connection opened.
    heard: f64,
    opened: f64,
    active: f64,
    rested: f64,
    words: u64,
}

/// The lab's voice host.
#[derive(Default)]
struct Host {
    commands: VecDeque<(ChatVoiceCommand, ChatVoiceContext)>,
    session: Option<Session>,
    turns: usize,
    refuse: bool,
    now: f64,
}

impl Session {
    fn at(&mut self, at: f64, beat: Beat) {
        self.beats.push((at, beat));
    }

    fn report(&self, event: ChatVoiceEvent) {
        self.context.emit(event);
    }

    /// Settles what someone said so far.
    fn settle(&self, speech: &Speech, interrupted: bool) {
        self.report(ChatVoiceEvent::TurnFinal {
            turn: speech.turn.clone(),
            role: speech.role,
            text: speech.said().trim_end().to_owned(),
            interrupted,
        });
    }

    /// Cuts the assistant short.
    fn interrupt(&mut self) {
        let speech = std::mem::take(&mut self.speech);
        for speech in speech {
            if speech.role == ChatVoiceRole::Assistant {
                self.settle(&speech, true);
            } else {
                self.speech.push(speech);
            }
        }
        self.beats.retain(|(_, beat)| {
            !matches!(beat, Beat::Say(speech) if speech.role == ChatVoiceRole::Assistant)
        });
        self.report(ChatVoiceEvent::Interrupted);
    }

    /// Plays the session up to `now`. Returns the turns that asked for work.
    fn play(&mut self, now: f64, passed: f64) -> Vec<String> {
        let mut asked = Vec::new();
        self.beats.sort_by(|(a, _), (b, _)| a.total_cmp(b));
        while self.beats.first().is_some_and(|(at, _)| *at <= now) {
            let (at, beat) = self.beats.remove(0);
            match beat {
                Beat::Report(event) => {
                    if event == ChatVoiceEvent::State(ChatVoiceState::Live) {
                        self.live = true;
                        self.heard = now;
                        self.opened = now;
                    }
                    self.report(event);
                }
                Beat::Say(mut speech) => {
                    speech.since = at;
                    self.speech.push(speech);
                }
                Beat::HandOn(turn) => asked.push(turn),
            }
        }
        if self.live {
            self.speak(now);
            self.rest(now);
            self.renew(now);
            self.measure(passed);
        }
        asked
    }

    /// Says the words due by `now`: a side at a time or both at once.
    fn speak(&mut self, now: f64) {
        let mut speech = std::mem::take(&mut self.speech);
        for speech in &mut speech {
            let due = ((now - speech.since) / WORD) as usize;
            let due = due.min(speech.words.len());
            if due == speech.told {
                continue;
            }
            let more: String = speech
                .words
                .iter()
                .take(due)
                .skip(speech.told)
                .cloned()
                .collect();
            self.words += (due - speech.told) as u64;
            speech.told = due;
            let (turn, role) = (speech.turn.clone(), speech.role);
            self.report(match self.provider {
                Provider::Aurora => ChatVoiceEvent::TurnDelta {
                    turn,
                    role,
                    text: more,
                },
                Provider::Brook => ChatVoiceEvent::TurnText {
                    turn,
                    role,
                    text: speech.said(),
                },
            });
        }
        speech.retain(|speech| {
            let goes_on = speech.told < speech.words.len();
            if !goes_on {
                self.settle(speech, false);
            }
            goes_on
        });
        let speaks = |role| speech.iter().any(|speech| speech.role == role);
        let user = speaks(ChatVoiceRole::User) && !self.muted;
        let assistant = speaks(ChatVoiceRole::Assistant);
        if user || assistant {
            self.heard = now;
        }
        // A voice's loudness, as two slow waves.
        let wave = |fast: f64| (0.55 + 0.25 * (now * fast).sin() + 0.2 * (now * 17.0).sin()) as f32;
        self.report(ChatVoiceEvent::Level {
            input: if user { wave(9.0) } else { 0.0 },
            output: if assistant { wave(7.0) } else { 0.0 },
        });
        self.report(ChatVoiceEvent::Activity {
            user_speaking: user,
            assistant_speaking: assistant,
        });
        self.speech = speech;
    }

    /// Aurora rests in silence and wakes when somebody speaks.
    fn rest(&mut self, now: f64) {
        if self.provider != Provider::Aurora {
            return;
        }
        let resting = now - self.heard > REST_AFTER;
        if resting != self.resting {
            self.resting = resting;
            self.report(ChatVoiceEvent::State(if resting {
                ChatVoiceState::Standby
            } else {
                ChatVoiceState::Live
            }));
        }
    }

    /// Brook's connection ends every so often, and another one takes over between two turns.
    fn renew(&mut self, now: f64) {
        if self.provider == Provider::Brook
            && now - self.opened > CONNECTION
            && self.speech.is_empty()
        {
            self.opened = now;
            self.report(ChatVoiceEvent::State(ChatVoiceState::Reconnecting));
            self.at(now + 1.0, Beat::Report(ChatVoiceEvent::Renewed));
        }
    }

    fn measure(&mut self, passed: f64) {
        if self.resting {
            self.rested += passed;
        } else {
            self.active += passed;
        }
        self.report(ChatVoiceEvent::Metrics(match self.provider {
            Provider::Aurora => ChatVoiceMetrics {
                active_seconds: Some(self.active),
                standby_seconds: Some(self.rested),
                cost: Some(ChatVoiceCost {
                    amount: self.active * 0.001 + self.rested * 0.0004,
                    currency: "USD".to_owned(),
                    note: Some("At the lab's invented rates".to_owned()),
                }),
                ..ChatVoiceMetrics::default()
            },
            Provider::Brook => ChatVoiceMetrics {
                input_audio_tokens: Some(self.words * 11),
                output_audio_tokens: Some(self.words * 14),
                other: vec![("Connections".to_owned(), "renewed as they end".to_owned())],
                ..ChatVoiceMetrics::default()
            },
        }));
    }
}

impl Host {
    /// Does what the reader asked.
    fn obey(&mut self, command: ChatVoiceCommand, context: ChatVoiceContext) {
        let now = self.now;
        if let ChatVoiceCommand::Start { provider, .. } = &command {
            self.start(Provider::of(provider.as_deref()), context);
            return;
        }
        let Some(session) = self.session.as_mut() else {
            return;
        };
        match command {
            ChatVoiceCommand::End => {
                for speech in std::mem::take(&mut session.speech) {
                    session.settle(&speech, true);
                }
                session.live = false;
                session.beats.clear();
                let off = ChatVoiceEvent::Microphone(ChatVoiceMicrophone::Off);
                session.report(off);
                let state = ChatVoiceEvent::State(ChatVoiceState::Off);
                session.at(now + 0.4, Beat::Report(state));
            }
            ChatVoiceCommand::MuteMicrophone(muted) => {
                session.muted = muted;
                session.report(ChatVoiceEvent::Microphone(if muted {
                    ChatVoiceMicrophone::Muted
                } else {
                    ChatVoiceMicrophone::Capturing
                }));
            }
            ChatVoiceCommand::MuteSpeaker(muted) => {
                session.speaker_muted = muted;
                session.report(ChatVoiceEvent::SpeakerMuted(muted));
            }
            ChatVoiceCommand::Interrupt => session.interrupt(),
            ChatVoiceCommand::ScreenShare(shared) => {
                session.report(ChatVoiceEvent::ScreenShare(shared));
            }
            ChatVoiceCommand::Camera(shared) => session.report(ChatVoiceEvent::Camera(shared)),
            ChatVoiceCommand::SendText { text, .. } => {
                let answer = format!("You typed: {text}. I read it, so no other reply starts.");
                self.say(ChatVoiceRole::Assistant, &answer, 0.3);
            }
            ChatVoiceCommand::Retry => {
                session.beats.clear();
                session.report(ChatVoiceEvent::State(ChatVoiceState::Live));
            }
            ChatVoiceCommand::Start { .. }
            | ChatVoiceCommand::SelectInput(_)
            | ChatVoiceCommand::SelectOutput(_)
            | ChatVoiceCommand::SelectProvider(_)
            | ChatVoiceCommand::SelectModel(_)
            | ChatVoiceCommand::SelectVoice(_)
            | ChatVoiceCommand::OpenSettings => {}
        }
    }

    fn start(&mut self, provider: Provider, context: ChatVoiceContext) {
        let now = self.now;
        context.emit(ChatVoiceEvent::Microphone(ChatVoiceMicrophone::Requesting));
        let mut session = Session {
            context,
            provider,
            beats: Vec::new(),
            speech: Vec::new(),
            muted: false,
            speaker_muted: false,
            live: false,
            resting: false,
            heard: now,
            opened: now,
            active: 0.0,
            rested: 0.0,
            words: 0,
        };
        let microphone = if self.refuse {
            ChatVoiceMicrophone::Denied
        } else {
            ChatVoiceMicrophone::Capturing
        };
        session.at(
            now + 0.8,
            Beat::Report(ChatVoiceEvent::Microphone(microphone)),
        );
        let state = if self.refuse {
            ChatVoiceEvent::Error {
                message: "Allow the microphone in your system's settings, then start again."
                    .to_owned(),
                fatal: true,
            }
        } else {
            ChatVoiceEvent::State(ChatVoiceState::Live)
        };
        session.at(now + 1.4, Beat::Report(state));
        self.session = Some(session);
    }

    /// Someone says `text` in `delay` seconds. Returns the turn.
    fn say(&mut self, role: ChatVoiceRole, text: &str, delay: f64) -> Option<String> {
        self.turns += 1;
        let session = self.session.as_mut()?;
        let turn = format!("voice-{}-{}", session.context.session(), self.turns);
        let speech = Speech::new(turn.clone(), role, text);
        session.at(self.now + delay, Beat::Say(speech));
        Some(turn)
    }

    /// The reader says `text`, the assistant acknowledges it with `answer`, and with `works` the
    /// chat's assistant gets the request.
    fn talk(&mut self, text: &str, answer: &str, works: bool) {
        let took = text.split(' ').count() as f64 * WORD + 0.2;
        let turn = self.say(ChatVoiceRole::User, text, 0.0);
        self.say(ChatVoiceRole::Assistant, answer, took + 0.3);
        if let (true, Some(turn), Some(session)) = (works, turn, self.session.as_mut()) {
            session.at(self.now + took, Beat::HandOn(turn));
        }
    }
}

/// The voice lab's state.
pub struct VoiceLab {
    agent: ScriptedAgent,
    host: Rc<RefCell<Host>>,
    provider: Provider,
    stored: usize,
    settings: usize,
}

impl std::fmt::Debug for VoiceLab {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VoiceLab").finish_non_exhaustive()
    }
}

impl VoiceLab {
    fn new() -> Self {
        let welcome = ChatMessageData::new(
            "welcome",
            Some("assistant"),
            "2026-03-02T10:00:00Z",
            vec![ChatPart::text(
                "Hello! Type to me as always, or start voice with the microphone and press what \
                 you would say.",
            )],
        );
        let mut agent = ScriptedAgent::new("me", "assistant", LAB_START, vec![welcome], script);
        let host = Rc::new(RefCell::new(Host::default()));
        let inbox = Rc::clone(&host);
        agent.controller = agent.controller.voice(move |command, context| {
            inbox.borrow_mut().commands.push_back((command, context));
        });
        agent.controller.set_voice_setup(Provider::Aurora.setup());
        Self {
            agent,
            host,
            provider: Provider::Aurora,
            stored: 0,
            settings: 0,
        }
    }

    /// Runs the invented provider for a frame.
    fn tick(&mut self, ui: &Ui) {
        let now = ui.input(|input| input.time);
        let mut host = self.host.borrow_mut();
        let passed = (now - host.now).clamp(0.0, 0.5);
        host.now = now;
        while let Some((command, context)) = host.commands.pop_front() {
            log(ui, format!("command: {}", spell(&command)));
            match &command {
                ChatVoiceCommand::SelectProvider(id) => {
                    self.provider = Provider::of(Some(id));
                    self.agent.controller.set_voice_setup(self.provider.setup());
                }
                ChatVoiceCommand::OpenSettings => self.settings += 1,
                ChatVoiceCommand::Start { .. }
                | ChatVoiceCommand::End
                | ChatVoiceCommand::MuteMicrophone(_)
                | ChatVoiceCommand::MuteSpeaker(_)
                | ChatVoiceCommand::Interrupt
                | ChatVoiceCommand::SelectInput(_)
                | ChatVoiceCommand::SelectOutput(_)
                | ChatVoiceCommand::SelectModel(_)
                | ChatVoiceCommand::SelectVoice(_)
                | ChatVoiceCommand::SendText { .. }
                | ChatVoiceCommand::Camera(_)
                | ChatVoiceCommand::ScreenShare(_)
                | ChatVoiceCommand::Retry => {}
            }
            host.obey(command, context);
        }
        let mut asked = Vec::new();
        if let Some(session) = &mut host.session {
            asked = session.play(now, passed);
            // The work that goes on, as the chat's assistant tells it.
            let work = self.agent.controller.status_text().map(str::to_owned);
            session.report(ChatVoiceEvent::Progress {
                task: "work".to_owned(),
                text: work.filter(|text| !text.is_empty()),
            });
            if session.context.is_current() {
                ui.ctx().request_repaint();
            }
        }
        drop(host);
        self.agent.tick(ui);
        for turn in asked {
            let controller = &mut self.agent.controller;
            controller.send_spoken(&turn, ChatSendOptions::default());
        }
        self.stored += self.agent.controller.take_spoken_turns().len();
    }
}

/// The command as the event log shows it.
fn spell(command: &ChatVoiceCommand) -> String {
    match command {
        ChatVoiceCommand::Start { provider, .. } => {
            format!(
                "start with {}",
                provider.as_deref().unwrap_or("any provider")
            )
        }
        ChatVoiceCommand::End => "end".to_owned(),
        ChatVoiceCommand::MuteMicrophone(on) => format!("mute the microphone: {on}"),
        ChatVoiceCommand::MuteSpeaker(on) => format!("mute the speaker: {on}"),
        ChatVoiceCommand::Interrupt => "interrupt".to_owned(),
        ChatVoiceCommand::SelectInput(id) => format!("listen through {id}"),
        ChatVoiceCommand::SelectOutput(id) => format!("speak through {id}"),
        ChatVoiceCommand::SelectProvider(id) => format!("provider {id}"),
        ChatVoiceCommand::SelectModel(id) => format!("model {id}"),
        ChatVoiceCommand::SelectVoice(id) => format!("voice {id}"),
        ChatVoiceCommand::SendText { text, .. } => format!("typed text for the session: {text}"),
        ChatVoiceCommand::OpenSettings => "open the settings".to_owned(),
        ChatVoiceCommand::Camera(on) => format!("share the camera: {on}"),
        ChatVoiceCommand::ScreenShare(on) => format!("share the screen: {on}"),
        ChatVoiceCommand::Retry => "reconnect now".to_owned(),
    }
}

/// What the reader can say, and what can go wrong.
fn stage(ui: &mut Ui, host: &mut Host, controller: &ChatController) {
    let talks = controller.voice_state().is_talking();
    let button = |ui: &mut Ui, label: &str| {
        let button = Button::new(label).size(Size::Sm).enabled(talks);
        ui.add(button).clicked()
    };
    row(ui, |ui| {
        if button(ui, "Say “run the route tests”") {
            host.talk(
                "Please run the route tests for Saturday",
                "Sure, I am running them now. It takes a moment, so ask me anything meanwhile.",
                true,
            );
        }
        if button(ui, "Say “delete the old route”") {
            host.talk(
                "Delete the old route please",
                "I need your approval for that. Please press Approve in the chat.",
                true,
            );
        }
        if button(ui, "Say “yes, do it”") {
            host.talk(
                "Yes, do it",
                "I heard you, and only the Approve button can approve it.",
                false,
            );
        }
        if button(ui, "Both speak at once") {
            host.say(
                ChatVoiceRole::Assistant,
                "The coastal path starts at the harbour and follows the cliffs to the second cove.",
                0.0,
            );
            host.say(ChatVoiceRole::User, "Wait, which harbour do you mean?", 0.8);
        }
    });
    row(ui, |ui| {
        let now = host.now;
        if button(ui, "Lose the connection")
            && let Some(session) = &mut host.session
        {
            session.report(ChatVoiceEvent::State(ChatVoiceState::Reconnecting));
            let live = ChatVoiceEvent::State(ChatVoiceState::Live);
            session.at(now + 4.0, Beat::Report(live));
        }
        if button(ui, "Report a problem")
            && let Some(session) = &host.session
        {
            session.report(ChatVoiceEvent::Error {
                message: "The last answer was not understood.".to_owned(),
                fatal: false,
            });
        }
        if button(ui, "Fail")
            && let Some(session) = &host.session
        {
            session.report(ChatVoiceEvent::Error {
                message: "The voice service closed the session.".to_owned(),
                fatal: true,
            });
        }
    });
    ui.add(Switch::new(&mut host.refuse, "Refuse the microphone"));
}

/// The chat voice lab.
pub fn chat_voice(ui: &mut Ui, lab: &mut Option<VoiceLab>) {
    let lab = lab.get_or_insert_with(VoiceLab::new);
    lab.tick(ui);
    section(
        ui,
        "In a chat over a controller",
        "Press the microphone in the composer, then what you would say. Spoken turns are drawn faded while they are said and join the one conversation when they end. “Run the route tests” hands work to the chat's own assistant: the session shows how it goes, and neither interrupting, muting nor ending voice stops it; the composer's Stop does. A spoken yes approves nothing. The voice options switch between two invented providers, which ends the session and starts a new one. Aurora rests in silence and tells its time with an estimate. Brook renews its connection every 20 seconds, counts tokens and takes what you type while it is live and nothing else runs.",
        |ui| {
            let people = [
                ChatParticipant::new("me", "Sam Rivera"),
                ChatParticipant::assistant("assistant", "Trip planner"),
            ];
            let now = lab.agent.now();
            let controller = &mut lab.agent.controller;
            let response = controller
                .chat("lab-chat-voice", &people)
                .conversation("voice")
                .preset(ChatPreset::Assistant)
                .now(now)
                .height(520.0)
                .placeholder("Ask the planner")
                .new_chat_button(true)
                .label("Conversation by voice and text")
                .show(ui);
            controller.apply(&response);
            if response.new_chat {
                controller.reset_conversation(Vec::new());
            }
            stage(ui, &mut lab.host.borrow_mut(), controller);
            let session = controller.voice_session().map_or_else(
                || "no session".to_owned(),
                |session| format!("session {session}"),
            );
            caption(
                ui,
                &format!(
                    "{session} · messages: {} · {} spoken turns stored · {} waiting · settings opened {} times",
                    controller.messages().len(),
                    lab.stored,
                    controller.waiting_spoken().count(),
                    lab.settings,
                ),
            );
        },
    );
    section(
        ui,
        "The bar alone",
        "ChatVoiceBar draws a status any host holds, without a chat or a controller. In a narrow place its controls wrap under the words. Each meter tells a screen reader whether its side is speaking. In the chat above, focus End voice and press Enter to return to the composer.",
        bars,
    );
    section(
        ui,
        "Starting voice",
        "ChatVoiceStart with its options, and where voice cannot start: the button says why.",
        starts,
    );
}

/// A session as each host might show it.
fn samples() -> Vec<(ChatVoiceSetup, ChatVoiceStatus)> {
    let live = ChatVoiceStatus {
        state: ChatVoiceState::Live,
        microphone: ChatVoiceMicrophone::Capturing,
        ..ChatVoiceStatus::default()
    };
    let aurora = Provider::Aurora.setup();
    let progress = |task: &str, text: &str| ChatVoiceProgress {
        task: task.to_owned(),
        text: text.to_owned(),
    };
    vec![
        (
            aurora.clone(),
            ChatVoiceStatus {
                user_speaking: true,
                assistant_speaking: true,
                input_level: 0.7,
                output_level: 0.9,
                screen_share: true,
                progress: vec![
                    progress("forecast", "Checking the forecast…"),
                    progress("tests", "Running the route tests…"),
                ],
                metrics: ChatVoiceMetrics {
                    active_seconds: Some(134.0),
                    standby_seconds: Some(31.0),
                    cost: Some(ChatVoiceCost {
                        amount: 0.146,
                        currency: "USD".to_owned(),
                        note: None,
                    }),
                    ..ChatVoiceMetrics::default()
                },
                ..live.clone()
            },
        ),
        (
            Provider::Brook.setup(),
            ChatVoiceStatus {
                microphone: ChatVoiceMicrophone::Muted,
                assistant_speaking: true,
                ..live.clone()
            },
        ),
        (
            aurora.clone(),
            ChatVoiceStatus {
                state: ChatVoiceState::Standby,
                speaker_muted: true,
                ..live.clone()
            },
        ),
        (
            aurora.clone(),
            ChatVoiceStatus {
                microphone: ChatVoiceMicrophone::Missing,
                ..live
            },
        ),
        (
            aurora,
            ChatVoiceStatus {
                state: ChatVoiceState::Failed,
                error: Some("The voice service closed the session.".to_owned()),
                ..ChatVoiceStatus::default()
            },
        ),
    ]
}

fn bars(ui: &mut Ui) {
    let examples = samples();
    for (salt, width) in [
        ("lab-voice-wide", 620.0),
        ("lab-voice-narrow", 260.0),
        ("lab-voice-tiny", 130.0),
    ] {
        column(ui, width, |ui| {
            for (index, (setup, status)) in examples.iter().enumerate() {
                let view = ChatVoiceView {
                    setup,
                    status,
                    turns: &[],
                };
                let shown = ChatVoiceBar::new((salt, index), view).show(ui);
                tell(ui, shown.request.as_ref());
            }
        });
    }
}

fn starts(ui: &mut Ui) {
    let status = ChatVoiceStatus::default();
    let ready = Provider::Aurora.setup();
    let missing = ChatVoiceSetup {
        unavailable: Some("Add a voice key in the settings first".to_owned()),
        ..ChatVoiceSetup::default()
    };
    row(ui, |ui| {
        for setup in [&ready, &missing] {
            let view = ChatVoiceView {
                setup,
                status: &status,
                turns: &[],
            };
            let asked = ChatVoiceStart::new(view).show(ui);
            tell(ui, asked.as_ref());
        }
    });
}

/// Logs what a control alone reported, which no controller does anything with.
fn tell(ui: &Ui, request: Option<&ChatVoiceRequest>) {
    let words = match request {
        None => return,
        Some(ChatVoiceRequest::Start) => "start",
        Some(ChatVoiceRequest::End) => "end",
        Some(ChatVoiceRequest::Retry) => "start again",
        Some(ChatVoiceRequest::DismissError) => "put the error away",
        Some(ChatVoiceRequest::Interrupt) => "interrupt",
        Some(ChatVoiceRequest::MuteMicrophone(_) | ChatVoiceRequest::MuteSpeaker(_)) => "mute",
        Some(ChatVoiceRequest::Camera(_) | ChatVoiceRequest::ScreenShare(_)) => "share",
        Some(ChatVoiceRequest::OpenSettings) => "open the settings",
        Some(
            ChatVoiceRequest::SelectInput(id)
            | ChatVoiceRequest::SelectOutput(id)
            | ChatVoiceRequest::SelectProvider(id)
            | ChatVoiceRequest::SelectModel(id)
            | ChatVoiceRequest::SelectVoice(id),
        ) => id,
    };
    log(ui, format!("asked: {words}"));
}
