//! Live voice for a chat: the data a host and a [`ChatController`](crate::ChatController) trade
//! over a voice session, and the controls that start, show and steer one
//! (`specs/CHAT-VOICE.md`).
//!
//! The library captures, plays and sends nothing. The host owns the microphone, the playback, the
//! connection and the credentials; it receives [`ChatVoiceCommand`]s and reports
//! [`ChatVoiceEvent`]s. What a provider can do is said by [`ChatVoiceCapabilities`], never by its
//! name.

mod bar;
mod glyphs;
mod menu;
mod meter;
mod model;
mod start;
mod words;

pub use bar::{ChatVoiceBar, ChatVoiceBarResponse};
pub use menu::ChatVoiceMenu;
pub use meter::ChatVoiceMeter;
pub use model::{
    ChatSpokenTurn, ChatVoiceCapabilities, ChatVoiceChoices, ChatVoiceCommand, ChatVoiceCost,
    ChatVoiceEvent, ChatVoiceMetrics, ChatVoiceMicrophone, ChatVoiceOption, ChatVoiceProgress,
    ChatVoiceRequest, ChatVoiceRole, ChatVoiceSetup, ChatVoiceState, ChatVoiceStatus,
    ChatVoiceSupport, ChatVoiceTurn, ChatVoiceView,
};
pub use start::ChatVoiceStart;
