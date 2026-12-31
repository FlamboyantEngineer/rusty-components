//! The voice orb lab: a live orb driven by a made-up voice or a slider, every pattern in every
//! state, the sizes and the colors a host sets (specs/VOICE-ORB.md), as ui-components' voice-orb
//! lab shows them.

use egui::{Color32, Slider, Ui};
use rusty_components::{
    AudioLevel, ColorField, SegmentedChoice, Switch, VoiceOrb, VoiceOrbPattern, VoiceOrbSize,
    VoiceOrbState,
};

use crate::section::{caption, row, section};

const PATTERNS: [(VoiceOrbPattern, &str); 4] = [
    (VoiceOrbPattern::Swirl, "swirl"),
    (VoiceOrbPattern::Breathe, "breathe"),
    (VoiceOrbPattern::Ripple, "ripple"),
    (VoiceOrbPattern::Wave, "wave"),
];
const STATES: [(VoiceOrbState, &str); 4] = [
    (VoiceOrbState::Idle, "idle"),
    (VoiceOrbState::Listening, "listening"),
    (VoiceOrbState::Thinking, "thinking"),
    (VoiceOrbState::Speaking, "speaking"),
];

/// Color sets a host might pick; none is the theme's own.
const PALETTES: [(&str, Option<[Color32; 3]>); 4] = [
    ("Default", None),
    (
        "Sunset",
        Some([
            Color32::from_rgb(0xf9, 0x73, 0x16),
            Color32::from_rgb(0xec, 0x48, 0x99),
            Color32::from_rgb(0xfa, 0xcc, 0x15),
        ]),
    ),
    (
        "Forest",
        Some([
            Color32::from_rgb(0x15, 0x80, 0x3d),
            Color32::from_rgb(0x0e, 0xa5, 0xe9),
            Color32::from_rgb(0x84, 0xcc, 0x16),
        ]),
    ),
    (
        "Ink",
        Some([
            Color32::from_rgb(0x33, 0x41, 0x55),
            Color32::from_rgb(0x64, 0x74, 0x8b),
            Color32::from_rgb(0x94, 0xa3, 0xb8),
        ]),
    ),
];

/// What the voice orb lab remembers.
#[derive(Debug)]
pub struct VoiceOrbLab {
    pattern: VoiceOrbPattern,
    state: VoiceOrbState,
    made_up: bool,
    level: f32,
    follower: AudioLevel,
    colors: [Option<String>; 3],
}

impl Default for VoiceOrbLab {
    fn default() -> Self {
        Self {
            pattern: VoiceOrbPattern::Swirl,
            state: VoiceOrbState::Listening,
            made_up: true,
            level: 0.6,
            follower: AudioLevel::new(),
            colors: [
                Some("#7c3aed".to_owned()),
                Some("#06b6d4".to_owned()),
                Some("#f43f5e".to_owned()),
            ],
        }
    }
}

/// A made-up voice at `seconds`: syllables a few a second, louder and quieter, with a pause every
/// few seconds.
fn speech(seconds: f64) -> f32 {
    let phrase = if seconds.rem_euclid(4.0) < 3.0 {
        1.0
    } else {
        0.0
    };
    let syllable = (seconds * 7.0).sin().abs() * (0.55 + 0.45 * (seconds * 1.7).sin());
    (phrase * syllable) as f32
}

fn level_for(state: VoiceOrbState, voice: f32) -> f32 {
    match state {
        VoiceOrbState::Idle => 0.0,
        VoiceOrbState::Thinking => 0.15,
        VoiceOrbState::Listening | VoiceOrbState::Speaking => voice,
    }
}

/// The three colors the fields hold, where all three read as colors.
fn picked(colors: &[Option<String>; 3]) -> Option<[Color32; 3]> {
    let read =
        |value: &Option<String>| value.as_deref().and_then(|hex| Color32::from_hex(hex).ok());
    let [first, second, third] = colors;
    Some([read(first)?, read(second)?, read(third)?])
}

/// The voice orb lab.
pub fn voice_orb(ui: &mut Ui, state: &mut VoiceOrbLab) {
    let voice = if state.made_up {
        let time = ui.input(|input| input.time);
        // The made-up voice is quiet on average, so its envelope is doubled to fill the range.
        (2.0 * state.follower.follow(time, speech(time))).min(1.0)
    } else {
        state.level
    };
    section(
        ui,
        "Live",
        "Pick a pattern and a state. A made-up voice drives the level through AudioLevel, its loudness over the last half second: the disc draws in while you speak (listening) and swells while the assistant speaks; turn it off to set the level by hand.",
        |ui| {
            ui.add(
                VoiceOrb::new("Live voice")
                    .size(VoiceOrbSize::Lg)
                    .pattern(state.pattern)
                    .state(state.state)
                    .level(level_for(state.state, voice)),
            );
            ui.add_space(8.0);
            row(ui, |ui| {
                ui.add(SegmentedChoice::new(&mut state.pattern, PATTERNS));
                ui.add(SegmentedChoice::new(&mut state.state, STATES));
            });
            row(ui, |ui| {
                ui.add(Switch::new(&mut state.made_up, "Made-up voice"));
                ui.add_enabled(
                    !state.made_up,
                    Slider::new(&mut state.level, 0.0..=1.0).text("Level"),
                );
            });
        },
    );
    section(
        ui,
        "Patterns and states",
        "Each pattern in each state, with the same voice.",
        |ui| {
            egui::Grid::new("voice-orb-matrix")
                .spacing([16.0, 12.0])
                .show(ui, |ui| {
                    ui.label("");
                    for (_, name) in STATES {
                        caption(ui, name);
                    }
                    ui.end_row();
                    for (pattern, pattern_name) in PATTERNS {
                        caption(ui, pattern_name);
                        for (orb_state, state_name) in STATES {
                            ui.add(
                                VoiceOrb::new(format!("{pattern_name}, {state_name}"))
                                    .pattern(pattern)
                                    .state(orb_state)
                                    .level(level_for(orb_state, voice)),
                            );
                        }
                        ui.end_row();
                    }
                });
        },
    );
    section(ui, "Sizes", "Small, medium and large.", |ui| {
        row(ui, |ui| {
            for (size, name) in [
                (VoiceOrbSize::Sm, "Small"),
                (VoiceOrbSize::Md, "Medium"),
                (VoiceOrbSize::Lg, "Large"),
            ] {
                ui.add(
                    VoiceOrb::new(name)
                        .size(size)
                        .state(VoiceOrbState::Speaking)
                        .level(voice),
                );
            }
        });
    });
    section(
        ui,
        "Colors",
        "A host gives three colors, the first the disc's ground, or none for the theme's blue, teal and violet. Change the three colors of the large orb.",
        |ui| {
            row(ui, |ui| {
                for (name, colors) in PALETTES {
                    ui.vertical(|ui| {
                        ui.add(
                            VoiceOrb::new(format!("{name} colors"))
                                .state(VoiceOrbState::Speaking)
                                .colors(colors)
                                .level(voice),
                        );
                        caption(ui, name);
                    });
                }
            });
            ui.add_space(8.0);
            row(ui, |ui| {
                ui.add(
                    VoiceOrb::new("Your colors")
                        .size(VoiceOrbSize::Lg)
                        .state(VoiceOrbState::Speaking)
                        .pattern(VoiceOrbPattern::Wave)
                        .colors(picked(&state.colors))
                        .level(voice),
                );
                ui.vertical(|ui| {
                    let [first, second, third] = &mut state.colors;
                    ColorField::new("First color", first).show(ui);
                    ColorField::new("Second color", second).show(ui);
                    ColorField::new("Third color", third).show(ui);
                });
            });
        },
    );
}
