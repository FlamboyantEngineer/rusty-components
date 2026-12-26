//! The arranging collection labs: transfer lists, facet lists, relation columns and step list
//! editors.

use egui::Ui;
use rusty_components::{
    EditorStep, FacetList, FacetOption, Glyph, RelationColumns, RelationDirection, RelationItem,
    RelationPath, StepColumn, StepListEditor, TransferItem, TransferList,
};

use crate::section::{caption, cycled, log, section};

/// What the arranging samples keep between frames.
#[derive(Debug)]
pub struct ArrangeState {
    columns: Vec<String>,
    toppings: Vec<String>,
    long: Vec<String>,
    long_items: Vec<TransferItem>,
    locked: Vec<String>,
    status: Vec<String>,
    cities: Vec<String>,
    colors: Vec<String>,
    relation_start: String,
    relation_path: RelationPath,
    steps: Vec<EditorStep>,
    saved_steps: Vec<EditorStep>,
    empty_steps: Vec<EditorStep>,
}

impl Default for ArrangeState {
    fn default() -> Self {
        Self {
            columns: vec!["name".to_owned(), "status".to_owned()],
            toppings: vec!["basil".to_owned()],
            long: Vec::new(),
            long_items: (1..=500)
                .map(|n| TransferItem::new(format!("item-{n}"), format!("Item {n}")))
                .collect(),
            locked: vec!["b".to_owned()],
            status: vec!["open".to_owned()],
            cities: vec!["city-3".to_owned()],
            colors: Vec::new(),
            relation_start: "part-2".to_owned(),
            steps: sample_steps(),
            saved_steps: sample_steps(),
            empty_steps: Vec::new(),
            relation_path: RelationPath {
                upstream: vec!["need-2".to_owned()],
                downstream: vec!["check-3".to_owned()],
            },
        }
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
                log(ui, format!("Columns: {}", state.columns.join(", ")));
            }
            if let Some((count, from)) = response.transferred {
                log(ui, format!("Moved {count} from {from:?}"));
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
            let _ = TransferList::new("long", "Items", &state.long_items).show(ui, &mut state.long);
        },
    );
    section(
        ui,
        "Disabled",
        "Every row, filter and button is locked.",
        |ui| {
            let items: Vec<TransferItem> = ["Alpha", "Beta", "Gamma"]
                .into_iter()
                .map(|label| {
                    TransferItem::new(label.get(..1).unwrap_or_default().to_lowercase(), label)
                })
                .collect();
            let _ = TransferList::new("locked", "Locked", &items)
                .enabled(false)
                .show(ui, &mut state.locked);
            caption(ui, "The value stays as it was.");
        },
    );
    section(
        ui,
        "Read-only",
        "Both sides scroll, filter and take focus; nothing is selected or moved.",
        |ui| {
            let items = topping_items();
            let _ = TransferList::new("read", "Read only", &items)
                .read_only(true)
                .reordering(true)
                .show(ui, &mut state.toppings);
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
            let name = *cycled(&CITY_NAMES, index);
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

/// Keeps a facet sample as narrow as a side panel.
fn narrow(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    let width = ui.available_width().min(260.0);
    ui.vertical(|ui| {
        ui.set_width(width);
        content(ui);
    });
}

/// Facet lists: counts, a fold past the limit, search past ten values, selected first.
pub fn facet_list(ui: &mut Ui, state: &mut ArrangeState) {
    section(
        ui,
        "Values with counts",
        "Each checkbox is named with its count; Archived is disabled.",
        |ui| {
            narrow(ui, |ui| {
                let options = vec![
                    FacetOption::new("open", "Open").count(1284),
                    FacetOption::new("review", "In review").count(96),
                    FacetOption::new("done", "Done").count(5402),
                    FacetOption::new("archived", "Archived")
                        .count(0)
                        .disabled(true),
                ];
                let response =
                    FacetList::new("status", "Status", &options).show(ui, &mut state.status);
                if response.changed {
                    log(ui, format!("Status: {}", state.status.join(", ")));
                }
            });
        },
    );
    section(
        ui,
        "Search, fold and selected first",
        "240 cities: a search field (try \"gote\" or \"evora\"), five shown, Show more reveals a page at a time, ticked values first while focus stays in the list.",
        |ui| {
            narrow(ui, |ui| {
                let options = city_options();
                let response = FacetList::new("cities", "City", &options)
                    .selected_first(true)
                    .show(ui, &mut state.cities);
                if response.changed {
                    log(ui, format!("Cities: {}", state.cities.join(", ")));
                }
            });
        },
    );
    section(
        ui,
        "Without counts",
        "Seven colors, folded at three.",
        |ui| {
            narrow(ui, |ui| {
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
            });
        },
    );
}

/// A small walk of plain steps: goals lead to needs, needs to parts, parts to checks.
const RELATIONS: [(&str, &str); 14] = [
    ("goal-1", "need-1"),
    ("goal-1", "need-2"),
    ("goal-2", "need-2"),
    ("goal-2", "need-3"),
    ("need-1", "part-1"),
    ("need-2", "part-2"),
    ("need-2", "part-3"),
    ("need-3", "part-3"),
    ("part-1", "check-1"),
    ("part-2", "check-2"),
    ("part-2", "check-3"),
    ("part-3", "check-4"),
    ("check-3", "report-1"),
    ("check-4", "report-1"),
];

fn relation_item(id: &str) -> RelationItem {
    let (kind, number) = id.split_once('-').unwrap_or((id, ""));
    let mut text = kind.to_owned();
    if let Some(first) = text.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    RelationItem::new(id, format!("{text} {number}"))
}

fn related(item: &RelationItem, direction: RelationDirection) -> Vec<RelationItem> {
    RELATIONS
        .iter()
        .filter_map(|(from, to)| match direction {
            RelationDirection::Upstream if *to == item.id => Some(relation_item(from)),
            RelationDirection::Downstream if *from == item.id => Some(relation_item(to)),
            RelationDirection::Upstream | RelationDirection::Downstream => None,
        })
        .collect()
}

/// Relation columns: walk upstream and downstream from an item.
pub fn relation_columns(ui: &mut Ui, state: &mut ArrangeState) {
    section(
        ui,
        "Walk relations",
        "Choose an item in a side column to open its own related items further along; arrow keys move within and between columns, Enter starts the walk again from an item, and the trail cuts the chain back.",
        |ui| {
            let item = relation_item(&state.relation_start);
            let response = RelationColumns::new("walk", "Relations", &item).show(
                ui,
                &mut state.relation_path,
                related,
            );
            if response.path_changed {
                log(
                    ui,
                    format!(
                        "Path: up {} / down {}",
                        state.relation_path.upstream.join(", "),
                        state.relation_path.downstream.join(", ")
                    ),
                );
            }
            if let Some(key) = response.action {
                log(ui, format!("Start from {key}"));
                state.relation_start = key;
                state.relation_path = RelationPath::default();
            }
        },
    );
}

fn sample_steps() -> Vec<EditorStep> {
    [
        ("a", "Open the settings page", "", "The settings page shows"),
        (
            "b",
            "Type a new display name",
            "Robin",
            "The name field reads Robin",
        ),
        ("c", "Press Save", "", "A saved message appears"),
    ]
    .into_iter()
    .map(|(id, action, data, expected)| {
        EditorStep::new(id)
            .value("action", action)
            .value("data", data)
            .value("expected", expected)
    })
    .collect()
}

fn step_columns() -> Vec<StepColumn> {
    vec![
        StepColumn::new("action", "Action").placeholder("What to do"),
        StepColumn::new("data", "Input data").placeholder("Optional"),
        StepColumn::new("expected", "Expected result").placeholder("What should happen"),
    ]
}

/// Step list editors: editing with dirty marks, read-only, empty.
pub fn step_list_editor(ui: &mut Ui, state: &mut ArrangeState) {
    let columns = step_columns();
    section(
        ui,
        "Edit steps",
        "Type in any field; menus insert, duplicate, move and delete; drag a handle or press Alt+Up and Alt+Down on it. Steps that differ from the saved ones are outlined.",
        |ui| {
            let response = StepListEditor::new("steps", &columns)
                .label("Procedure")
                .committed(&state.saved_steps)
                .show(ui, &mut state.steps);
            if response.changed {
                let ids: Vec<&str> = state.steps.iter().map(|step| step.id.as_str()).collect();
                log(ui, format!("Steps: {}", ids.join(", ")));
            }
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        response.dirty,
                        rusty_components::Button::new("Save").size(rusty_components::Size::Sm),
                    )
                    .clicked()
                {
                    state.saved_steps.clone_from(&state.steps);
                    log(ui, "Saved");
                }
                caption(
                    ui,
                    if response.dirty {
                        "Unsaved changes"
                    } else {
                        "Saved"
                    },
                );
            });
        },
    );
    section(ui, "Read-only", "No handles, menus or add button.", |ui| {
        let mut steps = sample_steps();
        let _ = StepListEditor::new("read-only", &columns)
            .read_only(true)
            .show(ui, &mut steps);
    });
    section(
        ui,
        "No steps",
        "The empty state and the add button.",
        |ui| {
            let _ = StepListEditor::new("empty", &columns).show(ui, &mut state.empty_steps);
        },
    );
}
