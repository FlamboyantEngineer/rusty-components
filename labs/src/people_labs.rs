//! The people and progress labs: avatars, avatar groups, user identities, steps, description
//! lists and relative times.

use egui::Ui;
use rusty_components::{
    Avatar, AvatarGroup, AvatarKind, AvatarShape, AvatarVariant, DescriptionList, DescriptionRow,
    PresenceStatus, RelativeTime, RowSpan, SegmentedChoice, Size, Step, StepStatus, Steps, Switch,
    UserIdentity,
};

use crate::section::{caption, cycled, log, row, section};

/// What the people samples keep between frames.
#[derive(Debug)]
pub struct PeopleState {
    current: usize,
    vertical: bool,
    compact: bool,
    stacked: bool,
    columns: usize,
}

impl Default for PeopleState {
    fn default() -> Self {
        Self {
            current: 2,
            vertical: false,
            compact: false,
            stacked: false,
            columns: 2,
        }
    }
}

const PEOPLE: [&str; 7] = [
    "Ada Lovelace",
    "Grace Hopper",
    "Alan Turing",
    "Katherine Johnson",
    "Edsger Dijkstra",
    "Barbara Liskov",
    "Donald Knuth",
];

/// Avatars at each size, variant and shape, with statuses and a group avatar.
pub fn avatar(ui: &mut Ui) {
    section(
        ui,
        "Sizes",
        "Initials on a color slot picked from the name: 20, 24, 32 and 40 pixels.",
        |ui| {
            row(ui, |ui| {
                for size in Size::ALL {
                    for name in &PEOPLE[..3] {
                        ui.add(Avatar::new(*name).size(size));
                    }
                }
            });
        },
    );
    section(
        ui,
        "Variants and shapes",
        "Filled or outlined; circles for people, rounded or square for bots and groups.",
        |ui| {
            row(ui, |ui| {
                for name in PEOPLE {
                    ui.add(Avatar::new(name).variant(AvatarVariant::Outlined));
                }
            });
            row(ui, |ui| {
                ui.add(Avatar::new("Build bot").shape(AvatarShape::Rounded));
                ui.add(Avatar::new("Archive").shape(AvatarShape::Square));
                ui.add(Avatar::new("Design team").kind(AvatarKind::Group));
                ui.add(
                    Avatar::new("Research team")
                        .kind(AvatarKind::Group)
                        .shape(AvatarShape::Rounded)
                        .size(Size::Lg),
                );
            });
        },
    );
    section(
        ui,
        "Presence",
        "A status dot on the corner, read with the name.",
        |ui| {
            row(ui, |ui| {
                for (index, status) in PresenceStatus::ALL.into_iter().enumerate() {
                    ui.add(
                        Avatar::new(*cycled(&PEOPLE, index))
                            .status(status)
                            .size(Size::Lg),
                    );
                    caption(ui, status.label());
                }
            });
        },
    );
}

/// Avatar groups: stacks with a count past a maximum, strips, sizes.
pub fn avatar_group(ui: &mut Ui) {
    let people = || PEOPLE.map(Avatar::new);
    section(
        ui,
        "Stack",
        "Avatars overlap, each ringed in the canvas color; +N counts the people past the maximum.",
        |ui| {
            for size in Size::ALL {
                row(ui, |ui| {
                    ui.add(AvatarGroup::new(people()).max_visible(4).size(size));
                    caption(ui, size.name());
                });
            }
        },
    );
    section(ui, "Strip", "Spaced avatars, 4 pixels apart.", |ui| {
        ui.add(AvatarGroup::new(people()).strip(true).max_visible(5));
    });
}

/// User identities at each size, with secondary lines and statuses.
pub fn user_identity(ui: &mut Ui) {
    section(
        ui,
        "Rows",
        "A decorative avatar, the name and a muted secondary line, at each size.",
        |ui| {
            for (index, size) in Size::ALL.into_iter().enumerate() {
                ui.add(
                    UserIdentity::new(Avatar::new(*cycled(&PEOPLE, index)))
                        .description(format!(
                            "{} · {}",
                            *cycled(
                                &["Analyst", "Admiral", "Researcher", "Mathematician"],
                                index
                            ),
                            size.name()
                        ))
                        .size(size),
                );
                ui.add_space(8.0);
            }
        },
    );
    section(
        ui,
        "Presence",
        "The status dot sits on the avatar's corner and is read after the name.",
        |ui| {
            for (index, status) in PresenceStatus::ALL.into_iter().enumerate() {
                ui.add(
                    UserIdentity::new(Avatar::new(*cycled(&PEOPLE, index + 3)))
                        .description(status.label())
                        .status(status),
                );
                ui.add_space(8.0);
            }
        },
    );
}

fn import_steps() -> Vec<Step> {
    vec![
        Step::new("upload", "Upload").description("Pick a file"),
        Step::new("prepare", "Prepare").description("Match the columns"),
        Step::new("review", "Review").optional(true),
        Step::new("import", "Import"),
    ]
}

/// Steps: horizontal and vertical, compact, failed and skipped steps, returning to a step.
pub fn steps(ui: &mut Ui, state: &mut PeopleState) {
    row(ui, |ui| {
        ui.add(
            SegmentedChoice::new(
                &mut state.current,
                [
                    (0, "upload"),
                    (1, "prepare"),
                    (2, "review"),
                    (3, "import"),
                    (4, "done"),
                ],
            )
            .size(Size::Sm),
        );
        ui.add(Switch::new(&mut state.vertical, "Vertical"));
        ui.add(Switch::new(&mut state.compact, "Compact"));
    });
    let ids = ["upload", "prepare", "review", "import"];
    let mut list = Steps::new(import_steps())
        .vertical(state.vertical)
        .compact(state.compact)
        .pressable(true);
    list = match ids.get(state.current) {
        Some(id) => list.current(*id),
        None => list.complete(true),
    };
    section(
        ui,
        "Import",
        "Settled steps before the current one can be pressed to return to them.",
        |ui| {
            if let Some(id) = list.show(ui).action {
                if let Some(index) = ids.iter().position(|step| *step == id) {
                    state.current = index;
                }
                log(ui, format!("Returned to {id}"));
            }
        },
    );
    section(
        ui,
        "Problems",
        "A failed current step reads as both current and failed; skipped steps are dashed.",
        |ui| {
            let _ = Steps::new([
                Step::new("account", "Account"),
                Step::new("profile", "Profile").status(StepStatus::Skipped),
                Step::new("payment", "Payment")
                    .status(StepStatus::Error)
                    .description("Card declined"),
                Step::new("confirm", "Confirm"),
            ])
            .current("payment")
            .vertical(state.vertical)
            .show(ui);
        },
    );
}

/// Description lists: inline and stacked, in columns, with spans and second definitions.
pub fn description_list(ui: &mut Ui, state: &mut PeopleState) {
    row(ui, |ui| {
        ui.add(Switch::new(&mut state.stacked, "Stacked"));
        ui.add(
            SegmentedChoice::new(&mut state.columns, [(1, "1"), (2, "2"), (3, "3")]).size(Size::Sm),
        );
    });
    section(
        ui,
        "Facts",
        "Labels and values on shared tracks, or values under labels; one column below 704 px. The address is truncated: hover it for the whole value.",
        |ui| {
            ui.add(
                DescriptionList::new([
                    DescriptionRow::new("Owner", "Ada Lovelace").secondary("Since March 2026"),
                    DescriptionRow::new("Status", "In review"),
                    DescriptionRow::new("Pages", "0"),
                    DescriptionRow::new("Created", "Dec 1, 2026"),
                    DescriptionRow::new(
                        "Summary",
                        "Quarterly figures for the northern region, with the notes from the planning meeting and the open questions.",
                    )
                    .span(RowSpan::Full),
                    DescriptionRow::new(
                        "Address",
                        "Flat 4, 221 Long Meadow Road, Riverside Business Park, Northfield",
                    )
                    .truncate(true),
                    DescriptionRow::new("Size", "2.4 MB"),
                    DescriptionRow::new("Format", "Spreadsheet"),
                ])
                .stacked(state.stacked)
                .columns(state.columns),
            );
        },
    );
}

/// 2026-12-14 12:00:00 UTC, the lab's clock at start.
const START: f64 = 1_797_249_600.0;

/// Relative times around a lab clock that ticks with the app.
pub fn relative_time(ui: &mut Ui) {
    let now = START + ui.input(|input| input.time);
    section(
        ui,
        "Words",
        "Relative to the lab's clock (it starts at noon, Dec 14, 2026 UTC); the absolute date shows on hover.",
        |ui| {
            let values = [
                ("Just now", "2026-12-14T11:59:40Z"),
                ("Minutes", "2026-12-14T11:42:00Z"),
                ("Hours", "2026-12-14T07:10:00Z"),
                ("Ahead", "2026-12-14T15:00:00Z"),
                ("A date", "2026-12-13"),
                ("Days", "2026-12-10T09:00:00Z"),
                ("Next week", "2026-12-18"),
                ("Farther", "2026-10-02T16:45:00Z"),
            ];
            egui::Grid::new("relative-times")
                .num_columns(3)
                .spacing([24.0, 8.0])
                .show(ui, |ui| {
                    for (name, value) in values {
                        caption(ui, name);
                        ui.monospace(value);
                        ui.add(RelativeTime::new(value, now));
                        ui.end_row();
                    }
                    caption(ui, "Unreadable");
                    ui.monospace("soon");
                    ui.add(RelativeTime::new("soon", now).placeholder("Not set"));
                    ui.end_row();
                });
        },
    );
}
