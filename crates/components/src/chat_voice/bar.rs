//! The bar of a voice session: who speaks, how it stands, and its controls
//! (RC-CHAT-VOICE-3.3 to 3.6).

use egui::{
    Align, Frame, Layout, Margin, Rect, Response, Sense, Stroke, Ui, UiBuilder, Vec2, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use super::{
    ChatVoiceMenu, ChatVoiceMeter, ChatVoiceMicrophone, ChatVoiceRequest, ChatVoiceState,
    ChatVoiceStatus, ChatVoiceSupport, ChatVoiceView, glyphs, words,
};
use crate::chat_activity::{show_announcements, throttled_announce};
use crate::{Button, ChatStatusLine, Glyph, StatusLineIcon, Tone, common::setters, strings};

/// Below this width the controls take a row of their own under the words.
const NARROW: f32 = 440.0;
/// Below this width the meters take a line of their own too, over the words.
const TINY: f32 = 200.0;
/// Between the bar's parts.
const GAP: f32 = 8.0;

/// What a [`ChatVoiceBar`] did this frame.
#[derive(Debug, Default)]
pub struct ChatVoiceBarResponse {
    /// The bar; none while no session shows.
    pub response: Option<Response>,
    /// What the reader asked for.
    pub request: Option<ChatVoiceRequest>,
}

/// The status and the controls of a voice session in a compact bar: a meter for each side, what
/// the session does, the work it handed on, what it used, and mute, interrupt, options and end.
/// While voice is off it takes no room. A [`Chat`](crate::Chat) draws one over its composer; it
/// works as well anywhere else.
#[must_use = "show it with `.show(ui)`"]
pub struct ChatVoiceBar<'a> {
    id_salt: egui::IdSalt,
    voice: ChatVoiceView<'a>,
    enabled: bool,
}

impl<'a> ChatVoiceBar<'a> {
    /// The bar of `voice`; `id_salt` tells bars apart.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug, voice: ChatVoiceView<'a>) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            voice,
            enabled: true,
        }
    }

    setters! {
        /// Whether its controls can be used. Ending voice always can.
        enabled(enabled: bool) = enabled;
    }

    /// Draws the bar.
    pub fn show(self, ui: &mut Ui) -> ChatVoiceBarResponse {
        let id = ui.make_persistent_id(("chat-voice-bar", self.id_salt));
        let status = self.voice.status;
        announce(ui, id.with("announce"), status);
        if status.state == ChatVoiceState::Off && status.error.is_none() {
            return ChatVoiceBarResponse::default();
        }
        let theme = Theme::of(ui);
        let mut request = None;
        let shown = Frame::new()
            .fill(theme.surface())
            .stroke(Stroke::new(1.0, theme.border()))
            .corner_radius(rusty_theme::radius(theme.tokens.radius))
            .inner_margin(Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = vec2(GAP, 2.0);
                let narrow = ui.available_width() < NARROW;
                if narrow {
                    self.words(ui, id, narrow);
                    let height = Size::Sm.control_height(theme.tokens);
                    let row = vec2(ui.available_width(), height);
                    let builder = UiBuilder::new()
                        .scope_id(id.with("buttons"))
                        .max_rect(Rect::from_min_size(ui.cursor().min, row))
                        .layout(Layout::left_to_right(Align::Center).with_main_wrap(true));
                    request = ui.scope_builder(builder, |ui| self.controls(ui, id)).inner;
                } else {
                    request = self.row(ui, id);
                }
            });
        ChatVoiceBarResponse {
            response: Some(shown.response),
            request,
        }
    }

    /// The words with the controls after them, which stand at half of the words' height and take
    /// the width they had last frame.
    fn row(&self, ui: &mut Ui, bar: egui::Id) -> Option<ChatVoiceRequest> {
        let id = bar.with("controls");
        let known: Option<f32> = crate::common::memory::load(ui.ctx(), id);
        let taken = known.unwrap_or_default();
        let room = ui.available_rect_before_wrap();
        let height = Size::Sm.control_height(Theme::of(ui).tokens);
        let left = (room.width() - taken - GAP).max(0.0);
        let column = Rect::from_min_size(room.min, vec2(left, f32::INFINITY));
        let words = ui.scope_builder(crate::common::column_in(column), |ui| {
            ui.set_width(left);
            self.words(ui, bar, false);
        });
        let tall = words.response.rect.height().max(height);
        let at = pos2(room.right() - taken, room.top() + (tall - height) / 2.0);
        let place = Rect::from_min_size(at, vec2(taken, height));
        let builder = UiBuilder::new()
            .scope_id(bar.with("buttons"))
            .max_rect(place)
            .layout(Layout::left_to_right(Align::Center));
        let controls = ui.scope_builder(builder, |ui| self.controls(ui, bar));
        let measured = controls.response.rect.width();
        if (measured - taken).abs() > 0.5 {
            crate::common::memory::store(ui.ctx(), id, measured);
            crate::common::lay_out_again(ui.ctx(), known.is_none(), "the voice controls measured");
        }
        controls.inner
    }

    /// The meters with the headline, and the quieter lines under them. They wrap in a `narrow`
    /// bar, which has little room for them, and are cut in a wide one, which stays low.
    fn words(&self, ui: &mut Ui, id: egui::Id, narrow: bool) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let status = self.voice.status;
        ui.spacing_mut().item_spacing.y = 2.0;
        let line = if narrow {
            crate::common::text
        } else {
            crate::common::text_cut
        };
        let mut quiet: Vec<String> = words::shared(status)
            .into_iter()
            .map(str::to_owned)
            .collect();
        quiet.extend(words::usage_line(&status.metrics));
        let alone = status.error.is_none() && status.progress.is_empty() && quiet.is_empty();
        let height = theme.line_height(tokens.font_size_sm);
        if alone && !narrow {
            // Level with the controls.
            ui.add_space((Size::Sm.control_height(tokens) - height) / 2.0);
        }
        let layout = if ui.available_width() < TINY {
            Layout::top_down(Align::Min)
        } else {
            Layout::left_to_right(Align::Min)
        };
        let line_size = vec2(ui.available_width(), height);
        ui.allocate_ui_with_layout(line_size, layout, |ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            if status.state.is_active() {
                // Level with the first line of the words.
                let level = Layout::left_to_right(Align::Center);
                ui.allocate_ui_with_layout(vec2(0.0, height), level, |ui| self.meters(ui));
            }
            let color = if words::needs_microphone(status) || !status.state.is_active() {
                Tone::Danger.color(&theme)
            } else {
                theme.text()
            };
            let font = theme.font(tokens.font_size_sm, Weight::Medium);
            let width = ui.available_width();
            ui.vertical(|ui| {
                ui.set_max_width(width);
                line(ui, &words::headline(status, true), font, color);
            });
        });
        let small = || theme.font(tokens.font_size_xs, Weight::Regular);
        if let Some(error) = &status.error {
            crate::common::text(ui, error, small(), Tone::Danger.color(&theme));
        }
        if let Some(latest) = status.progress.last() {
            let mut text = latest.text.clone();
            if status.progress.len() > 1 {
                text.push(' ');
                text.push_str(&strings::voice_more_tasks(status.progress.len() - 1));
            }
            ChatStatusLine::new(id.with("progress"))
                .text(Some(&text))
                .icon(StatusLineIcon::Spinner)
                .show(ui);
        }
        if !quiet.is_empty() {
            line(ui, &quiet.join(" \u{b7} "), small(), theme.muted());
        }
    }

    /// Each side's glyph and meter. The microphone's glyph is struck through unless the host says
    /// that it captures.
    fn meters(&self, ui: &mut Ui) {
        let status = self.voice.status;
        let offered = &self.voice.setup.capabilities;
        let hears = status.microphone == ChatVoiceMicrophone::Capturing;
        let level = |support: &ChatVoiceSupport, level| support.is_available().then_some(level);
        let sides = [
            (
                if hears {
                    glyphs::MICROPHONE
                } else {
                    glyphs::MICROPHONE_MUTED
                },
                strings::VOICE_INPUT_METER,
                level(&offered.input_activity, status.input_level).filter(|_| hears),
                hears && status.user_speaking,
            ),
            (
                if status.speaker_muted {
                    glyphs::SPEAKER_MUTED
                } else {
                    Glyph::SpeakerWave
                },
                strings::VOICE_OUTPUT_METER,
                level(&offered.output_activity, status.output_level),
                status.assistant_speaking,
            ),
        ];
        let theme = Theme::of(ui);
        for (glyph, label, level, speaking) in sides {
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let side = Vec2::splat(theme.tokens.icon_size_sm);
                let (rect, _) = ui.allocate_exact_size(side, Sense::hover());
                glyph.paint(ui.painter(), rect, theme.muted());
                ui.add(ChatVoiceMeter::new(label).level(level).speaking(speaking));
            });
        }
    }

    /// The controls. Each has its own place among them, taken or not, so one that comes or goes
    /// moves the focus of no other; the last one takes it from one that goes.
    fn controls(&self, ui: &mut Ui, id: egui::Id) -> Option<ChatVoiceRequest> {
        // `gap: 2px` between small ghost buttons, as in a toolbar.
        ui.spacing_mut().item_spacing.x = 2.0;
        let status = self.voice.status;
        let state = status.state;
        let active = state.is_active();
        let offered = &self.voice.setup.capabilities;
        let muted = status.microphone == ChatVoiceMicrophone::Muted;
        let (glyph, label) = if muted {
            (glyphs::MICROPHONE_MUTED, strings::VOICE_UNMUTE_MICROPHONE)
        } else {
            (glyphs::MICROPHONE, strings::VOICE_MUTE_MICROPHONE)
        };
        let ending = (state == ChatVoiceState::Ending).then_some(strings::VOICE_NOT_CONNECTED);
        let open = muted || status.microphone == ChatVoiceMicrophone::Capturing;
        let closed = (!open).then(|| words::closed_microphone(status));
        let mut places = Places::default();
        let mut control = |ui: &mut Ui, support: &ChatVoiceSupport, button, why, asks| {
            let why = support.reason().or(ending).or(why);
            let shown = active && support.is_shown();
            places.press(ui, shown.then_some(button), why, self.enabled, asks);
        };
        control(
            ui,
            &offered.microphone_mute,
            labelled(glyph, label),
            closed,
            ChatVoiceRequest::MuteMicrophone(!muted),
        );
        let (glyph, label) = if status.speaker_muted {
            (glyphs::SPEAKER_MUTED, strings::VOICE_UNMUTE_SPEAKER)
        } else {
            (Glyph::SpeakerWave, strings::VOICE_MUTE_SPEAKER)
        };
        control(
            ui,
            &offered.speaker_mute,
            labelled(glyph, label),
            None,
            ChatVoiceRequest::MuteSpeaker(!status.speaker_muted),
        );
        control(
            ui,
            &offered.interruption,
            labelled(Glyph::HandRaised, strings::VOICE_INTERRUPT)
                .tooltip(strings::VOICE_INTERRUPT_NOTE),
            (!status.assistant_speaking).then_some(strings::VOICE_NOT_SPEAKING),
            ChatVoiceRequest::Interrupt,
        );
        let (retry, why) = match state {
            ChatVoiceState::Reconnecting => (Some(strings::VOICE_RECONNECT), None),
            ChatVoiceState::Disconnected | ChatVoiceState::Failed => (
                Some(strings::VOICE_TRY_AGAIN),
                self.voice.setup.unavailable.as_deref(),
            ),
            ChatVoiceState::Off
            | ChatVoiceState::Connecting
            | ChatVoiceState::Live
            | ChatVoiceState::Standby
            | ChatVoiceState::Ending => (None, None),
        };
        let retry = retry.map(|label| labelled(Glyph::ArrowPath, label));
        places.press(ui, retry, why, self.enabled, ChatVoiceRequest::Retry);
        if active {
            let menu = ChatVoiceMenu::new(self.voice).enabled(self.enabled);
            let (trigger, request) = menu.show_with_trigger(ui);
            places.drawn.extend(trigger);
            places.request = request.or(places.request.take());
        } else {
            ui.skip_ahead_auto_ids(1);
        }
        let dismiss = (!active || status.error.is_some())
            .then(|| labelled(Glyph::XMark, strings::VOICE_DISMISS));
        places.press(ui, dismiss, None, true, ChatVoiceRequest::DismissError);
        let end = active.then(|| {
            labelled(glyphs::HANG_UP, strings::VOICE_END)
                .content_color(Tone::Danger.color(&Theme::of(ui)))
                .pending(state == ChatVoiceState::Ending)
        });
        places.press(ui, end, None, true, ChatVoiceRequest::End);
        places.keep_focus(ui, id.with("focus"));
        places.request
    }
}

/// The places of the bar's controls: which are taken this frame, and what was asked for in one.
#[derive(Default)]
struct Places {
    drawn: Vec<egui::Id>,
    request: Option<ChatVoiceRequest>,
}

impl Places {
    /// Draws `button` in the next place, or leaves the place empty.
    fn press(
        &mut self,
        ui: &mut Ui,
        button: Option<Button>,
        why: Option<&str>,
        enabled: bool,
        asks: ChatVoiceRequest,
    ) {
        let Some(button) = button else {
            ui.skip_ahead_auto_ids(1);
            return;
        };
        self.drawn.push(ui.next_auto_id());
        self.request = press(ui, button, why, enabled, asks).or(self.request.take());
    }

    /// Hands the focus of a control that went to the last one, unless something else took it.
    fn keep_focus(&self, ui: &Ui, id: egui::Id) {
        let focused = ui.memory(egui::Memory::focused);
        let held: Option<egui::Id> = crate::common::memory::load(ui.ctx(), id).flatten();
        let mut holds = focused.filter(|focused| self.drawn.contains(focused));
        if let (Some(gone), Some(last)) = (held, self.drawn.last())
            && !self.drawn.contains(&gone)
            && focused.is_none_or(|focused| focused == gone)
        {
            ui.memory_mut(|memory| memory.request_focus(*last));
            holds = Some(*last);
        }
        crate::common::memory::store_if_changed(ui.ctx(), id, holds);
    }
}

/// A small icon button of the bar.
fn labelled(glyph: Glyph, label: &'static str) -> Button {
    Button::icon(glyph, label).size(Size::Sm)
}

/// Draws `button`, disabled when there is a reason `why`, which it says, and keeps the focus on
/// it. Returns `request` when it was pressed.
fn press(
    ui: &mut Ui,
    button: Button,
    why: Option<&str>,
    enabled: bool,
    request: ChatVoiceRequest,
) -> Option<ChatVoiceRequest> {
    let mut button = button
        .enabled(enabled && why.is_none())
        .focusable_when_disabled(true);
    if let Some(why) = why {
        button = button.tooltip(why);
    }
    let response = ui.add(button);
    if let Some(why) = why {
        crate::common::access::describe_node(ui.ctx(), response.id, why);
    }
    (response.clicked() && enabled && why.is_none()).then_some(request)
}

/// Tells screen readers politely how the session stands when that changes, at most once every two
/// seconds (RC-CHAT-VOICE-3.6). Voice that was never on says nothing.
fn announce(ui: &mut Ui, id: egui::Id, status: &ChatVoiceStatus) {
    let words = words::announcement(status);
    let silent = status.state == ChatVoiceState::Off;
    throttled_announce(ui, id, words, |before, now| match before {
        None => (!silent).then(|| now.clone()),
        Some(before) => (before != now).then(|| now.clone()),
    });
    show_announcements(ui, id);
}
