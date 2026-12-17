//! The lab window: a bar to pick the lab, stylesheet and theme over the lab's page.

use egui::{CentralPanel, Frame, Margin, Panel, RichText, ScrollArea, Stroke, ThemePreference, Ui};
use rusty_components::{
    Density, Flavor, LabelLayout, PickerOption, PickerSection, SegmentedChoice, SelectField, Size,
    Theme, theme::Weight,
};

use crate::lab_groups::LabGroup;
use crate::labs::{Lab, State};

/// The lab picker: a select of every lab under the headings of ui-components' lab index, with a
/// search box that narrows it by title (RC-LABS-1.4). Returns whether the lab changed.
fn lab_picker(ui: &mut Ui, lab: &mut Lab) -> bool {
    let sections = LabGroup::ALL.iter().map(|group| {
        PickerSection::new(
            group.title(),
            group
                .labs()
                .into_iter()
                .map(|lab| PickerOption::new(lab.id(), lab.title())),
        )
        .label(group.title())
    });
    let mut id = Some(lab.id().to_owned());
    let response = SelectField::single("Lab", &mut id)
        .id_salt("lab-picker")
        .options(sections)
        .label_layout(LabelLayout::ControlOnly)
        // No reserved message line, so the field is as tall as the bar's other controls.
        .density(Density::Compact)
        .filterable(true)
        .size(Size::Sm)
        // Wide enough for the longest title, so picking never resizes the bar.
        .width(260.0)
        .show(ui);
    match id.as_deref().and_then(Lab::from_id) {
        Some(picked) if response.changed && picked != *lab => {
            *lab = picked;
            true
        }
        _ => false,
    }
}

/// How the labs open: which lab, theme and stylesheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// The lab shown first.
    pub lab: Lab,
    /// Light, dark, or the system's.
    pub theme: ThemePreference,
    /// The ui-components stylesheet the tokens come from.
    pub flavor: Flavor,
    /// A pixel parity case shown alone, without the lab bar (RC-LABS-1.5).
    pub parity: Option<&'static str>,
}

impl Options {
    /// Reads `[lab] [--theme light|dark|system] [--flavor reference|shadcn] [--parity <case>]`.
    pub fn from_args(args: impl Iterator<Item = String>) -> Self {
        let mut options = Self {
            lab: Lab::default(),
            theme: ThemePreference::Light,
            flavor: Flavor::Reference,
            parity: None,
        };
        let mut args = args.peekable();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--theme" => {
                    options.theme = match args.next().as_deref() {
                        Some("dark") => ThemePreference::Dark,
                        Some("system") => ThemePreference::System,
                        _ => ThemePreference::Light,
                    };
                }
                "--flavor" => {
                    options.flavor = match args.next().as_deref() {
                        Some("shadcn") => Flavor::Shadcn,
                        _ => Flavor::Reference,
                    };
                }
                "--parity" => {
                    options.parity = args.next().as_deref().and_then(crate::parity::find);
                }
                name => {
                    if let Some(found) = Lab::from_id(name) {
                        options.lab = found;
                    }
                }
            }
        }
        options
    }
}

/// The labs as an eframe app.
pub struct LabApp {
    options: Options,
    state: State,
}

impl LabApp {
    /// Installs the theme in `ctx` and opens the labs.
    pub fn new(ctx: &egui::Context, options: Options) -> Self {
        rusty_components::theme::install(ctx, options.flavor);
        ctx.set_theme(options.theme);
        Self {
            options,
            state: State::default(),
        }
    }

    fn bar(&mut self, ui: &mut Ui) {
        let theme = Theme::of(ui);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("rusty-components")
                    .font(theme.font(theme.tokens.font_size, Weight::Strong))
                    .color(theme.text()),
            );
            ui.label(RichText::new("labs").color(theme.muted()));
            ui.add_space(12.0);
            lab_picker(ui, &mut self.options.lab);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut preference = self.options.theme;
                if ui
                    .add(
                        SegmentedChoice::new(
                            &mut preference,
                            [
                                (ThemePreference::Light, "Light"),
                                (ThemePreference::Dark, "Dark"),
                                (ThemePreference::System, "System"),
                            ],
                        )
                        .size(Size::Sm),
                    )
                    .changed()
                {
                    self.options.theme = preference;
                    ui.ctx().set_theme(preference);
                }
                let mut flavor = self.options.flavor;
                if ui
                    .add(
                        SegmentedChoice::new(
                            &mut flavor,
                            Flavor::ALL.map(|flavor| (flavor, flavor.name())),
                        )
                        .size(Size::Sm),
                    )
                    .changed()
                {
                    self.options.flavor = flavor;
                    rusty_components::theme::set_flavor(ui.ctx(), flavor);
                }
            });
        });
    }
}

impl eframe::App for LabApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let theme = Theme::of(ui);
        if let Some(case) = self.options.parity {
            // The tool's page puts the ui-components case 16 pixels from the top left.
            CentralPanel::no_frame()
                .frame(
                    Frame::new()
                        .fill(theme.canvas())
                        .inner_margin(Margin::same(16)),
                )
                .show(ui, |ui| crate::parity::show(ui, case));
            return;
        }
        Panel::top("lab-bar")
            .frame(
                Frame::new()
                    .fill(theme.surface())
                    .stroke(Stroke::new(1.0, theme.border()))
                    .inner_margin(Margin::symmetric(16, 8)),
            )
            .show(ui, |ui| self.bar(ui));
        CentralPanel::no_frame()
            .frame(Frame::new().fill(theme.canvas()))
            .show(ui, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    Frame::new()
                        .inner_margin(Margin::symmetric(24, 16))
                        .show(ui, |ui| {
                            ui.set_max_width(980.0);
                            let lab = self.options.lab;
                            ui.label(
                                RichText::new(lab.title())
                                    .font(theme.font(theme.tokens.font_size_2xl, Weight::Strong))
                                    .color(theme.text()),
                            );
                            ui.label(RichText::new(lab.description()).color(theme.muted()));
                            lab.show(ui, &mut self.state);
                            ui.add_space(24.0);
                        });
                });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(args: &[&str]) -> Options {
        Options::from_args(args.iter().map(|arg| (*arg).to_owned()))
    }

    // RC-LABS-1.1, RC-LABS-1.2: the lab, theme and stylesheet come from the command line.
    #[test]
    fn reads_the_lab_theme_and_flavor() {
        let options = read(&["select", "--theme", "dark", "--flavor", "shadcn"]);
        assert_eq!(options.lab, Lab::Select);
        assert_eq!(options.theme, ThemePreference::Dark);
        assert_eq!(options.flavor, Flavor::Shadcn);
    }

    // RC-LABS-1.2: light and the reference stylesheet are the defaults.
    #[test]
    fn defaults_to_the_first_lab_in_light_reference() {
        let options = read(&[]);
        assert_eq!(options.lab, Lab::default());
        assert_eq!(options.theme, ThemePreference::Light);
        assert_eq!(options.flavor, Flavor::Reference);
    }

    // RC-LABS-1.1: an unknown lab name keeps the default lab.
    #[test]
    fn an_unknown_lab_keeps_the_default() {
        assert_eq!(
            read(&["no-such-lab", "--theme", "system"]).lab,
            Lab::default()
        );
        assert_eq!(read(&["--theme", "system"]).theme, ThemePreference::System);
    }

    // RC-LABS-1.5: `--parity` names a case of the pixel comparison; an unknown one is ignored.
    #[test]
    fn reads_a_parity_case() {
        assert_eq!(read(&["--parity", "tabs"]).parity, Some("tabs"));
        assert_eq!(read(&["--parity", "no-such-case"]).parity, None);
    }
}
