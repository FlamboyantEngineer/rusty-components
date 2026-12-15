//! Labs of the card and the card grid.

use std::collections::BTreeSet;

use egui::{Slider, Ui};
use rusty_components::{
    Badge, Button, Card, CardDensity, CardGrid, CardGridItem, CardVariant, PresentationStep,
    PresentationSteps, ProgressBar, SelectionMode, Size, Switch, Tone, Variant,
};

use crate::section::{row, section};

/// What the card labs keep between frames.
#[derive(Debug)]
pub struct CardState {
    events: Vec<String>,
    expanded: bool,
    loading: bool,
    width: f32,
    picked: BTreeSet<String>,
}

impl Default for CardState {
    fn default() -> Self {
        Self {
            events: Vec::new(),
            expanded: false,
            loading: true,
            width: 420.0,
            picked: BTreeSet::new(),
        }
    }
}

impl CardState {
    /// What the samples reported.
    pub fn events(&self) -> impl Iterator<Item = &String> {
        self.events.iter()
    }

    fn log(&mut self, event: impl Into<String>) {
        self.events.push(event.into());
        if self.events.len() > 40 {
            self.events.remove(0);
        }
    }
}

const BEDS: [(&str, &str, &str); 6] = [
    ("north", "North bed", "Leeks and onions"),
    ("south", "South bed", "Tomatoes under glass"),
    ("east", "East bed", "Beans on canes"),
    ("west", "West bed", "Squash and maize"),
    ("herbs", "Herb spiral", "Thyme, sage, rosemary"),
    ("fruit", "Fruit cage", "Currants and gooseberries"),
];

/// The card lab.
pub fn card(ui: &mut Ui, state: &mut CardState) {
    section(
        ui,
        "Parts",
        "Header with a title, description and actions; body; footer.",
        |ui| {
            ui.columns(2, |columns| {
                Card::new("parts")
                    .title("Orchard row 4")
                    .description("Twelve plum trees along the south wall")
                    .actions(|ui| {
                        ui.add(Button::new("Water").size(Size::Sm));
                        ui.add(
                            Button::new("Prune")
                                .size(Size::Sm)
                                .variant(Variant::Outline),
                        );
                    })
                    .footer(|ui| {
                        ui.label("Updated Monday");
                    })
                    .show(&mut columns[0], |ui| {
                        ui.label("Last pruned in March. Next feed due in two weeks.");
                    });
                let response = Card::new("action")
                    .title("Seed catalogue")
                    .description("Press anywhere on the card to open it")
                    .action()
                    .interactive(true)
                    .show(&mut columns[1], |ui| {
                        ui.label("Two hundred varieties, sorted by sowing month.");
                    });
                if response.activated {
                    state.log("card: opened the seed catalogue");
                }
            });
        },
    );
    section(
        ui,
        "Variants, sizes and densities",
        "Default and panel; md and sm; one interior padding.",
        |ui| {
            ui.columns(3, |columns| {
                Card::new("panel")
                    .title("Panel")
                    .description("A chrome region")
                    .variant(CardVariant::Panel)
                    .show(&mut columns[0], |ui| {
                        ui.label("Muted surface.");
                    });
                Card::new("small")
                    .title("Small card")
                    .description("Smaller insets")
                    .size(Size::Sm)
                    .selected(true)
                    .show(&mut columns[1], |ui| {
                        ui.label("Selected edge.");
                    });
                Card::new("compact")
                    .title("Compact density")
                    .density(CardDensity::Compact)
                    .footer(|ui| {
                        ui.label("8 px interior");
                    })
                    .show(&mut columns[2], |ui| {
                        ui.label("No borders between parts.");
                    });
            });
        },
    );
    section(
        ui,
        "Collapse and loading",
        "The toggle hides the body and shows the summary.",
        |ui| {
            row(ui, |ui| {
                ui.add(Switch::new(&mut state.loading, "Loading"));
            });
            ui.columns(2, |columns| {
                let response = Card::new("collapse")
                    .title("Harvest")
                    .leading(|ui| {
                        ui.add(Badge::new("Active").tone(Tone::Success));
                    })
                    .description("Plums and damsons")
                    .meta("Started Monday")
                    .collapsible(true)
                    .expanded(state.expanded)
                    .summary(|ui| {
                        ui.add(ProgressBar::new(0.4).label("Harvest"));
                    })
                    .show(&mut columns[0], |ui| {
                        ui.label("Forty crates picked of a hundred.");
                    });
                if let Some(expanded) = response.expand_requested {
                    state.expanded = expanded;
                    state.log(format!("card: expanded {expanded}"));
                }
                Card::new("loading")
                    .title("Weather")
                    .description("Next seven days")
                    .loading(state.loading)
                    .show(&mut columns[1], |ui| {
                        ui.label("Dry until Thursday, then showers.");
                    });
            });
        },
    );
    section(
        ui,
        "Adaptive presentations",
        "Below 360 px a card goes compact, below 200 px minimal; More shows what moved. The first follows the slider.",
        |ui| {
            row(ui, |ui| {
                ui.add(Slider::new(&mut state.width, 120.0..=520.0).text("Width"));
            });
            let widths = [state.width, 280.0, 160.0];
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                for (index, width) in widths.into_iter().enumerate() {
                    ui.allocate_ui(egui::vec2(width, 0.0), |ui| {
                        ui.set_width(width);
                        adaptive_card(ui, index);
                    });
                }
            });
        },
    );
}

/// The adaptive sample, keyed by `index`.
fn adaptive_card(ui: &mut Ui, index: usize) {
    Card::new(("adaptive", index))
        .title("Orchard row 4")
        .abbreviation("R4")
        .leading(|ui| {
            ui.add(Badge::new("Active").tone(Tone::Success));
        })
        .description("Twelve plum trees along the south wall")
        .meta("Updated Monday")
        .actions(|ui| {
            ui.add(Button::new("Water").size(Size::Sm));
        })
        .collapsible(true)
        .summary(|ui| {
            ui.add(ProgressBar::new(0.4).label("Harvest"));
        })
        .presentation_steps(PresentationSteps {
            compact: Some(PresentationStep::width(360.0)),
            minimal: Some(PresentationStep::width(200.0)),
        })
        .show(ui, |ui| {
            ui.label("Notes about the row.");
        });
}

/// The card grid lab.
pub fn card_grid(ui: &mut Ui, state: &mut CardState) {
    section(
        ui,
        "Selectable grid",
        "Arrow keys move in two dimensions; Space or the checkbox selects; a press opens while none is selected.",
        |ui| {
            let items: Vec<CardGridItem> = BEDS
                .iter()
                .map(|(key, title, _)| CardGridItem::new(*key, *title))
                .collect();
            let response = CardGrid::new("beds")
                .label("Beds")
                .selection_mode(SelectionMode::Multiple)
                .actions(true)
                .min_item_width(220.0)
                .show(ui, &items, &mut state.picked, |ui, item, slot| {
                    let (_, title, description) = BEDS
                        .iter()
                        .find(|(key, _, _)| *key == item.key())
                        .copied()
                        .unwrap_or_default();
                    let mut card = Card::new(item.key())
                        .title(title)
                        .description(description)
                        .selected(slot.selected);
                    if let Some(selection) = slot.selection {
                        card = card.grid_selection(selection);
                    }
                    card.show(ui, |ui| {
                        ui.label("Six rows");
                    });
                });
            if let Some(key) = response.action {
                state.log(format!("card grid: opened {key}"));
            }
            if response.selection_changed {
                let keys: Vec<&str> = state.picked.iter().map(String::as_str).collect();
                state.log(format!("card grid: selected {}", keys.join(", ")));
            }
        },
    );
}
