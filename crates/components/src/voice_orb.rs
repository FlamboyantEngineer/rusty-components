//! A flat, round picture of a voice: drifting clouds on a disc that draws in while the reader
//! speaks and swells while the assistant speaks (RC-VOICE-ORB), after
//! ui-components' `VoiceOrb` and its reference stylesheet (`labs/reference/voice-orb.css`).
//!
//! The orb is flat: a disc of drifting clouds over a gradient, drawn as one mesh whose vertex colors
//! carry the gradient, the clouds (a fractal value noise) and the streak, since egui has no
//! gradients, filters or clip to a circle.

use std::f32::consts::TAU;

use egui::{
    Color32, Mesh, Rect, Response, Sense, Shape, Stroke, Ui, Vec2, Widget, accesskit::Role, vec2,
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

/// A round, animated picture of a voice: a flat disc of three colors with drifting clouds, drawn in
/// or swollen by `level` as the reader or the assistant speaks, moved by a pattern at the pace of
/// a state. It is an image named by its label.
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
        /// violet category fills. A translucent color paints a translucent part of the disc.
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

/// `color` as straight (not premultiplied) channels and alpha from 0 to 1, so a translucent
/// color keeps its hue and stays translucent.
fn channels(color: Color32) -> [f32; 4] {
    color
        .to_srgba_unmultiplied()
        .map(|channel| f32::from(channel) / 255.0)
}

/// `under` with `over` laid on it at `share`, or screened by it at `share` when `screen`, so it
/// only ever lightens.
/// The alpha mixes the same way, which for a screen is the alpha of laying `over` on `under`.
fn blend(under: [f32; 4], over: [f32; 4], share: f32, screen: bool) -> [f32; 4] {
    let share = share.clamp(0.0, 1.0);
    let mut mixed = under;
    for (channel, tint) in mixed.iter_mut().zip(over) {
        *channel = if screen {
            1.0 - (1.0 - *channel) * (1.0 - tint * share)
        } else {
            *channel + (tint - *channel) * share
        };
    }
    mixed
}

fn color32(channels: [f32; 4]) -> Color32 {
    // Between 0 and 255 once held to 0 to 1, so each fits.
    let [r, g, b, a] = channels.map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8);
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// A hash of a lattice point, from 0 to 1.
fn lattice(x: i32, y: i32) -> f32 {
    let mut hash = (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841);
    hash ^= hash >> 13;
    hash = hash.wrapping_mul(0x85eb_ca6b);
    hash ^= hash >> 16;
    (hash & 0xff_ffff) as f32 / 16_777_215.0
}

/// Smooth value noise at `point`, from 0 to 1.
fn noise(point: Vec2) -> f32 {
    let (x, y) = (point.x.floor(), point.y.floor());
    let (fx, fy) = (point.x - x, point.y - y);
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (sx, sy) = (ease(fx), ease(fy));
    // Lattice coordinates: the points the orb samples stay far inside i32.
    let (ix, iy) = (x as i32, y as i32);
    let top = lattice(ix, iy) + (lattice(ix + 1, iy) - lattice(ix, iy)) * sx;
    let bottom = lattice(ix, iy + 1) + (lattice(ix + 1, iy + 1) - lattice(ix, iy + 1)) * sx;
    top + (bottom - top) * sy
}

/// Fractal noise: three octaves of value noise, each finer and fainter, from 0 to 1.
fn clouds(point: Vec2) -> f32 {
    let mut sum = 0.0;
    let mut weight = 0.5;
    let mut scale = 1.0;
    for _ in 0..3 {
        sum += noise(point * scale) * weight;
        weight *= 0.5;
        scale *= 2.03;
    }
    sum / 0.875
}

/// How much white cloud covers a point: the noise past a threshold, as the stylesheet's alpha
/// matrix (2.4 × noise − 0.75) does.
fn cover(point: Vec2) -> f32 {
    (2.4 * clouds(point) - 0.75).clamp(0.0, 1.0)
}

/// Back and forth from 0 to 1 and back over a round, eased, as an alternating CSS animation.
fn there_and_back(phase: f32) -> f32 {
    let t = if phase < 0.5 {
        phase * 2.0
    } else {
        2.0 - phase * 2.0
    };
    t * t * (3.0 - 2.0 * t)
}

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

    /// How far the level moves the disc from its resting size: in while the reader speaks, out
    /// while the assistant speaks.
    fn swell(&self) -> f32 {
        match self.state {
            VoiceOrbState::Listening => -0.1 * self.level,
            VoiceOrbState::Speaking => 0.1 * self.level,
            VoiceOrbState::Idle | VoiceOrbState::Thinking => 0.0,
        }
    }

    /// The disc's half widths: at rest 88% of the orb, moved by the swell, by breathe and by wave.
    fn radii(&self) -> Vec2 {
        let half = self.rect.width() / 2.0;
        let share = if self.pattern == VoiceOrbPattern::Ripple {
            0.72
        } else {
            1.0
        };
        let base = half * share * (0.88 + self.swell());
        let period = self.state.period();
        match self.pattern {
            VoiceOrbPattern::Breathe => {
                let swell = (self.phase(period * 0.7) * TAU).sin().abs();
                Vec2::splat(base * (1.0 + 0.02 * swell))
            }
            VoiceOrbPattern::Wave => {
                let turn = (self.phase(period * 0.6) * TAU).sin();
                let wide = if turn >= 0.0 { 1.02 } else { 0.96 };
                let tall = if turn >= 0.0 { 0.96 } else { 1.02 };
                let along = turn.abs();
                vec2(
                    base * (1.0 + (wide - 1.0) * along),
                    base * (1.0 + (tall - 1.0) * along),
                )
            }
            VoiceOrbPattern::Swirl | VoiceOrbPattern::Ripple => Vec2::splat(base),
        }
    }

    /// Where the two cloud layers have drifted, in disc widths: across and back, and for swirl
    /// faster and down too, the second layer the other way.
    fn drifts(&self) -> [Vec2; 2] {
        let period = self.state.period();
        let swirl = self.pattern == VoiceOrbPattern::Swirl;
        let (pace, down) = if swirl { (2.0, 1.0) } else { (4.0, 0.0) };
        let first = there_and_back(self.phase(period * pace)) * 2.0;
        let second = there_and_back(self.phase(period * pace * 1.5)) * 3.0;
        [vec2(first, first * down), vec2(-second, -second * down)]
    }

    /// The color of the disc at `point`, given as a share of the disc from its middle (-1 to 1).
    fn color_at(&self, point: Vec2, drifts: [Vec2; 2], light: [f32; 4]) -> [f32; 4] {
        let [ground, second, third] = self.colors.map(channels);
        // Down the disc from the top: the second color at the top, the first from three quarters.
        let down = f32::midpoint(point.y, 1.0);
        let mut color = blend(second, ground, (down / 0.75).min(1.0), false);
        // The third color pools at the bottom (an ellipse 70% by 45% at 60%, 100%).
        let pool = (point - vec2(0.2, 1.0)) / vec2(1.4, 0.9);
        color = blend(color, third, 0.6 * (1.0 - pool.length()).max(0.0), false);
        // Clouds, thickest at the top: the first fades out by 75% down, the second by 90%.
        // White, as the stylesheet's noise is in every theme.
        let white = channels(Color32::WHITE);
        let [near, far] = drifts;
        let thick = (1.0 - (down - 0.1) / 0.65).clamp(0.0, 1.0);
        color = blend(color, white, cover((point + near) * 1.6) * thick, true);
        let thin = (1.0 - down / 0.9).clamp(0.0, 1.0);
        color = blend(
            color,
            white,
            0.6 * cover((point - far) * 1.1 + vec2(7.0, 3.0)) * thin,
            true,
        );
        // A faint streak of light, from the top left down to the right.
        let across = (point.x * 0.57 + point.y * -0.82 + 0.1).abs();
        blend(color, light, 0.3 * (1.0 - across / 0.3).max(0.0), true)
    }

    fn shapes(&self, highlight: Color32) -> Vec<Shape> {
        const RINGS: u32 = 18;
        const STEPS: u32 = 72;
        let center = self.rect.center();
        let radii = self.radii();
        let drifts = self.drifts();
        let light = channels(highlight);
        let mut mesh = Mesh::default();
        let mut vertex = |share: Vec2| {
            let color = color32(self.color_at(share, drifts, light));
            mesh.colored_vertex(center + share * radii, color);
        };
        vertex(Vec2::ZERO);
        for ring in 1..=RINGS {
            let out = ring as f32 / RINGS as f32;
            for step in 0..STEPS {
                let angle = TAU * step as f32 / STEPS as f32;
                vertex(vec2(angle.cos(), angle.sin()) * out);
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
        let mut shapes = vec![Shape::mesh(mesh)];
        self.rings(&mut shapes);
        shapes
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
/// raised by the gain and held to 0 to 1 (RC-VOICE-ORB-3.1). No samples, or a gain that gives no
/// finite number, are silence.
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
    let raised = loudness * options.gain;
    if loudness < options.floor || !raised.is_finite() {
        0.0
    } else {
        raised.clamp(0.0, 1.0)
    }
}

/// The envelope of a loudness: its mean over the last half second by default, counting the time
/// before the first reading as silence, so a sound takes the window to reach its full level and
/// the window to fall silent (RC-VOICE-ORB-3.2). Feed it the time and the loudness each frame. A
/// reading stands for at most a fifth of the window before it, so a gap in the readings counts as
/// silence, and a time earlier than the last (a clock that starts again) starts over from silence.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioLevel {
    window: f64,
    last: Option<f64>,
    /// What was heard: from when, until when, how loud.
    spans: Vec<(f64, f64, f32)>,
    shown: f32,
}

impl Default for AudioLevel {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioLevel {
    /// An envelope over half a second, at silence.
    pub fn new() -> Self {
        Self::with_window(0.5)
    }

    /// An envelope over `seconds`, at silence; a window of no length is a tenth of a second.
    pub fn with_window(seconds: f64) -> Self {
        Self {
            window: if seconds > 0.0 { seconds } else { 0.1 },
            last: None,
            spans: Vec::new(),
            shown: 0.0,
        }
    }

    /// Takes the time in seconds and the loudness heard then (0 to 1; a bad number is silence),
    /// and returns the level to show.
    pub fn follow(&mut self, at: f64, loudness: f32) -> f32 {
        let loudness = if loudness.is_finite() {
            loudness.clamp(0.0, 1.0)
        } else {
            0.0
        };
        match self.last {
            Some(last) if at < last => self.spans.clear(),
            Some(last) if at > last => {
                let from = last.max(at - self.window / 5.0);
                self.spans.push((from, at, loudness));
            }
            Some(_) | None => {}
        }
        self.last = Some(at);
        let start = at - self.window;
        self.spans.retain(|(_, to, _)| *to > start);
        let total: f64 = self
            .spans
            .iter()
            .map(|(from, to, loudness)| f64::from(*loudness) * (to - from.max(start)))
            .sum();
        // A mean of values from 0 to 1, so it fits an f32.
        self.shown = (total / self.window).clamp(0.0, 1.0) as f32;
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
