//! The arranging collection labs: transfer lists, facet lists, relation columns and step list
//! editors.

use egui::Ui;
use rusty_components::{FacetList, FacetOption, Glyph, TransferItem, TransferList};

use crate::section::{caption, section};

/// What the arranging samples keep between frames.
#[derive(Debug)]
pub struct ArrangeState {
    events: Vec<String>,
    columns: Vec<String>,
    toppings: Vec<String>,
    long: Vec<String>,
    locked: Vec<String>,
    status: Vec<String>,
    cities: Vec<String>,
    colors: Vec<String>,
}

impl Default for ArrangeState {
    fn default() -> Self {
        Self {
            events: Vec::new(),
            columns: vec!["name".to_owned(), "status".to_owned()],
            toppings: vec!["basil".to_owned()],
            long: Vec::new(),
            locked: vec!["b".to_owned()],
            status: vec!["open".to_owned()],
            cities: vec!["city-3".to_owned()],
            colors: Vec::new(),
        }
    }
}

impl ArrangeState {
    /// The events the samples reported, newest last.
    pub fn events(&self) -> &[String] {
        &self.events
    }
}

fn column_items() -> Vec<TransferItem> {
    [
        ("name", "Name", "Text", Glyph::Document),
        ("status", "Status", "Choice", Glyph::Check),
        ("owner", "Owner", "Person", Glyph::Users),
        ("created", "Created", "Date", Glyph::Calendar),
        ("updated", "Updated", "Date", Glyph::Calendar),
        ("size", "Size", "Number", Glyph::Hashtag),
        ("tags", "Tags", "Labels", Glyph::ListBullet),
        ("notes", "Notes", "Long text", Glyph::Document),
    ]
    .into_iter()
    .map(|(id, label, kind, glyph)| TransferItem::new(id, label).description(kind).glyph(glyph))
    .collect()
}

fn topping_items() -> Vec<TransferItem> {
    [
        "Basil",
        "Crème fraîche",
        "Jalapeño",
        "Olives",
        "Pineapple",
        "Rocket",
        "Sun-dried tomato",
    ]
    .into_iter()
    .map(|label| TransferItem::new(label.to_lowercase(), label))
    .collect()
}

/// Transfer lists: columns with reordering, accent-blind filtering, many items, disabled.
pub fn transfer_list(ui: &mut Ui, state: &mut ArrangeState) {
    let events = &mut state.events;
    section(
        ui,
        "Choose and order columns",
        "Select rows (Shift and Ctrl extend), then move them with the buttons, a double click or Enter. Reorder the chosen side by dragging or with Move up and Move down.",
        |ui| {
            let items = column_items();
            let response = TransferList::new("columns", "Columns", &items)
                .available_label("Hidden")
                .chosen_label("Shown")
                .disabled_keys(["notes"])
                .reordering(true)
                .show(ui, &mut state.columns);
            if response.changed {
                events.push(format!("Columns: {}", state.columns.join(", ")));
            }
            if let Some((count, from)) = response.transferred {
                events.push(format!("Moved {count} from {from:?}"));
            }
        },
    );
    section(
        ui,
        "Filtering ignores case and accents",
        "Type \"creme\" or \"jalapeno\" in either filter.",
        |ui| {
            let items = topping_items();
            let _ = TransferList::new("toppings", "Toppings", &items).show(ui, &mut state.toppings);
        },
    );
    section(
        ui,
        "Many items",
        "Five hundred items: each side draws only the rows in view; Ctrl+A selects every shown row.",
        |ui| {
            let items: Vec<TransferItem> = (1..=500)
                .map(|n| TransferItem::new(format!("item-{n}"), format!("Item {n}")))
                .collect();
            let _ = TransferList::new("long", "Items", &items).show(ui, &mut state.long);
        },
    );
    section(
        ui,
        "Disabled",
        "Every row, filter and button is locked.",
        |ui| {
            let items: Vec<TransferItem> = ["Alpha", "Beta", "Gamma"]
                .into_iter()
                .map(|label| TransferItem::new(label[..1].to_lowercase(), label))
                .collect();
            let _ = TransferList::new("locked", "Locked", &items)
                .enabled(false)
                .show(ui, &mut state.locked);
            caption(ui, "The value stays as it was.");
        },
    );
}

const CITY_NAMES: [&str; 12] = [
    "Ålesund",
    "Bergen",
    "Córdoba",
    "Dresden",
    "Évora",
    "Florence",
    "Göteborg",
    "Helsinki",
    "Innsbruck",
    "Jönköping",
    "Kraków",
    "Lisbon",
];

fn city_options() -> Vec<FacetOption> {
    (0..240)
        .map(|index| {
            let name = CITY_NAMES[index % CITY_NAMES.len()];
            let round = index / CITY_NAMES.len();
            let label = if round == 0 {
                name.to_owned()
            } else {
                format!("{name} {}", round + 1)
            };
            let count = 4800 / (index as u64 + 1) + 3;
            FacetOption::new(format!("city-{index}"), label).count(count)
        })
        .collect()
}

/// Facet lists: counts, a fold past the limit, search past ten values, selected first.
pub fn facet_list(ui: &mut Ui, state: &mut ArrangeState) {
    let events = &mut state.events;
    section(
        ui,
        "Values with counts",
        "Each checkbox is named with its count; Archived is disabled.",
        |ui| {
            ui.set_width(ui.available_width().min(260.0));
            let options = vec![
                FacetOption::new("open", "Open").count(1284),
                FacetOption::new("review", "In review").count(96),
                FacetOption::new("done", "Done").count(5402),
                FacetOption::new("archived", "Archived")
                    .count(0)
                    .disabled(true),
            ];
            let response = FacetList::new("status", "Status", &options).show(ui, &mut state.status);
            if response.changed {
                events.push(format!("Status: {}", state.status.join(", ")));
            }
        },
    );
    section(
        ui,
        "Search, fold and selected first",
        "240 cities: a search field (try \"gote\" or \"evora\"), five shown, Show more reveals a page at a time, ticked values first while focus stays in the list.",
        |ui| {
            ui.set_width(ui.available_width().min(260.0));
            let options = city_options();
            let response = FacetList::new("cities", "City", &options)
                .selected_first(true)
                .show(ui, &mut state.cities);
            if response.changed {
                events.push(format!("Cities: {}", state.cities.join(", ")));
            }
        },
    );
    section(
        ui,
        "Without counts",
        "Seven colors, folded at three.",
        |ui| {
            ui.set_width(ui.available_width().min(260.0));
            let options: Vec<FacetOption> = [
                "Red", "Orange", "Yellow", "Green", "Blue", "Indigo", "Violet",
            ]
            .into_iter()
            .map(|label| FacetOption::new(label.to_lowercase(), label))
            .collect();
            let _ = FacetList::new("colors", "Color", &options)
                .limit(3)
                .show(ui, &mut state.colors);
            caption(ui, &format!("Ticked: {}", state.colors.join(", ")));
        },
    );
}
