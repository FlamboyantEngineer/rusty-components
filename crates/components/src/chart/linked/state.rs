//! State (digital) channels: named states drawn as steps or labelled segments (RC-CHART-17).

use crate::Tone;

/// One named state of a state channel, such as `ON`, `Idle` or `Hi-Z`.
#[must_use]
#[derive(Clone, Debug, PartialEq)]
pub struct ChannelState {
    pub(crate) label: String,
    pub(crate) tone: Option<Tone>,
    pub(crate) floating: bool,
}

impl ChannelState {
    /// A state named `label`, drawn in its channel's color.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            tone: None,
            floating: false,
        }
    }

    /// Draws the state in a tone's color instead of the channel's.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = Some(tone);
        self
    }

    /// Marks a floating state (high impedance, Hi-Z): dashed at mid-height as a step, a bare
    /// middle line as a segment.
    pub fn floating(mut self, floating: bool) -> Self {
        self.floating = floating;
        self
    }
}

/// How a state channel draws its states.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StateStyle {
    /// A level per state, bottom to top in list order, joined by vertical edges. The default.
    #[default]
    Steps,
    /// One band of segments, a segment per run of a state with its name inside (bus style).
    Segments,
}

/// A channel's states, their style and the level each draws at.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct States {
    pub list: Vec<ChannelState>,
    pub style: StateStyle,
    /// The level of each state on the y axis: solid states 0, 1, 2… in list order, floating
    /// ones between the lowest and highest solid level.
    pub levels: Vec<f64>,
}

impl States {
    pub fn new(list: Vec<ChannelState>) -> Self {
        let solid = list.iter().filter(|state| !state.floating).count();
        let top = solid.saturating_sub(1) as f64;
        // Floating states sit halfway up; with an odd number of levels that is a level, so half
        // a level higher.
        let middle = if solid > 1 && solid % 2 == 1 {
            top / 2.0 + 0.5
        } else {
            top / 2.0
        };
        let mut next = 0.0;
        let levels = list
            .iter()
            .map(|state| {
                if state.floating {
                    middle
                } else {
                    next += 1.0;
                    next - 1.0
                }
            })
            .collect();
        Self {
            list,
            style: StateStyle::Steps,
            levels,
        }
    }

    /// The y axis's full range: half a level beyond the lowest and highest level as steps, one
    /// band as segments.
    pub fn home(&self) -> (f64, f64) {
        match self.style {
            StateStyle::Segments => (0.0, 1.0),
            StateStyle::Steps => {
                let top = self.levels.iter().copied().fold(0.0, f64::max);
                (-0.5, top + 0.5)
            }
        }
    }

    /// Where a state draws: its level as steps, the band's middle as segments.
    pub fn y(&self, state: usize) -> f64 {
        match self.style {
            StateStyle::Segments => 0.5,
            StateStyle::Steps => self.levels.get(state).copied().unwrap_or(f64::NAN),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-CHART-17.2: solid states stack in order and floating ones sit between them.
    #[test]
    fn floating_states_sit_between_the_solid_levels() {
        let two = States::new(vec![
            ChannelState::new("OFF"),
            ChannelState::new("ON"),
            ChannelState::new("Hi-Z").floating(true),
        ]);
        assert_eq!(two.levels, vec![0.0, 1.0, 0.5]);
        assert_eq!(two.home(), (-0.5, 1.5));
        let three = States::new(vec![
            ChannelState::new("Idle"),
            ChannelState::new("Z").floating(true),
            ChannelState::new("Run"),
            ChannelState::new("Fault"),
        ]);
        assert_eq!(three.levels, vec![0.0, 1.5, 1.0, 2.0]);
    }
}
