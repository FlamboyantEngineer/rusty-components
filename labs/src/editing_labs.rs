//! The editing field labs: inline edit, tag group and tags input.

use std::collections::BTreeSet;

use egui::Ui;
use rusty_components::{
    DuplicateMatch, InlineEdit, InlineEditResponse, SelectionMode, Size, Tag, TagGroup,
    TagGroupSize, TagsInput, Tone, strings,
};

use crate::section::{caption, section};

/// A row of samples aligned at their tops, wrapping when narrow.
fn row(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    let layout = egui::Layout::left_to_right(egui::Align::Min).with_main_wrap(true);
    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 0.0), layout, |ui| {
        ui.spacing_mut().item_spacing = egui::vec2(16.0, 12.0);
        content(ui);
    });
}

/// A column of `width` inside a row.
fn column(ui: &mut Ui, width: f32, content: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, 0.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
            content(ui);
        },
    );
}

/// A save the lab runs later, as a host saving over the network would.
#[derive(Debug, Default)]
struct SlowSave {
    value: Option<String>,
    frames: u32,
}

/// What the editing samples keep between frames.
#[derive(Debug)]
pub struct EditingState {
    events: Vec<String>,
    titles: [String; 5],
    pending: [SlowSave; 2],
    errors: [Option<String>; 2],
    tags: Vec<Tag>,
    toned: Vec<Tag>,
    selection: BTreeSet<String>,
    single: BTreeSet<String>,
    labels: [Vec<String>; 5],
}

impl Default for EditingState {
    fn default() -> Self {
        let tag = |key: &str, text: &str| Tag::new(key, text);
        Self {
            events: Vec::new(),
            titles: [
                "Quarterly plan".to_owned(),
                String::new(),
                "Saved after a moment".to_owned(),
                "Fails to save".to_owned(),
                "Locked title".to_owned(),
            ],
            pending: [SlowSave::default(), SlowSave::default()],
            errors: [None, None],
            tags: vec![
                tag("design", "Design"),
                tag("research", "Research"),
                tag("archived", "Archived").disabled(true),
                tag("review", "Review"),
                tag("long", "A much longer tag that may not fit"),
            ],
            toned: vec![
                tag("info", "Info").tone(Tone::Info),
                tag("done", "Done").tone(Tone::Success),
                tag("risk", "At risk").tone(Tone::Warning),
                tag("blocked", "Blocked").tone(Tone::Danger),
                tag("plain", "Neutral"),
            ],
            selection: BTreeSet::from(["research".to_owned()]),
            single: BTreeSet::new(),
            labels: [
                vec!["design".to_owned(), "draft".to_owned()],
                Vec::new(),
                vec!["north".to_owned(), "south".to_owned(), "east".to_owned()],
                vec!["one".to_owned(), "two".to_owned()],
                vec!["locked".to_owned(), "values".to_owned()],
            ],
        }
    }
}

impl EditingState {
    /// The lab's event log, newest last.
    pub fn events(&self) -> &[String] {
        &self.events
    }

    fn log(&mut self, event: String) {
        self.events.push(event);
        if self.events.len() > 40 {
            self.events.remove(0);
        }
    }

    fn log_edit(&mut self, label: &str, edit: &InlineEditResponse) {
        if edit.opened {
            self.log(format!("{label} opened"));
        }
        if edit.cancelled {
            self.log(format!("{label} cancelled"));
        }
        if let Some(value) = &edit.save {
            self.log(format!("{label} saves {value:?}"));
        }
    }
}

/// The inline edit lab.
pub fn inline_edit(ui: &mut Ui, state: &mut EditingState) {
    // The slow saves land after half a second; the failing one fails.
    for (index, slow) in state.pending.iter_mut().enumerate() {
        if let Some(value) = &slow.value {
            slow.frames += 1;
            if slow.frames > 30 {
                if index == 0 {
                    state.titles[2].clone_from(value);
                } else {
                    state.errors[1] = Some(strings::SAVE_FAILED.to_owned());
                }
                slow.value = None;
            }
            ui.ctx().request_repaint();
        }
    }
    let mut edits = Vec::new();
    section(
        ui,
        "Inline edit",
        "A value read in place: a press, Enter, Space or F2 opens its editor; Enter or leaving \
         saves, Escape cancels. A save may take a while, and a failed one keeps the editor open.",
        |ui| {
            row(ui, |ui| {
                column(ui, 300.0, |ui| {
                    caption(ui, "Saves at once");
                    let edit = InlineEdit::new("Title", &state.titles[0]).show(ui);
                    if let Some(value) = &edit.save {
                        state.titles[0].clone_from(value);
                    }
                    edits.push(("Title", edit));
                });
                column(ui, 300.0, |ui| {
                    caption(ui, "Empty, with a placeholder and buttons");
                    let edit = InlineEdit::new("Subtitle", &state.titles[1])
                        .placeholder("Add a subtitle")
                        .show_actions(true)
                        .show(ui);
                    if let Some(value) = &edit.save {
                        state.titles[1].clone_from(value);
                    }
                    edits.push(("Subtitle", edit));
                });
            });
            row(ui, |ui| {
                column(ui, 300.0, |ui| {
                    caption(ui, "Saves after a moment");
                    let edit = InlineEdit::new("Slow title", &state.titles[2])
                        .show_actions(true)
                        .pending(state.pending[0].value.is_some())
                        .show(ui);
                    if let Some(value) = &edit.save {
                        state.pending[0] = SlowSave {
                            value: Some(value.clone()),
                            frames: 0,
                        };
                    }
                    edits.push(("Slow title", edit));
                });
                column(ui, 300.0, |ui| {
                    caption(ui, "Fails to save");
                    let edit = InlineEdit::new("Failing title", &state.titles[3])
                        .pending(state.pending[1].value.is_some())
                        .error(state.errors[1].as_deref())
                        .default_editing(true)
                        .show(ui);
                    if let Some(value) = &edit.save {
                        state.errors[1] = None;
                        state.pending[1] = SlowSave {
                            value: Some(value.clone()),
                            frames: 0,
                        };
                    }
                    if edit.closed {
                        state.errors[1] = None;
                    }
                    edits.push(("Failing title", edit));
                });
                column(ui, 240.0, |ui| {
                    caption(ui, "Disabled");
                    let edit = InlineEdit::new("Locked", &state.titles[4])
                        .enabled(false)
                        .show(ui);
                    edits.push(("Locked", edit));
                });
            });
        },
    );
    for (label, edit) in edits {
        state.log_edit(label, &edit);
    }
}

/// The tag group lab.
pub fn tag_group(ui: &mut Ui, state: &mut EditingState) {
    let mut removed = Vec::new();
    let mut changed = Vec::new();
    section(
        ui,
        "Tag group",
        "One tab stop: the arrows move between tags and wrap. Delete or Backspace removes the \
         focused tag, or every selected one; presses select.",
        |ui| {
            row(ui, |ui| {
                column(ui, 360.0, |ui| {
                    caption(ui, "Removable, several selectable");
                    let group = TagGroup::new("Topics")
                        .removable(true)
                        .selection_mode(SelectionMode::Multiple)
                        .show(ui, &state.tags, &mut state.selection);
                    removed.extend(group.removed.clone());
                    if group.selection_changed {
                        changed.push("Topics");
                    }
                    if state.tags.is_empty() && ui.button("Put the tags back").clicked() {
                        state.tags = EditingState::default().tags;
                    }
                });
                column(ui, 320.0, |ui| {
                    caption(ui, "Tones, one selectable");
                    let group = TagGroup::new("Statuses")
                        .selection_mode(SelectionMode::Single)
                        .show(ui, &state.toned, &mut state.single);
                    if group.selection_changed {
                        changed.push("Statuses");
                    }
                });
            });
            row(ui, |ui| {
                for (size, name) in [
                    (TagGroupSize::Sm, "Small"),
                    (TagGroupSize::Md, "Medium"),
                    (TagGroupSize::Lg, "Large"),
                ] {
                    column(ui, 220.0, |ui| {
                        caption(ui, name);
                        let _ = TagGroup::new(format!("{name} tags"))
                            .size(size)
                            .tone(Tone::Info)
                            .show(
                                ui,
                                state.toned.get(..3).unwrap_or_default(),
                                &mut BTreeSet::new(),
                            );
                    });
                }
                column(ui, 200.0, |ui| {
                    caption(ui, "Empty");
                    let _ = TagGroup::new("No tags").empty_state("No tags yet").show(
                        ui,
                        &[],
                        &mut BTreeSet::new(),
                    );
                });
            });
        },
    );
    if !removed.is_empty() {
        state
            .tags
            .retain(|tag| !removed.iter().any(|key| key == tag.key()));
        state.log(format!("Topics removed {removed:?}"));
    }
    for name in changed {
        let selection = if name == "Topics" {
            &state.selection
        } else {
            &state.single
        };
        let text = format!("{name} selected {selection:?}");
        state.log(text);
    }
}

/// The tags input lab.
pub fn tags_input(ui: &mut Ui, state: &mut EditingState) {
    let mut commits = Vec::new();
    section(
        ui,
        "Tags input",
        "Enter, a comma or a pasted list adds tags; a duplicate or a tag past the most stays in \
         the input. Backspace in the empty input reaches the last tag.",
        |ui| {
            row(ui, |ui| {
                column(ui, 320.0, |ui| {
                    let field = TagsInput::new("Labels", &mut state.labels[0])
                        .placeholder("Add a label")
                        .description("Separate labels with commas.")
                        .show_restore_button(true)
                        .width(320.0)
                        .show(ui);
                    commits.push(("Labels", field.committed));
                });
                column(ui, 320.0, |ui| {
                    let field = TagsInput::new("Recipients", &mut state.labels[1])
                        .placeholder("Up to three")
                        .max_values(3)
                        .duplicate_match(DuplicateMatch::Exact)
                        .add_on_blur(true)
                        .required(true)
                        .validation_mode(rusty_components::ValidationMode::Blur)
                        .width(320.0)
                        .show(ui);
                    commits.push(("Recipients", field.committed));
                });
            });
            row(ui, |ui| {
                column(ui, 320.0, |ui| {
                    let field = TagsInput::new("Regions", &mut state.labels[2])
                        .description("Enter or F2 on a tag, or a double click, edits it.")
                        .allows_editing(true)
                        .validate_tag(|tag| {
                            (tag.len() > 12).then(|| "Use 12 characters or fewer.".to_owned())
                        })
                        .width(320.0)
                        .show(ui);
                    commits.push(("Regions", field.committed));
                });
                column(ui, 260.0, |ui| {
                    let field = TagsInput::new("Small", &mut state.labels[3])
                        .size(Size::Sm)
                        .width(260.0)
                        .show(ui);
                    commits.push(("Small", field.committed));
                });
            });
            row(ui, |ui| {
                column(ui, 320.0, |ui| {
                    let _ = TagsInput::new("Read-only labels", &mut state.labels[4])
                        .read_only(true)
                        .width(320.0)
                        .show(ui);
                });
                column(ui, 320.0, |ui| {
                    let mut disabled = state.labels[4].clone();
                    let _ = TagsInput::new("Disabled labels", &mut disabled)
                        .enabled(false)
                        .width(320.0)
                        .show(ui);
                });
            });
        },
    );
    for (label, committed) in commits {
        if let Some(value) = committed {
            state.log(format!("{label} committed {value:?}"));
        }
    }
}
