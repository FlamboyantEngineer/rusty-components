//! The field labs: the plain input and the text field.

use egui::{RichText, Ui};
use rusty_components::{
    Button, Density, Glyph, Input, Issue, LabelLayout, Size, TextField, TextFieldResponse,
    TextFieldType, Theme, ValidationMode, Validity, Variant, theme::Weight,
};

use crate::section::{caption, cycled, section};

/// A row of fields, aligned at their tops so their labels line up, wrapping when narrow.
fn row(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    let layout = egui::Layout::left_to_right(egui::Align::Min).with_main_wrap(true);
    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 0.0), layout, |ui| {
        ui.spacing_mut().item_spacing = egui::vec2(16.0, 12.0);
        content(ui);
    });
}

/// Names a sample can not take in the duplicate-name sample.
const TAKEN_NAMES: [&str; 3] = ["north", "south", "east"];

/// What the field samples keep between frames.
#[derive(Debug)]
pub struct FieldState {
    events: Vec<String>,
    input: [String; 6],
    /// The two independent drafts and what each last committed.
    drafts: [String; 2],
    committed: [String; 2],
    commits: u32,
    host: String,
    email: String,
    url: String,
    name: String,
    code: String,
    note: String,
    secret: String,
    secret_revealed: bool,
    secret_debug: String,
    read_only: String,
    disabled: String,
    long_host: String,
    sizes: [String; 4],
    layouts: [String; 4],
    amount: String,
    search: String,
    restore: String,
    available: bool,
    help: [String; 2],
}

impl Default for FieldState {
    fn default() -> Self {
        Self {
            events: Vec::new(),
            input: [
                String::new(),
                "Plain text".to_owned(),
                "Not valid".to_owned(),
                "Disabled".to_owned(),
                "Read only, still selectable".to_owned(),
                "masked text".to_owned(),
            ],
            drafts: ["alpha".to_owned(), "beta".to_owned()],
            committed: ["alpha".to_owned(), "beta".to_owned()],
            commits: 0,
            host: String::new(),
            email: "someone@".to_owned(),
            url: "example.com".to_owned(),
            name: "north".to_owned(),
            code: "AB".to_owned(),
            note: "A first line\nand a second one.".to_owned(),
            secret: "correct horse".to_owned(),
            help: ["Orchard road".to_owned(), "Orchard road".to_owned()],
            secret_revealed: false,
            secret_debug: String::new(),
            read_only: "node-07.cluster.example.invalid".to_owned(),
            disabled: "Not available".to_owned(),
            long_host:
                "a-very-long-host-name-that-goes-on.and-on.subdomain.region-west.example.invalid"
                    .to_owned(),
            sizes: Default::default(),
            layouts: [
                "Ada".to_owned(),
                "Lovelace".to_owned(),
                "Analyst".to_owned(),
                String::new(),
            ],
            amount: "12.5".to_owned(),
            search: String::new(),
            restore: "Original".to_owned(),
            available: true,
        }
    }
}

impl FieldState {
    fn log(&mut self, event: impl Into<String>) {
        self.events.push(event.into());
    }

    /// Logs what a text field reported this frame, naming it `label`; a masked field's value
    /// is never logged.
    fn report(&mut self, label: &str, edit: &TextFieldResponse, masked: bool) {
        if let Some(value) = &edit.committed {
            if masked {
                self.log(format!("{label}: committed (masked)"));
            } else {
                self.log(format!("{label}: committed “{value}”"));
            }
        }
        if edit.reverted {
            self.log(format!("{label}: reverted"));
        }
    }

    /// The events the samples reported, newest last.
    pub fn events(&self) -> &[String] {
        &self.events
    }
}

/// The plain input lab.
pub fn input(ui: &mut Ui, state: &mut FieldState) {
    section(
        ui,
        "States",
        "A framed text input with no label of its own: empty, filled, invalid, disabled, read-only and masked.",
        |ui| {
            let [empty, filled, invalid, disabled, read_only, masked] = &mut state.input;
            row(ui, |ui| {
                let _ = ui.add(
                    Input::new(empty)
                        .label("Empty")
                        .placeholder("Placeholder")
                        .width(200.0),
                );
                let _ = ui.add(Input::new(filled).label("Filled").width(200.0));
                let _ = ui.add(
                    Input::new(invalid)
                        .label("Invalid")
                        .invalid(true)
                        .width(200.0),
                );
            });
            row(ui, |ui| {
                let _ = ui.add(
                    Input::new(disabled)
                        .label("Disabled")
                        .enabled(false)
                        .width(200.0),
                );
                let _ = ui.add(
                    Input::new(read_only)
                        .label("Read only")
                        .read_only(true)
                        .width(200.0),
                );
                let _ = ui.add(Input::new(masked).label("Masked").masked(true).width(200.0));
            });
        },
    );
    section(
        ui,
        "Sizes",
        "Extra small, small, medium and large take the control heights and type of their size.",
        |ui| {
            row(ui, |ui| {
                for (size, value) in Size::ALL.into_iter().zip(&mut state.sizes) {
                    let _ = ui.add(
                        Input::new(value)
                            .label(size.name())
                            .placeholder(size.name())
                            .size(size)
                            .width(150.0),
                    );
                }
            });
        },
    );
}

/// The text field lab.
pub fn text_field(ui: &mut Ui, state: &mut FieldState) {
    commit_section(ui, state);
    validation_section(ui, state);
    help_section(ui, state);
    masked_section(ui, state);
    states_section(ui, state);
    frame_section(ui, state);
    layout_section(ui, state);
}

fn commit_section(ui: &mut Ui, state: &mut FieldState) {
    section(
        ui,
        "Commit and revert",
        "Two fields with their own drafts. Typing changes the value only; Enter or leaving the field commits it once; Escape puts the committed value back.",
        |ui| {
            row(ui, |ui| {
                for index in 0..2 {
                    ui.push_id(index, |ui| {
                        let label = *cycled(&["First name", "Second name"], index);
                        let (Some(draft), Some(committed)) =
                            (state.drafts.get_mut(index), state.committed.get_mut(index))
                        else {
                            return;
                        };
                        let edit = TextField::new(label, draft)
                            .committed(committed)
                            .show_restore_button(true)
                            .enabled(state.available)
                            .width(240.0)
                            .show(ui);
                        if let Some(value) = &edit.committed {
                            committed.clone_from(value);
                            state.commits += 1;
                        }
                        state.report(label, &edit, false);
                    });
                }
            });
            let theme = Theme::of(ui);
            ui.label(
                RichText::new(format!(
                    "Committed: “{}” and “{}” · commits: {}",
                    state.committed[0], state.committed[1], state.commits
                ))
                .font(theme.font(theme.tokens.font_size_md, Weight::Medium))
                .color(theme.text()),
            );
            row(ui, |ui| {
                let label = if state.available {
                    "Make unavailable"
                } else {
                    "Make available"
                };
                if ui.add(Button::new(label).size(Size::Sm)).clicked() {
                    state.available = !state.available;
                }
                if ui.add(Button::new("Reset count").size(Size::Sm)).clicked() {
                    state.commits = 0;
                }
            });
        },
    );
}

fn help_section(ui: &mut Ui, state: &mut FieldState) {
    section(
        ui,
        "Help",
        "Help shows inline under the control by default; help_button(true) puts it in a help button's tooltip instead.",
        |ui| {
            row(ui, |ui| {
                let [inline, button] = &mut state.help;
                let _ = TextField::new("Street", inline)
                    .description("Where the parcel goes.")
                    .help("Leave out the house number; it has its own field.")
                    .width(260.0)
                    .show(ui);
                let _ = TextField::new("Street (help button)", button)
                    .description("Where the parcel goes.")
                    .help("Leave out the house number; it has its own field.")
                    .help_button(true)
                    .width(260.0)
                    .show(ui);
            });
        },
    );
}

fn validation_section(ui: &mut Ui, state: &mut FieldState) {
    section(
        ui,
        "Validation",
        "Required, length, email and URL rules, and the caller's own checks; messages keep their line so nothing moves.",
        |ui| {
            row(ui, |ui| {
                let edit = TextField::new("Host", &mut state.host)
                    .placeholder("server.example.invalid")
                    .required(true)
                    .max_length(253)
                    .show_count(true)
                    .description("A name or address.")
                    .width(260.0)
                    .show(ui);
                state.report("Host", &edit, false);
                let edit = TextField::new("Email", &mut state.email)
                    .kind(TextFieldType::Email)
                    .width(260.0)
                    .show(ui);
                state.report("Email", &edit, false);
                let edit = TextField::new("Address", &mut state.url)
                    .kind(TextFieldType::Url)
                    .width(260.0)
                    .show(ui);
                state.report("Address", &edit, false);
            });
            row(ui, |ui| {
                let edit = TextField::new("Unique name", &mut state.name)
                    .description("north, south and east are taken.")
                    .validate(|value| {
                        let taken = TAKEN_NAMES.contains(&value.trim().to_lowercase().as_str());
                        if taken {
                            vec![
                                Issue::error(format!("“{}” is already taken.", value.trim()))
                                    .with_validity(Validity::CustomError),
                            ]
                        } else {
                            Vec::new()
                        }
                    })
                    .width(260.0)
                    .show(ui);
                state.report("Unique name", &edit, false);
                let edit = TextField::new("Code", &mut state.code)
                    .min_length(4)
                    .validation_mode(ValidationMode::Blur)
                    .description("Checked once you leave it.")
                    .width(260.0)
                    .show(ui);
                state.report("Code", &edit, false);
                let mut pending = "checking".to_owned();
                let _ = TextField::new("Pending", &mut pending)
                    .pending(true)
                    .width(260.0)
                    .show(ui);
            });
            row(ui, |ui| {
                let mut warned = "Plain".to_owned();
                let _ = TextField::new("Warning", &mut warned)
                    .validate(|_| vec![Issue::warning("This value is unusual.")])
                    .width(260.0)
                    .show(ui);
            });
        },
    );
}

fn masked_section(ui: &mut Ui, state: &mut FieldState) {
    section(
        ui,
        "Masked text",
        "A password field draws dots, never copies its text and never names it to assistive technology; the eye shows it.",
        |ui| {
            row(ui, |ui| {
                let edit = TextField::new("Access key", &mut state.secret)
                    .kind(TextFieldType::Password)
                    .allows_reveal(true)
                    .revealed(&mut state.secret_revealed)
                    .required(true)
                    .width(260.0)
                    .show(ui);
                state.secret_debug = format!("{edit:?}");
                state.report("Access key", &edit, true);
            });
            caption(ui, &format!("Diagnostics: {}", state.secret_debug));
        },
    );
}

fn states_section(ui: &mut Ui, state: &mut FieldState) {
    section(
        ui,
        "Read-only, disabled and overflow",
        "Read-only text stays selectable and copyable behind a dashed border; disabled text is dimmed; a long value scrolls inside its frame.",
        |ui| {
            row(ui, |ui| {
                let _ = TextField::new("Read only", &mut state.read_only)
                    .read_only(true)
                    .width(260.0)
                    .show(ui);
                let _ = TextField::new("Disabled", &mut state.disabled)
                    .enabled(false)
                    .description("Unavailable while offline.")
                    .width(260.0)
                    .show(ui);
                let edit = TextField::new("Long host", &mut state.long_host)
                    .width(260.0)
                    .show(ui);
                state.report("Long host", &edit, false);
            });
        },
    );
}

fn frame_section(ui: &mut Ui, state: &mut FieldState) {
    section(
        ui,
        "Adornments, restore and several lines",
        "Content inside the frame before and after the text; the restore button shows while the field is dirty; a multiline field grows from 3 to 6 rows.",
        |ui| {
            row(ui, |ui| {
                let theme = Theme::of(ui);
                let icon = theme.tokens.icon_size_md;
                let muted = theme.muted();
                let edit = TextField::new("Search", &mut state.search)
                    .kind(TextFieldType::Search)
                    .placeholder("Find…")
                    .start_adornment(move |ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(egui::Vec2::splat(icon), egui::Sense::hover());
                        Glyph::MagnifyingGlass.paint(ui.painter(), rect, muted);
                    })
                    .width(240.0)
                    .show(ui);
                state.report("Search", &edit, false);
                let edit = TextField::new("Amount", &mut state.amount)
                    .end_adornment(|ui| {
                        let theme = Theme::of(ui);
                        ui.label(
                            RichText::new("kg")
                                .font(theme.control_font(Size::Md, Weight::Regular))
                                .color(theme.muted()),
                        );
                    })
                    .width(180.0)
                    .show(ui);
                state.report("Amount", &edit, false);
                let edit = TextField::new("Restorable", &mut state.restore)
                    .show_restore_button(true)
                    .description("Edit, then press the arrow.")
                    .width(240.0)
                    .show(ui);
                state.report("Restorable", &edit, false);
            });
            row(ui, |ui| {
                let edit = TextField::new("Notes", &mut state.note)
                    .multiline(true)
                    .rows(3, Some(6))
                    .show_count(true)
                    .width(360.0)
                    .show(ui);
                state.report("Notes", &edit, false);
            });
        },
    );
}

fn layout_section(ui: &mut Ui, state: &mut FieldState) {
    section(
        ui,
        "Label layouts, sizes and density",
        "The label above, before with a colon, after, or only naming the control; compact fields keep no message line.",
        |ui| {
            let layouts = [
                ("First", LabelLayout::LabelControl),
                ("Last", LabelLayout::LabelColonControl),
                ("Role", LabelLayout::ControlLabel),
                ("Unlabelled", LabelLayout::ControlOnly),
            ];
            row(ui, |ui| {
                for ((label, layout), value) in layouts.into_iter().zip(&mut state.layouts) {
                    let _ = TextField::new(label, value)
                        .label_layout(layout)
                        .placeholder(if layout == LabelLayout::ControlOnly {
                            "Named, not labelled"
                        } else {
                            ""
                        })
                        .width(220.0)
                        .show(ui);
                }
            });
            row(ui, |ui| {
                for (size, value) in Size::ALL.into_iter().zip(&mut state.sizes) {
                    let _ = TextField::new(format!("Size {}", size.name()), value)
                        .size(size)
                        .density(Density::Compact)
                        .placeholder(size.name())
                        .width(170.0)
                        .show(ui);
                }
            });
            row(ui, |ui| {
                let _ = ui.add(
                    Button::new("Apply")
                        .variant(Variant::Primary)
                        .size(Size::Sm),
                );
                caption(ui, "Fields line up with buttons of their size.");
            });
        },
    );
}
