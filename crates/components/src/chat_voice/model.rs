//! What a voice session is made of, as plain data: what the host offers, what the reader asks for,
//! what the host reports and what the controls show (RC-CHAT-VOICE-1).

/// Where a voice session stands (RC-CHAT-VOICE-1.1). Listening and speaking are activity, which
/// overlap, not states: see [`ChatVoiceStatus`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ChatVoiceState {
    /// No session.
    #[default]
    Off,
    /// The reader asked for a session and the host connects it.
    Connecting,
    /// The assistant hears and speaks.
    Live,
    /// The session rests until somebody speaks, where the provider has such a state.
    Standby,
    /// The connection was lost and the host restores it.
    Reconnecting,
    /// The reader ended the session and the host closes it.
    Ending,
    /// The connection was lost for good.
    Disconnected,
    /// The session could not start or go on.
    Failed,
}

impl ChatVoiceState {
    /// Whether a session exists, from connecting until it has closed.
    pub fn is_active(self) -> bool {
        match self {
            Self::Connecting | Self::Live | Self::Standby | Self::Reconnecting | Self::Ending => {
                true
            }
            Self::Off | Self::Disconnected | Self::Failed => false,
        }
    }

    /// Whether the assistant can be talked to: live, or resting until somebody speaks.
    pub fn is_talking(self) -> bool {
        matches!(self, Self::Live | Self::Standby)
    }
}

/// What the microphone does, as the host reports it (RC-CHAT-VOICE-1.2). No command changes it, so
/// it never claims a capture, or the end of one, that did not happen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ChatVoiceMicrophone {
    /// Not capturing.
    #[default]
    Off,
    /// The system asks the reader for permission.
    Requesting,
    /// Capturing: what the reader says is heard.
    Capturing,
    /// Open, and what it hears goes nowhere.
    Muted,
    /// The reader or the system refused permission.
    Denied,
    /// There is none.
    Missing,
}

/// Whether the host and its provider can do something (RC-CHAT-VOICE-1.3).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ChatVoiceSupport {
    /// They cannot, and no control shows: the default.
    #[default]
    Hidden,
    /// They cannot now: the control shows disabled and says why.
    Disabled(String),
    /// They can.
    Available,
}

impl ChatVoiceSupport {
    /// Whether they can.
    pub fn is_available(&self) -> bool {
        *self == Self::Available
    }

    /// Whether a control shows for it, enabled or not.
    pub fn is_shown(&self) -> bool {
        *self != Self::Hidden
    }

    /// Why it is disabled.
    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::Disabled(reason) => Some(reason),
            Self::Hidden | Self::Available => None,
        }
    }
}

/// What the host and the selected provider can do, all hidden by default (RC-CHAT-VOICE-1.3).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatVoiceCapabilities {
    /// Muting the microphone.
    pub microphone_mute: ChatVoiceSupport,
    /// Muting what the assistant says.
    pub speaker_mute: ChatVoiceSupport,
    /// Cutting the assistant's speech short.
    pub interruption: ChatVoiceSupport,
    /// Choosing the microphone.
    pub input_devices: ChatVoiceSupport,
    /// Choosing the speaker.
    pub output_devices: ChatVoiceSupport,
    /// Reporting how loud the reader is.
    pub input_activity: ChatVoiceSupport,
    /// Reporting how loud the assistant is.
    pub output_activity: ChatVoiceSupport,
    /// Resting while nobody speaks.
    pub standby: ChatVoiceSupport,
    /// Taking the reader's typed text into the session (RC-CHAT-VOICE-4.4).
    pub text_steering: ChatVoiceSupport,
    /// Reporting how work the assistant handed on goes.
    pub task_progress: ChatVoiceSupport,
    /// Renewing the connection without ending the conversation.
    pub renewal: ChatVoiceSupport,
    /// The host's voice settings.
    pub settings: ChatVoiceSupport,
    /// Sharing the camera.
    pub camera: ChatVoiceSupport,
    /// Sharing the screen.
    pub screen_share: ChatVoiceSupport,
}

/// Something to choose: a provider, a model, a voice or a device.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatVoiceOption {
    /// Identifies it.
    pub id: String,
    /// Its name.
    pub label: String,
    /// Why it cannot be chosen; none when it can.
    pub disabled_reason: Option<String>,
}

impl ChatVoiceOption {
    /// An option `id` named `label`.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            disabled_reason: None,
        }
    }

    /// Keeps it listed but out of reach, and says why.
    #[must_use]
    pub fn disabled(mut self, reason: impl Into<String>) -> Self {
        self.disabled_reason = Some(reason.into());
        self
    }
}

/// Options and the one chosen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatVoiceChoices {
    /// The options, in menu order.
    pub options: Vec<ChatVoiceOption>,
    /// The chosen one's id; none leaves the choice to the host.
    pub selected: Option<String>,
}

impl ChatVoiceChoices {
    /// `options` with `selected` chosen.
    pub fn new(options: Vec<ChatVoiceOption>, selected: Option<&str>) -> Self {
        Self {
            options,
            selected: selected.map(str::to_owned),
        }
    }

    /// The chosen option, while listed.
    pub fn current(&self) -> Option<&ChatVoiceOption> {
        let selected = self.selected.as_deref()?;
        self.options.iter().find(|option| option.id == selected)
    }

    /// Chooses `id` when it is listed, available and not chosen yet; says whether it did.
    pub(crate) fn select(&mut self, id: &str) -> bool {
        let offered = self
            .options
            .iter()
            .any(|option| option.id == id && option.disabled_reason.is_none());
        if !offered || self.selected.as_deref() == Some(id) {
            return false;
        }
        self.selected = Some(id.to_owned());
        true
    }
}

/// What the host offers for voice, replaced whenever it changes (RC-CHAT-VOICE-1.4).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatVoiceSetup {
    /// What the host and the selected provider can do.
    pub capabilities: ChatVoiceCapabilities,
    /// The voice providers, chosen apart from whatever answers the chat.
    pub providers: ChatVoiceChoices,
    /// The selected provider's models.
    pub models: ChatVoiceChoices,
    /// The selected model's voices.
    pub voices: ChatVoiceChoices,
    /// The microphones.
    pub inputs: ChatVoiceChoices,
    /// The speakers.
    pub outputs: ChatVoiceChoices,
    /// Why voice cannot start now, such as a missing key; none when it can.
    pub unavailable: Option<String>,
    /// What happens to what is said, for the reader to know before they start.
    pub privacy_note: Option<String>,
}

/// Who speaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChatVoiceRole {
    /// The reader.
    User,
    /// The assistant.
    Assistant,
}

/// What the host is to do (RC-CHAT-VOICE-2.1). It comes with the
/// [`ChatVoiceContext`](crate::ChatVoiceContext) of the session it is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatVoiceCommand {
    /// Starts a session with what is selected; none leaves the choice to the host.
    Start {
        /// The provider.
        provider: Option<String>,
        /// The model.
        model: Option<String>,
        /// The voice.
        voice: Option<String>,
        /// The microphone.
        input_device: Option<String>,
        /// The speaker.
        output_device: Option<String>,
    },
    /// Ends the session. It ends nothing else.
    End,
    /// Mutes the microphone, or opens it again.
    MuteMicrophone(bool),
    /// Mutes what the assistant says, or lets it be heard again.
    MuteSpeaker(bool),
    /// Cuts the assistant's speech short. The work it handed on goes on.
    Interrupt,
    /// Listens through this microphone from now on.
    SelectInput(String),
    /// Speaks through this speaker from now on.
    SelectOutput(String),
    /// The reader chose this provider: offer its models and voices with a new setup.
    SelectProvider(String),
    /// The reader chose this model.
    SelectModel(String),
    /// The reader chose this voice.
    SelectVoice(String),
    /// Takes text the reader typed into the session (RC-CHAT-VOICE-4.4). The message is in the
    /// conversation and nothing else answers it.
    SendText {
        /// The message in the conversation.
        message_id: String,
        /// Its text.
        text: String,
    },
    /// Opens the host's voice settings.
    OpenSettings,
    /// Shares the camera, or stops.
    Camera(bool),
    /// Shares the screen, or stops.
    ScreenShare(bool),
    /// Tries the lost connection again now rather than when the host would.
    Retry,
}

/// What the host reports of a session (RC-CHAT-VOICE-2.2).
#[derive(Clone, Debug, PartialEq)]
pub enum ChatVoiceEvent {
    /// Where the session stands. `Off`, `Disconnected` and `Failed` end it.
    State(ChatVoiceState),
    /// What the microphone does.
    Microphone(ChatVoiceMicrophone),
    /// Whether what the assistant says is muted.
    SpeakerMuted(bool),
    /// The devices changed, or another one is in use.
    Devices {
        /// The microphones.
        inputs: ChatVoiceChoices,
        /// The speakers.
        outputs: ChatVoiceChoices,
    },
    /// How loud both sides are, from 0 to 1.
    Level {
        /// The reader.
        input: f32,
        /// The assistant.
        output: f32,
    },
    /// Who speaks now; both may.
    Activity {
        /// The reader speaks.
        user_speaking: bool,
        /// The assistant speaks.
        assistant_speaking: bool,
    },
    /// More of what a turn says.
    TurnDelta {
        /// The turn, unique in the conversation: its message takes this id.
        turn: String,
        /// Who speaks.
        role: ChatVoiceRole,
        /// The added text.
        text: String,
    },
    /// All a turn says so far, in place of what it said: for text that is still a guess.
    TurnText {
        /// The turn.
        turn: String,
        /// Who speaks.
        role: ChatVoiceRole,
        /// The whole text.
        text: String,
    },
    /// What a turn said in the end: it becomes a message.
    TurnFinal {
        /// The turn.
        turn: String,
        /// Who spoke.
        role: ChatVoiceRole,
        /// The whole text, as it was heard.
        text: String,
        /// It was cut short.
        interrupted: bool,
    },
    /// The turn came to nothing.
    TurnDropped {
        /// The turn.
        turn: String,
    },
    /// The assistant's speech was cut short. Nothing else stops.
    Interrupted,
    /// How work the assistant handed on goes; none once it is over.
    Progress {
        /// The work.
        task: String,
        /// What it does now.
        text: Option<String>,
    },
    /// The connection was renewed; the session and the conversation go on.
    Renewed,
    /// Something went wrong.
    Error {
        /// What the reader is told.
        message: String,
        /// It ends the session as `Failed`.
        fatal: bool,
    },
    /// What the session used so far: totals, never increments.
    Metrics(ChatVoiceMetrics),
    /// Whether the camera is shared.
    Camera(bool),
    /// Whether the screen is shared.
    ScreenShare(bool),
}

/// What a session used, as far as the provider tells (RC-CHAT-VOICE-1.5). Nothing here is
/// computed: what is not known shows nowhere.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatVoiceMetrics {
    /// Seconds the session was live.
    pub active_seconds: Option<f64>,
    /// Seconds it rested.
    pub standby_seconds: Option<f64>,
    /// Audio tokens heard.
    pub input_audio_tokens: Option<u64>,
    /// Audio tokens spoken.
    pub output_audio_tokens: Option<u64>,
    /// Text tokens read.
    pub input_text_tokens: Option<u64>,
    /// Text tokens written.
    pub output_text_tokens: Option<u64>,
    /// What the host estimates the session costs.
    pub cost: Option<ChatVoiceCost>,
    /// Other figures, by name, as they are to read.
    pub other: Vec<(String, String)>,
}

/// An estimated cost.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatVoiceCost {
    /// The amount.
    pub amount: f64,
    /// Its currency, such as `USD`.
    pub currency: String,
    /// What the estimate rests on.
    pub note: Option<String>,
}

/// Work the assistant handed on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatVoiceProgress {
    /// Identifies it.
    pub task: String,
    /// What it does now.
    pub text: String,
}

/// A turn being spoken, not a message yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatVoiceTurn {
    /// The id its message takes.
    pub id: String,
    /// Who speaks.
    pub role: ChatVoiceRole,
    /// What was heard so far.
    pub text: String,
}

/// A spoken turn that became a message, for the host to store
/// ([`take_spoken_turns`](crate::ChatController::take_spoken_turns)).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatSpokenTurn {
    /// The message's id.
    pub id: String,
    /// The session it was spoken in.
    pub session: u64,
    /// Who spoke.
    pub role: ChatVoiceRole,
    /// What was said.
    pub text: String,
    /// It was cut short.
    pub interrupted: bool,
    /// When it ended, as an RFC 3339 date and time.
    pub created_at: String,
}

/// Everything the controls show of a session (RC-CHAT-VOICE-1.6).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatVoiceStatus {
    /// Where the session stands.
    pub state: ChatVoiceState,
    /// What the microphone does.
    pub microphone: ChatVoiceMicrophone,
    /// What the assistant says is muted.
    pub speaker_muted: bool,
    /// The reader speaks.
    pub user_speaking: bool,
    /// The assistant speaks.
    pub assistant_speaking: bool,
    /// How loud the reader is, from 0 to 1.
    pub input_level: f32,
    /// How loud the assistant is, from 0 to 1.
    pub output_level: f32,
    /// The camera is shared.
    pub camera: bool,
    /// The screen is shared.
    pub screen_share: bool,
    /// Work that goes on, in the order it began.
    pub progress: Vec<ChatVoiceProgress>,
    /// What the session used so far.
    pub metrics: ChatVoiceMetrics,
    /// What went wrong last.
    pub error: Option<String>,
}

/// What a chat needs to show voice: the controller's
/// ([`voice_view`](crate::ChatController::voice_view)) or a host's own.
#[derive(Clone, Copy, Debug)]
pub struct ChatVoiceView<'a> {
    /// What the host offers.
    pub setup: &'a ChatVoiceSetup,
    /// How the session goes.
    pub status: &'a ChatVoiceStatus,
    /// The turns being spoken.
    pub turns: &'a [ChatVoiceTurn],
}

/// What the reader asked for in a voice control (RC-CHAT-VOICE-3): hand it to
/// [`ChatController::apply_voice`](crate::ChatController::apply_voice).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatVoiceRequest {
    /// Start a session.
    Start,
    /// End it.
    End,
    /// Try again: the lost connection, or a new session after a failed one.
    Retry,
    /// Put the error away.
    DismissError,
    /// Mute the microphone, or open it again.
    MuteMicrophone(bool),
    /// Mute the assistant, or let it be heard again.
    MuteSpeaker(bool),
    /// Cut the assistant's speech short.
    Interrupt,
    /// Listen through this microphone.
    SelectInput(String),
    /// Speak through this speaker.
    SelectOutput(String),
    /// Use this provider.
    SelectProvider(String),
    /// Use this model.
    SelectModel(String),
    /// Use this voice.
    SelectVoice(String),
    /// Open the host's voice settings.
    OpenSettings,
    /// Share the camera, or stop.
    Camera(bool),
    /// Share the screen, or stop.
    ScreenShare(bool),
}
