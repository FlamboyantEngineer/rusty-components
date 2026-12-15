//! The arranging collection labs: transfer lists, facet lists, relation columns and step list
//! editors.

use egui::Ui;
use rusty_components::{Glyph, TransferItem, TransferList};

use crate::section::{caption, section};

/// What the arranging samples keep between frames.
#[derive(Debug)]
pub struct ArrangeState {
    events: Vec<String>,
    columns: Vec<String>,
    toppings: Vec<String>,
    long: Vec<String>,
    locked: Vec<String>,
}

impl Default for ArrangeState {
    fn default() -> Self {
        Self {
            events: Vec::new(),
            columns: vec!["name".to_owned(), "status".to_owned()],
            toppings: vec!["basil".to_owned()],
            long: Vec::new(),
            locked: vec!["b".to_owned()],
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
