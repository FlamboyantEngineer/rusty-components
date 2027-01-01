//! The navigation and list labs: breadcrumbs, overflow lists, navigation menus, action rows,
//! zoom controls, drag handles, traces and reaction bars.

use egui::{RichText, Slider, Ui};
use rusty_components::{
    ActionOverflow, ActionRow, Badge, Breadcrumb, BreadcrumbOverflow, CollapseFrom, Crumb,
    DragHandle, Glyph, MenuEntry, NavigationLink, NavigationMenu, OverflowList, Reaction,
    ReactionBar, ReactionPresentation, RowAction, SegmentedChoice, Size, Switch, Tone, Trace,
    TraceIcon, TraceLine, TraceStatus, ZoomControl, ZoomPreset,
};

use crate::section::{caption, log_change, row, section};

/// What the navigation samples keep between frames.
#[derive(Debug)]
pub struct NavigationState {
    trail_width: f32,
    list_width: f32,
    tall_item: bool,
    row_width: f32,
    collapse_start: bool,
    size: Size,
    zoom: f64,
    zoom_small: f64,
    zoom_disabled: bool,
    bold: bool,
    italic: bool,
    pinned: bool,
    saving: bool,
    reactions: Vec<Reaction>,
    rows: Vec<&'static str>,
    dragging: Option<usize>,
    thought_open: bool,
}

impl Default for NavigationState {
    fn default() -> Self {
        Self {
            trail_width: 360.0,
            list_width: 320.0,
            tall_item: false,
            row_width: 420.0,
            collapse_start: false,
            size: Size::Md,
            zoom: 100.0,
            zoom_small: 137.5,
            zoom_disabled: false,
            bold: true,
            italic: false,
            pinned: false,
            saving: false,
            reactions: vec![
                Reaction::new("👍")
                    .count(5)
                    .people(["Ana Lima", "Ben Ode", "Chloe Park", "Dev Rao", "Eli Moss"])
                    .reacted(true),
                Reaction::new("🎉").people(["Ana Lima", "Ben Ode"]),
                Reaction::new("👀").count(1234),
            ],
            rows: vec!["Apples", "Pears", "Plums", "Quinces"],
            dragging: None,
            thought_open: true,
        }
    }
}

fn trail() -> Vec<Crumb> {
    vec![
        Crumb::new("Home").id("home"),
        Crumb::new("Garden").id("garden"),
        Crumb::new("Orchard rows").id("orchard"),
        Crumb::new("South wall").id("south").places(vec![
            MenuEntry::item("north", "North wall").into(),
            MenuEntry::item("east", "East wall").into(),
            MenuEntry::item("west", "West wall").into(),
        ]),
        Crumb::new("Row four, twelve plum trees"),
    ]
}

/// A width slider for a sample that reacts to its room.
fn width_slider(ui: &mut Ui, label: &str, width: &mut f32, range: std::ops::RangeInclusive<f32>) {
    row(ui, |ui| {
        caption(ui, label);
        ui.add(Slider::new(width, range).suffix(" px"));
    });
}

/// Draws `content` in a box `width` wide.
fn boxed(ui: &mut Ui, width: f32, content: impl FnOnce(&mut Ui)) {
    ui.allocate_ui(egui::vec2(width, 0.0), |ui| {
        ui.set_width(width);
        content(ui);
    });
}

/// The breadcrumb lab.
pub fn breadcrumb(ui: &mut Ui, state: &mut NavigationState) {
    section(
        ui,
        "Trail",
        "Every crumb before the current one is a link; the arrow keys move between them.",
        |ui| {
            for size in Size::ALL {
                let response = Breadcrumb::new(trail()).size(size).show(ui);
                if let Some(id) = response.action {
                    log_change(ui, format!("breadcrumb: {id}"));
                }
                ui.add_space(4.0);
            }
        },
    );
    section(
        ui,
        "Running out of room",
        "Truncate shrinks every label with an ellipsis; menu keeps the first and current crumbs and \
         lists the middle ones in a menu.",
        |ui| {
            width_slider(ui, "Width", &mut state.trail_width, 120.0..=720.0);
            caption(ui, "Truncate");
            boxed(ui, state.trail_width, |ui| {
                let response = Breadcrumb::new(trail()).show(ui);
                if let Some(id) = response.action {
                    log_change(ui, format!("breadcrumb: {id}"));
                }
            });
            caption(ui, "Menu");
            boxed(ui, state.trail_width, |ui| {
                let response = Breadcrumb::new(trail())
                    .overflow(BreadcrumbOverflow::Menu)
                    .label("Collapsing trail")
                    .show(ui);
                if let Some(id) = response.action {
                    log_change(ui, format!("breadcrumb: {id}"));
                }
            });
        },
    );
    section(ui, "Disabled and plain", "", |ui| {
        let _ = Breadcrumb::new(trail())
            .enabled(false)
            .label("Disabled trail")
            .show(ui);
        ui.add_space(4.0);
        let _ = Breadcrumb::new(trail())
            .separator(Some(Glyph::ChevronDoubleRight))
            .label("Other separator")
            .show(ui);
    });
}

/// The overflow list lab.
pub fn overflow_list(ui: &mut Ui, state: &mut NavigationState) {
    let fruit = [
        "Apple",
        "Banana",
        "Cherry",
        "Damson",
        "Elderberry",
        "Fig",
        "Grape",
        "Huckleberry",
    ];
    section(
        ui,
        "Fitting items",
        "As many items as fit, the rest counted by an indicator at the collapsing end.",
        |ui| {
            width_slider(ui, "Width", &mut state.list_width, 80.0..=720.0);
            row(ui, |ui| {
                ui.add(Switch::new(
                    &mut state.collapse_start,
                    "Collapse from the start",
                ));
            });
            let from = if state.collapse_start {
                CollapseFrom::Start
            } else {
                CollapseFrom::End
            };
            boxed(ui, state.list_width, |ui| {
                let response = OverflowList::new("fruit").collapse_from(from).show(
                    ui,
                    &fruit,
                    |fruit| *fruit,
                    |ui, fruit, _| {
                        ui.add(Badge::new(*fruit).tone(Tone::Info));
                    },
                    |ui, hidden| {
                        ui.add(Badge::new(format!("+{}", hidden.len())));
                    },
                );
                caption(
                    ui,
                    &format!(
                        "{} shown, {} hidden",
                        response.visible.len(),
                        response.hidden.len()
                    ),
                );
            });
        },
    );
    section(
        ui,
        "Priorities",
        "The first and selected items have a higher priority, so they stay longest.",
        |ui| {
            boxed(ui, state.list_width, |ui| {
                let priorities: Vec<_> = (0..fruit.len())
                    .map(|at| match at {
                        0 => 2,
                        4 => 1,
                        _ => 0,
                    })
                    .collect();
                let _ = OverflowList::new("ranked")
                    .priorities(priorities)
                    .min_visible(1)
                    .show(
                        ui,
                        &fruit,
                        |fruit| *fruit,
                        |ui, fruit, index| {
                            let tone = if index == 4 {
                                Tone::Success
                            } else {
                                Tone::Neutral
                            };
                            ui.add(Badge::new(*fruit).tone(tone));
                        },
                        |ui, hidden| {
                            ui.add(Badge::new(format!("{} more fruit", hidden.len())));
                        },
                    );
            });
        },
    );
    section(
        ui,
        "Height",
        "The row is as tall as its tallest item, and gets lower again when that item does.",
        |ui| {
            row(ui, |ui| {
                ui.add(Switch::new(&mut state.tall_item, "Tall first item"));
            });
            let tall = state.tall_item;
            let shown = OverflowList::new("tall").show(
                ui,
                &["Apple", "Banana", "Cherry"],
                |fruit| *fruit,
                |ui, fruit, index| {
                    let size = if tall && index == 0 { 40.0 } else { 14.0 };
                    ui.label(RichText::new(*fruit).size(size));
                },
                |ui, hidden| {
                    ui.add(Badge::new(format!("+{}", hidden.len())));
                },
            );
            let height = shown.response.rect.height();
            caption(ui, &format!("The row is {height:.0} points tall"));
        },
    );
}

/// The navigation menu lab.
pub fn navigation_menu(ui: &mut Ui) {
    section(
        ui,
        "Site navigation",
        "Rest the mouse on an item, or press it, to open its panel; Escape closes it.",
        |ui| {
            let response = NavigationMenu::new("Main").show(ui, |nav| {
                nav.link(NavigationLink::new("Home").current(true));
                nav.item("guides", "Guides", |panel| {
                    panel.link(
                        NavigationLink::new("Planting")
                            .description("Beds, rows and spacing for a new plot."),
                    );
                    panel.link(
                        NavigationLink::new("Pruning")
                            .description("When and how to cut back each tree."),
                    );
                    panel.link(
                        NavigationLink::new("Harvest")
                            .description("Picking, storing and keeping fruit."),
                    );
                });
                nav.item("tools", "Tools", |panel| {
                    panel.link(
                        NavigationLink::new("Planner").description("Lay out beds on a grid."),
                    );
                    panel.link(
                        NavigationLink::new("Calendar").description("Sowing and picking dates."),
                    );
                });
                nav.item_enabled("archive", "Archive", false, |_| {});
                nav.link(NavigationLink::new("About"));
            });
            if response.open_changed {
                log_change(
                    ui,
                    format!(
                        "navigation menu: open {}",
                        response.open.as_deref().unwrap_or("none")
                    ),
                );
            }
            if let Some(link) = response.followed {
                log_change(ui, format!("navigation menu: followed {link}"));
            }
            // Room under the list for an open panel.
            ui.add_space(150.0);
        },
    );
}

fn edit_actions(state: &NavigationState) -> Vec<RowAction> {
    vec![
        RowAction::new("bold", "Bold")
            .glyph(Glyph::Bold)
            .selected(state.bold),
        RowAction::new("italic", "Italic")
            .glyph(Glyph::Italic)
            .selected(state.italic),
        RowAction::new("link", "Link").glyph(Glyph::Link),
        RowAction::new("pin", "Pin")
            .glyph(Glyph::Star)
            .selected(state.pinned)
            .priority(1),
        RowAction::new("save", "Save")
            .glyph(Glyph::Disk)
            .pending(state.saving),
        RowAction::new("share", "Share")
            .glyph(Glyph::ArrowUpTray)
            .enabled(false)
            .tooltip("Save the row before sharing it"),
        RowAction::new("more", "Arrange")
            .glyph(Glyph::AdjustmentsHorizontal)
            .items(vec![
                MenuEntry::item("up", "Move up")
                    .glyph(Glyph::ArrowUp)
                    .into(),
                MenuEntry::item("down", "Move down")
                    .glyph(Glyph::ArrowDown)
                    .into(),
                MenuEntry::Separator,
                MenuEntry::item("delete", "Delete")
                    .glyph(Glyph::Trash)
                    .tone(Tone::Danger)
                    .into(),
            ]),
    ]
}

fn apply(ui: &Ui, state: &mut NavigationState, response: &rusty_components::ActionRowResponse) {
    if let Some(id) = &response.pressed {
        match id.as_str() {
            "bold" => state.bold = !state.bold,
            "italic" => state.italic = !state.italic,
            "pin" => state.pinned = !state.pinned,
            "save" => state.saving = !state.saving,
            _ => {}
        }
        log_change(ui, format!("action row: pressed {id}"));
    }
    if let Some((action, item)) = &response.chosen {
        log_change(ui, format!("action row: {action} chose {item}"));
    }
}

/// The action row lab.
pub fn action_row(ui: &mut Ui, state: &mut NavigationState) {
    section(
        ui,
        "Actions as data",
        "Icon buttons with tooltips after a lead: toggles, a pending save, a disabled share whose \
         tooltip explains it, and a menu.",
        |ui| {
            let size = state.size;
            row(ui, |ui| {
                caption(ui, "Size");
                ui.add(SegmentedChoice::new(
                    &mut state.size,
                    Size::ALL.map(|size| (size, size.name())),
                ));
            });
            let actions = edit_actions(state);
            let response = ActionRow::new("edit")
                .size(size)
                .show_with_lead(ui, &actions, |ui| {
                    ui.label("Twelve plum trees along the south wall");
                });
            apply(ui, state, &response);
        },
    );
    section(
        ui,
        "Toolbar",
        "One tab stop; the arrow keys move between the actions.",
        |ui| {
            let actions = edit_actions(state);
            let response = ActionRow::new("toolbar")
                .toolbar("Formatting")
                .show(ui, &actions);
            apply(ui, state, &response);
        },
    );
    section(
        ui,
        "Scrolling lead",
        "Lead content wider than its room scrolls sideways; the actions keep up to half the row.",
        |ui| {
            width_slider(ui, "Width", &mut state.row_width, 120.0..=720.0);
            let actions = edit_actions(state);
            boxed(ui, state.row_width, |ui| {
                let response = ActionRow::new("lead-scroll")
                    .overflow(ActionOverflow::Menu)
                    .lead_scroll(true)
                    .show_with_lead(ui, &actions, |ui| {
                        for bed in ["Row four", "South wall", "Greenhouse", "Cold frame"] {
                            ui.add(Badge::new(bed));
                        }
                    });
                apply(ui, state, &response);
            });
        },
    );
    section(
        ui,
        "Overflow menu",
        "Actions that do not fit move to a more menu; Pin has a higher priority and stays longest.",
        |ui| {
            width_slider(ui, "Width", &mut state.row_width, 120.0..=720.0);
            let actions = edit_actions(state);
            boxed(ui, state.row_width, |ui| {
                let response = ActionRow::new("overflow")
                    .overflow(ActionOverflow::Menu)
                    .show_with_lead(ui, &actions, |ui| {
                        ui.label("Row four");
                    });
                apply(ui, state, &response);
            });
        },
    );
}

/// The zoom control lab.
pub fn zoom_control(ui: &mut Ui, state: &mut NavigationState) {
    section(
        ui,
        "Zoom",
        "Zoom out, a slider over the levels, zoom in and the value; the wheel over it steps too.",
        |ui| {
            let response = ZoomControl::new(&mut state.zoom)
                .reset(100.0)
                .presets(vec![
                    ZoomPreset::Percent(50.0),
                    ZoomPreset::Percent(100.0),
                    ZoomPreset::Percent(200.0),
                    ZoomPreset::named("fit-width", "Fit to width"),
                    ZoomPreset::named("fit-page", "Fit to page"),
                ])
                .enabled(!state.zoom_disabled)
                .show(ui);
            if let Some(level) = response.requested {
                log_change(
                    ui,
                    format!("zoom: {}", rusty_components::format_zoom(level)),
                );
            }
            if let Some(preset) = response.preset {
                // A host resolves a named preset; the lab fits to 137.5%.
                state.zoom = 137.5;
                log_change(ui, format!("zoom: preset {preset}"));
            }
            row(ui, |ui| {
                ui.add(Switch::new(&mut state.zoom_disabled, "Disabled"));
            });
        },
    );
    section(
        ui,
        "Sizes and values between levels",
        "137.5% lies between levels: a step reaches the neighbouring level on either side.",
        |ui| {
            for size in Size::ALL {
                row(ui, |ui| {
                    caption(ui, size.name());
                    let _ = ZoomControl::new(&mut state.zoom_small)
                        .size(size)
                        .label(format!("Zoom {}", size.name()))
                        .show(ui);
                });
            }
        },
    );
    section(
        ui,
        "Without the slider",
        "A narrow toolbar leaves the slider out: the buttons, the value and the wheel stay.",
        |ui| {
            let _ = ZoomControl::new(&mut state.zoom_small)
                .slider(false)
                .label("Zoom without slider")
                .show(ui);
        },
    );
}

/// The drag handle lab.
pub fn drag_handle(ui: &mut Ui, state: &mut NavigationState) {
    section(
        ui,
        "Reordering rows",
        "Drag a row by its handle. Handles stay out of the tab sequence; the last row cannot move.",
        |ui| {
            let count = state.rows.len();
            let mut drop_at = None;
            for (index, &name) in state.rows.clone().iter().enumerate() {
                row(ui, |ui| {
                    let handle =
                        ui.add(DragHandle::new(format!("Drag {name}")).enabled(index + 1 < count));
                    if handle.drag_started() {
                        state.dragging = Some(index);
                    }
                    ui.label(name);
                    if let Some(from) = state.dragging
                        && from != index
                        && ui.ctx().input(|input| input.pointer.any_released())
                        && ui.rect_contains_pointer(ui.min_rect().expand2(egui::vec2(0.0, 4.0)))
                    {
                        drop_at = Some((from, index));
                    }
                });
            }
            if let Some((from, to)) = drop_at {
                let moved = state.rows.remove(from);
                state.rows.insert(to, moved);
                log_change(ui, format!("drag handle: moved {moved}"));
            }
            if ui.ctx().input(|input| input.pointer.any_released()) {
                state.dragging = None;
            }
            ui.add_space(8.0);
            row(ui, |ui| {
                caption(ui, "Sizes and states");
                let _ = ui.add(DragHandle::new("Drag in tab order").tab_stop(true));
                let _ = ui.add(DragHandle::new("Disabled").enabled(false));
            });
        },
    );
}

/// The trace lab.
pub fn trace(ui: &mut Ui, state: &mut NavigationState) {
    section(
        ui,
        "Steps",
        "Muted lines of what an agent did; the running step reads in the text color, a failed one \
         in danger, a pending one with its icon faded.",
        |ui| {
            let mut toggled = None;
            Trace::new().show(ui, |trace| {
                trace.line(
                    TraceLine::new("Read notes.txt")
                        .glyph(Glyph::Document)
                        .description("0.2s"),
                );
                trace.line(
                    TraceLine::new("Searched the orchard log")
                        .glyph(Glyph::MagnifyingGlass)
                        .description("1.4s"),
                );
                let thought = trace.collapsible_with(
                    TraceLine::new("Thought for 3s").glyph(Glyph::Sparkles),
                    &mut state.thought_open,
                    |ui| {
                        ui.label(
                            "Compared the planting dates with the frost table, then picked the \
                             rows that can still be sown this week.",
                        );
                    },
                );
                if thought.trigger.clicked() {
                    toggled = Some(thought.expanded);
                }
                trace.collapsible(
                    TraceLine::new("Ran the sowing planner")
                        .glyph(Glyph::CommandLine)
                        .description("exit 0"),
                    |ui| {
                        ui.monospace("planned 12 rows\nskipped 2 shaded rows");
                    },
                );
                trace.line(
                    TraceLine::new("Writing the summary")
                        .icon(TraceIcon::Spinner)
                        .status(TraceStatus::Running),
                );
                trace.line(
                    TraceLine::new("Send the summary")
                        .glyph(Glyph::PaperAirplane)
                        .status(TraceStatus::Pending),
                );
                trace.line(
                    TraceLine::new("Could not reach the weather service")
                        .glyph(Glyph::ExclamationCircle)
                        .status(TraceStatus::Error),
                );
            });
            if let Some(open) = toggled {
                log_change(ui, format!("trace: details open {open}"));
            }
        },
    );
}

/// The reaction bar lab.
pub fn reaction_bar(ui: &mut Ui, state: &mut NavigationState) {
    section(
        ui,
        "Chips",
        "Press a chip to toggle your reaction; the add button offers more. Each chip is named by \
         who reacted.",
        |ui| {
            let response = ReactionBar::new(&state.reactions).show(ui);
            react(ui, &mut state.reactions, response.toggled);
        },
    );
    section(ui, "Read-only and summary", "", |ui| {
        caption(ui, "Read-only");
        let _ = ReactionBar::new(&state.reactions)
            .toggles(false)
            .label("Read-only reactions")
            .show(ui);
        ui.add_space(8.0);
        caption(ui, "Summary");
        let response = ReactionBar::new(&state.reactions)
            .presentation(ReactionPresentation::Summary)
            .label("Reaction summary")
            .show(ui);
        react(ui, &mut state.reactions, response.toggled);
    });
}

/// Applies and logs what a reaction bar toggled.
fn react(ui: &Ui, reactions: &mut Vec<Reaction>, toggled: Option<(String, bool)>) {
    if let Some((emoji, on)) = toggled {
        toggle(reactions, &emoji, on);
        let state = if on { "on" } else { "off" };
        log_change(ui, format!("reactions: {emoji} {state}"));
    }
}

/// Applies a toggle as a host would: adds or removes the reader, and drops empty reactions.
fn toggle(reactions: &mut Vec<Reaction>, emoji: &str, on: bool) {
    if let Some(index) = reactions.iter().position(|r| r.emoji() == emoji) {
        let Some(old) = reactions.get(index) else {
            return;
        };
        let total = old.total();
        let next = if on {
            total + 1
        } else {
            total.saturating_sub(1)
        };
        if next == 0 {
            reactions.remove(index);
        } else {
            let names: Vec<String> = old
                .names()
                .iter()
                .filter(|name| *name != "You")
                .cloned()
                .collect();
            let next = Reaction::new(emoji).count(next).people(names).reacted(on);
            if let Some(slot) = reactions.get_mut(index) {
                *slot = next;
            }
        }
    } else if on {
        reactions.push(Reaction::new(emoji).count(1).reacted(true));
    }
}
