//! A small meter of how loud somebody is (RC-CHAT-VOICE-3.5).

use egui::{Rect, Response, Sense, Ui, Widget, accesskit::Role, pos2, vec2};
use rusty_theme::Theme;

use crate::common::{access::info_labeled, setters};

/// How far each bar follows the level: the middle leads.
const BARS: [f32; 5] = [0.45, 0.8, 1.0, 0.7, 0.4];
/// A bar's width and the gap between two.
const BAR: f32 = 2.0;
/// The height of a bar at rest.
const REST: f32 = 3.0;
/// What a side that speaks shows where its loudness is not known, or not to move.
const STEADY: f32 = 0.6;
/// Below this nobody speaks: a room is never silent.
const QUIET: f32 = 0.05;

/// Five bars that rise with how loud somebody is, from 0 to 1. Without a level they stand still,
/// raised to 0.6 while they speak, as ui-components' meter. With reduced motion they only ever stand at rest or raised.
#[must_use = "add it with `ui.add`"]
pub struct ChatVoiceMeter {
    label: String,
    level: Option<f32>,
    speaking: bool,
}

impl ChatVoiceMeter {
    /// A meter whose accessible name is `label`. Its level is for the eye and is never read out.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            level: None,
            speaking: false,
        }
    }

    setters! {
        /// How loud it is, from 0 to 1, where the host knows.
        level(level: Option<f32>) = level;
        /// Whether somebody speaks: the bars take the accent.
        speaking(speaking: bool) = speaking;
    }

    /// How far the bars are up, from 0 to 1.
    fn height(&self, reduced: bool) -> f32 {
        match self.level {
            None if self.speaking => STEADY,
            Some(level) if !level.is_finite() => 0.0,
            Some(level) if !reduced => level.clamp(0.0, 1.0),
            Some(level) if level > QUIET => STEADY,
            Some(_) | None => 0.0,
        }
    }
}

impl Widget for ChatVoiceMeter {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let count = BARS.len() as f32;
        let tall = theme.tokens.icon_size_sm;
        let size = vec2(count * BAR + (count - 1.0) * BAR, tall);
        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
        info_labeled(&response, Role::Image, true, &self.label);
        let activity = if self.speaking { "Speaking" } else { "Silent" };
        crate::common::access::describe_node(ui.ctx(), response.id, activity);
        let reduced = crate::motion::reduced(ui.ctx());
        let target = self.height(reduced);
        let level = if reduced {
            target
        } else {
            let time = theme.tokens.duration_fast;
            ui.ctx().animate_value_with_time(response.id, target, time)
        };
        let color = if self.speaking {
            theme.accent_ink()
        } else {
            theme.muted()
        };
        for (index, share) in BARS.into_iter().enumerate() {
            let left = rect.left() + index as f32 * 2.0 * BAR;
            let height = REST + (tall - REST) * share * level;
            let bar = Rect::from_min_size(
                pos2(left, rect.center().y - height / 2.0),
                vec2(BAR, height),
            );
            ui.painter().rect_filled(bar, BAR / 2.0, color);
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-CHAT-VOICE-3.5: with reduced motion the bars take two heights only, and a meter without
    // a level still tells who speaks.
    #[test]
    fn bars_follow_the_level_unless_motion_is_reduced() {
        let meter = |level, speaking| ChatVoiceMeter::new("Voice").level(level).speaking(speaking);
        let near = |a: f32, b: f32| (a - b).abs() < 1e-6;
        assert!(near(meter(Some(0.3), true).height(false), 0.3));
        assert!(near(meter(Some(7.0), true).height(false), 1.0));
        assert!(near(meter(Some(0.3), true).height(true), STEADY));
        assert!(near(meter(Some(0.9), true).height(true), STEADY));
        assert!(near(meter(Some(0.01), false).height(true), 0.0));
        assert!(near(meter(None, true).height(false), STEADY));
        assert!(near(meter(Some(f32::NAN), false).height(false), 0.0));
        assert!(
            near(meter(Some(f32::NAN), true).height(false), 0.0),
            "a bad number is silence"
        );
    }
}
