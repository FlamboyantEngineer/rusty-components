//! The chat model picker's effort slider: one step per effort the current model takes
//! (`effortDisplay="slider"`, RC-CHAT-MODEL-PICKER-5.3).

use egui::{
    Color32, CursorIcon, EventFilter, Key, Mesh, Painter, Pos2, Rect, Response, Role, Sense,
    Stroke, Ui, WidgetInfo, pos2, text::LayoutJob, vec2,
};
use rusty_theme::{Theme, Weight};

use crate::{
    chat_model_picker::ChatEffortSliderFill,
    common::{
        access::{Adjustable, accesskit_node, info_labeled},
        focus_visible, galley, paint_focus_halo,
    },
    motion, strings,
};

/// What the slider shows: the efforts' names, the current step, and info text below.
pub(crate) struct EffortSlider<'a> {
    pub(crate) id: egui::Id,
    pub(crate) names: Vec<&'a str>,
    pub(crate) index: usize,
    pub(crate) enabled: bool,
    pub(crate) info: Option<&'a str>,
    /// Each step's fill look, in step order (RC-CHAT-MODEL-PICKER-5.5).
    pub(crate) fills: Vec<Option<ChatEffortSliderFill>>,
    /// Whether the sparkles may float.
    pub(crate) animated: bool,
}

/// Where each sparkle sits along the fill, how large it is and how far through its float it
/// starts: `.ui-chat-model-picker__slider-sparkle:nth-child(n)`.
const SPARKLES: [(f32, f32, f32); 8] = [
    (0.08, 0.8, 0.0),
    (0.20, 1.1, 0.38),
    (0.33, 0.7, 0.71),
    (0.45, 1.0, 0.17),
    (0.57, 0.9, 0.5),
    (0.68, 1.2, 0.88),
    (0.80, 0.75, 0.25),
    (0.91, 1.0, 0.63),
];

/// `.ui-chat-model-picker__slider-sparkle { width: 7px; height: 7px }`.
const SPARKLE: f32 = 7.0;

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
        let reach = Adjustable {
            min: 0.0,
            max: last as f64,
            step: 1.0,
        };
        if moved.is_none() {
            // The efforts are few: an index fits in f64 and back.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let asked = reach
                .asked(&response, self.index as f64)
                .map(|step| step.round() as usize);
            moved = asked;
        }
        let shown = moved.unwrap_or(self.index).min(last);
        self.access(ui, &response, shown, enabled);
        reach.describe(&response, shown as f64);

        let painter = ui.painter();
        let round = rusty_theme::radius(tokens.radius_full);
        painter.rect_filled(track, round, fade(theme.pressed()));
        // `.ui-chat-model-picker__slider[data-animated] .ui-chat-model-picker__slider-thumb`:
        // `transition: left var(--ref-duration) ease-out`, and the fill's width with it.
        let glide = if self.animated { tokens.duration } else { 0.0 };
        let at = motion::tween(
            ui.ctx(),
            response.id,
            shown as f32,
            glide,
            motion::Ease::Out,
        );
        let thumb_x = run.min.x
            + if last == 0 {
                0.0
            } else {
                run.width() * at / last as f32
            };
        let fill = Rect::from_min_max(track.min, pos2(thumb_x + TRACK / 2.0, track.max.y));
        let look = self.fills.get(shown).copied().flatten();
        match look {
            None => {
                painter.rect_filled(fill, round, fade(theme.accent()));
            }
            Some(look) => {
                // `[data-fill] .ui-chat-model-picker__slider-fill`: accent to category 2.
                let from = fade(theme.accent());
                let to = fade(Color32::from(tokens.category_2));
                painter.add(gradient_pill(fill, from, to));
                if look == ChatEffortSliderFill::Sparkles {
                    self.paint_sparkles(ui, &painter.with_clip_rect(fill), fill, &theme);
                }
            }
        }
        // A sparkles fill shows its sparkles in place of the step dots.
        let dots = if look == Some(ChatEffortSliderFill::Sparkles) {
            0
        } else {
            last + 1
        };
        for step in 0..dots {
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

    /// The sparkles floating up through a `Sparkles` fill, or resting on its middle while still
    /// (`animated(false)` or reduced motion).
    fn paint_sparkles(&self, ui: &Ui, painter: &Painter, fill: Rect, theme: &Theme) {
        let floating = self.animated && !motion::reduced(ui.ctx());
        // `animation: ref-effort-sparkle calc(var(--ref-duration-loop) * 2) ease-in-out`.
        let phase = motion::phase(ui.ctx(), theme.tokens.duration_loop * 2.0);
        for (at, scale, delay) in SPARKLES {
            let size = SPARKLE * scale;
            let center = pos2(fill.min.x + fill.width() * at, fill.center().y);
            let (rise, opacity) = if floating {
                // From 40% below the middle to 160% above, fading in by 40% of the way and out.
                let t = ease_in_out((phase + delay).fract());
                let opacity = if t < 0.4 {
                    0.95 * t / 0.4
                } else {
                    0.95 * (1.0 - t) / 0.6
                };
                (size * (0.4 - 2.0 * t), opacity)
            } else {
                (0.0, 0.85)
            };
            let color = theme.on_fill().gamma_multiply(opacity);
            painter.add(sparkle(center + vec2(0.0, rise), size, color));
        }
        if floating {
            ui.ctx().request_repaint();
        }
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
        accesskit_node(ui.ctx(), response.id, &mut |node| {
            node.set_value(name.clone());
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

/// The CSS `ease-in-out` curve, close enough for a sparkle's float.
fn ease_in_out(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// A pill (a rectangle with fully rounded ends) shaded from `from` at its start to `to` at its end.
fn gradient_pill(rect: Rect, from: Color32, to: Color32) -> Mesh {
    const ARC: usize = 12;
    let radius = (rect.height() / 2.0).min(rect.width() / 2.0);
    let color_at = |x: f32| {
        let t = if rect.width() > 0.0 {
            (x - rect.min.x) / rect.width()
        } else {
            0.0
        };
        motion::mix(from, to, t)
    };
    let mut outline: Vec<Pos2> = Vec::with_capacity(2 * (ARC + 1));
    let ends = [
        (pos2(rect.max.x - radius, rect.center().y), -90.0_f32),
        (pos2(rect.min.x + radius, rect.center().y), 90.0_f32),
    ];
    for (center, start) in ends {
        for step in 0..=ARC {
            let angle = (start + 180.0 * step as f32 / ARC as f32).to_radians();
            outline.push(center + radius * vec2(angle.cos(), angle.sin()));
        }
    }
    let mut mesh = Mesh::default();
    let middle = rect.center();
    mesh.colored_vertex(middle, color_at(middle.x));
    for point in &outline {
        mesh.colored_vertex(*point, color_at(point.x));
    }
    // A fan from the middle: the pill is convex.
    let count = u32::try_from(outline.len()).unwrap_or(0);
    for index in 0..count {
        mesh.add_triangle(0, 1 + index, 1 + (index + 1) % count);
    }
    mesh
}

/// A four-pointed star `size` across: `clip-path: polygon(50% 0, 62% 38%, 100% 50%, …)`.
fn sparkle(center: Pos2, size: f32, color: Color32) -> Mesh {
    let half = size / 2.0;
    let inner = half * 0.24;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, color);
    for point in 0..8_u16 {
        let angle = (f32::from(point) * 45.0 - 90.0).to_radians();
        let reach = if point % 2 == 0 {
            half
        } else {
            inner * std::f32::consts::SQRT_2
        };
        mesh.colored_vertex(center + reach * vec2(angle.cos(), angle.sin()), color);
    }
    for point in 0..8_u32 {
        mesh.add_triangle(0, 1 + point, 1 + (point + 1) % 8);
    }
    mesh
}
