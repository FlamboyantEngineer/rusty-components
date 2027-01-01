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

/// The width of the disc an orb of 80 px paints in `state` at `level`, under reduced motion.
fn disc_width(state: VoiceOrbState, level: f32) -> f32 {
    let mut harness = orb(move || {
        VoiceOrb::new("Voice")
            .state(state)
            .pattern(VoiceOrbPattern::Swirl)
            .level(level)
    });
    set_motion(&harness, false);
    harness.run_steps(2);
    painted_bounds(&harness).width()
}

// RC-VOICE-ORB-1.2: the disc rests at 88% of the orb; a louder assistant swells it and a
// louder reader draws it in, by up to a tenth; a bad number is silence.
#[test]
fn speaker_and_loudness_set_the_disc_size() {
    let near = |width: f32, share: f32| (width - 80.0 * share).abs() < 0.05;
    for state in STATES {
        assert!(near(disc_width(state, 0.0), 0.88), "{state:?} rests");
    }
    assert!(near(disc_width(VoiceOrbState::Idle, 1.0), 0.88));
    assert!(near(disc_width(VoiceOrbState::Thinking, 1.0), 0.88));
    let listening = disc_width(VoiceOrbState::Listening, 0.5);
    assert!(near(listening, 0.83), "{listening}");
    let speaking = disc_width(VoiceOrbState::Speaking, 0.5);
    assert!(near(speaking, 0.93), "{speaking}");
    // Reduced motion shows any voice at the steady middle level.
    assert!(near(disc_width(VoiceOrbState::Speaking, 1.0), 0.93));
    assert!(near(disc_width(VoiceOrbState::Speaking, f32::NAN), 0.88));
    assert!(near(disc_width(VoiceOrbState::Listening, -3.0), 0.88));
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

// RC-VOICE-ORB-2.1: a translucent host color paints a translucent disc of its own hue, not an
// opaque darker one.
#[test]
fn a_translucent_color_paints_a_translucent_disc() {
    let half_red = Color32::from_rgba_unmultiplied(255, 0, 0, 128);
    let mut harness = orb(move || {
        VoiceOrb::new("Voice")
            .state(VoiceOrbState::Speaking)
            .colors(Some([half_red; 3]))
    });
    set_motion(&harness, false);
    harness.run_steps(2);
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
    assert!(!painted.is_empty(), "the disc paints");
    let clear = painted
        .iter()
        .filter(|color| color.a() < 160)
        .map(Color32::to_srgba_unmultiplied)
        .collect::<Vec<_>>();
    assert!(!clear.is_empty(), "some of the disc shows through");
    assert!(
        clear.iter().all(|[r, g, b, _]| *r > 200 && r > g && r > b),
        "and stays red: {:?}",
        clear.first()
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

// RC-VOICE-ORB-3.2: the level is the mean loudness over the last half second, the time before
// the first reading counted as silence: a held sound takes the window to rise and to fall.
#[test]
fn audio_level_is_a_half_second_envelope() {
    let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
    let mut level = AudioLevel::new();
    assert!(near(level.follow(10.0, 1.0), 0.0));
    let mut ramp = Vec::new();
    for frame in 1..=40 {
        ramp.push(level.follow(10.0 + f64::from(frame) * 0.025, 1.0));
    }
    assert!(ramp.windows(2).all(|pair| pair[1] >= pair[0]), "{ramp:?}");
    assert!(near(ramp[9], 0.5), "{ramp:?}");
    assert!(near(ramp[19], 1.0), "{ramp:?}");
    assert!(near(level.level(), 1.0));
    assert!(near(level.follow(11.25, 0.0), 0.5));
    assert!(near(level.follow(11.5, 0.0), 0.0));
    assert!(near(level.follow(11.5, f32::NAN), 0.0));
    let mut short = AudioLevel::with_window(0.1);
    let mut shown = Vec::new();
    for frame in 0..=20 {
        shown.push(short.follow(f64::from(frame) * 0.01, 1.0));
    }
    assert!(near(shown[5], 0.5), "{shown:?}");
    assert!(near(shown[20], 1.0), "{shown:?}");
}

// RC-VOICE-ORB-3.2: a clock that starts again (a new stream) starts the envelope over from
// silence, instead of holding the old level until the new clock catches up.
#[test]
fn audio_level_starts_over_when_the_clock_goes_back() {
    let mut level = AudioLevel::new();
    for frame in 0..=300 {
        level.follow(f64::from(frame) / 60.0, 1.0);
    }
    assert!(level.level() > 0.99, "{}", level.level());
    assert!(level.follow(0.0, 0.0) < 1e-6, "{}", level.level());
    for frame in 1..=120 {
        level.follow(f64::from(frame) / 60.0, 0.0);
    }
    assert!(level.level() < 1e-6, "{}", level.level());
    for frame in 121..=135 {
        level.follow(f64::from(frame) / 60.0, 1.0);
    }
    assert!(
        (level.level() - 0.5).abs() < 0.01,
        "a new sound rises over the window: {}",
        level.level()
    );
}

// RC-VOICE-ORB-3.2: a gap in the readings counts as silence, so the first loud reading after a
// pause does not show the full level at once.
#[test]
fn audio_level_counts_a_gap_as_silence() {
    let mut level = AudioLevel::new();
    level.follow(0.0, 0.0);
    let shown = level.follow(3.0, 1.0);
    assert!((shown - 0.2).abs() < 1e-4, "a fifth of the window: {shown}");
}

// RC-VOICE-ORB-3.1: the level stays from 0 to 1 whatever the gain; a gain that gives no number
// is silence.
#[test]
fn measure_level_stays_from_0_to_1() {
    let loud = [0.5, -0.5];
    let gain = |gain: f32| AudioLevelOptions { floor: 0.02, gain };
    assert!(measure_level(&loud, gain(-3.0)).abs() < 1e-6);
    assert!(measure_level(&loud, gain(f32::NAN)).abs() < 1e-6);
    assert!(measure_level(&loud, gain(f32::INFINITY)).abs() < 1e-6);
    assert!((measure_level(&loud, gain(3.0)) - 1.0).abs() < 1e-6);
}
