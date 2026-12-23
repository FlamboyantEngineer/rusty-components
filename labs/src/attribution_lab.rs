//! The attribution lab: templates, people, avatars, cards, times, offsets and live notes.

use egui::Ui;
use rusty_components::{Attribution, Button, Card, CardTrigger, Date, Person, Size, Switch};

use crate::section::{caption, cycled, section};

/// Noon, Dec 14, 2026 UTC: the fixed clock of the matrices.
const NOW: f64 = 1_797_249_600.0;

/// What the attribution samples keep between frames.
#[derive(Debug)]
pub struct AttributionState {
    notes: Vec<String>,
    show_tooltip: bool,
}

impl Default for AttributionState {
    fn default() -> Self {
        Self {
            notes: Vec::new(),
            show_tooltip: true,
        }
    }
}

fn maria() -> Person {
    Person::new("Maria Santos").color_key("maria")
}

fn jon() -> Person {
    Person::new("Jon Berg").color_key("jon")
}

fn person_card(ui: &mut Ui, name: &str, description: &str) {
    let _ = Card::new(("person-card", name))
        .title(name)
        .show(ui, |ui| ui.label(description));
}

const TEMPLATES: [(&str, Option<&str>); 3] = [
    ("default", None),
    ("edited", Some("Edited {time} by {person}")),
    ("person first", Some("{person} commented {time}")),
];

const TIMES: [(&str, &str); 4] = [
    ("minutes", "2026-12-14T11:42:00Z"),
    ("yesterday", "2026-12-13"),
    ("absolute", "2026-10-02"),
    ("missing", ""),
];

/// An ISO 8601 instant, to the second, for `seconds` since 1970 (UTC).
fn iso(seconds: f64) -> String {
    let seconds = seconds.floor() as i64;
    let date = Date::from_days(seconds.div_euclid(86_400));
    let clock = seconds.rem_euclid(86_400);
    format!(
        "{date}T{:02}:{:02}:{:02}Z",
        clock / 3600,
        clock / 60 % 60,
        clock % 60
    )
}

/// A row of captions over fixed-width columns.
fn table_row(ui: &mut Ui, columns: &[(&str, f32)]) {
    ui.horizontal_top(|ui| {
        for (text, width) in columns {
            ui.vertical(|ui| {
                ui.set_width(*width);
                caption(ui, text);
            });
        }
    });
}

/// A row: its caption, then one fixed-width cell per column, so sentences wrap at the cell's
/// width rather than at a grid's remembered one.
fn cells(ui: &mut Ui, name: &str, widths: &[f32], mut cell: impl FnMut(&mut Ui, usize)) {
    ui.push_id(name, |ui| {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(90.0);
                caption(ui, name);
            });
            for (column, width) in widths.iter().enumerate() {
                ui.push_id(column, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(*width);
                        cell(ui, column);
                    });
                });
            }
        });
        ui.add_space(8.0);
    });
}

/// The attribution lab.
#[expect(
    clippy::literal_string_with_formatting_args,
    reason = "the attribution's own template placeholders, not format arguments"
)]
pub fn attribution(ui: &mut Ui, state: &mut AttributionState) {
    section(
        ui,
        "Templates and people",
        "The default sentence, a caller template and one that starts with the person; the person as a name, with an avatar, or opening their card. The clock is fixed at noon, Dec 14, 2026 UTC.",
        |ui| {
            table_row(
                ui,
                &[
                    ("", 90.0),
                    ("name", 230.0),
                    ("avatar", 250.0),
                    ("card", 280.0),
                ],
            );
            for (name, template) in TEMPLATES {
                cells(ui, name, &[230.0, 250.0, 280.0], |ui, column| {
                    let person = *cycled(&["name", "avatar", "card"], column);
                    let mut attribution = Attribution::new(TIMES[0].1, NOW)
                        .person(maria())
                        .show_avatar(person == "avatar");
                    if let Some(template) = template {
                        attribution = attribution.template(template);
                    }
                    if person == "card" {
                        attribution = attribution.card(|ui| {
                            person_card(ui, "Maria Santos", "maria@example.com");
                        });
                    }
                    attribution.show(ui);
                });
            }
        },
    );
    section(
        ui,
        "Avatar with the name",
        "As a plain name and opening a card, in a narrow column so the sentence wraps: the avatar stays centred on the name.",
        |ui| {
            ui.horizontal_top(|ui| {
                for (key, card) in [("name", false), ("card", true)] {
                    ui.vertical(|ui| {
                        ui.set_max_width(190.0);
                        caption(ui, key);
                        let mut attribution = Attribution::new(TIMES[0].1, NOW)
                            .person(jon())
                            .show_avatar(true)
                            .template(
                                "The summary was rewritten {time} by {person} after the review",
                            );
                        if card {
                            attribution = attribution.card(|ui| {
                                person_card(ui, "Jon Berg", "Field research");
                            });
                        }
                        ui.push_id(key, |ui| attribution.show(ui));
                    });
                    ui.add_space(32.0);
                }
            });
        },
    );
    section(
        ui,
        "Times",
        "Minutes ago, yesterday, an absolute date past the fallback and a missing time, at the start of the sentence and inside it.",
        |ui| {
            table_row(ui, &[("", 90.0), ("default", 230.0), ("edited", 330.0)]);
            for (name, time) in TIMES {
                cells(ui, name, &[230.0, 330.0], |ui, column| {
                    let attribution = Attribution::new(time, NOW).person(maria());
                    if column == 0 {
                        attribution.show(ui);
                    } else {
                        attribution.template("Edited {time} by {person}").show(ui);
                    }
                });
            }
        },
    );
    section(
        ui,
        "Without a person",
        "Only the time, and a shorter fallback that reads yesterday as its date.",
        |ui| {
            for (name, days) in [("7 days", 7), ("1 day", 1)] {
                cells(ui, name, &[330.0], |ui, _| {
                    Attribution::new("2026-12-13", NOW)
                        .fallback_after_days(days)
                        .show(ui);
                });
            }
        },
    );
    section(
        ui,
        "Clock offsets and tooltip",
        "Now is 23:30 UTC; the edit was at 22:00 UTC the day before. On clocks at UTC and 8 hours behind it reads yesterday, on one an hour ahead two days ago, and the tooltip's absolute time moves with the clock. Switch the tooltip off where a surrounding control already shows the time.",
        |ui| {
            ui.add(Switch::new(
                &mut state.show_tooltip,
                "Show the time tooltip",
            ));
            ui.add_space(8.0);
            for (name, minutes) in [("UTC", 0), ("UTC−8", -480), ("UTC+1", 60)] {
                cells(ui, name, &[330.0], |ui, _| {
                    // 23:30 UTC on Dec 14 against an edit at 22:00 UTC on Dec 13.
                    Attribution::new("2026-12-13T22:00:00Z", NOW + 11.5 * 3600.0)
                        .person(maria())
                        .template("Edited {time} by {person}")
                        .utc_offset_minutes(minutes)
                        .show_tooltip(state.show_tooltip)
                        .show(ui);
                });
            }
        },
    );
    section(
        ui,
        "Live",
        "Stamped on the lab's running clock with a hover card on the author: the times keep themselves current.",
        |ui| {
            let now = NOW + ui.input(|input| input.time);
            if state.notes.is_empty() {
                state.notes.push(iso(now));
            }
            for (index, time) in state.notes.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(format!("Note {}: ", index + 1));
                    Attribution::new(time.as_str(), now)
                        .person(jon())
                        .template("added {time} by {person}")
                        .show_avatar(true)
                        .card_trigger(CardTrigger::Hover)
                        .card(|ui| person_card(ui, "Jon Berg", "Field research"))
                        .show(ui);
                });
            }
            if ui.add(Button::new("Add a note").size(Size::Sm)).clicked() {
                state.notes.push(iso(now));
            }
        },
    );
}
