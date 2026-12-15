//! The data view labs: timeline. The lab owns the items and applies each change, as an owner
//! does.

use std::collections::BTreeSet;

use egui::Ui;
use rusty_components::{
    Checkbox, Date, SegmentedChoice, SelectionMode, Size, Timeline, TimelineDependency,
    TimelineItem, TimelineRow, TimelineScale, Tone,
};

use crate::section::{caption, section};

fn day(text: &str) -> Date {
    Date::parse(text).unwrap_or_else(|| Date::from_days(0))
}

/// The data view labs' state.
#[derive(Debug, Default)]
pub struct DataViewState {
    timeline: TimelineLab,
}

/// The timeline lab's plan.
#[derive(Debug)]
struct TimelineLab {
    rows: Vec<TimelineRow>,
    items: Vec<TimelineItem>,
    dependencies: Vec<TimelineDependency>,
    scale: TimelineScale,
    selection: BTreeSet<String>,
    editable: bool,
    events: Vec<String>,
}

impl Default for TimelineLab {
    fn default() -> Self {
        let rows = vec![
            TimelineRow::new("discovery", "Discovery").children(vec![
                TimelineRow::new("interviews", "Interviews"),
                TimelineRow::new("survey", "Survey"),
            ]),
            TimelineRow::new("design", "Design").children(vec![
                TimelineRow::new("flows", "Flows"),
                TimelineRow::new("visuals", "Visuals"),
            ]),
            TimelineRow::new("build", "Build"),
            TimelineRow::new("launch", "Launch"),
        ];
        let items = vec![
            TimelineItem::bar(
                "i1",
                "interviews",
                "User interviews",
                day("2026-03-02"),
                day("2026-03-10"),
            )
            .progress(1.0)
            .tone(Tone::Success),
            TimelineItem::bar(
                "s1",
                "survey",
                "Survey",
                day("2026-03-05"),
                day("2026-03-16"),
            )
            .progress(0.7)
            .tone(Tone::Info),
            TimelineItem::bar(
                "f1",
                "flows",
                "Key flows",
                day("2026-03-11"),
                day("2026-03-24"),
            )
            .progress(0.4)
            .tone(Tone::Info),
            TimelineItem::bar(
                "v1",
                "visuals",
                "Visual design",
                day("2026-03-20"),
                day("2026-04-07"),
            )
            .progress(0.1),
            TimelineItem::bar(
                "b1",
                "build",
                "First build",
                day("2026-03-30"),
                day("2026-04-24"),
            )
            .tone(Tone::Warning),
            TimelineItem::milestone("m1", "launch", "Review", day("2026-04-08")),
            TimelineItem::milestone("m2", "launch", "Release", day("2026-04-28"))
                .tone(Tone::Danger)
                .read_only(true),
        ];
        let dependencies = vec![
            TimelineDependency::new("i1", "f1"),
            TimelineDependency::new("f1", "v1"),
            TimelineDependency::new("v1", "m1"),
            TimelineDependency::new("f1", "b1"),
            TimelineDependency::new("b1", "m2"),
        ];
        Self {
            rows,
            items,
            dependencies,
            scale: TimelineScale::Week,
            selection: BTreeSet::from(["f1".to_owned()]),
            editable: true,
            events: Vec::new(),
        }
    }
}

/// The timeline: zoom, groups, dependencies, today, moves, resizes and selection.
pub fn timeline(ui: &mut Ui, state: &mut DataViewState) {
    let state = &mut state.timeline;
    section(
        ui,
        "Plan",
        "Drag a bar to move it, drag its ends to resize it, or focus it and use the arrow keys (Shift changes its end). Collapse a group with its chevron. The release milestone is read-only; today is Mar 11.",
        |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    SegmentedChoice::new(
                        &mut state.scale,
                        TimelineScale::ALL.map(|scale| (scale, scale.name())),
                    )
                    .size(Size::Sm),
                );
                ui.add_space(16.0);
                ui.add(Checkbox::new(&mut state.editable, "Editable"));
            });
            ui.add_space(12.0);
            let response = Timeline::new("Product plan", &state.rows, &state.items)
                .dependencies(&state.dependencies)
                .scale(state.scale)
                .today(day("2026-03-11"))
                .selection(SelectionMode::Multiple, &mut state.selection)
                .editable(state.editable)
                .show(ui);
            if let Some(change) = response.change {
                let (start, end) = change.next.days();
                state.events.push(format!(
                    "{}: {} to {}",
                    change.next.label,
                    start.medium(),
                    end.medium()
                ));
                if let Some(item) = state
                    .items
                    .iter_mut()
                    .find(|item| item.id == change.next.id)
                {
                    *item = change.next;
                }
            }
            let selected: Vec<&str> = state
                .items
                .iter()
                .filter(|item| state.selection.contains(&item.id))
                .map(|item| item.label.as_str())
                .collect();
            caption(
                ui,
                &format!(
                    "Selected: {}. Last change: {}.",
                    if selected.is_empty() {
                        "nothing".to_owned()
                    } else {
                        selected.join(", ")
                    },
                    state.events.last().map_or("none", String::as_str)
                ),
            );
        },
    );
}
