//! Voice in the chat: the turns being spoken under the messages and the session's bar over the
//! composer (RC-CHAT-VOICE-4).

use egui::Ui;
use rusty_theme::{Theme, Weight};

use super::{Chat, ChatResponse, State, row};
use crate::{
    ChatAuthor, ChatMessage, ChatOrigin, ChatVoiceBar, ChatVoiceRole, ChatVoiceStatus,
    ChatVoiceTurn, TimePlacement, TranscriptEntry, strings,
};

/// The transcript's row for a turn being spoken: no message, so nothing announces, counts or
/// answers it.
pub(super) fn entry(turn: &ChatVoiceTurn) -> TranscriptEntry<'static> {
    TranscriptEntry::part(format!("voice-turn:{}", turn.id))
}

/// Whether the reader hears the assistant: reading a message out as well would talk over it.
pub(super) fn is_heard(status: &ChatVoiceStatus) -> bool {
    status.state.is_active() && !status.speaker_muted
}

/// Draws a turn being spoken where its message will stand: faded, with a line under it saying
/// that it goes on (RC-CHAT-VOICE-4.2).
pub(super) fn turn(chat: &Chat<'_>, ui: &mut Ui, turn: &ChatVoiceTurn) {
    let sent = turn.role == ChatVoiceRole::User;
    let (origin, note) = if sent {
        (ChatOrigin::Sent, strings::VOICE_HEARING)
    } else {
        (ChatOrigin::Received, strings::VOICE_SPEAKING)
    };
    let (variant, width) = row::message_look(chat, origin);
    let id = format!("voice-turn:{}", turn.id);
    let mut view = ChatMessage::new(id)
        .origin(origin)
        .variant(variant)
        .show_avatar(false)
        .show_author_name(false)
        .time_placement(TimePlacement::None);
    if let Some(width) = width {
        view = view.width(width);
    }
    let author = if sent {
        chat.participant(chat.current_user)
    } else {
        let mut others = chat.participants.iter();
        others.find(|other| other.kind == super::ParticipantKind::Assistant)
    };
    if let Some(author) = author {
        view = view.author(ChatAuthor::new(author.name.clone()));
    }
    view.show(ui, |ui| {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        ui.spacing_mut().item_spacing.y = 2.0;
        let ink = ui
            .visuals()
            .override_text_color
            .unwrap_or_else(|| theme.text());
        let line = |ui: &mut Ui, text: &str, size: f32, italic: bool| {
            let font = theme.font(size, Weight::Regular);
            let mut text = crate::common::rich(&theme, text, font).color(ink.gamma_multiply(0.7));
            if italic {
                text = text.italics();
            }
            ui.add(egui::Label::new(text).wrap());
        };
        if !turn.text.trim().is_empty() {
            line(ui, turn.text.trim(), tokens.font_size, false);
        }
        line(ui, note, tokens.font_size_xs, true);
    });
}

impl Chat<'_> {
    /// The voice session's bar. When it goes with the focus in it, the composer takes the focus.
    pub(super) fn voice_bar(&self, ui: &mut Ui, state: &mut State, out: &mut ChatResponse) {
        let bar = self
            .voice
            .map(|voice| {
                ChatVoiceBar::new(self.id_salt_for("voice"), voice)
                    .enabled(self.enabled)
                    .show(ui)
            })
            .unwrap_or_default();
        out.voice = bar.request;
        if let Some(held) = state.voice_focused
            && bar.response.is_none()
            && self.composer
            && let Some(text) = state.text_id
            && ui.memory(|memory| memory.focused().is_none_or(|id| id == held))
        {
            ui.memory_mut(|memory| memory.request_focus(text));
        }
        state.voice_focused = bar
            .response
            .and_then(|bar| crate::focus::focused_in(ui, bar.rect));
    }
}
