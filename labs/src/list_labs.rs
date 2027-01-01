//! Labs of the list rows and the list view.

use std::collections::BTreeSet;

use egui::Ui;
use rusty_components::{
    Button, DragTrigger, DropPosition, Glyph, Leading, LeadingVariant, List, ListColumn,
    ListLoading, ListMove, ListRow, ListView, ListViewEntry, ListViewItem, ListViewSection,
    RowVariant, SelectionBehavior, SelectionMode, Size, Switch, Tone, Variant,
};

use crate::section::{listed, log, row, section};

/// What the list labs keep between frames.
#[derive(Debug)]
pub struct ListState {
    removed: BTreeSet<&'static str>,
    hidden: BTreeSet<&'static str>,
    checked: BTreeSet<String>,
    picked: BTreeSet<String>,
    order: Vec<String>,
    moved: BTreeSet<String>,
    handle_only: bool,
    long: Vec<String>,
    loading: bool,
}

const FRUIT: [(&str, &str); 6] = [
    ("apples", "Apples"),
    ("pears", "Pears"),
    ("plums", "Plums"),
    ("cherries", "Cherries"),
    ("quinces", "Quinces"),
    ("medlars", "Medlars"),
];

impl Default for ListState {
    fn default() -> Self {
        Self {
            removed: BTreeSet::new(),
            hidden: BTreeSet::from(["carrots"]),
            checked: BTreeSet::from(["pears".to_owned()]),
            picked: BTreeSet::new(),
            order: FRUIT.iter().map(|(key, _)| (*key).to_owned()).collect(),
            moved: BTreeSet::new(),
            handle_only: false,
            long: (1..=200).map(|n| format!("Seed packet {n}")).collect(),
            loading: false,
        }
    }
}

/// The list row lab.
pub fn list_row(ui: &mut Ui, state: &mut ListState) {
    section(
        ui,
        "Rows",
        "Links, actions and read-only rows; one tab stop, the arrow keys move between rows.",
        |ui| {
            let response = List::new("rows").label("Recent pages").show(ui, |list| {
                list.row(
                    ListRow::new("orchard", "Orchard plan")
                        .meta("Updated today")
                        .glyph(Glyph::Document)
                        .url("https://example.com/orchard")
                        .current(true),
                );
                list.row(
                    ListRow::new("watering", "Watering schedule")
                        .meta("Overdue by two days")
                        .glyph(Glyph::Calendar)
                        .tone(Tone::Danger)
                        .action(),
                );
                list.row(
                    ListRow::new("archive", "Last year's harvest")
                        .meta("Archived")
                        .glyph(Glyph::Folder)
                        .action()
                        .enabled(false),
                );
                list.row(
                    ListRow::new("notes", "Soil notes")
                        .meta("Read-only")
                        .glyph(Glyph::InformationCircle),
                );
            });
            if let Some(key) = response.pressed {
                log(ui, format!("list: pressed {key}"));
            }
            if response.navigated_past_start {
                log(ui, "list: past the start");
            }
        },
    );
    section(
        ui,
        "Trailing controls, header and footer",
        "Controls beside the row text; removing the focused row moves focus to its neighbour.",
        |ui| {
            let mut remove = None;
            List::new("trailing")
                .label("Beds")
                .divided(true)
                .show(ui, |list| {
                    for (key, title) in [
                        ("north", "North bed"),
                        ("south", "South bed"),
                        ("east", "East bed"),
                    ] {
                        if state.removed.contains(key) {
                            continue;
                        }
                        let row = ListRow::new(key, title)
                            .meta("Six rows")
                            .leading(Leading::Glyph(Glyph::Sun))
                            .leading_variant(LeadingVariant::Icon)
                            .action();
                        let (_, pressed) = list.row_with(row, |ui| {
                            ui.add(
                                Button::icon(Glyph::Trash, format!("Remove {title}"))
                                    .variant(Variant::Ghost)
                                    .size(Size::Sm),
                            )
                            .clicked()
                        });
                        if pressed {
                            remove = Some(key);
                        }
                    }
                    list.separator();
                    list.row(
                        ListRow::new("greenhouse", "Greenhouse")
                            .meta("Heated")
                            .header("Indoors")
                            .footer("Checked every morning")
                            .action(),
                    );
                });
            if let Some(key) = remove {
                state.removed.insert(key);
                log(ui, format!("list: removed {key}"));
            }
            if !state.removed.is_empty()
                && ui
                    .add(Button::new("Restore the beds").size(Size::Sm))
                    .clicked()
            {
                state.removed.clear();
            }
        },
    );
    section(
        ui,
        "Leading controls",
        "A show switch before each name, in a plain, a bordered and a muted row. Tab goes from the \
         switch to its row; the rows keep one tab stop between them. A hidden crop is dimmed.",
        |ui| {
            List::new("leading")
                .label("Crops on the map")
                .show(ui, |list| {
                    for (key, title, variant) in [
                        ("beans", "Beans", RowVariant::Default),
                        ("carrots", "Carrots", RowVariant::Outline),
                        ("peas", "Peas", RowVariant::Muted),
                    ] {
                        let shown = !state.hidden.contains(key);
                        let glyph = if shown { Glyph::Eye } else { Glyph::EyeSlash };
                        let meta = if shown { "Shown on the map" } else { "Hidden" };
                        let row = ListRow::new(key, title)
                            .meta(meta)
                            .variant(variant)
                            .size(Size::Sm)
                            .dimmed(!shown)
                            .action();
                        let (switched, row, ()) = list.row_between(
                            row,
                            |ui| {
                                ui.add(
                                    Button::icon(glyph, format!("Show {title}"))
                                        .selected(shown)
                                        .variant(Variant::Ghost)
                                        .size(Size::Sm),
                                )
                                .clicked()
                            },
                            |ui| {
                                let _more = ui.add(
                                    Button::icon(
                                        Glyph::EllipsisHorizontal,
                                        format!("More about {title}"),
                                    )
                                    .variant(Variant::Ghost)
                                    .size(Size::Sm),
                                );
                            },
                        );
                        if switched && !state.hidden.remove(key) {
                            state.hidden.insert(key);
                        }
                        if row.clicked() {
                            log(list.ui(), format!("list: pressed {key}"));
                        }
                        list.ui().add_space(4.0);
                    }
                });
        },
    );
    section(
        ui,
        "Columns",
        "A kind and a weight that line up from row to row. A press on them presses the row; the menu \
         at the end is a control of its own.",
        |ui| {
            let response = List::new("columns").label("Harvest").show(ui, |list| {
                for (key, kind, weight) in [
                    ("Blue potatoes", "Root", "12.5 kg"),
                    ("Runner beans from the south wall", "Legume", "840 g"),
                    ("Squash", "Cucurbit, winter", ""),
                ] {
                    list.row_with(
                        ListRow::new(key, key)
                            .size(Size::Xs)
                            .columns([
                                ListColumn::new(kind, 78.0),
                                ListColumn::new(weight, 56.0).align_end(true),
                            ])
                            .action(),
                        |ui| {
                            let _more = ui.add(
                                Button::icon(
                                    Glyph::EllipsisHorizontal,
                                    format!("More about {key}"),
                                )
                                .variant(Variant::Ghost)
                                .size(Size::Xs),
                            );
                        },
                    );
                }
            });
            if let Some(key) = response.pressed {
                log(ui, format!("list: pressed {key}"));
            }
        },
    );
    section(
        ui,
        "Variants and sizes",
        "Default, outline and muted rows in md, sm and xs.",
        |ui| {
            for (name, variant) in [
                ("Default", RowVariant::Default),
                ("Outline", RowVariant::Outline),
                ("Muted", RowVariant::Muted),
            ] {
                List::new(name).label(name).show(ui, |list| {
                    for size in [Size::Md, Size::Sm, Size::Xs] {
                        list.row(
                            ListRow::new(size.name(), format!("{name} row, {}", size.name()))
                                .meta("Meta line")
                                .glyph(Glyph::Star)
                                .variant(variant)
                                .size(size)
                                .action(),
                        );
                        list.ui().add_space(4.0);
                    }
                });
                ui.add_space(8.0);
            }
        },
    );
}

/// The list view lab.
pub fn list_view(ui: &mut Ui, state: &mut ListState) {
    section(
        ui,
        "Toggled selection",
        "Checkboxes select; the arrow keys and typing a title move focus; Space toggles.",
        |ui| {
            let entries: Vec<ListViewEntry> = FRUIT
                .iter()
                .map(|(key, title)| ListViewItem::new(*key, *title).meta("Fruit tree").into())
                .collect();
            let response = ListView::new("toggle")
                .label("Fruit trees")
                .selection_mode(SelectionMode::Multiple)
                .disabled_keys(["quinces"])
                .divided(true)
                .show(ui, &entries, &mut state.checked, |_, _| ());
            if response.selection_changed {
                let keys = listed(&state.checked, "");
                log(ui, format!("list view: selected {keys}"));
            }
        },
    );
    section(
        ui,
        "Replaced selection in sections",
        "A press selects one row; Ctrl adds and Shift extends; Enter acts. Headers stay in view.",
        |ui| {
            let section_of = |key: &str,
                              title: &'static str,
                              items: &[(&'static str, &'static str)]| {
                ListViewEntry::from(ListViewSection::new(
                    key,
                    title,
                    items
                        .iter()
                        .map(|(key, title)| ListViewItem::new(*key, *title).glyph(Glyph::Document))
                        .collect(),
                ))
            };
            let entries = vec![
                section_of(
                    "today",
                    "Today",
                    &[
                        ("t1", "Pruning notes"),
                        ("t2", "Seed order"),
                        ("t3", "Rain gauge"),
                    ],
                ),
                section_of(
                    "week",
                    "This week",
                    &[
                        ("w1", "Compost turns"),
                        ("w2", "Grafting log"),
                        ("w3", "Tool list"),
                    ],
                ),
                section_of(
                    "older",
                    "Older",
                    &[
                        ("o1", "Frost dates"),
                        ("o2", "Hedge plan"),
                        ("o3", "Pond survey"),
                    ],
                ),
            ];
            let response = ListView::new("replace")
                .label("Notes")
                .selection_mode(SelectionMode::Multiple)
                .selection_behavior(SelectionBehavior::Replace)
                .sticky_headers(true)
                .actions(true)
                .max_height(180.0)
                .show(ui, &entries, &mut state.picked, |_, _| ());
            if let Some(key) = response.action {
                log(ui, format!("list view: opened {key}"));
            }
        },
    );
    section(
        ui,
        "Reordering",
        "Drag a row, or press Arrow Right to its handle, Enter, the arrows and Enter again.",
        |ui| {
            row(ui, |ui| {
                ui.add(Switch::new(
                    &mut state.handle_only,
                    "Drag by the handle only",
                ));
            });
            let entries: Vec<ListViewEntry> = state
                .order
                .iter()
                .map(|key| {
                    let title = FRUIT.iter().find(|(k, _)| k == key).map_or("", |(_, t)| t);
                    ListViewItem::new(key.as_str(), title).into()
                })
                .collect();
            let trigger = if state.handle_only {
                DragTrigger::Handle
            } else {
                DragTrigger::Row
            };
            let response = ListView::new("reorder")
                .label("Planting order")
                .selection_mode(SelectionMode::Multiple)
                .reorder(Some(trigger))
                .show(ui, &entries, &mut state.moved, |_, _| ());
            if let Some(change) = response.moved {
                apply_move(&mut state.order, &change);
                log(
                    ui,
                    format!(
                        "list view: moved {} {:?} {}",
                        change.keys.join(", "),
                        change.position,
                        change.target
                    ),
                );
            }
        },
    );
    section(
        ui,
        "Long and loading lists",
        "Two hundred rows draw only those in view; reaching the end loads twenty more.",
        |ui| {
            let entries: Vec<ListViewEntry> = state
                .long
                .iter()
                .map(|title| {
                    ListViewItem::new(title.as_str(), title.as_str())
                        .meta("Packet")
                        .into()
                })
                .collect();
            let response = ListView::new("long")
                .label("Seed packets")
                .loads_more(true)
                .loading(state.loading.then_some(ListLoading::LoadingMore))
                .max_height(240.0)
                .show(ui, &entries, &mut BTreeSet::new(), |_, _| ());
            if state.loading {
                let start = state.long.len() + 1;
                state
                    .long
                    .extend((start..start + 20).map(|n| format!("Seed packet {n}")));
                state.loading = false;
            } else if response.load_more && state.long.len() < 400 {
                state.loading = true;
                log(ui, "list view: load more");
            }
            ListView::new("empty")
                .label("Empty")
                .empty_state("No packets match.")
                .show(ui, &[], &mut BTreeSet::new(), |_, _| ());
        },
    );
}

/// Applies a drop to `order`, as the owner of the rows does.
fn apply_move(order: &mut Vec<String>, change: &ListMove) {
    order.retain(|key| !change.keys.contains(key));
    let at = order
        .iter()
        .position(|key| key == &change.target)
        .unwrap_or(order.len());
    let at = match change.position {
        DropPosition::Before => at,
        DropPosition::After => (at + 1).min(order.len()),
    };
    for (offset, key) in change.keys.iter().enumerate() {
        order.insert(at + offset, key.clone());
    }
}
