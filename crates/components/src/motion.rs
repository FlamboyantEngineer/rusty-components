//! Motion: the transitions and loops of ui-components' reference stylesheet, at the theme's
//! durations (specs/MOTION.md, RC-MOTION-1).
//!
//! A transition eases from where the value is now to its new target, as a CSS `transition` does,
//! and a value seen for the first time takes its target at once. A host asks for reduced motion
//! by setting the egui style's `animation_time` to 0, the counterpart of
//! `prefers-reduced-motion: reduce`: every transition then jumps and every loop rests
//! (RC-MOTION-1.3).

use egui::{Color32, Context, Id, Rect, Ui, Vec2, emath::TSTransform, pos2};

use crate::common::memory::{self, keep_drawn, recall_drawn};

/// The timing function of a transition (CSS `transition-timing-function`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ease {
    /// CSS `ease`, the default.
    Smooth,
    /// CSS `ease-out`.
    Out,
    /// CSS `ease-in`.
    In,
}

impl Ease {
    /// Progress at `t` (0 to 1) along this curve.
    pub(crate) fn at(self, t: f32) -> f32 {
        let (x1, y1, x2, y2) = match self {
            Self::Smooth => (0.25, 0.1, 0.25, 1.0),
            Self::Out => (0.0, 0.0, 0.58, 1.0),
            Self::In => (0.42, 0.0, 1.0, 1.0),
        };
        cubic_bezier(x1, y1, x2, y2, t.clamp(0.0, 1.0))
    }
}

/// The y of a CSS `cubic-bezier(x1, y1, x2, y2)` timing curve at x, found by bisection (the curve is monotonic in x).
pub(crate) fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    let along = |a: f32, b: f32, s: f32| {
        let u = 1.0 - s;
        3.0 * u * u * s * a + 3.0 * u * s * s * b + s * s * s
    };
    let (mut low, mut high) = (0.0_f32, 1.0_f32);
    for _ in 0..24 {
        let mid = f32::midpoint(low, high);
        if along(x1, x2, mid) < x {
            low = mid;
        } else {
            high = mid;
        }
    }
    along(y1, y2, f32::midpoint(low, high))
}

/// Whether the host asked for reduced motion: the egui style's `animation_time` is 0
/// (RC-MOTION-1.3).
pub(crate) fn reduced(ctx: &Context) -> bool {
    ctx.global_style().animation_time <= 0.0
}

/// How far a loop of `period` seconds is through its round, from 0 up to 1 (RC-MOTION-1.2). The
/// remainder is taken in `f64`: an `f32` counts a clock of days in steps longer than a frame.
pub(crate) fn phase(ctx: &Context, period: f32) -> f32 {
    let period = f64::from(period.max(0.1));
    let time = ctx.input(|input| input.time);
    let phase = (time.rem_euclid(period) / period) as f32;
    // The largest f64 below 1 rounds to 1 as an f32, which is the start of the next round.
    if phase >= 1.0 { 0.0 } else { phase }
}

/// A value a transition can carry.
pub(crate) trait Tweenable: Copy + PartialEq + Send + Sync + 'static {
    /// The value `t` of the way from `self` to `to`.
    fn lerp(self, to: Self, t: f32) -> Self;

    /// Whether the two are one target. Two NaN are, unlike by `==`: a target that never equals
    /// itself would start a new transition every frame.
    fn is_same(self, other: Self) -> bool {
        self == other
    }
}

impl Tweenable for f32 {
    fn lerp(self, to: Self, t: f32) -> Self {
        self + (to - self) * t
    }

    fn is_same(self, other: Self) -> bool {
        self.to_bits() == other.to_bits() || (self.is_nan() && other.is_nan())
    }
}

impl Tweenable for Rect {
    fn lerp(self, to: Self, t: f32) -> Self {
        Rect::from_min_max(
            pos2(self.min.x.lerp(to.min.x, t), self.min.y.lerp(to.min.y, t)),
            pos2(self.max.x.lerp(to.max.x, t), self.max.y.lerp(to.max.y, t)),
        )
    }

    fn is_same(self, other: Self) -> bool {
        self.min.x.is_same(other.min.x)
            && self.min.y.is_same(other.min.y)
            && self.max.x.is_same(other.max.x)
            && self.max.y.is_same(other.max.y)
    }
}

impl Tweenable for Color32 {
    fn lerp(self, to: Self, t: f32) -> Self {
        mix(self, to, t)
    }
}

/// `t` of the way from `from` to `to`, channel by channel (premultiplied, as egui paints).
pub(crate) fn mix(from: Color32, to: Color32, t: f32) -> Color32 {
    let channel = |a: u8, b: u8| {
        let value = f32::from(a) + (f32::from(b) - f32::from(a)) * t.clamp(0.0, 1.0);
        // The value lies between two u8 channels, so it fits.
        value.round() as u8
    };
    Color32::from_rgba_premultiplied(
        channel(from.r(), to.r()),
        channel(from.g(), to.g()),
        channel(from.b(), to.b()),
        channel(from.a(), to.a()),
    )
}

#[derive(Clone, Copy)]
struct Tween<T> {
    from: T,
    to: T,
    start: f64,
    /// The frame the first value was seen in: 0 for an entrance.
    first_frame: u64,
}

/// Eases the value kept under `id` towards `target` over `seconds`, and returns where it is now
/// (RC-MOTION-1.1). A new target starts a new transition from the current value; the first value
/// seen under `id` is taken at once, and so is one a later pass of that same frame corrects.
pub(crate) fn tween<T: Tweenable>(ctx: &Context, id: Id, target: T, seconds: f32, ease: Ease) -> T {
    let now = ctx.input(|input| input.time);
    let id = id.with("rusty-components/tween");
    let seconds = if reduced(ctx) { 0.0 } else { seconds };
    let frame = ctx.cumulative_frame_nr();
    let stored = recall_drawn::<Tween<T>>(ctx, id);
    let at = |tween: &Tween<T>| {
        let elapsed = (now - tween.start) as f32;
        if seconds <= 0.0 || elapsed >= seconds {
            tween.to
        } else {
            tween.from.lerp(tween.to, ease.at(elapsed / seconds))
        }
    };
    let tween = match stored {
        Some(tween) if tween.to.is_same(target) => tween,
        Some(tween) if tween.first_frame != frame => Tween {
            from: at(&tween),
            to: target,
            start: now,
            ..tween
        },
        Some(_) | None => Tween {
            from: target,
            to: target,
            start: now,
            first_frame: frame,
        },
    };
    if stored.is_none_or(|stored| !stored.to.is_same(target)) {
        keep_drawn(ctx, id, tween);
    }
    let value = at(&tween);
    if !value.is_same(target) {
        ctx.request_repaint();
    }
    value
}

/// The rect of a part that slides between `slots` (the tab bar, the segmented thumb) towards slot
/// `index`, over `seconds` (RC-MOTION-1.7). What eases is the slot the part stands on, not its
/// pixels: mid-slide it lies between its two nearest slots as they are laid out now, so a resized
/// parent carries it along at once, as a CSS indicator inset into its item follows the item's
/// layout and transitions only when the selection moves.
pub(crate) fn slide_between(
    ctx: &Context,
    id: Id,
    slots: &[Rect],
    index: usize,
    seconds: f32,
    ease: Ease,
) -> Option<Rect> {
    let last = slots.len().checked_sub(1)?;
    let target = index.min(last);
    // Slot counts are a handful of tabs or segments, so they fit an f32 exactly.
    let at = tween(ctx, id, target as f32, seconds, ease).clamp(0.0, last as f32);
    // `at` is within 0 and `last`, so its floor is a slot index.
    let below = at.floor() as usize;
    let from = slots.get(below)?;
    let to = slots.get((below + 1).min(last))?;
    Some(from.lerp(*to, at - at.floor()))
}

/// 1 when `on`, 0 when not, eased between them over `seconds` (RC-MOTION-1.1).
pub(crate) fn toggle(ctx: &Context, id: Id, on: bool, seconds: f32, ease: Ease) -> f32 {
    tween(ctx, id, if on { 1.0 } else { 0.0 }, seconds, ease)
}

/// The pass a part was last drawn in.
#[derive(Clone, Copy)]
struct Entered(u64);

/// How far a part that just appeared is through its entrance, from 0 to 1 over `seconds`
/// (a CSS `[data-entering]` animation from `opacity: 0`, RC-MOTION-1.5). A part counts as new when
/// it was not drawn in the pass before; it then plays its entrance again.
pub(crate) fn enter(ctx: &Context, id: Id, seconds: f32, ease: Ease) -> f32 {
    let pass = ctx.cumulative_pass_nr();
    let seen_id = id.with("rusty-components/entered");
    let last = recall_drawn::<Entered>(ctx, seen_id);
    keep_drawn(ctx, seen_id, Entered(pass));
    let tween_id = id.with("rusty-components/entrance");
    if last.is_none_or(|last| last.0 + 1 < pass) {
        let start = Tween {
            from: 0.0,
            to: 0.0,
            start: ctx.input(|input| input.time),
            first_frame: 0,
        };
        keep_drawn::<Tween<f32>>(ctx, tween_id.with("rusty-components/tween"), start);
    }
    tween(ctx, tween_id, 1.0, seconds, ease)
}

/// Draws `content` through its entrance: fading in from transparent and sliding in from
/// `from` (`translate`) over `seconds`, as a `[data-entering]` keyframe animation does
/// (RC-MOTION-1.5). Layout and ids are untouched; only the drawing moves.
pub(crate) fn entrance<R>(
    ui: &mut Ui,
    id: Id,
    seconds: f32,
    from: Vec2,
    content: impl FnOnce(&mut Ui) -> R,
) -> R {
    let progress = enter(ui.ctx(), id, seconds, Ease::Out);
    if progress >= 1.0 {
        return content(ui);
    }
    let layer = ui.layer_id();
    let start = ui
        .ctx()
        .graphics_mut(|graphics| graphics.entry(layer).next_idx());
    // Without a scope, which would give the content other ids than it has once it stands: a press
    // that starts during the entrance and ends after it would be lost.
    let opacity = ui.opacity();
    ui.multiply_opacity(progress);
    let inner = content(ui);
    ui.set_opacity(opacity);
    let offset = from * (1.0 - progress);
    ui.ctx().graphics_mut(|graphics| {
        let list = graphics.entry(layer);
        let end = list.next_idx();
        list.transform_range(start, end, TSTransform::from_translation(offset));
    });
    inner
}

#[cfg(feature = "conversation")]
/// Shows `content` while `open`, its height easing open and closed over `seconds` with the
/// content clipped to it, as a panel with `transition: height` does (RC-MOTION-1.6). Returns
/// what `content` returned while it is drawn.
pub(crate) fn reveal<R>(
    ui: &mut Ui,
    id: Id,
    open: bool,
    seconds: f32,
    content: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    crate::common::upright(ui, |ui| {
        let room = ui.available_rect_before_wrap();
        let builder = crate::common::column_in(room.with_max_y(f32::INFINITY));
        let shown = reveal_in(ui, id, (open, seconds), (builder, 0.0), content);
        shown.map(|(inner, size, height)| {
            let size = egui::vec2(size.x, height);
            ui.advance_cursor_after_rect(Rect::from_min_size(room.min, size));
            inner
        })
    })
}

/// Draws `content` from the corner of `builder`'s room while `open`, or while it still closes, its
/// height easing over `seconds` and the content clipped to it. `around` is the space above and
/// below the content that opens with it. The pass that opens it draws the content too, still
/// clipped to nothing: focus moved into it stays. Returns what `content` returned, its size, and
/// the height that shows; the caller allocates that.
pub(crate) fn reveal_in<R>(
    ui: &mut Ui,
    id: Id,
    (open, seconds): (bool, f32),
    (builder, around): (egui::UiBuilder, f32),
    content: impl FnOnce(&mut Ui) -> R,
) -> Option<(R, Vec2, f32)> {
    let openness = toggle(ui.ctx(), id.with("openness"), open, seconds, Ease::Smooth);
    if openness <= 0.0 && !open {
        return None;
    }
    let height_id = id.with("height");
    let full: Option<f32> = memory::load(ui.ctx(), height_id);
    // A panel not measured yet shows nothing while it opens: this pass measures it.
    let clip = match full {
        _ if openness >= 1.0 => f32::INFINITY,
        Some(full) => full * openness,
        None => 0.0,
    };
    let room = egui::vec2(ui.available_width(), clip);
    let mut child = ui.new_child(builder);
    child.shrink_clip_rect(Rect::from_min_size(ui.cursor().min, room));
    let inner = content(&mut child);
    let size = child.min_rect().size();
    let height = size.y + around;
    if full.is_none_or(|full| (full - height).abs() > 0.5) {
        memory::store(ui.ctx(), height_id, height);
    }
    Some((inner, size, height * openness.min(1.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ease_curves_keep_their_ends() {
        for ease in [Ease::Smooth, Ease::Out] {
            assert!(ease.at(0.0).abs() < 1e-4);
            assert!((ease.at(1.0) - 1.0).abs() < 1e-4);
        }
        // CSS `ease` is ahead of linear in the middle; `ease-out` more so early on.
        assert!(Ease::Smooth.at(0.5) > 0.75);
        assert!(Ease::Out.at(0.25) > 0.35);
    }

    // RC-MOTION-1.1: a target that is no number comes to rest instead of starting anew each frame.
    #[test]
    fn a_nan_target_comes_to_rest() {
        let ctx = Context::default();
        for time in [0.0, 1.0, 2.0, 3.0] {
            let input = egui::RawInput {
                time: Some(time),
                ..egui::RawInput::default()
            };
            let mut stored = None;
            let mut output = ctx.run_ui(input, |ui| {
                let id = Id::unique("nan");
                let _ = tween(ui.ctx(), id, f32::NAN, 0.1, Ease::Smooth);
                stored = recall_drawn::<Tween<f32>>(ui.ctx(), id.with("rusty-components/tween"));
            });
            output.textures_delta.clear();
            assert_eq!(stored.map(|tween| tween.start), Some(0.0));
        }
    }

    /// Runs one pass at `time` seconds and returns what `draw` returned.
    fn pass_at<R>(ctx: &Context, time: f64, draw: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        let input = egui::RawInput {
            time: Some(time),
            ..egui::RawInput::default()
        };
        let mut draw = Some(draw);
        let mut out = None;
        let mut output = ctx.run_ui(input, |ui| {
            if let Some(draw) = draw.take() {
                out = Some(draw(ui));
            }
        });
        output.textures_delta.clear();
        out
    }

    // RC-MOTION-1.4: durations are seconds, as egui takes them: a half-second tween is part way
    // at a quarter second and done at half a second of egui's clock.
    #[test]
    fn durations_are_seconds() {
        let ctx = Context::default();
        let id = Id::unique("seconds");
        let at = |time: f64, target: f32| {
            pass_at(&ctx, time, |ui| {
                tween(ui.ctx(), id, target, 0.5, Ease::Smooth)
            })
        };
        assert_eq!(at(0.0, 0.0), Some(0.0));
        let started = at(10.0, 1.0).unwrap_or_default();
        assert!(started.abs() < 1e-4, "starts where it was: {started}");
        let partway = at(10.25, 1.0).unwrap_or_default();
        assert!(partway > 0.2 && partway < 0.95, "part way: {partway}");
        assert_eq!(at(10.5, 1.0), Some(1.0), "done after half a second");
    }

    // RC-MOTION-1.6: a reveal eases a panel's height open and closed, its content clipped to it.
    #[cfg(feature = "conversation")]
    #[test]
    fn a_reveal_eases_the_height_with_its_content_clipped() {
        let ctx = Context::default();
        let id = Id::unique("reveal");
        let at = |time: f64, open: bool| {
            pass_at(&ctx, time, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let top = ui.cursor().min.y;
                let clip = reveal(ui, id, open, 0.4, |ui| {
                    ui.allocate_space(egui::vec2(50.0, 100.0));
                    ui.clip_rect().height()
                });
                (ui.cursor().min.y - top, clip)
            })
            .unwrap_or_default()
        };
        assert_eq!(at(0.0, false), (0.0, None), "closed shows nothing");
        let (height, _) = at(1.0, true);
        assert!(
            height < 0.5,
            "the first pass measures and shows nothing: {height}"
        );
        let (height, clip) = at(1.25, true);
        assert!(height > 5.0 && height < 95.0, "part open: {height}");
        assert!(
            clip.is_some_and(|clip| (clip - height).abs() < 1.0),
            "clipped to it: {clip:?}"
        );
        let (height, _) = at(2.0, true);
        assert!((height - 100.0).abs() < 0.5, "fully open: {height}");
        let (height, _) = at(3.0, false);
        assert!(
            (height - 100.0).abs() < 0.5,
            "closing starts fully open: {height}"
        );
        let (height, _) = at(3.15, false);
        assert!(height > 5.0 && height < 95.0, "part closed: {height}");
        assert_eq!(at(4.0, false), (0.0, None), "closed again");
    }

    #[test]
    fn mix_meets_both_ends() {
        assert_eq!(mix(Color32::BLACK, Color32::WHITE, 0.0), Color32::BLACK);
        assert_eq!(mix(Color32::BLACK, Color32::WHITE, 1.0), Color32::WHITE);
        assert_eq!(mix(Color32::BLACK, Color32::WHITE, 0.5).r(), 128);
    }
}
