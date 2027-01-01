//! The seek bar: a progress bar the reader moves, in a playback bar, over a recording and in every
//! size.

use egui::Ui;
use rusty_components::{
    Button, DropdownMenu, Glyph, MenuItem, ProgressBar, Select, Size, Tone, TooltipExt as _,
};

use crate::section::{log_change, row, section};

/// How many frames the sample animation has.
const FRAMES: usize = 48;
/// Frames a second at normal speed.
const RATE: f64 = 12.0;
const SPEEDS: [(f64, &str); 5] = [
    (0.25, "0.25×"),
    (0.5, "0.5×"),
    (1.0, "1×"),
    (2.0, "2×"),
    (4.0, "4×"),
];

/// What the sample does at its last frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Loop {
    Once,
    Repeat,
}

impl Loop {
    fn glyph(self) -> Glyph {
        match self {
            Self::Once => Glyph::ArrowRight,
            Self::Repeat => Glyph::ArrowPathRoundedSquare,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Once => "Once",
            Self::Repeat => "Repeat",
        }
    }
}

/// The samples' positions and the playback's state.
#[derive(Debug)]
pub struct SeekState {
    frame: usize,
    /// The time since the shown frame came, in seconds.
    waited: f64,
    playing: bool,
    speed: f64,
    mode: Loop,
    seconds: f64,
    level: f64,
}

impl Default for SeekState {
    fn default() -> Self {
        Self {
            frame: 17,
            waited: 0.0,
            playing: false,
            speed: 1.0,
            mode: Loop::Repeat,
            seconds: 42.0,
            level: 0.3,
        }
    }
}

impl SeekState {
    /// Goes on by the time since the last frame drawn, while it plays.
    fn play(&mut self, ui: &Ui) {
        if !self.playing {
            return;
        }
        ui.ctx().request_repaint();
        self.waited += f64::from(ui.input(|input| input.stable_dt));
        let hold = 1.0 / (RATE * self.speed);
        while self.waited >= hold {
            self.waited -= hold;
            if self.frame + 1 < FRAMES {
                self.frame += 1;
            } else if self.mode == Loop::Repeat {
                self.frame = 0;
            } else {
                self.playing = false;
                self.waited = 0.0;
                return;
            }
        }
    }

    fn step(&mut self, on: bool) {
        self.playing = false;
        self.frame = if on {
            (self.frame + 1).min(FRAMES - 1)
        } else {
            self.frame.saturating_sub(1)
        };
    }

    /// The buttons, the speed, the loop and the frames of a playback, the bar `width` wide.
    fn playback(&mut self, ui: &mut Ui, width: f32) {
        let action = |ui: &mut Ui, glyph, label: &str| {
            let button = Button::icon(glyph, label).size(Size::Sm).tooltip(label);
            ui.add(button).clicked()
        };
        if action(ui, Glyph::Backward, "Back a frame") {
            self.step(false);
        }
        let (glyph, label) = if self.playing {
            (Glyph::Pause, "Pause")
        } else {
            (Glyph::Play, "Play")
        };
        if action(ui, glyph, label) {
            self.playing = !self.playing;
            self.waited = 0.0;
            if self.playing && self.frame + 1 == FRAMES {
                self.frame = 0;
            }
        }
        if action(ui, Glyph::Forward, "On a frame") {
            self.step(true);
        }
        let speed = Select::new(&mut self.speed, SPEEDS)
            .label("Playback speed")
            .size(Size::Sm)
            .width(72.0);
        ui.add(speed);
        let trigger =
            Button::icon(self.mode.glyph(), format!("Loop: {}", self.mode.label())).size(Size::Sm);
        DropdownMenu::from_button(trigger)
            .chevron(false)
            .size(Size::Sm)
            .show(ui, |menu| {
                for mode in [Loop::Once, Loop::Repeat] {
                    let item = MenuItem::new(mode.label())
                        .glyph(mode.glyph())
                        .checked(self.mode == mode);
                    if menu.add(item).clicked() {
                        self.mode = mode;
                    }
                }
            });
        let bar = ProgressBar::steps(&mut self.frame, FRAMES)
            .label("Frame")
            .show_label(false)
            .size(Size::Sm)
            .width(width);
        if ui
            .add(bar)
            .tooltip("Choose a frame: drag or use the arrow keys")
            .changed()
        {
            self.playing = false;
            log_change(ui, format!("Frame {} of {FRAMES}", self.frame + 1));
        }
        ui.label(format!("{:.2} s", self.frame as f64 / RATE));
    }
}

/// Minutes and seconds: `1:05`.
fn clock(at: f64) -> String {
    let seconds = at.round() as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// The seek bar's samples.
pub fn show(ui: &mut Ui, state: &mut SeekState) {
    section(
        ui,
        "Seek bar in a playback bar",
        "A progress bar the reader moves: click or drag it, or focus it and use the arrows, Page Up and Page Down, Home and End. Among steps it snaps to the nearest. The second bar is narrow and still keeps off its neighbours.",
        |ui| {
            state.play(ui);
            for width in [156.0, 48.0] {
                ui.push_id(width as u32, |ui| {
                    row(ui, |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        state.playback(ui, width);
                    });
                });
            }
        },
    );
    section(
        ui,
        "Seek bars over a range",
        "With its label and its position above; in every size; with a tone; and disabled.",
        |ui| {
            let bar = ProgressBar::seek(&mut state.seconds, 0.0..=184.0)
                .label("Recording")
                .show_value(true)
                .key_step(5.0)
                .format_position(clock);
            if ui.add(bar).changed() {
                log_change(ui, format!("Recording at {}", clock(state.seconds)));
            }
            ui.add_space(8.0);
            for size in Size::ALL {
                let bar = ProgressBar::seek(&mut state.level, 0.0..=1.0)
                    .label(format!("Level, {size:?}"))
                    .show_label(false)
                    .size(size);
                ui.add(bar);
            }
            let warning = ProgressBar::seek(&mut state.level, 0.0..=1.0)
                .label("Level, warning")
                .show_label(false)
                .tone(Tone::Warning);
            ui.add(warning);
            let off = ProgressBar::seek(&mut state.level, 0.0..=1.0).label("Disabled");
            ui.add_enabled(false, off);
        },
    );
}
