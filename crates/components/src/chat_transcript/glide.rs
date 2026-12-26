//! The glide that brings a sent message to the top of the view, and the space kept after it
//! (RC-CHAT-TRANSCRIPT-1.5), as ui-components' `transcript-motion.ts` and `transcript-spacer.ts`.

/// The share of a glide spent speeding up, and again slowing down; the rest is at full speed
/// (`rampShare`).
const RAMP_SHARE: f32 = 6.0 / 13.0;
/// The shortest and longest glide, in seconds, and how much each point of travel adds
/// (`shortestGlide`, `longestGlide`, `glideBase`, `glidePerPixel`).
const SHORTEST: f32 = 0.2925;
const LONGEST: f32 = 0.52;
const BASE: f32 = 0.195;
const PER_POINT: f32 = 0.000_292_5;

/// How far along a glide is at `progress` (0 to 1): it speeds up evenly through the first
/// [`RAMP_SHARE`] of the time, travels at full speed, then slows down evenly to a stop, so the
/// speed draws a trapezoid and the position never overshoots (`easeGlide`).
pub(crate) fn ease(progress: f32) -> f32 {
    let time = progress.clamp(0.0, 1.0);
    let full_speed = 1.0 / (1.0 - RAMP_SHARE);
    if time < RAMP_SHARE {
        return full_speed * time * time / (2.0 * RAMP_SHARE);
    }
    if time <= 1.0 - RAMP_SHARE {
        return full_speed * (RAMP_SHARE / 2.0 + time - RAMP_SHARE);
    }
    let left = 1.0 - time;
    1.0 - full_speed * left * left / (2.0 * RAMP_SHARE)
}

/// How long a glide over `distance` points lasts, in seconds (`resolveGlideDuration`).
pub(crate) fn duration(distance: f32) -> f32 {
    (BASE + distance.abs() * PER_POINT).clamp(SHORTEST, LONGEST)
}

/// A glide of the scroll offset towards a target that may move while it runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Glide {
    /// The offset it left from.
    pub(crate) from: f32,
    /// When it started, in the input's seconds.
    pub(crate) start: f64,
    /// Its length in seconds, set once the target is first known.
    pub(crate) length: Option<f32>,
    /// Where the message it brings to the top stood last.
    pub(crate) message: Option<f32>,
}

impl Glide {
    pub(crate) fn new(from: f32, start: f64) -> Self {
        Self {
            from,
            start,
            length: None,
            message: None,
        }
    }

    /// Moves the glide along with the message it brings to `target`, when the content above the
    /// message changed height: the message only ever comes closer to the top.
    pub(crate) fn follow(&mut self, target: f32) {
        if let Some(before) = self.message.replace(target) {
            self.from += target - before;
        }
    }

    /// The offset at `now` towards `target`, and whether the glide has ended. The first call
    /// sets its length from the distance; a glide of less than a point ends at once.
    pub(crate) fn at(&mut self, target: f32, now: f64) -> (f32, bool) {
        let length = *self.length.get_or_insert_with(|| {
            if (target - self.from).abs() < 1.0 {
                0.0
            } else {
                duration(target - self.from)
            }
        });
        if length <= 0.0 {
            return (target, true);
        }
        let progress = ((now - self.start) as f32 / length).max(0.0);
        if progress >= 1.0 {
            return (target, true);
        }
        (self.from + (target - self.from) * ease(progress), false)
    }
}

/// The space kept below the feed once the anchor lets go: what the view still shows of it, never
/// more than before, so scrolling back down stops at the conversation's end (`trimSpacer`).
/// `view_bottom` and `feed_end` are in content points; `tail` is the padding after the space. A
/// message of endless height keeps none.
pub(crate) fn trim(kept: f32, view_bottom: f32, feed_end: f32, tail: f32) -> f32 {
    let kept = if kept.is_finite() { kept } else { 0.0 };
    (view_bottom - tail - feed_end).min(kept).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-CHAT-TRANSCRIPT-1.5: the glide speeds up, holds full speed and slows down, and its
    // length grows with the distance between its bounds.
    #[test]
    fn eases_on_a_trapezoid() {
        assert!(ease(0.0).abs() < 1e-6);
        assert!((ease(1.0) - 1.0).abs() < 1e-6);
        assert!((ease(0.5) - 0.5).abs() < 1e-6);
        let speed = |t: f32| (ease(t + 0.001) - ease(t)) / 0.001;
        assert!(speed(0.1) < speed(0.3));
        assert!((speed(0.47) - speed(0.52)).abs() < 0.01);
        assert!(speed(0.9) < speed(0.7));
        assert!((speed(0.5) - 13.0 / 7.0).abs() < 0.01);
        assert!((duration(0.0) - SHORTEST).abs() < 1e-6);
        assert!((duration(600.0) - 0.3705).abs() < 1e-4);
        assert!((duration(5_000.0) - LONGEST).abs() < 1e-6);
    }

    // RC-CHAT-TRANSCRIPT-1.5: the glide follows its target and ends on it.
    #[test]
    fn glides_to_a_moving_target() {
        let mut glide = Glide::new(0.0, 10.0);
        let (start, done) = glide.at(400.0, 10.0);
        assert!(start.abs() < 1e-3 && !done);
        let (middle, _) = glide.at(500.0, 10.0 + f64::from(duration(400.0)) / 2.0);
        assert!((middle - 250.0).abs() < 1.0, "{middle}");
        assert_eq!(glide.at(500.0, 11.0), (500.0, true));
        assert_eq!(Glide::new(5.0, 0.0).at(5.5, 0.0), (5.5, true));
    }

    // RC-CHAT-TRANSCRIPT-1.5: content that grows above the message takes the glide along.
    #[test]
    fn moves_along_with_its_message() {
        let mut glide = Glide::new(100.0, 10.0);
        glide.follow(500.0);
        let half = 10.0 + f64::from(duration(400.0)) / 2.0;
        assert!((glide.at(500.0, 10.0).0 - 100.0).abs() < 1e-3);
        let left = 500.0 - glide.at(500.0, half).0;
        glide.follow(800.0);
        assert!((800.0 - glide.at(800.0, half).0 - left).abs() < 1e-3);
    }

    // RC-CHAT-TRANSCRIPT-1.5: the kept space shrinks to what the view shows and never grows.
    #[test]
    fn trims_the_kept_space() {
        assert!((trim(200.0, 900.0, 700.0, 12.0) - 188.0).abs() < 1e-6);
        assert!((trim(100.0, 900.0, 700.0, 12.0) - 100.0).abs() < 1e-6);
        assert!(trim(200.0, 600.0, 700.0, 12.0).abs() < 1e-6);
    }

    // RC-CHAT-TRANSCRIPT-1.5: content without a finite height leaves no space and stops nothing.
    #[test]
    fn trims_what_is_not_finite_to_nothing() {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(trim(bad, 500.0, 100.0, 10.0).abs() < f32::EPSILON);
            assert!(trim(bad, bad, bad, 10.0).abs() < f32::EPSILON);
        }
        assert!(trim(40.0, f32::NAN, 100.0, 10.0).is_finite());
        assert!((trim(40.0, 130.0, 100.0, 10.0) - 20.0).abs() < 1e-6);
    }
}
