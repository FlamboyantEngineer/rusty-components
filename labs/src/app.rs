//! The lab window: a bar to pick the lab, stylesheet and theme over the lab's page.

use egui::{CentralPanel, Frame, Margin, Panel, RichText, ScrollArea, Stroke, ThemePreference, Ui};
use rusty_components::{Flavor, SegmentedChoice, Select, Size, Theme, theme::Weight};

use crate::labs::{Lab, State};

/// How the labs open: which lab, theme and stylesheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// The lab shown first.
    pub lab: Lab,
    /// Light, dark, or the system's.
    pub theme: ThemePreference,
    /// The ui-components stylesheet the tokens come from.
    pub flavor: Flavor,
}

impl Options {
    /// Reads `[lab] [--theme light|dark|system] [--flavor reference|shadcn]`; `lab` wins over
    /// the lab named in the arguments, which a lab's own binary uses.
    pub fn from_args(args: impl Iterator<Item = String>, lab: Option<Lab>) -> Self {
        let mut options = Self {
            lab: lab.unwrap_or_default(),
            theme: ThemePreference::Light,
            flavor: Flavor::Reference,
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
                name if lab.is_none() => {
                    if let Some(found) = Lab::from_id(name) {
                        options.lab = found;
                    }
                }
                _ => {}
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
            let mut lab = self.options.lab;
            if ui
                .add(
                    Select::new(&mut lab, Lab::ALL.iter().map(|lab| (*lab, lab.title())))
                        .size(Size::Sm),
                )
                .changed()
            {
                self.options.lab = lab;
            }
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
