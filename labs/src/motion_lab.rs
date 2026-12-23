//! The motion lab: every transition and loop of the port in one place, with a reduced-motion
//! switch (`specs/MOTION.md`).

use egui::Ui;
use rusty_components::{
    Banner, Button, Choice, ChoiceGroup, ChoiceOrientation, Disclosure, DropdownMenu, MenuItem,
    ProgressBar, SavePhase, SaveStatus, SegmentedChoice, Skeleton, Spinner, Switch, Tabs, Theme,
    Tone,
};

use crate::section::{caption, row, section};

/// What the motion lab remembers.
#[derive(Debug)]
pub struct MotionState {
    reduced: bool,
    tab: u8,
    view: u8,
    plan: Option<u8>,
    on: bool,
    expanded: bool,
    progress: f32,
    banner: bool,
    phase: SavePhase,
}

impl Default for MotionState {
    fn default() -> Self {
        Self {
            reduced: false,
            tab: 0,
            view: 0,
            plan: Some(0),
            on: false,
            expanded: false,
            progress: 0.25,
            banner: true,
            phase: SavePhase::Saved,
        }
    }
}

/// The motion lab.
pub fn motion(ui: &mut Ui, state: &mut MotionState) {
    section(
        ui,
        "Reduced motion",
        "Sets the egui style's animation time to 0, as prefers-reduced-motion does: transitions jump and loops rest. It applies to every lab.",
        |ui| {
            if ui
                .add(Switch::new(&mut state.reduced, "Reduce motion"))
                .changed()
            {
                let time = if state.reduced {
                    0.0
                } else {
                    Theme::of(ui).tokens.duration_fast
                };
                ui.ctx().all_styles_mut(|style| style.animation_time = time);
            }
        },
    );
    section(
        ui,
        "Sliding indicators",
        "The tab bar and the segmented thumb slide to the new choice over --ref-duration.",
        |ui| {
            let _ = ui.add(Tabs::new(
                &mut state.tab,
                [
                    (0, "Overview"),
                    (1, "Activity"),
                    (2, "Settings"),
                    (3, "Members"),
                ],
            ));
            ui.add_space(12.0);
            let _ = ui.add(SegmentedChoice::new(
                &mut state.view,
                [(0, "Day"), (1, "Week"), (2, "Month"), (3, "Year")],
            ));
        },
    );
    section(
        ui,
        "Controls",
        "Hover and press the buttons; open the menu; pick a radio; flip the switch.",
        |ui| {
            row(ui, |ui| {
                let _ = ui.add(Button::new("Secondary"));
                let _ = ui.add(Button::new("Primary").variant(rusty_components::Variant::Primary));
                let _ = ui.add(Button::new("Ghost").variant(rusty_components::Variant::Ghost));
                let _ = DropdownMenu::new("Options").show(ui, |menu| {
                    let _ = menu.add(MenuItem::new("Rename"));
                    let _ = menu.add(MenuItem::new("Duplicate"));
                });
                let _ = ui.add(Switch::new(&mut state.on, "Notifications"));
            });
            ui.add_space(8.0);
            let _ = ChoiceGroup::new("Plan", &mut state.plan)
                .orientation(ChoiceOrientation::Horizontal)
                .choices([
                    Choice::new(0, "Starter"),
                    Choice::new(1, "Team"),
                    Choice::new(2, "Enterprise"),
                ])
                .show(ui);
        },
    );
    section(
        ui,
        "Entrances",
        "A banner slides down as it appears; each save phase fades in.",
        |ui| {
            row(ui, |ui| {
                let label = if state.banner {
                    "Hide banner"
                } else {
                    "Show banner"
                };
                if ui.add(Button::new(label)).clicked() {
                    state.banner = !state.banner;
                }
                if ui.add(Button::new("Next save phase")).clicked() {
                    state.phase = match state.phase {
                        SavePhase::Dirty => SavePhase::Saving,
                        SavePhase::Saving => SavePhase::Saved,
                        SavePhase::Idle
                        | SavePhase::Saved
                        | SavePhase::Error
                        | SavePhase::Offline => SavePhase::Dirty,
                    };
                }
                let _ = SaveStatus::new("motion", state.phase).show(ui);
            });
            ui.add_space(8.0);
            ui.set_max_width(520.0);
            if state.banner {
                let _ = Banner::new("motion-banner")
                    .tone(Tone::Info)
                    .title("Sync resumed")
                    .description("Changes made offline are being uploaded.")
                    .show(ui);
            } else {
                caption(ui, "Hidden.");
            }
        },
    );
    section(
        ui,
        "Panels and fills",
        "A disclosure eases its height; a progress fill eases its width.",
        |ui| {
            ui.set_max_width(520.0);
            let _ = Disclosure::new("motion-details", "Release details")
                .expanded(&mut state.expanded)
                .show(ui, |ui| {
                    ui.label(
                        "Version 2.4 adds offline drafts, faster search and a new export dialog.",
                    );
                });
            ui.add_space(8.0);
            row(ui, |ui| {
                for value in [0.0, 0.25, 0.75, 1.0] {
                    if ui
                        .add(Button::new(format!("{:.0}%", value * 100.0)))
                        .clicked()
                    {
                        state.progress = value;
                    }
                }
            });
            ui.add(
                ProgressBar::new(state.progress)
                    .label("Upload")
                    .show_value(true)
                    .width(320.0),
            );
        },
    );
    section(
        ui,
        "Loops",
        "Spinner, indeterminate bar and skeleton pulse; under reduced motion they rest.",
        |ui| {
            row(ui, |ui| {
                ui.add(Spinner::new());
                ui.add(ProgressBar::indeterminate().label("Loading").width(200.0));
            });
            ui.add_space(8.0);
            ui.add(Skeleton::new().animated(true));
        },
    );
}
