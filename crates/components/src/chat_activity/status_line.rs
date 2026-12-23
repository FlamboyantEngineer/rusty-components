//! Chat status line: one live line saying what the assistant thinks or does now
//! (RC-CHAT-ACTIVITY-4).

use egui::{Rect, Response, Sense, Ui, Vec2, vec2};
use rusty_theme::{Theme, Weight};

use super::{show_announcements, throttled_announce};
use crate::{Glyph, Spinner, fit::one_line, strings, trace::shimmer};

/// What the assistant does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum StatusLineActivity {
    /// Thinks: the text shows and is announced (the default).
    #[default]
    Thinking,
    /// Writes its answer: the indicator alone, announcing nothing.
    Writing,
}

/// The line's decorative indicator.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum StatusLineIcon {
    /// None while thinking (the text alone says the assistant works) and the busy indicator
    /// while writing: the default.
    #[default]
    Auto,
    /// The busy indicator in either activity.
    Spinner,
    /// The caller's glyph, pulsing.
    Glyph(Glyph),
    /// No indicator.
    Hidden,
}

/// One muted line after an optional pulsing icon or busy indicator, shimmering while the
/// assistant works; announced politely at most once every two seconds (RC-CHAT-ACTIVITY-4).
#[must_use = "show it with `.show(ui)`"]
pub struct ChatStatusLine<'a> {
    id_salt: egui::IdSalt,
    text: Option<&'a str>,
    running: bool,
    activity: StatusLineActivity,
    icon: StatusLineIcon,
}

impl<'a> ChatStatusLine<'a> {
    /// A status line; `id_salt` tells lines apart.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            text: None,
            running: true,
            activity: StatusLineActivity::Thinking,
            icon: StatusLineIcon::Auto,
        }
    }

    /// What the assistant does now, such as "Searching trains…"; "Thinking…" without one.
    pub fn text(mut self, text: Option<&'a str>) -> Self {
        self.text = text.filter(|text| !text.is_empty());
        self
    }

    /// The line shows while running (the default); it draws nothing otherwise.
    pub fn running(mut self, running: bool) -> Self {
        self.running = running;
        self
    }

    /// Thinking (the default) or writing.
    pub fn activity(mut self, activity: StatusLineActivity) -> Self {
        self.activity = activity;
        self
    }

    /// The decorative indicator.
    pub fn icon(mut self, icon: StatusLineIcon) -> Self {
        self.icon = icon;
        self
    }

    /// Draws the line; `None` once it no longer runs.
    pub fn show(self, ui: &mut Ui) -> Option<Response> {
        let id = ui.make_persistent_id(("chat-status-line", &self.id_salt));
        let announce = id.with("announce");
        if !self.running {
            ui.data_mut(|data| data.remove::<(Option<f64>, Option<Option<String>>)>(announce));
            return None;
        }
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let text = self.text.unwrap_or(strings::CHAT_THINKING);
        let writing = self.activity == StatusLineActivity::Writing;
        let indicator = match (self.icon, writing) {
            (StatusLineIcon::Auto, false) | (StatusLineIcon::Hidden, _) => None,
            (StatusLineIcon::Auto | StatusLineIcon::Spinner, _) => Some(None),
            (StatusLineIcon::Glyph(glyph), _) => Some(Some(glyph)),
        };
        let font = theme.font(tokens.font_size_sm, Weight::Regular);
        let height = ui.fonts_mut(|fonts| fonts.row_height(&font));
        let icon = tokens.icon_size_sm;
        // .ui-chat-status-line { gap: 8px }
        let gap = 8.0;
        let width = ui.available_width();
        let (rect, response) =
            ui.allocate_exact_size(vec2(width, height.max(icon)), Sense::hover());
        let mut x = rect.min.x;
        if let Some(glyph) = indicator {
            let icon_rect = Rect::from_min_size(
                egui::pos2(x, rect.center().y - icon / 2.0),
                Vec2::splat(icon),
            );
            match glyph {
                None => Spinner::new()
                    .size(icon)
                    .color(theme.muted())
                    .paint(ui, icon_rect),
                Some(glyph) => {
                    // ref-chat-status-pulse: opacity 1 to 0.55, scale 1 to 0.85, alternating.
                    let period = f64::from(tokens.duration_loop);
                    let time = ui.input(|input| input.time);
                    #[expect(clippy::cast_possible_truncation, reason = "a fraction of a cycle")]
                    let phase = ((time % (2.0 * period)) / period) as f32;
                    let t = if crate::motion::reduced(ui.ctx()) {
                        0.0
                    } else if phase > 1.0 {
                        2.0 - phase
                    } else {
                        phase
                    };
                    let eased = 0.5 - 0.5 * (t * std::f32::consts::PI).cos();
                    let scaled = Rect::from_center_size(
                        icon_rect.center(),
                        Vec2::splat(icon * (1.0 - 0.15 * eased)),
                    );
                    glyph.paint(
                        ui.painter(),
                        scaled,
                        theme.muted().gamma_multiply(1.0 - 0.45 * eased),
                    );
                    if !crate::motion::reduced(ui.ctx()) && ui.is_rect_visible(icon_rect) {
                        ui.ctx().request_repaint();
                    }
                }
            }
            x += icon + gap;
        }
        if !writing {
            let (mut galley, _) = one_line(ui, text, font, theme.muted(), rect.max.x - x);
            let at = egui::pos2(x, rect.center().y - galley.size().y / 2.0);
            shimmer(ui, &mut galley, at, theme.muted(), theme.text());
            ui.painter().galley(at, galley, theme.muted());
        }
        let announced = (!writing).then(|| text.to_owned());
        throttled_announce(ui, announce, announced, |before, now| {
            let now = now.as_ref()?;
            (before != Some(&Some(now.clone()))).then(|| now.clone())
        });
        show_announcements(ui, announce);
        Some(response)
    }
}
