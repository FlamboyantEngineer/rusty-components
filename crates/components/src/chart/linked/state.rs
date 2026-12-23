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

/// The clock edges that place a channel's sampling points (RC-CHART-17.8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ClockEdge {
    /// Where the clock rises through the middle of its range. The default.
    #[default]
    Rising,
    /// Where the clock falls through the middle of its range.
    Falling,
    /// Both.
    Both,
}

/// Where a channel is sampled: at each `edge` of the channel keyed `clock`, `delay` later on
/// the x axis (negative is earlier). The chart knows no protocol: a mode is an edge and a delay.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Sampling {
    pub clock: String,
    pub edge: ClockEdge,
    pub delay: f64,
    pub mark: SampleMark,
}

/// The shape of a sampling point (RC-CHART-17.8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SampleShape {
    /// A dot. The default.
    #[default]
    Circle,
    /// A square.
    Square,
    /// A square on its corner.
    Diamond,
    /// A triangle pointing up.
    Triangle,
    /// An ×.
    Cross,
    /// A short vertical line across the level.
    Tick,
}

impl SampleShape {
    /// Every shape.
    pub const ALL: [Self; 6] = [
        Self::Circle,
        Self::Square,
        Self::Diamond,
        Self::Triangle,
        Self::Cross,
        Self::Tick,
    ];

    /// The shape's name.
    pub fn label(self) -> &'static str {
        match self {
            Self::Circle => "Circle",
            Self::Square => "Square",
            Self::Diamond => "Diamond",
            Self::Triangle => "Triangle",
            Self::Cross => "Cross",
            Self::Tick => "Tick",
        }
    }
}

/// How a channel's sampling points draw: a shape and a color, by default a dot in the color of
/// the state sampled (its tone's, else the channel's).
#[must_use]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SampleMark {
    pub(crate) shape: SampleShape,
    pub(crate) tone: Option<crate::Tone>,
    pub(crate) color: Option<egui::Color32>,
}

impl SampleMark {
    /// A mark of `shape`, in the sampled state's color.
    pub fn new(shape: SampleShape) -> Self {
        Self {
            shape,
            ..Self::default()
        }
    }

    /// Draws every point in a tone's color.
    pub fn tone(mut self, tone: crate::Tone) -> Self {
        self.tone = Some(tone);
        self
    }

    /// Draws every point in a color the host chose, such as one of its own series colors; wins
    /// over a tone.
    pub fn color(mut self, color: egui::Color32) -> Self {
        self.color = Some(color);
        self
    }
}

/// How a bus writes its values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Radix {
    /// `0xA5`, padded to the bus's width. The default.
    #[default]
    Hex,
    /// `165`.
    Dec,
    /// `0b1010_0101`, padded to the bus's width.
    Bin,
}

impl Radix {
    /// Every radix, in menu order.
    pub const ALL: [Self; 3] = [Self::Hex, Self::Dec, Self::Bin];

    /// The radix's menu name.
    pub fn label(self) -> &'static str {
        match self {
            Self::Hex => "Hexadecimal",
            Self::Dec => "Decimal",
            Self::Bin => "Binary",
        }
    }
}

/// One sample of a bus channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BusValue {
    /// A value, written in the bus's radix.
    Value(u64),
    /// One of the bus's named marks, by index: a start, an acknowledgement, a stop.
    Mark(usize),
    /// Nothing on the bus: no segment until the next sample.
    Idle,
}

/// A bus channel's width and radix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Bus {
    pub bits: u32,
    pub radix: Radix,
}

impl Bus {
    /// A value as the bus writes it in `radix`.
    pub fn write(self, value: u64, radix: Radix) -> String {
        let mask = if self.bits >= 64 {
            u64::MAX
        } else {
            (1u64 << self.bits) - 1
        };
        let value = value & mask;
        match radix {
            Radix::Dec => value.to_string(),
            Radix::Hex => {
                let digits = self.bits.div_ceil(4) as usize;
                format!("0x{value:0digits$X}")
            }
            Radix::Bin => {
                let digits = self.bits as usize;
                let text = format!("{value:0digits$b}");
                // Groups of four from the right, as `0b1010_0101`.
                let mut grouped = String::new();
                for (index, digit) in text.chars().enumerate() {
                    if index > 0 && (digits - index).is_multiple_of(4) {
                        grouped.push('_');
                    }
                    grouped.push(digit);
                }
                format!("0b{grouped}")
            }
        }
    }
}

/// A channel's states, their style and the level each draws at.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct States {
    pub list: Vec<ChannelState>,
    pub style: StateStyle,
    /// The level of each state on the y axis: solid states 0, 1, 2… in list order, floating
    /// ones between the lowest and highest solid level.
    pub levels: Vec<f64>,
    /// A bus channel's width and radix: its samples carry values as well as states.
    pub bus: Option<Bus>,
    /// Whether state names are written in their runs.
    pub names: bool,
}

impl States {
    /// The state at `at` in the list.
    pub fn state(&self, at: usize) -> Option<&ChannelState> {
        self.list.get(at)
    }

    /// The level of the state at `at` on the y axis.
    pub fn level(&self, at: usize) -> Option<f64> {
        self.levels.get(at).copied()
    }

    /// Whether the state at `at` is floating.
    pub fn floating(&self, at: usize) -> bool {
        self.state(at).is_some_and(|state| state.floating)
    }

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
            bus: None,
            names: true,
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

    /// Halfway between the lowest and the highest solid level, which a clock's edges cross.
    pub fn middle(&self) -> f64 {
        let solid = self.list.iter().filter(|state| !state.floating).count();
        solid.saturating_sub(1) as f64 / 2.0
    }

    /// A solid state's level, whatever the style; `None` for a floating one.
    pub fn solid_level(&self, state: usize) -> Option<f64> {
        let solid = self.list.get(state).is_some_and(|state| !state.floating);
        solid.then(|| self.level(state)).flatten()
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

    // RC-CHART-17.7: a bus writes its values padded to its width in each radix.
    #[test]
    fn bus_values_follow_the_radix() {
        let bus = Bus {
            bits: 8,
            radix: Radix::Hex,
        };
        assert_eq!(bus.write(0xA5, Radix::Hex), "0xA5");
        assert_eq!(bus.write(0x5, Radix::Hex), "0x05");
        assert_eq!(bus.write(0xA5, Radix::Dec), "165");
        assert_eq!(bus.write(0xA5, Radix::Bin), "0b1010_0101");
        assert_eq!(bus.write(0x1A5, Radix::Hex), "0xA5");
    }
}
