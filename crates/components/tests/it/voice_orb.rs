//! The voice orb: its name and size, what it paints and how it moves, and reading a level from
//! samples (specs/VOICE-ORB.md).

use egui::accesskit::Role;
use egui::{Color32, Rect, Shape};
use egui_kittest::Harness;
use rusty_components::{
    AudioLevel, AudioLevelOptions, Theme, VoiceOrb, VoiceOrbPattern, VoiceOrbSize, VoiceOrbState,
    measure_level,
};

use super::drawing::flat;
use super::motion::set_motion;
use super::support::Drive as _;

const PATTERNS: [VoiceOrbPattern; 4] = [
    VoiceOrbPattern::Swirl,
    VoiceOrbPattern::Breathe,
    VoiceOrbPattern::Ripple,
    VoiceOrbPattern::Wave,
];
const STATES: [VoiceOrbState; 4] = [
    VoiceOrbState::Idle,
    VoiceOrbState::Listening,
    VoiceOrbState::Thinking,
    VoiceOrbState::Speaking,
];

fn orb(build: impl Fn() -> VoiceOrb + 'static) -> Harness<'static> {
    Harness::builder().with_step_dt(0.05).build_ui(move |ui| {
        ui.add(build());
    })
}

/// The box round everything the orb painted (the page's own rectangles left out).
fn painted_bounds<S>(harness: &Harness<'_, S>) -> Rect {
    flat(&harness.output().shapes)
        .filter(|shape| !matches!(shape, Shape::Rect(_)))
        .map(Shape::visual_bounding_rect)
        .fold(Rect::NOTHING, Rect::union)
}

/// The shapes of a frame, to tell whether two frames differ.
fn frame<S>(harness: &Harness<'_, S>) -> Vec<Shape> {
    flat(&harness.output().shapes).cloned().collect()
}

// RC-VOICE-ORB-1.1: an image named by its label, 80 px by default, 40 and 144 for the other
// sizes.
#[test]
fn orb_is_a_named_image_of_its_size() {
    for (size, side) in [
        (None, 80.0),
        (Some(VoiceOrbSize::Sm), 40.0),
        (Some(VoiceOrbSize::Lg), 144.0),
    ] {
        let mut harness = orb(move || {
            let orb = VoiceOrb::new("Assistant voice");
            match size {
                Some(size) => orb.size(size),
                None => orb,
            }
        });
        harness.run_steps(2);
        let rect = harness.rect_of(Role::Image, "Assistant voice");
        assert!((rect.width() - side).abs() < 0.01, "{rect:?}");
        assert!((rect.height() - side).abs() < 0.01, "{rect:?}");
    }
}

// RC-VOICE-ORB-1.2: a louder voice swells the disc and its glow; a bad number is silence.
#[test]
fn louder_voice_paints_a_larger_orb() {
    let bounds = |level: f32| {
        let mut harness = orb(move || {
            VoiceOrb::new("Voice")
                .state(VoiceOrbState::Speaking)
                .pattern(VoiceOrbPattern::Breathe)
                .level(level)
        });
        set_motion(&harness, false);
        harness.run_steps(2);
        painted_bounds(&harness).width()
    };
    let silent = bounds(0.0);
    assert!(bounds(0.6) > silent + 1.0, "{silent}");
    assert!((bounds(f32::NAN) - silent).abs() < 0.01);
    assert!((bounds(-3.0) - silent).abs() < 0.01);
}

/// The mean of `colors`, channel by channel.
fn mean(colors: &[Color32]) -> [f32; 3] {
    let count = colors.len().max(1) as f32;
    colors.iter().fold([0.0; 3], |[r, g, b], color| {
        [
            r + f32::from(color.r()) / count,
            g + f32::from(color.g()) / count,
            b + f32::from(color.b()) / count,
        ]
    })
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.iter()
        .zip(b)
        .map(|(a, b)| (a - b) * (a - b))
        .sum::<f32>()
        .sqrt()
}

/// How far a color is from gray: its largest channel less its smallest.
fn colorfulness([r, g, b]: [f32; 3]) -> f32 {
    r.max(g).max(b) - r.min(g).min(b)
}

/// The mean color of the disc the orb paints, idle or speaking, in the theme's or the host's
/// colors.
fn disc_color(state: VoiceOrbState, colors: Option<[Color32; 3]>) -> ([f32; 3], [f32; 3]) {
    let mut harness = orb(move || VoiceOrb::new("Voice").state(state).colors(colors));
    set_motion(&harness, false);
    harness.run_steps(2);
    let tokens = Theme::of_ctx(&harness.ctx).tokens;
    let own = mean(&[
        tokens.category_0_fill.color(),
        tokens.category_5_fill.color(),
        tokens.category_2_fill.color(),
    ]);
    let painted: Vec<Color32> = flat(&harness.output().shapes)
        .filter_map(|shape| {
            if let Shape::Mesh(mesh) = shape {
                Some(mesh.vertices.iter().map(|vertex| vertex.color))
            } else {
                None
            }
        })
        .flatten()
        .collect();
    (mean(&painted), own)
}

// RC-VOICE-ORB-2.1: the disc mixes the theme's category 0, 5 and 2 fills unless the host
// gives three colors; an idle orb is paler than a speaking one.
#[test]
fn orb_takes_theme_colors_or_the_hosts() {
    let host = [
        Color32::from_rgb(249, 115, 22),
        Color32::from_rgb(236, 72, 153),
        Color32::from_rgb(250, 204, 21),
    ];
    let theirs = mean(&host);
    let (themed, own) = disc_color(VoiceOrbState::Speaking, None);
    assert!(
        distance(themed, own) < distance(themed, theirs),
        "{themed:?}"
    );
    let (hosted, _) = disc_color(VoiceOrbState::Speaking, Some(host));
    assert!(
        distance(hosted, theirs) < distance(hosted, own),
        "{hosted:?}"
    );
    let (idle, _) = disc_color(VoiceOrbState::Idle, Some(host));
    assert!(
        colorfulness(idle) < colorfulness(hosted),
        "{idle:?} {hosted:?}"
    );
}

// RC-VOICE-ORB-2.2: every pattern in every state moves while it stays inside its square, and
// holds still under reduced motion, without rings.
#[test]
fn every_pattern_moves_inside_its_square_unless_motion_is_reduced() {
    for pattern in PATTERNS {
        for state in STATES {
            let mut harness = orb(move || {
                VoiceOrb::new("Voice")
                    .pattern(pattern)
                    .state(state)
                    .level(1.0)
            });
            set_motion(&harness, true);
            harness.run_steps(2);
            let square = harness.rect_of(Role::Image, "Voice").expand(0.5);
            let before = frame(&harness);
            let mut moved = false;
            for _ in 0..12 {
                harness.step();
                let bounds = painted_bounds(&harness);
                assert!(
                    square.contains_rect(bounds),
                    "{pattern:?} {state:?} {bounds:?}"
                );
                moved |= frame(&harness) != before;
            }
            assert!(moved, "{pattern:?} {state:?} moves");
            set_motion(&harness, false);
            harness.run_steps(2);
            let still = frame(&harness);
            harness.run_steps(6);
            assert_eq!(still, frame(&harness), "{pattern:?} {state:?} holds still");
            let rings = flat(&harness.output().shapes)
                .filter(|shape| matches!(shape, Shape::Circle(_)))
                .count();
            assert_eq!(rings, 0, "{pattern:?} {state:?} draws no ring");
        }
    }
}

// RC-VOICE-ORB-2.2: the ripple pattern sends out rings; the others draw none.
#[test]
fn only_ripple_sends_out_rings() {
    for pattern in PATTERNS {
        let mut harness = orb(move || {
            VoiceOrb::new("Voice")
                .pattern(pattern)
                .state(VoiceOrbState::Speaking)
                .level(0.5)
        });
        set_motion(&harness, true);
        harness.run_steps(3);
        let rings = flat(&harness.output().shapes)
            .filter(|shape| matches!(shape, Shape::Circle(_)))
            .count();
        let expected = if pattern == VoiceOrbPattern::Ripple {
            2
        } else {
            0
        };
        assert_eq!(rings, expected, "{pattern:?}");
    }
}

// RC-VOICE-ORB-3.1: the root mean square of the samples, 0 below the floor, raised by the gain
// and held to 1.
#[test]
fn measure_level_reads_loudness() {
    let options = AudioLevelOptions::default();
    let near = |a: f32, b: f32| (a - b).abs() < 1e-5;
    assert!(near(measure_level(&[], options), 0.0));
    assert!(near(
        measure_level(&[0.01, -0.01, 0.01, -0.01], options),
        0.0
    ));
    assert!(near(measure_level(&[0.1, -0.1, 0.1, -0.1], options), 0.3));
    assert!(near(measure_level(&[0.9, -0.9], options), 1.0));
    assert!(near(measure_level(&[f32::NAN, f32::NAN], options), 0.0));
    let gentle = AudioLevelOptions {
        floor: 0.0,
        gain: 1.0,
    };
    assert!(near(measure_level(&[0.5, -0.5], gentle), 0.5));
}

// RC-VOICE-ORB-3.2: a level rises at once, falls a fifth of the way each frame and settles on
// silence.
#[test]
fn audio_level_rises_at_once_and_falls_gradually() {
    let mut level = AudioLevel::new();
    let near = |a: f32, b: f32| (a - b).abs() < 1e-5;
    assert!(near(level.follow(1.0), 1.0));
    assert!(near(level.follow(0.0), 0.8));
    assert!(near(level.follow(0.0), 0.64));
    for _ in 0..40 {
        level.follow(0.0);
    }
    assert!(near(level.level(), 0.0), "{}", level.level());
    assert!(near(level.follow(0.3), 0.3));
}
