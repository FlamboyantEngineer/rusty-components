//! The simple field labs: textarea, input group, inline text field, search field, boolean field,
//! choice group, rating field, pin input, masked text field, color swatches and grid size picker.

use egui::{RichText, Ui};
use rusty_components::{
    AddonAlign, BooleanField, BooleanVariant, Choice, ChoiceGroup, ChoiceOrientation, ColorSwatch,
    ColorSwatchButton, ColorSwatchPicker, Glyph, GridSize, GridSizePicker, InlineTextField,
    InputGroup, InputGroupButton, InputGroupText, Issue, MaskedTextField, MultiChoiceGroup,
    PickResponse, PinInput, PinInputType, Rating, RatingField, RatingStep, SearchField,
    SearchLabelLayout, Size, SwatchItem, SwatchLayout, SwatchSize, Textarea, ValidationMode,
    Variant,
};

use crate::section::{caption, section};

/// A row of fields aligned at their tops, wrapping when narrow.
fn row(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    let layout = egui::Layout::left_to_right(egui::Align::Min).with_main_wrap(true);
    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 0.0), layout, |ui| {
        ui.spacing_mut().item_spacing = egui::vec2(16.0, 12.0);
        content(ui);
    });
}

/// A column of `width` inside a row.
fn column(ui: &mut Ui, width: f32, content: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, 0.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
            content(ui);
        },
    );
}

/// What the simple field samples keep between frames.
#[derive(Debug)]
pub struct SimpleFieldState {
    events: Vec<String>,
    notes: [String; 4],
    group: [String; 6],
    captions: [String; 3],
    queries: [String; 6],
    booleans: [Option<bool>; 11],
    plan: Option<&'static str>,
    plans: [Option<&'static str>; 4],
    toppings: Vec<&'static str>,
    days: Vec<&'static str>,
    ratings: [Option<f64>; 6],
    pins: [String; 7],
    masked: [String; 7],
    swatches: [Option<String>; 3],
    table: Option<GridSize>,
}

impl Default for SimpleFieldState {
    fn default() -> Self {
        Self {
            events: Vec::new(),
            notes: [
                String::new(),
                "Two lines of notes,\nwrapped in the frame.".to_owned(),
                "Read-only notes".to_owned(),
                "Disabled notes".to_owned(),
            ],
            group: [
                "120".to_owned(),
                "example".to_owned(),
                String::new(),
                "Draft a reply".to_owned(),
                "4".to_owned(),
                String::new(),
            ],
            captions: [
                "A quiet lake at dawn".to_owned(),
                "Figure 2: sample layout".to_owned(),
                "Read-only caption".to_owned(),
            ],
            queries: [
                String::new(),
                "report".to_owned(),
                "pending query".to_owned(),
                "read only".to_owned(),
                String::new(),
                "x".to_owned(),
            ],
            booleans: [
                Some(true),
                None,
                Some(false),
                Some(true),
                None,
                Some(true),
                Some(false),
                Some(true),
                Some(false),
                None,
                None,
            ],
            plan: Some("plus"),
            plans: [None, Some("basic"), Some("plus"), Some("team")],
            toppings: vec!["olives"],
            days: vec!["mon", "wed"],
            ratings: [Some(3.0), Some(3.5), None, Some(4.0), Some(2.0), Some(5.0)],
            pins: [
                String::new(),
                "4821".to_owned(),
                "AB12".to_owned(),
                "123".to_owned(),
                "246810".to_owned(),
                "9184".to_owned(),
                "5512".to_owned(),
            ],
            masked: [
                String::new(),
                "abc1234".to_owned(),
                "K1A0B1".to_owned(),
                "55512".to_owned(),
                "4155550123".to_owned(),
                "2025550147".to_owned(),
                "6175550199".to_owned(),
            ],
            swatches: [
                Some("#2563eb".to_owned()),
                Some("rgb(22, 163, 74)".to_owned()),
                None,
            ],
            table: None,
        }
    }
}

impl SimpleFieldState {
    /// What the samples reported.
    pub fn events(&self) -> &[String] {
        &self.events
    }

    fn log(&mut self, event: String) {
        self.events.push(event);
        if self.events.len() > 40 {
            self.events.remove(0);
        }
    }

    fn log_pick<T: std::fmt::Debug>(&mut self, label: &str, response: &PickResponse<T>) {
        if let Some(value) = &response.committed {
            self.log(format!("{label} committed {value:?}"));
        }
        if response.restored {
            self.log(format!("{label} restored"));
        }
    }
}

/// The textarea lab.
pub fn textarea(ui: &mut Ui, state: &mut SimpleFieldState) {
    section(
        ui,
        "States",
        "A framed multiline input; Enter inserts a line. Name it from a label beside it.",
        |ui| {
            row(ui, |ui| {
                column(ui, 260.0, |ui| {
                    caption(ui, "Empty, with a placeholder");
                    ui.add(
                        Textarea::new(&mut state.notes[0])
                            .label("Notes")
                            .placeholder("Write a note…"),
                    );
                });
                column(ui, 260.0, |ui| {
                    caption(ui, "Grows to five rows, then scrolls");
                    ui.add(
                        Textarea::new(&mut state.notes[1])
                            .label("Long notes")
                            .rows(2, Some(5)),
                    );
                });
            });
            row(ui, |ui| {
                column(ui, 260.0, |ui| {
                    caption(ui, "Invalid");
                    ui.add(
                        Textarea::new(&mut state.notes[0])
                            .label("Invalid notes")
                            .id_salt("invalid-notes")
                            .invalid(true),
                    );
                });
                column(ui, 260.0, |ui| {
                    caption(ui, "Read only");
                    ui.add(
                        Textarea::new(&mut state.notes[2])
                            .label("Read-only notes")
                            .read_only(true),
                    );
                });
                column(ui, 260.0, |ui| {
                    caption(ui, "Disabled");
                    ui.add(
                        Textarea::new(&mut state.notes[3])
                            .label("Disabled notes")
                            .enabled(false),
                    );
                });
            });
        },
    );
}

/// The input group lab.
pub fn input_group(ui: &mut Ui, state: &mut SimpleFieldState) {
    let mut cleared = false;
    let mut sent = false;
    section(
        ui,
        "Addons",
        "Text and actions along the input's edges, in one frame. Pressing plain addon text focuses the input.",
        |ui| {
            row(ui, |ui| {
                column(ui, 260.0, |ui| {
                    caption(ui, "Prefix and suffix text");
                    ui.add(
                        InputGroup::input(&mut state.group[0])
                            .label("Amount")
                            .addon(AddonAlign::InlineStart, |ui| {
                                ui.add(InputGroupText::new("$"));
                            })
                            .addon(AddonAlign::InlineEnd, |ui| {
                                ui.add(InputGroupText::new("USD"));
                            }),
                    );
                });
                column(ui, 260.0, |ui| {
                    caption(ui, "A glyph and a clear button");
                    ui.add(
                        InputGroup::input(&mut state.group[1])
                            .label("Address")
                            .addon(AddonAlign::InlineStart, |ui| {
                                let (rect, _) = ui.allocate_exact_size(
                                    egui::vec2(16.0, 16.0),
                                    egui::Sense::hover(),
                                );
                                let color = rusty_components::Theme::of(ui).muted();
                                Glyph::GlobeAlt.paint(ui.painter(), rect, color);
                            })
                            .addon(AddonAlign::InlineEnd, |ui| {
                                if ui
                                    .add(InputGroupButton::icon(Glyph::XMark, "Clear address"))
                                    .clicked()
                                {
                                    cleared = true;
                                }
                            }),
                    );
                });
                column(ui, 260.0, |ui| {
                    caption(ui, "Invalid, with a placeholder");
                    ui.add(
                        InputGroup::input(&mut state.group[2])
                            .label("Handle")
                            .placeholder("name")
                            .invalid(true)
                            .addon(AddonAlign::InlineStart, |ui| {
                                ui.add(InputGroupText::new("@"));
                            }),
                    );
                });
            });
            row(ui, |ui| {
                column(ui, 400.0, |ui| {
                    caption(ui, "A textarea with a header and a toolbar below");
                    ui.add(
                        InputGroup::textarea(&mut state.group[3])
                            .label("Reply")
                            .rows(3)
                            .addon(AddonAlign::BlockStart, |ui| {
                                ui.add(InputGroupText::new("To: the team"));
                            })
                            .addon(AddonAlign::BlockEnd, |ui| {
                                ui.add(InputGroupButton::icon(Glyph::PaperClip, "Attach"));
                                ui.add(InputGroupText::new("Markdown"));
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .add(
                                                InputGroupButton::text("Send")
                                                    .variant(rusty_components::Variant::Primary)
                                                    .size(Size::Sm),
                                            )
                                            .clicked()
                                        {
                                            sent = true;
                                        }
                                    },
                                );
                            }),
                    );
                });
                column(ui, 200.0, |ui| {
                    caption(ui, "Small, and disabled");
                    ui.add(
                        InputGroup::input(&mut state.group[4])
                            .label("Quantity")
                            .size(Size::Sm)
                            .addon(AddonAlign::InlineEnd, |ui| {
                                ui.add(InputGroupText::new("pcs"));
                            }),
                    );
                    ui.add(
                        InputGroup::input(&mut state.group[5])
                            .label("Disabled group")
                            .placeholder("Disabled")
                            .enabled(false)
                            .addon(AddonAlign::InlineStart, |ui| {
                                ui.add(InputGroupText::new("#"));
                            }),
                    );
                });
            });
        },
    );
    if cleared {
        state.group[1].clear();
        state.log("Address cleared".to_owned());
    }
    if sent {
        state.log(format!("Reply sent: {}", state.group[3]));
    }
}

/// The inline text field lab.
pub fn inline_text_field(ui: &mut Ui, state: &mut SimpleFieldState) {
    section(
        ui,
        "Editing in place",
        "Borderless until hovered or focused. Enter commits, focus leaving commits a change, Escape puts the text back.",
        |ui| {
            for (index, label) in ["Photo caption", "Figure caption"].into_iter().enumerate() {
                let theme = rusty_components::Theme::of(ui);
                let Some(committed) = state.captions.get(index).cloned() else {
                    continue;
                };
                ui.label(
                    RichText::new(format!("Committed: {committed}"))
                        .color(theme.muted())
                        .size(theme.tokens.font_size_sm),
                );
                let edit = InlineTextField::new(label, &committed)
                    .placeholder("Add a caption")
                    .width(320.0)
                    .show(ui);
                if let Some(text) = edit.committed {
                    // The host stores the text trimmed, which the field then shows.
                    if let Some(slot) = state.captions.get_mut(index) {
                        text.trim().clone_into(slot);
                    }
                    state.log(format!("{label} committed {text:?}"));
                }
                if edit.cancelled {
                    state.log(format!("{label} cancelled"));
                }
                ui.add_space(8.0);
            }
            caption(ui, "Read only");
            let _ = InlineTextField::new("Read-only caption", &state.captions[2])
                .read_only(true)
                .width(320.0)
                .show(ui);
        },
    );
}

/// The search field lab.
pub fn search_field(ui: &mut Ui, state: &mut SimpleFieldState) {
    let mut events = Vec::new();
    section(
        ui,
        "Search boxes",
        "Enter submits, Escape and the clear button empty the query.",
        |ui| {
            row(ui, |ui| {
                column(ui, 240.0, |ui| {
                    caption(ui, "Empty, with a placeholder");
                    let search = SearchField::new("Search files", &mut state.queries[0])
                        .placeholder("Search files")
                        .show(ui);
                    if let Some(query) = search.submitted {
                        events.push(format!("Searched {query:?}"));
                    }
                    if search.cleared {
                        events.push("Search cleared".to_owned());
                    }
                });
                column(ui, 240.0, |ui| {
                    caption(ui, "With a query");
                    let _ = SearchField::new("Search reports", &mut state.queries[1]).show(ui);
                });
                column(ui, 240.0, |ui| {
                    caption(ui, "Loading results");
                    let _ = SearchField::new("Search pending", &mut state.queries[2])
                        .pending(true)
                        .show(ui);
                });
            });
            row(ui, |ui| {
                for (size, name) in [
                    (Size::Xs, "xs"),
                    (Size::Sm, "sm"),
                    (Size::Md, "md"),
                    (Size::Lg, "lg"),
                ] {
                    column(ui, 200.0, |ui| {
                        caption(ui, name);
                        let _ = SearchField::new(format!("Search {name}"), &mut state.queries[4])
                            .id_salt(("sizes", name))
                            .size(size)
                            .placeholder("Filter")
                            .width(200.0)
                            .show(ui);
                    });
                }
            });
            row(ui, |ui| {
                column(ui, 240.0, |ui| {
                    caption(ui, "Read only and disabled");
                    let _ = SearchField::new("Read-only search", &mut state.queries[3])
                        .read_only(true)
                        .show(ui);
                    let mut disabled = String::from("disabled");
                    let _ = SearchField::new("Disabled search", &mut disabled)
                        .enabled(false)
                        .show(ui);
                });
                column(ui, 260.0, |ui| {
                    let _ = SearchField::new("Find a person", &mut state.queries[5])
                        .label_layout(SearchLabelLayout::LabelControl)
                        .description("At least two characters.")
                        .validate(|query| {
                            if query.chars().count() == 1 {
                                vec![Issue::error("Type one more character.")]
                            } else {
                                Vec::new()
                            }
                        })
                        .width(260.0)
                        .show(ui);
                });
            });
        },
    );
    for event in events {
        state.log(event);
    }
}

/// The boolean field lab.
pub fn boolean_field(ui: &mut Ui, state: &mut SimpleFieldState) {
    let mut responses = Vec::new();
    section(
        ui,
        "Variants",
        "A checkbox, a switch, two segments, a dropdown and a toggle button; each press commits.",
        |ui| {
            row(ui, |ui| {
                let variants = [
                    ("Checkbox", BooleanVariant::Checkbox),
                    ("Switch", BooleanVariant::Switch),
                    ("Segmented", BooleanVariant::Segmented),
                    ("Dropdown", BooleanVariant::Dropdown),
                    ("Toggle button", BooleanVariant::ToggleButton),
                ];
                for ((name, variant), value) in variants.into_iter().zip(&mut state.booleans) {
                    let response = BooleanField::new(format!("{name} answer"), value)
                        .variant(variant)
                        .true_label("Yes")
                        .false_label("No")
                        .description(name)
                        .width(180.0)
                        .show(ui);
                    responses.push((name, response));
                }
            });
        },
    );
    section(
        ui,
        "Unset allowed",
        "Presses cycle unset, true and false; segments and the dropdown list the unset value.",
        |ui| {
            row(ui, |ui| {
                let variants = [
                    ("Checkbox", BooleanVariant::Checkbox),
                    ("Switch", BooleanVariant::Switch),
                    ("Segmented", BooleanVariant::Segmented),
                    ("Toggle button", BooleanVariant::ToggleButton),
                ];
                for ((name, variant), value) in
                    variants.into_iter().zip(state.booleans.iter_mut().skip(5))
                {
                    let response = BooleanField::new(format!("{name} with unset"), value)
                        .variant(variant)
                        .allows_unset(true)
                        .width(200.0)
                        .show(ui);
                    responses.push((name, response));
                }
            });
        },
    );
    section(
        ui,
        "Field behaviour",
        "Required consent, dirty against a committed value with restore, read only and disabled.",
        |ui| {
            row(ui, |ui| {
                let response = BooleanField::new("Accept the terms", &mut state.booleans[2])
                    .required(true)
                    .width(200.0)
                    .show(ui);
                responses.push(("Terms", response));
                let response = BooleanField::new("Publish", &mut state.booleans[9])
                    .variant(BooleanVariant::Segmented)
                    .allows_unset(true)
                    .committed(Some(false))
                    .show_restore_button(true)
                    .width(240.0)
                    .show(ui);
                responses.push(("Publish", response));
                let mut on = Some(true);
                let _ = BooleanField::new("Read-only switch", &mut on)
                    .variant(BooleanVariant::Switch)
                    .read_only(true)
                    .width(160.0)
                    .show(ui);
                let _ = BooleanField::new("Read-only toggle", &mut on)
                    .variant(BooleanVariant::ToggleButton)
                    .read_only(true)
                    .width(160.0)
                    .show(ui);
                let _ = BooleanField::new("Read-only dropdown", &mut on)
                    .variant(BooleanVariant::Dropdown)
                    .read_only(true)
                    .width(160.0)
                    .show(ui);
                let _ = BooleanField::new("Required answer", &mut state.booleans[10])
                    .variant(BooleanVariant::Segmented)
                    .required(true)
                    .width(160.0)
                    .show(ui);
                let _ = BooleanField::new("Disabled checkbox", &mut on)
                    .enabled(false)
                    .width(160.0)
                    .show(ui);
            });
        },
    );
    for (name, response) in responses {
        state.log_pick(name, &response);
    }
}

const PLANS: [(&str, &str, &str); 4] = [
    ("basic", "Basic", "One workspace and a week of history."),
    ("plus", "Plus", "Unlimited history and shared folders."),
    ("team", "Team", "Everything in Plus, for up to 20 people."),
    ("custom", "Custom", "Talk to us about larger teams."),
];

fn plan_choices() -> Vec<Choice<&'static str>> {
    PLANS
        .iter()
        .map(|(value, label, description)| {
            Choice::new(*value, *label)
                .description(*description)
                .disabled(*value == "custom")
        })
        .collect()
}

/// The choice group lab.
pub fn choice_group(ui: &mut Ui, state: &mut SimpleFieldState) {
    let mut events = Vec::new();
    section(
        ui,
        "Single choice",
        "Radios with descriptions: Tab enters on the selected radio, the arrow keys move and pick, skipping the disabled one.",
        |ui| {
            row(ui, |ui| {
                let response = ChoiceGroup::new("Plan", &mut state.plan)
                    .choices(plan_choices())
                    .description("Change it any time.")
                    .width(300.0)
                    .show(ui);
                if let Some(value) = response.committed {
                    events.push(format!("Plan committed {value:?}"));
                }
                column(ui, 340.0, |ui| {
                    let response = ChoiceGroup::new("Size", &mut state.plans[0])
                        .choices(["S", "M", "L", "XL"].map(|size| Choice::new(size, size)))
                        .orientation(ChoiceOrientation::Horizontal)
                        .required(true)
                        .validation_mode(ValidationMode::Change)
                        .width(340.0)
                        .show(ui);
                    if let Some(value) = response.committed {
                        events.push(format!("Size committed {value:?}"));
                    }
                    let _ = ChoiceGroup::new("Saved plan", &mut state.plans[1])
                        .choices(
                            PLANS
                                .iter()
                                .take(3)
                                .map(|(value, label, _)| Choice::new(*value, *label)),
                        )
                        .orientation(ChoiceOrientation::Horizontal)
                        .committed(Some("team"))
                        .show_restore_button(true)
                        .size(Size::Sm)
                        .width(340.0)
                        .show(ui);
                });
            });
            row(ui, |ui| {
                let _ = ChoiceGroup::new("Read-only plan", &mut state.plans[2])
                    .choices(plan_choices().into_iter().take(3))
                    .read_only(true)
                    .width(200.0)
                    .show(ui);
                let _ = ChoiceGroup::new("Disabled plan", &mut state.plans[3])
                    .choices(plan_choices().into_iter().take(3))
                    .enabled(false)
                    .width(200.0)
                    .show(ui);
                let mut invalid = None;
                let _ = ChoiceGroup::new("Required plan", &mut invalid)
                    .choices(plan_choices().into_iter().take(3))
                    .required(true)
                    .width(200.0)
                    .show(ui);
            });
        },
    );
    section(
        ui,
        "Multiple choice",
        "Checkboxes with a select-all box that ticks or clears every enabled choice.",
        |ui| {
            row(ui, |ui| {
                let response = MultiChoiceGroup::new("Toppings", &mut state.toppings)
                    .select_all("All toppings")
                    .choices([
                        Choice::new("olives", "Olives"),
                        Choice::new("peppers", "Peppers"),
                        Choice::new("onions", "Onions").description("Sliced thin"),
                        Choice::new("anchovies", "Anchovies").disabled(true),
                    ])
                    .width(260.0)
                    .show(ui);
                if let Some(value) = response.committed {
                    events.push(format!("Toppings committed {value:?}"));
                }
                let _ = MultiChoiceGroup::new("Days", &mut state.days)
                    .choices(
                        [
                            ("mon", "Mon"),
                            ("tue", "Tue"),
                            ("wed", "Wed"),
                            ("thu", "Thu"),
                            ("fri", "Fri"),
                        ]
                        .map(|(value, label)| Choice::new(value, label)),
                    )
                    .orientation(ChoiceOrientation::Horizontal)
                    .committed(vec!["mon"])
                    .show_restore_button(true)
                    .required(true)
                    .width(360.0)
                    .show(ui);
            });
        },
    );
    for event in events {
        state.log(event);
    }
}

/// The rating field lab.
pub fn rating_field(ui: &mut Ui, state: &mut SimpleFieldState) {
    let mut responses = Vec::new();
    section(
        ui,
        "Rating fields",
        "Glyphs as radios: hover previews, a press or an arrow key picks and commits.",
        |ui| {
            row(ui, |ui| {
                let response = RatingField::new("Your rating", &mut state.ratings[0])
                    .description("Whole stars")
                    .width(200.0)
                    .show(ui);
                responses.push(("Rating", response));
                let response = RatingField::new("Half stars", &mut state.ratings[1])
                    .step(RatingStep::Half)
                    .description("Half steps")
                    .width(200.0)
                    .show(ui);
                responses.push(("Half", response));
                let response = RatingField::new("Required rating", &mut state.ratings[2])
                    .required(true)
                    .max_value(10.0)
                    .size(Size::Sm)
                    .width(260.0)
                    .show(ui);
                responses.push(("Required", response));
            });
            row(ui, |ui| {
                let response = RatingField::new("Saved rating", &mut state.ratings[3])
                    .committed(Some(2.0))
                    .show_restore_button(true)
                    .icon(Glyph::HandThumbUp)
                    .size(Size::Lg)
                    .width(240.0)
                    .show(ui);
                responses.push(("Saved", response));
                let _ = RatingField::new("Read-only rating", &mut state.ratings[4])
                    .read_only(true)
                    .size(Size::Xs)
                    .width(160.0)
                    .show(ui);
                let _ = RatingField::new("Disabled rating", &mut state.ratings[5])
                    .enabled(false)
                    .size(Size::Xs)
                    .width(160.0)
                    .show(ui);
            });
        },
    );
    section(
        ui,
        "Rating",
        "A score as glyphs filled up to it, fractions included, read as one image.",
        |ui| {
            for (value, size) in [
                (Some(4.3), Size::Sm),
                (Some(2.75), Size::Md),
                (None, Size::Lg),
            ] {
                ui.horizontal(|ui| {
                    let rating = Rating::new(value).size(size);
                    let name = rating.name();
                    ui.add(rating);
                    caption(ui, &name);
                });
            }
            ui.horizontal(|ui| {
                ui.add(
                    Rating::new(Some(3.6))
                        .value_label("3.6 out of 5, 120 reviews")
                        .icon(Glyph::FaceSmile),
                );
                caption(ui, "3.6 out of 5, 120 reviews");
            });
        },
    );
    for (name, response) in responses {
        state.log_pick(name, &response);
    }
}

/// The pin input lab.
pub fn pin_input(ui: &mut Ui, state: &mut SimpleFieldState) {
    let mut responses = Vec::new();
    section(
        ui,
        "Codes",
        "Typing advances, Backspace erases and moves back, the arrows move, a paste fills from the \
         focused cell, Ctrl+A selects the whole code. A finished code commits and completes.",
        |ui| {
            row(ui, |ui| {
                let response = PinInput::new("Verification code", &mut state.pins[0], 6)
                    .separators(&[3])
                    .description("Six digits, read as two groups")
                    .width(340.0)
                    .show(ui);
                responses.push(("Verification code", response));
                let response = PinInput::new("PIN", &mut state.pins[1], 4)
                    .concealed(true)
                    .placeholder("○")
                    .width(240.0)
                    .show(ui);
                responses.push(("PIN", response));
                let response = PinInput::new("Voucher", &mut state.pins[2], 6)
                    .kind(PinInputType::Alphanumeric)
                    .placeholder("·")
                    .size(Size::Sm)
                    .width(280.0)
                    .show(ui);
                responses.push(("Voucher", response));
            });
        },
    );
    section(
        ui,
        "Field behaviour",
        "A partly filled code is invalid; dirty against a committed code with restore; read only \
         and disabled.",
        |ui| {
            row(ui, |ui| {
                let response = PinInput::new("Partial code", &mut state.pins[3], 6)
                    .required(true)
                    .width(320.0)
                    .show(ui);
                responses.push(("Partial", response));
                let response = PinInput::new("Saved code", &mut state.pins[4], 6)
                    .committed("135790")
                    .show_restore_button(true)
                    .size(Size::Lg)
                    .width(420.0)
                    .show(ui);
                responses.push(("Saved", response));
            });
            row(ui, |ui| {
                let _ = PinInput::new("Read-only code", &mut state.pins[5], 4)
                    .read_only(true)
                    .width(240.0)
                    .show(ui);
                let _ = PinInput::new("Disabled code", &mut state.pins[6], 4)
                    .enabled(false)
                    .width(240.0)
                    .show(ui);
            });
        },
    );
    for (name, response) in responses {
        if let Some(code) = &response.committed {
            state.log(format!("{name} committed {code}"));
        }
        if let Some(code) = &response.completed {
            state.log(format!("{name} completed {code}"));
        }
        if response.restored {
            state.log(format!("{name} restored"));
        }
    }
}

/// The masked text field lab.
pub fn masked_text_field(ui: &mut Ui, state: &mut SimpleFieldState) {
    let mut responses = Vec::new();
    section(
        ui,
        "Masks",
        "9 takes a digit, a a letter, A a letter in upper case and * either; other characters are \
         separators, written once a slot after them is filled. The value is the raw characters.",
        |ui| {
            row(ui, |ui| {
                let response =
                    MaskedTextField::new("Phone", &mut state.masked[0], "(999) 999-9999")
                        .description("Ten digits")
                        .width(240.0)
                        .show(ui);
                responses.push(("Phone", response));
                let response = MaskedTextField::new("Plate", &mut state.masked[1], "AAA-9999")
                    .description("Letters become upper case")
                    .width(200.0)
                    .show(ui);
                responses.push(("Plate", response));
                let response = MaskedTextField::new("Postal code", &mut state.masked[2], "A9A 9A9")
                    .size(Size::Sm)
                    .width(180.0)
                    .show(ui);
                responses.push(("Postal code", response));
            });
        },
    );
    section(
        ui,
        "Field behaviour",
        "An incomplete value is invalid; a paste too long for the mask is refused whole; dirty \
         against a committed value with restore; read only and disabled.",
        |ui| {
            row(ui, |ui| {
                let response =
                    MaskedTextField::new("Incomplete", &mut state.masked[3], "(999) 999-9999")
                        .required(true)
                        .width(240.0)
                        .show(ui);
                responses.push(("Incomplete", response));
                let response =
                    MaskedTextField::new("Saved phone", &mut state.masked[4], "(999) 999-9999")
                        .committed("4155550100")
                        .show_restore_button(true)
                        .width(240.0)
                        .show(ui);
                responses.push(("Saved", response));
            });
            row(ui, |ui| {
                let _ =
                    MaskedTextField::new("Read-only phone", &mut state.masked[5], "(999) 999-9999")
                        .read_only(true)
                        .width(240.0)
                        .show(ui);
                let _ =
                    MaskedTextField::new("Disabled phone", &mut state.masked[6], "(999) 999-9999")
                        .enabled(false)
                        .width(240.0)
                        .show(ui);
            });
            for (name, value) in [("Phone", &state.masked[0]), ("Plate", &state.masked[1])] {
                caption(ui, &format!("{name} value: {value:?}"));
            }
        },
    );
    for (name, response) in responses {
        if let Some(raw) = &response.committed {
            state.log(format!("{name} committed {raw:?}"));
        }
        if response.refused {
            state.log(format!("{name} refused a paste"));
        }
    }
}

/// The sample palette: neutral, warm and cool colors in several notations.
const PALETTE: [&str; 10] = [
    "#111827", "#6b7280", "#dc2626", "#ea580c", "#ca8a04", "#16a34a", "#0891b2", "#2563eb",
    "#7c3aed", "#db2777",
];

/// The color swatch lab.
pub fn color_swatch(ui: &mut Ui, state: &mut SimpleFieldState) {
    section(
        ui,
        "Swatches",
        "Each named by its color, or by a given name; a translucent color shows the checkerboard, \
         and text no swatch reads draws an empty one named No color.",
        |ui| {
            for (color, size) in [
                (Some("#336699"), SwatchSize::Xs),
                (Some("rgb(220, 38, 38)"), SwatchSize::Sm),
                (Some("hsl(142, 71%, 45%)"), SwatchSize::Md),
                (Some("#2563eb80"), SwatchSize::Lg),
                (Some("hsb(45, 90%, 95%)"), SwatchSize::Xl),
                (None, SwatchSize::Lg),
                (Some("red"), SwatchSize::Lg),
            ] {
                ui.horizontal(|ui| {
                    let swatch = ColorSwatch::new(color).size(size);
                    let name = swatch.name();
                    ui.add(swatch);
                    caption(ui, &format!("{} – {name}", color.unwrap_or("nothing")));
                });
            }
        },
    );
    let mut picks = Vec::new();
    section(
        ui,
        "Swatch pickers",
        "One tab stop; the arrows move between swatches past disabled ones, Enter, Space or a \
         press picks. Every item of the picked color shows as picked, whatever its spelling.",
        |ui| {
            row(ui, |ui| {
                column(ui, 280.0, |ui| {
                    caption(ui, "Grid");
                    let mut picker =
                        ColorSwatchPicker::new(&mut state.swatches[0]).label("Accent color");
                    for color in PALETTE {
                        picker = picker.item(SwatchItem::new(color));
                    }
                    let response = picker
                        .item(SwatchItem::new("#000000").disabled(true))
                        .item(SwatchItem::new("rgb(37, 99, 235)").color_name("Ocean"))
                        .show(ui);
                    picks.push(("Accent color", response.picked));
                });
                column(ui, 120.0, |ui| {
                    caption(ui, "Stack, large");
                    let response = ColorSwatchPicker::new(&mut state.swatches[1])
                        .label("Status color")
                        .layout(SwatchLayout::Stack)
                        .size(SwatchSize::Lg)
                        .item(SwatchItem::new("#16a34a").color_name("Done"))
                        .item(SwatchItem::new("#ca8a04").color_name("Waiting"))
                        .item(SwatchItem::new("#dc2626").color_name("Blocked"))
                        .show(ui);
                    picks.push(("Status color", response.picked));
                });
                column(ui, 200.0, |ui| {
                    caption(ui, "Small, disabled");
                    let mut picker = ColorSwatchPicker::new(&mut state.swatches[2])
                        .label("Disabled colors")
                        .size(SwatchSize::Sm)
                        .enabled(false);
                    for color in &PALETTE[..6] {
                        picker = picker.item(SwatchItem::new(*color));
                    }
                    let _ = picker.show(ui);
                });
            });
        },
    );
    section(
        ui,
        "Swatch buttons",
        "An icon button over a bar of the color it applies; the color names the button's \
         description.",
        |ui| {
            ui.horizontal(|ui| {
                let accent = state.swatches[0].clone();
                ui.add(ColorSwatchButton::new(Glyph::Bold, "Text color").color(accent.as_deref()));
                ui.add(
                    ColorSwatchButton::new(Glyph::PencilSquare, "Fill color")
                        .color(Some("#fde047"))
                        .variant(Variant::Secondary),
                );
                ui.add(ColorSwatchButton::new(Glyph::Bold, "No color").color(None));
                ui.add(
                    ColorSwatchButton::new(Glyph::Bold, "Small text color")
                        .color(Some("#dc2626"))
                        .size(Size::Sm),
                );
                ui.add(
                    ColorSwatchButton::new(Glyph::Bold, "Disabled color")
                        .color(Some("#16a34a"))
                        .enabled(false),
                );
            });
        },
    );
    for (name, picked) in picks {
        if let Some(color) = picked {
            state.log(format!("{name} picked {color}"));
        }
    }
}

/// The grid size picker lab.
pub fn grid_size_picker(ui: &mut Ui, state: &mut SimpleFieldState) {
    let mut chosen = None;
    section(
        ui,
        "Table size",
        "Hover or focus a cell to preview; the grid grows one past the preview up to its maximum. \
         The arrows, Home and End move; Ctrl with Home or End reaches the corners.",
        |ui| {
            row(ui, |ui| {
                column(ui, 260.0, |ui| {
                    caption(ui, "Up to 10 by 10");
                    chosen = GridSizePicker::new().show(ui).selected.or(chosen);
                });
                column(ui, 260.0, |ui| {
                    caption(ui, "Up to 6 by 8, showing 3 by 3");
                    chosen = GridSizePicker::new()
                        .label("Small table size")
                        .max(6, 8)
                        .min(3, 3)
                        .show(ui)
                        .selected
                        .or(chosen);
                });
                column(ui, 200.0, |ui| {
                    caption(ui, "Disabled");
                    let _ = GridSizePicker::new()
                        .label("Disabled table size")
                        .enabled(false)
                        .show(ui);
                });
            });
            let text = state.table.map_or_else(
                || "No table chosen yet".to_owned(),
                |size| format!("Chose {} by {}", size.rows, size.columns),
            );
            caption(ui, &text);
        },
    );
    if let Some(size) = chosen {
        state.table = Some(size);
        state.log(format!("Chose {} × {}", size.rows, size.columns));
    }
}
