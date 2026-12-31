//! The control that starts voice (RC-CHAT-VOICE-3.2).

use egui::Ui;
use rusty_theme::Size;

use super::{ChatVoiceMenu, ChatVoiceRequest, ChatVoiceState, ChatVoiceView, glyphs};
use crate::{Button, common::setters, strings};

/// The button that starts voice, after the [`ChatVoiceMenu`] while no session runs. It stays
/// where it is during a session, disabled, so the focus does too; the session's own controls are
/// in the [`ChatVoiceBar`](crate::ChatVoiceBar).
#[must_use = "show it with `.show(ui)` or `controls.voice(ui, voice)`"]
pub struct ChatVoiceStart<'a> {
    voice: ChatVoiceView<'a>,
    enabled: bool,
    round: bool,
}

impl<'a> ChatVoiceStart<'a> {
    /// Starts a session of `voice`.
    pub fn new(voice: ChatVoiceView<'a>) -> Self {
        Self {
            voice,
            enabled: true,
            round: false,
        }
    }

    setters! {
        /// Whether it can be used, besides what the host's setup says.
        enabled(enabled: bool) = enabled;
        /// Fully rounded, as a chat's composer has its buttons.
        round(round: bool) = round;
    }

    /// Draws it. Returns what the reader asked for.
    pub fn show(self, ui: &mut Ui) -> Option<ChatVoiceRequest> {
        let state = self.voice.status.state;
        let on = state.is_active() && state != ChatVoiceState::Ending;
        let chosen = if state.is_active() {
            // The menu's place: the button keeps its id, and the focus with it.
            ui.skip_ahead_auto_ids(1);
            None
        } else {
            ChatVoiceMenu::new(self.voice)
                .enabled(self.enabled)
                .round(self.round)
                .show(ui)
        };
        let why = if on {
            Some(strings::VOICE_IS_ON)
        } else {
            self.voice.setup.unavailable.as_deref()
        };
        let mut button = Button::icon(glyphs::MICROPHONE, strings::VOICE_START)
            .size(Size::Sm)
            .round(self.round)
            .selected(on)
            .enabled(self.enabled && why.is_none())
            .focusable_when_disabled(self.enabled);
        if let Some(why) = why {
            button = button.tooltip(why);
        }
        let response = ui.add(button);
        if let Some(why) = why {
            crate::common::access::describe_node(ui.ctx(), response.id, why);
        }
        let started = response.clicked() && self.enabled && why.is_none();
        started.then_some(ChatVoiceRequest::Start).or(chosen)
    }
}
