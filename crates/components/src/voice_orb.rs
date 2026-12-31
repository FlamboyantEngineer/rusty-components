//! A round, animated picture of a voice that swells with how loud it is (RC-VOICE-ORB), after
//! ui-components' `VoiceOrb` and its reference stylesheet (`labs/reference/voice-orb.css`).
//!
//! egui has no blur, so the soft shapes are fans whose middle takes a color and whose rim fades to
//! nothing, and the glow is a few rings fading out round the disc.

use std::f32::consts::TAU;

use egui::{
    Color32, Mesh, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2, Widget, accesskit::Role,
    vec2,
};
use rusty_theme::Theme;

use crate::common::{access::info_labeled, setters};

/// What the voice is doing, which sets how fast the orb moves (RC-VOICE-ORB-2.2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum VoiceOrbState {
    /// Nobody speaks: slow and paler.
    #[default]
    Idle,
    /// The reader speaks.
    Listening,
    /// The assistant prepares its answer: fastest.
    Thinking,
    /// The assistant speaks.
    Speaking,
}

impl VoiceOrbState {
    /// One round of the motion in seconds (`--ref-voice-orb-period`).
    fn period(self) -> f32 {
        match self {
            Self::Idle => 6.0,
            Self::Listening => 4.0,
            Self::Speaking => 2.5,
            Self::Thinking => 1.6,
        }
    }
}

/// How the orb moves (RC-VOICE-ORB-2.2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum VoiceOrbPattern {
    /// The shapes circle round the middle.
    #[default]
    Swirl,
    /// The disc swells and brightens.
    Breathe,
    /// Rings leave a smaller disc, further the louder the voice.
    Ripple,
    /// The disc stretches one way, then the other.
    Wave,
}

/// How large the orb is (`--ref-voice-orb-size`: 2.5, 5 or 9 rem).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum VoiceOrbSize {
    /// 40 px across.
    Sm,
    /// 80 px across.
    #[default]
    Md,
    /// 144 px across.
    Lg,
}

impl VoiceOrbSize {
    /// The side of the orb's square in points.
    pub fn side(self) -> f32 {
        match self {
            Self::Sm => 40.0,
            Self::Md => 80.0,
            Self::Lg => 144.0,
        }
    }
}

/// Below this level the voice is silent under reduced motion.
const QUIET: f32 = 0.05;
/// The level a voice shows under reduced motion.
const STEADY: f32 = 0.5;

/// A round, animated picture of a voice: a disc of three colors that swells with `level`, moved
/// by a pattern at the pace of a state. It is an image named by its label.
#[must_use = "add it with `ui.add`"]
pub struct VoiceOrb {
    label: String,
    level: f32,
    state: VoiceOrbState,
    pattern: VoiceOrbPattern,
    size: VoiceOrbSize,
    colors: Option<[Color32; 3]>,
}

impl VoiceOrb {
    /// An orb whose accessible name is `label`, idle and silent.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            level: 0.0,
            state: VoiceOrbState::Idle,
            pattern: VoiceOrbPattern::Swirl,
            size: VoiceOrbSize::Md,
            colors: None,
        }
    }

    setters! {
        /// How loud the voice is now, from 0 to 1; a bad number is silence.
        level(level: f32) = level;
        /// What the voice is doing.
        state(state: VoiceOrbState) = state;
        /// How the orb moves.
        pattern(pattern: VoiceOrbPattern) = pattern;
        /// How large the orb is.
        size(size: VoiceOrbSize) = size;
        /// The three colors of the disc, the first its ground; none takes the theme's blue, teal and
        /// violet category fills.
        colors(colors: Option<[Color32; 3]>) = colors;
    }
}

/// The level the orb shows: held to 0 to 1, 0 for a bad number, and only silent or a steady
/// middle under reduced motion (RC-VOICE-ORB-1.2).
fn shown_level(level: f32, reduced: bool) -> f32 {
    let level = if level.is_finite() {
        level.clamp(0.0, 1.0)
    } else {
        0.0
    };
    match (reduced, level > QUIET) {
        (false, _) => level,
        (true, true) => STEADY,
        (true, false) => 0.0,
    }
}

/// `color` with a third of its color taken out, as `saturate(0.7)` does.
fn paler(color: Color32) -> Color32 {
    let [r, g, b, a] = color.to_array();
    let gray = 0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b);
    let toward = |channel: u8| {
        let value = f32::from(channel) + (gray - f32::from(channel)) * 0.3;
        // Between two u8 values, so it fits.
        value.round().clamp(0.0, 255.0) as u8
    };
    Color32::from_rgba_premultiplied(toward(r), toward(g), toward(b), a)
}

/// A soft light on the disc: its color at the middle, fading to nothing at its rim.
#[derive(Clone, Copy)]
struct Light {
    center: Pos2,
    radii: Vec2,
    color: Color32,
    strength: f32,
    /// Whether it screens what is under it, so it only ever lightens, as the highlight does.
    screen: bool,
}

impl Light {
    /// How much of the light reaches `point`, from 0 to `strength`.
    fn at(&self, point: Pos2) -> f32 {
        let away = (point - self.center) / self.radii;
        let near = (1.0 - away.length_sq()).max(0.0);
        self.strength * near * near
    }
}

/// `color` as linear-ish channels from 0 to 1 (the premultiplied channels, opaque colors only).
fn channels(color: Color32) -> [f32; 3] {
    let [r, g, b, _] = color.to_array();
    [r, g, b].map(|channel| f32::from(channel) / 255.0)
}

/// The disc as one mesh: rings of points from the middle to the rim, each colored by the ground
/// under the lights, so every light stays inside the disc as the stylesheet's clip keeps it.
fn disc(center: Pos2, radii: Vec2, ground: Color32, lights: &[Light]) -> Shape {
    const RINGS: u32 = 14;
    const STEPS: u32 = 72;
    let color_at = |point: Pos2| {
        let mut mixed = channels(ground);
        for light in lights {
            let share = light.at(point).clamp(0.0, 1.0);
            let color = channels(light.color);
            for (channel, tint) in mixed.iter_mut().zip(color) {
                *channel = if light.screen {
                    1.0 - (1.0 - *channel) * (1.0 - tint * share)
                } else {
                    *channel + (tint - *channel) * share
                };
            }
        }
        let [r, g, b] = mixed.map(|channel| {
            // Between 0 and 255 once held to 0 to 1, so it fits.
            (channel.clamp(0.0, 1.0) * 255.0).round() as u8
        });
        Color32::from_rgb(r, g, b)
    };
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, color_at(center));
    for ring in 1..=RINGS {
        let out = ring as f32 / RINGS as f32;
        for step in 0..STEPS {
            let angle = TAU * step as f32 / STEPS as f32;
            let point = center + vec2(angle.cos() * radii.x, angle.sin() * radii.y) * out;
            mesh.colored_vertex(point, color_at(point));
        }
    }
    let at = |ring: u32, step: u32| 1 + (ring - 1) * STEPS + step % STEPS;
    for step in 0..STEPS {
        mesh.add_triangle(0, at(1, step), at(1, step + 1));
    }
    for ring in 2..=RINGS {
        for step in 0..STEPS {
            let (inner, inner_next) = (at(ring - 1, step), at(ring - 1, step + 1));
            let (outer, outer_next) = (at(ring, step), at(ring, step + 1));
            mesh.add_triangle(inner, outer, outer_next);
            mesh.add_triangle(inner, outer_next, inner_next);
        }
    }
    Shape::mesh(mesh)
}

/// A filled ellipse of `color`.
fn ellipse(center: Pos2, radii: Vec2, color: Color32) -> Shape {
    const STEPS: u32 = 64;
    let points = (0..STEPS)
        .map(|step| {
            let angle = TAU * step as f32 / STEPS as f32;
            center + vec2(angle.cos() * radii.x, angle.sin() * radii.y)
        })
        .collect();
    Shape::convex_polygon(points, color, Stroke::NONE)
}

/// Where each of the three shapes sits, as a share of its own size (`translate` of each blob).
const PLACES: [Vec2; 3] = [vec2(-0.12, -0.09), vec2(0.12, 0.03), vec2(-0.02, 0.12)];
/// How fast each shape circles against the period: the second the other way, slower.
const TURNS: [f32; 3] = [1.0, -1.0 / 1.4, 1.0 / 0.8];

/// What one frame of the orb draws with: where it is in its motion and how loud.
struct Frame {
    rect: Rect,
    level: f32,
    /// Seconds since the clock began, or none to hold still.
    time: Option<f32>,
    state: VoiceOrbState,
    pattern: VoiceOrbPattern,
    colors: [Color32; 3],
}

impl Frame {
    /// How far a loop of `period` seconds is through, from 0 to 1; 0 when still.
    fn phase(&self, period: f32) -> f32 {
        self.time
            .map_or(0.0, |time| (time / period).rem_euclid(1.0))
    }

    /// The disc's half widths: the level swells it, breathe and wave move it.
    fn radii(&self) -> Vec2 {
        let half = self.rect.width() / 2.0;
        let share = if self.pattern == VoiceOrbPattern::Ripple {
            0.72
        } else {
            1.0
        };
        let base = half * share * (0.8 + 0.16 * self.level);
        let period = self.state.period();
        match self.pattern {
            VoiceOrbPattern::Breathe => {
                let swell = (self.phase(period * 0.7) * TAU).sin().abs();
                Vec2::splat(base * (1.0 + 0.04 * swell))
            }
            VoiceOrbPattern::Wave => {
                let turn = (self.phase(period * 0.6) * TAU).sin();
                let wide = if turn >= 0.0 { 1.04 } else { 0.94 };
                let tall = if turn >= 0.0 { 0.94 } else { 1.04 };
                let along = turn.abs();
                vec2(
                    base * (1.0 + (wide - 1.0) * along),
                    base * (1.0 + (tall - 1.0) * along),
                )
            }
            VoiceOrbPattern::Swirl | VoiceOrbPattern::Ripple => Vec2::splat(base),
        }
    }

    fn shapes(&self, highlight: Color32) -> Vec<Shape> {
        let center = self.rect.center();
        let radii = self.radii();
        let [ground, second, third] = self.colors;
        let mut shapes = Vec::new();
        self.glow(&mut shapes, radii);
        let mut lights = vec![
            Light {
                center: center - radii * 0.4,
                radii: radii * 1.2,
                color: second,
                strength: 0.9,
                screen: false,
            },
            Light {
                center: center + radii * vec2(0.4, 0.5),
                radii: radii * 1.3,
                color: third,
                strength: 0.9,
                screen: false,
            },
        ];
        let blob = radii * 0.6 * (0.9 + 0.3 * self.level);
        let moving = matches!(
            self.pattern,
            VoiceOrbPattern::Swirl | VoiceOrbPattern::Ripple
        );
        let pace = if self.pattern == VoiceOrbPattern::Ripple {
            2.0
        } else {
            1.0
        };
        for ((place, turn), color) in PLACES.into_iter().zip(TURNS).zip([second, third, ground]) {
            let orbit = if moving {
                let angle =
                    self.phase(self.state.period() * pace / turn.abs()) * TAU * turn.signum();
                vec2(angle.cos(), angle.sin()) * 0.08
            } else {
                Vec2::ZERO
            };
            lights.push(Light {
                center: center + (place * 1.2 + orbit) * blob,
                radii: blob,
                color,
                strength: 0.85,
                screen: false,
            });
        }
        lights.push(Light {
            center: center + radii * vec2(-0.32, -0.42),
            radii: radii * vec2(0.3, 0.2),
            color: highlight,
            strength: 0.55,
            screen: true,
        });
        shapes.push(disc(center, radii, ground, &lights));
        self.rings(&mut shapes);
        shapes
    }

    /// The glow round the disc, as far out as the level, inside the orb's square.
    fn glow(&self, shapes: &mut Vec<Shape>, radii: Vec2) {
        let room = self.rect.width() / 2.0 - radii.max_elem();
        let reach = room * self.level;
        if reach < 0.5 {
            return;
        }
        let [ground, ..] = self.colors;
        for step in 1..=4 {
            let out = reach * step as f32 / 4.0;
            let alpha = 0.18 * (1.0 - (step - 1) as f32 / 4.0);
            shapes.push(ellipse(
                self.rect.center(),
                radii + Vec2::splat(out),
                ground.gamma_multiply(alpha),
            ));
        }
        // The outermost first, so the glow thickens towards the disc.
        shapes.reverse();
    }

    /// The ripple pattern's two rings, leaving the disc and fading.
    fn rings(&self, shapes: &mut Vec<Shape>) {
        if self.pattern != VoiceOrbPattern::Ripple || self.time.is_none() {
            return;
        }
        let half = self.rect.width() / 2.0;
        let period = self.state.period() * 0.5;
        for offset in [0.0, 0.5] {
            let t = (self.phase(period) + offset).rem_euclid(1.0);
            let eased = 1.0 - (1.0 - t) * (1.0 - t);
            let scale = 0.7 + (0.15 + 0.15 * self.level) * eased;
            let width = 2.0;
            let radius = half * scale - width / 2.0;
            let [ground, ..] = self.colors;
            let color = ground.gamma_multiply(0.6 * (1.0 - eased));
            shapes.push(Shape::circle_stroke(
                self.rect.center(),
                radius,
                Stroke::new(width, color),
            ));
        }
    }
}

impl Widget for VoiceOrb {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let side = self.size.side();
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
        info_labeled(&response, Role::Image, true, &self.label);
        if !ui.is_rect_visible(rect) {
            return response;
        }
        let ctx = ui.ctx();
        let reduced = crate::motion::reduced(ctx);
        let target = shown_level(self.level, reduced);
        let level = if reduced {
            target
        } else {
            ctx.animate_value_with_time(response.id, target, theme.tokens.duration_fast)
        };
        let time = if reduced {
            None
        } else {
            ctx.request_repaint();
            // The clock of the orb's loops; f32 holds a day in steps well under a frame.
            Some(ctx.input(|input| input.time.rem_euclid(86_400.0)) as f32)
        };
        let tokens = theme.tokens;
        let mut colors = self.colors.unwrap_or([
            tokens.category_0_fill.color(),
            tokens.category_5_fill.color(),
            tokens.category_2_fill.color(),
        ]);
        if self.state == VoiceOrbState::Idle {
            colors = colors.map(paler);
        }
        let frame = Frame {
            rect,
            level,
            time,
            state: self.state,
            pattern: self.pattern,
            colors,
        };
        ui.painter().extend(frame.shapes(theme.on_fill()));
        response
    }
}

/// How the loudness of samples becomes a level (RC-VOICE-ORB-3.1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AudioLevelOptions {
    /// Loudness below this is silence: a room is never quite still. 0.02 by default.
    pub floor: f32,
    /// How much the loudness is raised before it is held to 1; speech is quiet. 3 by default.
    pub gain: f32,
}

impl Default for AudioLevelOptions {
    fn default() -> Self {
        Self {
            floor: 0.02,
            gain: 3.0,
        }
    }
}

/// How loud `samples` (from -1 to 1) are, from 0 to 1: their root mean square, 0 below the floor,
/// raised by the gain and held to 1 (RC-VOICE-ORB-3.1). No samples are silence.
pub fn measure_level(samples: &[f32], options: AudioLevelOptions) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f32 = samples
        .iter()
        .map(|sample| {
            let sample = if sample.is_finite() { *sample } else { 0.0 };
            sample * sample
        })
        .sum();
    let loudness = (sum / samples.len() as f32).sqrt();
    if loudness < options.floor {
        0.0
    } else {
        (loudness * options.gain).min(1.0)
    }
}

/// A level that rises at once and falls gradually, so an orb neither flickers nor drops between
/// two syllables (RC-VOICE-ORB-3.2). Feed it a level each frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AudioLevel {
    shown: f32,
}

impl AudioLevel {
    /// The step under which a falling level settles on the one heard.
    const STEP: f32 = 0.01;
    /// The share of the way down a falling level goes each frame.
    const FALL: f32 = 0.2;

    /// A level at silence.
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes the level heard this frame and returns the one to show.
    pub fn follow(&mut self, heard: f32) -> f32 {
        let heard = if heard.is_finite() {
            heard.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.shown = if heard >= self.shown || self.shown - heard < Self::STEP {
            heard
        } else {
            self.shown - (self.shown - heard) * Self::FALL
        };
        self.shown
    }

    /// The level shown now.
    pub fn level(&self) -> f32 {
        self.shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-VOICE-ORB-1.2: the level is held to 0 to 1, a bad number is silence, and reduced motion
    // shows only silence or a steady middle.
    #[test]
    fn level_is_held_and_steady_under_reduced_motion() {
        let near = |a: f32, b: f32| (a - b).abs() < 1e-6;
        assert!(near(shown_level(0.35, false), 0.35));
        assert!(near(shown_level(4.0, false), 1.0));
        assert!(near(shown_level(-1.0, false), 0.0));
        assert!(near(shown_level(f32::NAN, false), 0.0));
        assert!(near(shown_level(0.8, true), STEADY));
        assert!(near(shown_level(0.01, true), 0.0));
    }
}
