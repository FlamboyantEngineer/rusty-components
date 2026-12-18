//! The chat model picker's effort slider: one step per effort the current model takes
//! (`effortDisplay="slider"`, RC-CHAT-MODEL-PICKER-5.3).

use egui::{
    CursorIcon, EventFilter, Key, Rect, Response, Role, Sense, Stroke, Ui, WidgetInfo, pos2,
    text::LayoutJob, vec2,
};
use rusty_theme::{Theme, Weight};

use crate::{
    common::{
        access::{accesskit_node, info_labeled},
        focus_visible, galley, paint_focus_halo,
    },
    strings,
};

/// What the slider shows: the efforts' names, the current step, and info text below.
pub(crate) struct EffortSlider<'a> {
    pub(crate) id: egui::Id,
    pub(crate) names: Vec<&'a str>,
    pub(crate) index: usize,
    pub(crate) enabled: bool,
    pub(crate) info: Option<&'a str>,
}

// `.ui-chat-model-picker__slider-track { height: 20px }`, `__slider-thumb { 24px }`.
const TRACK: f32 = 20.0;
const THUMB: f32 = 24.0;

impl EffortSlider<'_> {
    /// Draws the slider and returns the step the reader moved it to.
    pub(crate) fn show(self, ui: &mut Ui) -> Option<usize> {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let last = self.names.len().saturating_sub(1);
        let enabled = self.enabled && last > 0;
        // `.ui-chat-model-picker__slider { width: 280px; padding: 10px 12px; gap: 8px }`.
        // A fixed width: the popup sizes itself to its content, so taking the available width
        // would widen it every frame. 280px less the 12px padding on each side.
        let width = 256.0;
        ui.add_space(6.0);
        let header_font = theme.font(tokens.font_size_sm, Weight::Regular);
        let label = galley(ui, strings::CHAT_EFFORT, header_font.clone());
        let value = galley(
            ui,
            self.names.get(self.index).copied().unwrap_or_default(),
            theme.font(tokens.font_size_sm, Weight::Medium),
        );
        let header = ui
            .allocate_response(vec2(width, label.size().y), Sense::hover())
            .rect;
        let fade = |color| {
            if enabled {
                color
            } else {
                theme.disabled(color)
            }
        };
        ui.painter().galley(
            pos2(header.min.x + 12.0, header.min.y),
            label,
            fade(theme.muted()),
        );
        ui.painter().galley(
            pos2(header.max.x - 12.0 - value.size().x, header.min.y),
            value,
            fade(theme.text()),
        );
        ui.add_space(8.0);
        let sense = if enabled {
            Sense::click_and_drag() | Sense::FOCUSABLE
        } else {
            Sense::hover()
        };
        let (outer, response) = ui.allocate_exact_size(vec2(width, THUMB), sense);
        let response = response.on_hover_cursor(if enabled {
            CursorIcon::Grab
        } else {
            CursorIcon::Default
        });
        // The track inset by the padding; steps run along its rounded inside.
        let track = Rect::from_min_max(
            pos2(outer.min.x + 12.0, outer.center().y - TRACK / 2.0),
            pos2(outer.max.x - 12.0, outer.center().y + TRACK / 2.0),
        );
        let run = track.shrink2(vec2(TRACK / 2.0, 0.0));
        let step_x = |step: usize| {
            if last == 0 {
                run.min.x
            } else {
                run.min.x + run.width() * step as f32 / last as f32
            }
        };
        let mut moved = self.pointer_step(ui, &response, run, last);
        if moved.is_none() && response.has_focus() {
            moved = self.key_step(ui, &response, last);
        }
        let shown = moved.unwrap_or(self.index).min(last);
        self.access(ui, &response, shown, enabled);

        let painter = ui.painter();
        let round = rusty_theme::radius(tokens.radius_full);
        painter.rect_filled(track, round, fade(theme.pressed()));
        let thumb_x = step_x(shown);
        let fill = Rect::from_min_max(track.min, pos2(thumb_x + TRACK / 2.0, track.max.y));
        painter.rect_filled(fill, round, fade(theme.accent()));
        for step in 0..=last {
            let center = pos2(step_x(step), track.center().y);
            let color = if step <= shown {
                theme.on_fill().gamma_multiply(0.7)
            } else {
                theme.muted()
            };
            painter.circle_filled(center, 2.0, fade(color));
        }
        let thumb = Rect::from_center_size(pos2(thumb_x, track.center().y), vec2(THUMB, THUMB));
        painter.add(egui::Shape::Circle(egui::epaint::CircleShape {
            center: thumb.center(),
            radius: THUMB / 2.0 + 1.0,
            fill: theme.border(),
            stroke: Stroke::NONE,
        }));
        painter.circle_filled(thumb.center(), THUMB / 2.0, fade(theme.on_fill()));
        if focus_visible(&response) {
            paint_focus_halo(painter, thumb, round, &theme);
        }
        if let Some(info) = self.info {
            ui.add_space(8.0);
            // `.ui-chat-model-picker__slider-info`: muted, xs, wrapping.
            let job = LayoutJob::simple(
                info.to_owned(),
                theme.font(tokens.font_size_xs, Weight::Regular),
                theme.muted(),
                width - 24.0,
            );
            let text = ui.fonts_mut(|fonts| fonts.layout_job(job));
            let info_response = ui.allocate_response(vec2(width, text.size().y), Sense::hover());
            info_labeled(&info_response, Role::Label, true, info);
            let rect = info_response.rect;
            ui.painter()
                .galley(pos2(rect.min.x + 12.0, rect.min.y), text, theme.muted());
        }
        ui.add_space(6.0);
        moved.filter(|step| *step != self.index)
    }

    /// The step under the pointer while it presses or drags the track.
    fn pointer_step(&self, ui: &Ui, response: &Response, run: Rect, last: usize) -> Option<usize> {
        if !(response.is_pointer_button_down_on() || response.clicked()) {
            return None;
        }
        let x = response.interact_pointer_pos()?.x;
        response.request_focus();
        ui.memory_mut(|memory| memory.set_focus_lock_filter(self.id, arrows()));
        if last == 0 || run.width() <= 0.0 {
            return Some(0);
        }
        let ratio = ((x - run.min.x) / run.width()).clamp(0.0, 1.0);
        // Rounded to the nearest step: an index of at most a few dozen fits in f32.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let step = (ratio * last as f32).round() as usize;
        Some(step.min(last))
    }

    /// Arrow keys move a step, Home and End go to the ends.
    fn key_step(&self, ui: &Ui, response: &Response, last: usize) -> Option<usize> {
        ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, arrows()));
        let rtl = ui.layout().prefer_right_to_left();
        ui.input_mut(|input| {
            let none = egui::Modifiers::NONE;
            let (back, forward) = if rtl {
                (Key::ArrowRight, Key::ArrowLeft)
            } else {
                (Key::ArrowLeft, Key::ArrowRight)
            };
            if input.consume_key(none, back) || input.consume_key(none, Key::ArrowDown) {
                Some(self.index.saturating_sub(1))
            } else if input.consume_key(none, forward) || input.consume_key(none, Key::ArrowUp) {
                Some((self.index + 1).min(last))
            } else if input.consume_key(none, Key::Home) {
                Some(0)
            } else if input.consume_key(none, Key::End) {
                Some(last)
            } else {
                None
            }
        })
    }

    /// A slider named "Effort" whose value reads as the effort's name.
    fn access(&self, ui: &Ui, response: &Response, shown: usize, enabled: bool) {
        let name = self
            .names
            .get(shown)
            .copied()
            .unwrap_or_default()
            .to_owned();
        response.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::Slider, enabled, strings::CHAT_EFFORT);
            info.value = Some(shown as f64);
            info
        });
        let last = self.names.len().saturating_sub(1);
        accesskit_node(ui.ctx(), response.id, &mut |node| {
            node.set_value(name.clone());
            node.set_numeric_value(shown as f64);
            node.set_min_numeric_value(0.0);
            node.set_max_numeric_value(last as f64);
            node.set_numeric_value_step(1.0);
        });
    }
}

/// The keys a focused slider keeps from focus movement.
fn arrows() -> EventFilter {
    EventFilter {
        horizontal_arrows: true,
        vertical_arrows: true,
        ..EventFilter::default()
    }
}
