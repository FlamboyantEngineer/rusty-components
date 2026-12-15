//! The picker labs: combobox and combobox field.

use egui::Ui;
use rusty_components::{
    Combobox, ComboboxField, ComboboxVariant, Glyph, MenuTrigger, PickerEntry, PickerOption,
    PickerSection, Size, Switch, ValidationMode,
};

use crate::section::{caption, section};

/// A row of controls aligned at their tops, wrapping when narrow.
fn row(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    let layout = egui::Layout::left_to_right(egui::Align::Min).with_main_wrap(true);
    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 0.0), layout, |ui| {
        ui.spacing_mut().item_spacing = egui::vec2(16.0, 12.0);
        content(ui);
    });
}

/// A captioned column of `width` inside a row.
fn column(ui: &mut Ui, width: f32, title: &str, content: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, 0.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
            caption(ui, title);
            content(ui);
        },
    );
}

/// What the picker samples keep between frames.
#[derive(Debug)]
pub struct PickerState {
    events: Vec<String>,
    singles: [Option<String>; 12],
    multiples: [Vec<String>; 3],
    fruits: Vec<PickerOption>,
    field: Option<String>,
    field_tags: Vec<String>,
    open_on_focus: bool,
}

impl Default for PickerState {
    fn default() -> Self {
        let mut singles: [Option<String>; 12] = Default::default();
        singles[1] = Some("pear".to_owned());
        singles[4] = Some("plum".to_owned());
        singles[5] = Some("fig".to_owned());
        Self {
            events: Vec::new(),
            singles,
            multiples: [
                vec!["apple".to_owned(), "kiwi".to_owned()],
                vec!["tomato".to_owned(), "basil".to_owned(), "pepper".to_owned()],
                vec!["fig".to_owned()],
            ],
            fruits: fruits(),
            field: None,
            field_tags: vec!["plum".to_owned()],
            open_on_focus: false,
        }
    }
}

impl PickerState {
    fn log(&mut self, event: String) {
        self.events.push(event);
        if self.events.len() > 6 {
            self.events.remove(0);
        }
    }
}

fn fruits() -> Vec<PickerOption> {
    [
        ("apple", "Apple"),
        ("apricot", "Apricot"),
        ("banana", "Banana"),
        ("cherry", "Cherry"),
        ("fig", "Fig"),
        ("grape", "Grape"),
        ("kiwi", "Kiwi"),
        ("lemon", "Lemon"),
        ("mango", "Mango"),
        ("pear", "Pear"),
        ("plum", "Plum"),
    ]
    .into_iter()
    .map(|(id, label)| PickerOption::new(id, label))
    .collect()
}

fn garden() -> Vec<PickerEntry> {
    vec![
        PickerSection::new(
            "fruit",
            [
                PickerOption::new("fig", "Fig").description("Two crops a year"),
                PickerOption::new("plum", "Plum").description("Wants a sunny wall"),
                PickerOption::new("quince", "Quince").disabled(true),
            ],
        )
        .label("Fruit trees")
        .into(),
        PickerSection::new(
            "herbs",
            [
                PickerOption::new("basil", "Basil").icon(Glyph::Sparkles),
                PickerOption::new("mint", "Mint").icon(Glyph::Sun),
                PickerOption::new("thyme", "Thyme").icon(Glyph::Star),
            ],
        )
        .label("Herbs")
        .into(),
        PickerSection::new(
            "vegetables",
            [
                PickerOption::new("pepper", "Pepper"),
                PickerOption::new("tomato", "Tomato"),
            ],
        )
        .label("Vegetables")
        .into(),
    ]
}

fn report(state: &mut PickerState, name: &str, response: &rusty_components::ComboboxResponse) {
    if let Some(reason) = response.changed {
        let value = response.value.join(", ");
        state.log(format!("{name}: value {value:?} ({reason:?})"));
    }
    if let Some((open, reason)) = response.open_changed {
        state.log(format!("{name}: open {open} ({reason:?})"));
    }
    if let Some(text) = &response.created {
        state.log(format!("{name}: add {text:?}"));
    }
}

/// The combobox lab.
pub fn combobox(ui: &mut Ui, state: &mut PickerState) {
    section(
        ui,
        "Variants and sizes",
        "A plain combobox and the search variant, then the four sizes. Type to filter, use the arrow keys and Enter, or open the list with its button.",
        |ui| {
            row(ui, |ui| {
                column(ui, 240.0, "default", |ui| {
                    let response = Combobox::single("plain", &mut state.singles[0])
                        .label("Fruit")
                        .placeholder("Pick a fruit")
                        .default_items(state.fruits.clone())
                        .show(ui);
                    report(state, "default", &response);
                });
                column(ui, 240.0, "search", |ui| {
                    let response = Combobox::single("search", &mut state.singles[1])
                        .label("Find a fruit")
                        .variant(ComboboxVariant::Search)
                        .default_items(state.fruits.clone())
                        .show(ui);
                    report(state, "search", &response);
                });
            });
            row(ui, |ui| {
                for (index, size) in [Size::Xs, Size::Sm, Size::Md, Size::Lg]
                    .into_iter()
                    .enumerate()
                {
                    column(ui, 200.0, &format!("{size:?}").to_lowercase(), |ui| {
                        Combobox::single(("size", index), &mut state.singles[6 + index])
                            .label("Fruit")
                            .size(size)
                            .width(200.0)
                            .placeholder("Fruit")
                            .default_items(state.fruits.clone())
                            .show(ui);
                    });
                }
            });
        },
    );
    section(
        ui,
        "States",
        "Disabled, read-only, invalid and loading.",
        |ui| {
            row(ui, |ui| {
                column(ui, 200.0, "disabled", |ui| {
                    Combobox::single("disabled", &mut state.singles[2])
                        .label("Fruit")
                        .width(200.0)
                        .placeholder("Pick a fruit")
                        .enabled(false)
                        .default_items(state.fruits.clone())
                        .show(ui);
                });
                column(ui, 200.0, "read-only", |ui| {
                    Combobox::single("read-only", &mut state.singles[4])
                        .label("Fruit")
                        .width(200.0)
                        .read_only(true)
                        .default_items(state.fruits.clone())
                        .show(ui);
                });
                column(ui, 200.0, "invalid", |ui| {
                    Combobox::single("invalid", &mut state.singles[3])
                        .label("Fruit")
                        .width(200.0)
                        .placeholder("Pick a fruit")
                        .invalid(true)
                        .default_items(state.fruits.clone())
                        .show(ui);
                });
                column(ui, 200.0, "loading", |ui| {
                    Combobox::single("loading", &mut state.singles[5])
                        .label("Fruit")
                        .width(200.0)
                        .loading(true)
                        .items(Vec::<PickerEntry>::new())
                        .known_options([PickerOption::new("fig", "Fig")])
                        .show(ui);
                });
            });
        },
    );
    section(
        ui,
        "Sections, descriptions and icons",
        "Options in headed sections, with descriptions, icons and a disabled option; typed terms are marked in the labels.",
        |ui| {
            row(ui, |ui| {
                column(ui, 260.0, "sections", |ui| {
                    ui.add(Switch::new(&mut state.open_on_focus, "Open on focus"));
                    let trigger = if state.open_on_focus {
                        MenuTrigger::Focus
                    } else {
                        MenuTrigger::Input
                    };
                    let response = Combobox::single("garden", &mut state.singles[10])
                        .label("Plant")
                        .width(260.0)
                        .placeholder("Search the garden")
                        .menu_trigger(trigger)
                        .highlight_matches(true)
                        .default_items(garden())
                        .show(ui);
                    report(state, "garden", &response);
                });
            });
        },
    );
    section(
        ui,
        "Several values",
        "Picked options become chips before the input; picking toggles an option and keeps the list open. Remove a chip with its button, or Delete on it.",
        |ui| {
            row(ui, |ui| {
                column(ui, 300.0, "multiple", |ui| {
                    let response = Combobox::multiple("tags", &mut state.multiples[0])
                        .label("Fruit")
                        .width(300.0)
                        .placeholder("Add fruit")
                        .default_items(state.fruits.clone())
                        .show(ui);
                    report(state, "multiple", &response);
                });
                column(ui, 300.0, "with icons", |ui| {
                    Combobox::multiple("garden-tags", &mut state.multiples[1])
                        .label("Plants")
                        .width(300.0)
                        .default_items(garden())
                        .show(ui);
                });
                column(ui, 200.0, "read-only", |ui| {
                    Combobox::multiple("read-only-tags", &mut state.multiples[2])
                        .label("Fruit")
                        .width(200.0)
                        .read_only(true)
                        .default_items(state.fruits.clone())
                        .show(ui);
                });
            });
        },
    );
    section(
        ui,
        "Typing",
        "Adding the typed text as an option, highlighting the first match, and completing inline: type \"ma\" to see \"mango\" completed.",
        |ui| {
            row(ui, |ui| {
                column(ui, 240.0, "add an option", |ui| {
                    let response = Combobox::single("create", &mut state.singles[11])
                        .label("Fruit")
                        .placeholder("Type a new fruit")
                        .allows_create(true)
                        .auto_highlight(true)
                        .default_items(state.fruits.clone())
                        .show(ui);
                    report(state, "create", &response);
                    if let Some(text) = response.created {
                        let id = text.to_lowercase();
                        state.fruits.push(PickerOption::new(id.clone(), text));
                        state.singles[11] = Some(id);
                    }
                });
                column(ui, 240.0, "inline completion", |ui| {
                    Combobox::single("inline", &mut state.singles[9])
                        .label("Fruit")
                        .completes_inline(true)
                        .default_items(state.fruits.clone())
                        .show(ui);
                });
            });
        },
    );
    if !state.events.is_empty() {
        caption(ui, &state.events.join("\n"));
    }
}

/// The combobox field lab.
pub fn combobox_field(ui: &mut Ui, state: &mut PickerState) {
    section(
        ui,
        "Field",
        "A label, a description and validation around the combobox: the required field reports once you leave it empty; the second marks itself dirty once its value changes.",
        |ui| {
            row(ui, |ui| {
                ComboboxField::new(
                    "Favourite fruit",
                    Combobox::single("field-fruit", &mut state.field)
                        .placeholder("Pick a fruit")
                        .default_items(state.fruits.clone()),
                )
                .description("Shown on your card.")
                .required(true)
                .validation_mode(ValidationMode::Blur)
                .show(ui);
                ComboboxField::new(
                    "Orchard",
                    Combobox::multiple("field-tags", &mut state.field_tags)
                        .default_items(state.fruits.clone()),
                )
                .description("The trees to plant this year.")
                .show(ui);
            });
        },
    );
}
