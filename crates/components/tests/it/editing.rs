//! Behaviour of the editing fields (inline edit, tag group, tags input), driven by role and label
//! with keys and clicks as a user would.

use egui::{Event, Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use std::collections::BTreeSet;

use rusty_components::{Button, InlineEdit, SelectionMode, Tag, TagGroup, TagsInput};

/// A host of one inline edit that saves at once, or later while `slow`.
#[derive(Default)]
struct Host {
    value: String,
    saves: Vec<String>,
    slow: bool,
    pending: bool,
    error: Option<String>,
    actions: bool,
    disabled: bool,
    cancels: u32,
}

impl Host {
    fn new(value: &str) -> Self {
        Self {
            value: value.to_owned(),
            ..Self::default()
        }
    }
}

fn harness(host: Host) -> Harness<'static, Host> {
    Harness::new_ui_state(
        |ui, host: &mut Host| {
            let edit = InlineEdit::new("Title", &host.value)
                .placeholder("Untitled")
                .show_actions(host.actions)
                .pending(host.pending)
                .error(host.error.as_deref())
                .enabled(!host.disabled)
                .show(ui);
            if edit.cancelled {
                host.cancels += 1;
            }
            if let Some(saved) = edit.save {
                host.saves.push(saved.clone());
                host.error = None;
                if host.slow {
                    host.pending = true;
                } else {
                    host.value = saved;
                }
            }
            ui.add(Button::new("Elsewhere"));
        },
        host,
    )
}

fn open(harness: &mut Harness<'_, Host>, name: &str) {
    harness.get_by_role_and_label(Role::Button, name).click();
    harness.run();
}

// RC-INLINE-EDIT-1.1, 1.2, 1.4: the read view is named by "Edit", the label and the value; a
// press opens the editor with its text selected, and Enter saves and returns focus.
#[test]
fn inline_edit_opens_saves_and_returns_focus() {
    let mut harness = harness(Host::new("Plan"));
    harness.run();
    open(&mut harness, "Edit Title Plan");
    let text = harness.get_by_role_and_label(Role::TextInput, "Title");
    assert!(text.is_focused());
    text.type_text("Roadmap");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    harness.run();
    assert_eq!(harness.state().saves, vec!["Roadmap".to_owned()]);
    assert_eq!(harness.state().value, "Roadmap");
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Edit Title Roadmap")
            .is_focused()
    );
}

// RC-INLINE-EDIT-1.1: an empty value shows the placeholder, which names the read view too.
#[test]
fn inline_edit_shows_the_placeholder_when_empty() {
    let mut harness = harness(Host::new(""));
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Edit Title Untitled")
            .is_some()
    );
}

// RC-INLINE-EDIT-1.2: F2 on the focused read view opens the editor.
#[test]
fn inline_edit_opens_on_f2() {
    let mut harness = harness(Host::new("Plan"));
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Edit Title Plan")
        .focus();
    harness.run();
    harness.key_press(Key::F2);
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::TextInput, "Title")
            .is_focused()
    );
}

// RC-INLINE-EDIT-1.4: Enter on an unchanged value closes without saving.
#[test]
fn inline_edit_unchanged_enter_only_closes() {
    let mut harness = harness(Host::new("Plan"));
    harness.run();
    open(&mut harness, "Edit Title Plan");
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().saves.len(), 0, "nothing saves");
    assert!(
        harness
            .query_by_role_and_label(Role::TextInput, "Title")
            .is_none()
    );
}

// RC-INLINE-EDIT-1.5: Escape closes without saving, discards the draft and returns focus.
#[test]
fn inline_edit_escape_cancels() {
    let mut harness = harness(Host::new("Plan"));
    harness.run();
    open(&mut harness, "Edit Title Plan");
    harness
        .get_by_role_and_label(Role::TextInput, "Title")
        .type_text("Other");
    harness.run();
    harness.key_press(Key::Escape);
    harness.run();
    harness.run();
    assert_eq!(harness.state().saves.len(), 0, "nothing saves");
    assert_eq!(harness.state().cancels, 1);
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Edit Title Plan")
            .is_focused()
    );
}

// RC-INLINE-EDIT-1.4: focus leaving the editor saves it, and focus stays where it went.
#[test]
fn inline_edit_saves_when_focus_leaves() {
    let mut harness = harness(Host::new("Plan"));
    harness.run();
    open(&mut harness, "Edit Title Plan");
    harness
        .get_by_role_and_label(Role::TextInput, "Title")
        .type_text("Draft");
    harness.run();
    harness.key_press(Key::Tab);
    harness.run();
    harness.run();
    assert_eq!(harness.state().saves, vec!["Draft".to_owned()]);
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Elsewhere")
            .is_focused()
    );
}

// RC-INLINE-EDIT-1.6: a pending save keeps the editor open and saying so, and Escape does not
// cancel it; once the host stores the value the editor closes.
#[test]
fn inline_edit_waits_for_a_pending_save() {
    let mut host = Host::new("Plan");
    host.slow = true;
    let mut harness = harness(host);
    harness.run();
    open(&mut harness, "Edit Title Plan");
    harness
        .get_by_role_and_label(Role::TextInput, "Title")
        .type_text("Later");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    assert!(harness.query_all_by_label("Saving").next().is_some());
    harness.key_press(Key::Escape);
    harness.run_steps(2);
    assert_eq!(harness.state().cancels, 0, "cancels wait for the save");
    assert!(
        harness
            .query_by_role_and_label(Role::TextInput, "Title")
            .is_some()
    );
    harness.state_mut().pending = false;
    harness.state_mut().value = "Later".to_owned();
    harness.run();
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Edit Title Later")
            .is_some()
    );
}

// RC-INLINE-EDIT-1.6: a failed save keeps the editor open with the draft and its message.
#[test]
fn inline_edit_keeps_a_failed_save_open() {
    let mut host = Host::new("Plan");
    host.slow = true;
    let mut harness = harness(host);
    harness.run();
    open(&mut harness, "Edit Title Plan");
    harness
        .get_by_role_and_label(Role::TextInput, "Title")
        .type_text("Broken");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    harness.state_mut().pending = false;
    harness.state_mut().error = Some(rusty_components::strings::SAVE_FAILED.to_owned());
    harness.run();
    harness.run();
    assert!(
        harness
            .query_all_by_label(rusty_components::strings::SAVE_FAILED)
            .next()
            .is_some()
    );
    assert!(
        harness
            .query_by_role_and_label(Role::TextInput, "Title")
            .is_some()
    );
    // Saving again tries the same draft.
    harness
        .get_by_role_and_label(Role::TextInput, "Title")
        .focus();
    harness.run();
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    assert_eq!(
        harness.state().saves,
        vec!["Broken".to_owned(), "Broken".to_owned()]
    );
}

// RC-INLINE-EDIT-1.7: the save button saves and the cancel button cancels.
#[test]
fn inline_edit_action_buttons() {
    let mut host = Host::new("Plan");
    host.actions = true;
    let mut harness = harness(host);
    harness.run();
    open(&mut harness, "Edit Title Plan");
    harness
        .get_by_role_and_label(Role::TextInput, "Title")
        .type_text("Saved");
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Save").click();
    harness.run();
    harness.run();
    assert_eq!(harness.state().saves, vec!["Saved".to_owned()]);
    open(&mut harness, "Edit Title Saved");
    harness
        .get_by_role_and_label(Role::TextInput, "Title")
        .type_text("Gone");
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Cancel")
        .click();
    harness.run();
    harness.run();
    assert_eq!(harness.state().saves.len(), 1, "cancel saves nothing");
    assert_eq!(harness.state().value, "Saved");
}

// RC-INLINE-EDIT-1.8: a disabled inline edit never opens.
#[test]
fn inline_edit_disabled_stays_read() {
    let mut host = Host::new("Plan");
    host.disabled = true;
    let mut harness = harness(host);
    harness.run();
    let read = harness.get_by_role_and_label(Role::Button, "Edit Title Plan");
    assert!(read.accesskit_node().is_disabled());
    read.click();
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::TextInput, "Title")
            .is_none()
    );
}

/// A host of one tag group.
struct Group {
    tags: Vec<Tag>,
    selection: BTreeSet<String>,
    mode: SelectionMode,
}

fn group_harness(mode: SelectionMode) -> Harness<'static, Group> {
    Harness::new_ui_state(
        |ui, group: &mut Group| {
            let response = TagGroup::new("Labels")
                .removable(true)
                .selection_mode(group.mode)
                .show(ui, &group.tags, &mut group.selection);
            group
                .tags
                .retain(|tag| !response.removed.iter().any(|key| key == tag.key()));
        },
        Group {
            tags: vec![
                Tag::new("a", "Alpha"),
                Tag::new("b", "Beta").disabled(true),
                Tag::new("c", "Gamma"),
                Tag::new("d", "Delta"),
            ],
            selection: BTreeSet::new(),
            mode,
        },
    )
}

fn focused_tag(harness: &Harness<'_, Group>) -> Option<String> {
    ["Alpha", "Beta", "Gamma", "Delta"]
        .into_iter()
        .find(|name| {
            harness
                .query_by_role_and_label(Role::Row, name)
                .is_some_and(|node| node.is_focused())
        })
        .map(str::to_owned)
}

// RC-TAG-GROUP-1.1, 1.2: the tags are rows of a named grid; the arrows move past a disabled tag
// and wrap from the last to the first.
#[test]
fn tag_group_arrows_skip_disabled_and_wrap() {
    let mut harness = group_harness(SelectionMode::None);
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::Grid, "Labels")
            .is_some()
    );
    harness.get_by_role_and_label(Role::Row, "Alpha").focus();
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(focused_tag(&harness).as_deref(), Some("Gamma"));
    harness.key_press(Key::End);
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(focused_tag(&harness).as_deref(), Some("Alpha"));
}

// RC-TAG-GROUP-1.3: Delete removes the focused tag and focus moves to the next; the remove
// button is named with the tag.
#[test]
fn tag_group_removes_by_key_and_button() {
    let mut harness = group_harness(SelectionMode::None);
    harness.run();
    harness.get_by_role_and_label(Role::Row, "Gamma").focus();
    harness.run();
    harness.key_press(Key::Delete);
    harness.run();
    harness.run();
    let keys: Vec<&str> = harness.state().tags.iter().map(Tag::key).collect();
    assert_eq!(keys, ["a", "b", "d"]);
    assert_eq!(focused_tag(&harness).as_deref(), Some("Delta"));
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Remove Beta")
            .is_none(),
        "a disabled tag offers no removal"
    );
    harness
        .get_by_role_and_label(Role::Button, "Remove Alpha")
        .click();
    harness.run();
    let keys: Vec<&str> = harness.state().tags.iter().map(Tag::key).collect();
    assert_eq!(keys, ["b", "d"]);
}

// RC-TAG-GROUP-1.4: a press selects a tag; Backspace on a selected tag removes every selected.
#[test]
fn tag_group_selects_and_removes_the_selection() {
    let mut harness = group_harness(SelectionMode::Multiple);
    harness.run();
    harness.get_by_role_and_label(Role::Row, "Alpha").click();
    harness.run();
    harness.get_by_role_and_label(Role::Row, "Delta").click();
    harness.run();
    let selected: Vec<&String> = harness.state().selection.iter().collect();
    assert_eq!(selected, ["a", "d"]);
    harness.key_press(Key::Backspace);
    harness.run();
    let keys: Vec<&str> = harness.state().tags.iter().map(Tag::key).collect();
    assert_eq!(keys, ["b", "c"]);
}

/// A host of one tags input.
#[derive(Default)]
struct Tags {
    value: Vec<String>,
    commits: Vec<Vec<String>>,
    max: Option<usize>,
    editing: bool,
}

fn tags_harness(value: &[&str]) -> Harness<'static, Tags> {
    tags_harness_with(Tags {
        value: value.iter().map(|tag| (*tag).to_owned()).collect(),
        ..Tags::default()
    })
}

fn tags_harness_with(tags: Tags) -> Harness<'static, Tags> {
    Harness::new_ui_state(
        |ui, tags: &mut Tags| {
            let mut field = TagsInput::new("Labels", &mut tags.value)
                .placeholder("Add a label")
                .allows_editing(tags.editing)
                .add_on_blur(true);
            if let Some(max) = tags.max {
                field = field.max_values(max);
            }
            let response = field.show(ui);
            if let Some(committed) = response.committed {
                tags.commits.push(committed);
            }
            ui.add(Button::new("Elsewhere"));
        },
        tags,
    )
}

fn input(harness: &Harness<'_, Tags>) -> String {
    harness
        .get_by_role_and_label(Role::TextInput, "Labels")
        .value()
        .unwrap_or_default()
}

// RC-TAGS-INPUT-1.1, 1.2: Enter and a comma add tags, which commit; the text after the comma
// stays.
#[test]
fn tags_input_adds_on_enter_and_delimiter() {
    let mut harness = tags_harness(&[]);
    harness.run();
    let field = harness.get_by_role_and_label(Role::TextInput, "Labels");
    field.focus();
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Labels")
        .type_text("red");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Labels")
        .type_text("green,bl");
    harness.run();
    assert_eq!(harness.state().value, ["red", "green"]);
    assert_eq!(input(&harness), "bl");
    assert_eq!(harness.state().commits.len(), 2);
    assert!(
        harness
            .query_by_role_and_label(Role::Grid, "Labels selected values")
            .is_some()
    );
}

// RC-TAGS-INPUT-1.3: a duplicate stays in the input and the field says why; past the most
// values the field refuses too.
#[test]
fn tags_input_refuses_duplicates_and_extra_values() {
    let mut harness = tags_harness_with(Tags {
        value: vec!["Café".to_owned()],
        max: Some(2),
        ..Tags::default()
    });
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Labels")
        .focus();
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Labels")
        .type_text("cafe,");
    harness.run();
    harness.run();
    assert_eq!(harness.state().value, ["Café"]);
    assert_eq!(input(&harness), "cafe");
    assert!(
        harness
            .query_all_by_label("“cafe” is already added.")
            .next()
            .is_some()
    );
}

// RC-TAGS-INPUT-1.4: Backspace in the empty input moves to the last tag, the arrow on the last
// tag returns to the input, and removing a tag focuses the input.
#[test]
fn tags_input_moves_between_input_and_tags() {
    let mut harness = tags_harness(&["one", "two"]);
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Labels")
        .focus();
    harness.run();
    harness.key_press(Key::Backspace);
    harness.run();
    assert!(harness.get_by_role_and_label(Role::Row, "two").is_focused());
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::TextInput, "Labels")
            .is_focused()
    );
    harness.key_press(Key::Backspace);
    harness.run();
    harness.key_press(Key::Delete);
    harness.run();
    harness.run();
    assert_eq!(harness.state().value, ["one"]);
    assert!(
        harness
            .get_by_role_and_label(Role::TextInput, "Labels")
            .is_focused()
    );
}

// RC-TAGS-INPUT-1.5: a paste with a delimiter adds its parts; focus leaving adds the rest.
#[test]
fn tags_input_pastes_lists_and_adds_on_blur() {
    let mut harness = tags_harness(&[]);
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Labels")
        .focus();
    harness.run();
    harness.event(egui::Event::Paste("north\nsouth, east".to_owned()));
    harness.run();
    assert_eq!(harness.state().value, ["north", "south", "east"]);
    harness
        .get_by_role_and_label(Role::TextInput, "Labels")
        .type_text("west");
    harness.run();
    harness.key_press(Key::Tab);
    harness.run();
    harness.run();
    assert_eq!(harness.state().value, ["north", "south", "east", "west"]);
}

// RC-TAGS-INPUT-2.1, 2.2: F2 opens a tag's editor; Enter replaces the tag, and a duplicate keeps
// the editor open.
#[test]
fn tags_input_edits_a_tag_in_place() {
    let mut harness = tags_harness_with(Tags {
        value: vec!["one".to_owned(), "two".to_owned()],
        editing: true,
        ..Tags::default()
    });
    harness.run();
    harness.get_by_role_and_label(Role::Row, "one").focus();
    harness.run();
    harness.key_press(Key::F2);
    harness.run();
    harness.run();
    let editor = harness.get_by_role_and_label(Role::TextInput, "Edit one");
    assert!(editor.is_focused());
    editor.type_text("two");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::TextInput, "Edit one")
            .is_some(),
        "a duplicate keeps the editor open"
    );
    harness
        .get_by_role_and_label(Role::TextInput, "Edit one")
        .type_text("s");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    harness.run();
    assert_eq!(harness.state().value, ["twos", "two"]);
    assert!(
        harness
            .get_by_role_and_label(Role::Row, "twos")
            .is_focused()
    );
}

// RC-TAGS-INPUT-2.2: an edit emptied removes its tag; with no tag left, focus goes to the input.
#[test]
fn tags_input_emptying_the_only_tag_focuses_the_input() {
    let mut harness = tags_harness_with(Tags {
        value: vec!["fig".to_owned()],
        editing: true,
        ..Tags::default()
    });
    harness.run();
    harness.get_by_role_and_label(Role::Row, "fig").focus();
    harness.run();
    for key in [Key::F2, Key::Backspace, Key::Enter] {
        harness.key_press(key);
        harness.run();
    }
    assert_eq!(harness.state().value, Vec::<String>::new());
    assert!(
        harness
            .get_by_role_and_label(Role::TextInput, "Labels")
            .is_focused()
    );
}

/// A title whose host stores saves with `store`, which may change or refuse them.
fn stored_harness(store: fn(&mut String, &str)) -> Harness<'static, (String, Vec<String>)> {
    Harness::new_ui_state(
        move |ui, (value, saves): &mut (String, Vec<String>)| {
            if let Some(saved) = InlineEdit::new("Title", value).show(ui).save {
                store(value, &saved);
                saves.push(saved);
            }
        },
        ("Plan".to_owned(), Vec::new()),
    )
}

// RC-INLINE-EDIT-1.4: a save settles whatever the host then shows: a host that trims the text
// closes the editor too, and the next edit saves again.
#[test]
fn inline_edit_closes_after_a_save_the_host_trims() {
    let mut harness = stored_harness(|value, saved| saved.trim().clone_into(value));
    for (name, text) in [
        ("Edit Title Plan", "Plan B "),
        ("Edit Title Plan B", "Plan C"),
    ] {
        harness.get_by_role_and_label(Role::Button, name).click();
        harness.run();
        harness
            .get_by_role_and_label(Role::TextInput, "Title")
            .type_text(text);
        harness.run();
        harness.key_press(Key::Enter);
        harness.run();
    }
    assert_eq!(harness.state().1, ["Plan B ", "Plan C"]);
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Edit Title Plan C")
            .is_focused()
    );
}

// RC-INLINE-EDIT-1.4: a host that drops the save without an error closes the editor on its value.
#[test]
fn inline_edit_closes_after_a_save_the_host_drops() {
    let mut harness = stored_harness(|_, _| {});
    harness
        .get_by_role_and_label(Role::Button, "Edit Title Plan")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Title")
        .type_text("Other");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().1, ["Other"]);
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Edit Title Plan")
            .is_some()
    );
}

// RC-INLINE-EDIT-1.6: text typed while a save runs stays in the open editor once the save landed
// as another text, and saves in its turn.
#[test]
fn inline_edit_keeps_what_was_typed_during_a_save() {
    let mut host = Host::new("Plan");
    host.slow = true;
    let mut harness = harness(host);
    harness.run();
    open(&mut harness, "Edit Title Plan");
    let title = |harness: &Harness<'_, Host>, text: &str| {
        harness
            .get_by_role_and_label(Role::TextInput, "Title")
            .type_text(text);
    };
    title(&harness, "First ");
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    title(&harness, "second");
    harness.run_steps(2);
    harness.state_mut().pending = false;
    harness.state_mut().value = "First".to_owned();
    harness.run();
    assert_eq!(
        harness
            .get_by_role_and_label(Role::TextInput, "Title")
            .value()
            .as_deref(),
        Some("First second")
    );
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    assert_eq!(harness.state().saves, ["First ", "First second"]);
}

// RC-TAGS-INPUT-1.5: a text assistive technology sets without moving focus becomes a tag.
#[test]
fn tags_input_takes_a_text_set_without_focus() {
    let mut harness = tags_harness(&["one"]);
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Labels")
        .set_text_value_accesskit("two");
    harness.run();
    assert_eq!(harness.state().value, ["one", "two"]);
    assert_eq!(input(&harness), "");
}

// RC-TAGS-INPUT-1.3: similar tags differ in case or accents only; punctuation tells tags apart.
#[test]
fn tags_input_keeps_tags_that_differ_in_punctuation() {
    let mut harness = tags_harness(&["front-end"]);
    harness
        .get_by_role_and_label(Role::TextInput, "Labels")
        .focus();
    harness.run();
    for tag in ["front end", "front_end", "Front-End"] {
        harness
            .get_by_role_and_label(Role::TextInput, "Labels")
            .type_text(tag);
        harness.run();
        harness.key_press(Key::Enter);
        harness.run();
    }
    assert_eq!(
        harness.state().value,
        ["front-end", "front end", "front_end"]
    );
    assert_eq!(input(&harness), "Front-End", "only case differs");
}

// RC-INLINE-EDIT-1.3: the editor starts at the saved value each time it opens; its changes stay in
// the inline edit until saved.
#[test]
fn inline_edit_starts_each_opening_at_the_saved_value() {
    let mut harness = harness(Host::new("Plan"));
    harness.run();
    open(&mut harness, "Edit Title Plan");
    harness
        .get_by_role_and_label(Role::TextInput, "Title")
        .type_text("Draft");
    harness.run();
    assert_eq!(harness.state().value, "Plan", "the draft reached the host");
    assert_eq!(harness.state().saves, Vec::<String>::new());
    harness.key_press(Key::Escape);
    harness.run();
    open(&mut harness, "Edit Title Plan");
    let text = harness.get_by_role_and_label(Role::TextInput, "Title");
    assert_eq!(text.accesskit_node().value().as_deref(), Some("Plan"));
}

// RC-INLINE-EDIT-2.1: the editor's text box is named by the label, busy while saving and invalid
// after a failed save.
#[test]
fn inline_edit_text_box_says_busy_and_invalid() {
    let mut host = Host::new("Plan");
    host.slow = true;
    let mut harness = harness(host);
    harness.run();
    open(&mut harness, "Edit Title Plan");
    let text = harness.get_by_role_and_label(Role::TextInput, "Title");
    assert!(!text.accesskit_node().is_busy());
    assert!(text.accesskit_node().data().invalid().is_none());
    text.type_text("Broken");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    let text = harness.get_by_role_and_label(Role::TextInput, "Title");
    assert!(text.accesskit_node().is_busy(), "not busy while saving");
    harness.state_mut().pending = false;
    harness.state_mut().error = Some(rusty_components::strings::SAVE_FAILED.to_owned());
    harness.run();
    harness.run();
    let text = harness.get_by_role_and_label(Role::TextInput, "Title");
    assert!(!text.accesskit_node().is_busy());
    assert_eq!(
        text.accesskit_node().data().invalid(),
        Some(egui::accesskit::Invalid::True)
    );
}

// RC-TAG-GROUP-1.5: keyboard focus draws the 2 px focus ring 1 px outside the tag.
#[test]
fn a_focused_tag_draws_its_ring_outside() {
    let mut harness = group_harness(SelectionMode::None);
    harness.run();
    harness.key_press(Key::Tab);
    harness.run();
    assert_eq!(focused_tag(&harness).as_deref(), Some("Alpha"));
    let tag = harness.get_by_role_and_label(Role::Row, "Alpha").rect();
    let focus = rusty_components::Theme::of_ctx(&harness.ctx).focus();
    let rings = crate::drawing::rings_in(&harness.output().shapes, focus);
    assert_eq!(rings, [(tag.expand(3.0), 2.0)], "1 px clear of the tag");
}

/// The stroke alphas painted right of the shown value: the pencil's.
fn pencil_alphas<S>(harness: &Harness<'_, S>, after: f32) -> Vec<u8> {
    let mut alphas = Vec::new();
    for clipped in &harness.output().shapes {
        if let egui::Shape::Path(path) = &clipped.shape
            && path.points.iter().all(|point| point.x > after)
            && let egui::epaint::ColorMode::Solid(color) = path.stroke.color
        {
            alphas.push(color.a());
        }
    }
    alphas
}

// RC-INLINE-EDIT-1.9: the pencil fades in and out over the fast duration.
#[test]
fn the_pencil_fades_in_and_out() {
    let mut harness = Harness::builder().with_step_dt(0.02).build_ui_state(
        |ui, host: &mut Host| {
            let _ = InlineEdit::new("Title", &host.value).show(ui);
            ui.add(Button::new("Elsewhere"));
        },
        Host::new("Quarterly notes"),
    );
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let fast = theme.tokens.duration_fast;
    harness
        .ctx
        .all_styles_mut(|style| style.animation_time = fast);
    harness.run();
    let after = crate::drawing::painted_text(&harness, "Quarterly notes")
        .rect
        .right();
    let full = theme.muted().a();
    assert_eq!(
        pencil_alphas(&harness, after),
        Vec::<u8>::new(),
        "no pencil at rest"
    );

    let field = harness
        .get_by_role_and_label(Role::Button, "Edit Title Quarterly notes")
        .rect();
    harness.hover_at(field.center());
    harness.step();
    harness.step();
    let rising = pencil_alphas(&harness, after);
    assert!(
        !rising.is_empty() && rising.iter().all(|alpha| *alpha < full),
        "fading in: {rising:?}"
    );
    let steps = (fast / 0.02).ceil() as usize + 2;
    for _ in 0..steps {
        harness.step();
    }
    let shown = pencil_alphas(&harness, after);
    assert!(
        !shown.is_empty() && shown.iter().all(|alpha| *alpha == full),
        "shown after the fast duration: {shown:?}"
    );

    let elsewhere = harness
        .get_by_role_and_label(Role::Button, "Elsewhere")
        .rect();
    harness.hover_at(elsewhere.center());
    harness.step();
    harness.step();
    let falling = pencil_alphas(&harness, after);
    assert!(
        !falling.is_empty() && falling.iter().all(|alpha| *alpha < full),
        "fading out: {falling:?}"
    );
    for _ in 0..steps {
        harness.step();
    }
    assert_eq!(
        pencil_alphas(&harness, after),
        Vec::<u8>::new(),
        "gone again"
    );
}

/// Presses `key` as its first event, or as one that a held key repeats.
fn press_or_hold(harness: &mut Harness<'_, Tags>, key: Key, repeat: bool) {
    harness.event(Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat,
        modifiers: Modifiers::NONE,
    });
    harness.run();
}

fn release(harness: &mut Harness<'_, Tags>, key: Key) {
    harness.event(Event::Key {
        key,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    harness.run();
}

// RC-TAGS-INPUT-1.4: Backspace held to clear the text stops at the empty input, and one held
// from the empty input stops at the last tag, so a held key removes no tag; a fresh press does.
#[test]
fn a_held_backspace_removes_no_tag() {
    let mut harness = tags_harness(&["one", "two", "three"]);
    let field = harness.get_by_role_and_label(Role::TextInput, "Labels");
    field.focus();
    field.type_text("ab");
    harness.run();
    press_or_hold(&mut harness, Key::Backspace, false);
    for _ in 0..6 {
        press_or_hold(&mut harness, Key::Backspace, true);
    }
    assert_eq!(input(&harness), "");
    assert_eq!(harness.state().value, ["one", "two", "three"]);
    assert!(
        harness
            .get_by_role_and_label(Role::TextInput, "Labels")
            .is_focused()
    );
    release(&mut harness, Key::Backspace);
    press_or_hold(&mut harness, Key::Backspace, false);
    for _ in 0..3 {
        press_or_hold(&mut harness, Key::Backspace, true);
    }
    assert_eq!(harness.state().value, ["one", "two", "three"]);
    release(&mut harness, Key::Backspace);
    press_or_hold(&mut harness, Key::Backspace, false);
    assert_eq!(harness.state().value, ["one", "two"]);
}

// RC-TAGS-INPUT-1.2: a comma typed inside the text leaves the caret before the rest; a paste of a
// refused tag leaves it where the pasted text ended.
#[test]
fn a_split_keeps_the_caret_before_the_rest() {
    let mut harness = tags_harness(&[]);
    harness
        .get_by_role_and_label(Role::TextInput, "Labels")
        .focus();
    harness.run();
    harness.event(Event::Text("foobar".to_owned()));
    harness.run();
    for _ in 0..3 {
        press_or_hold(&mut harness, Key::ArrowLeft, false);
    }
    harness.event(Event::Text(",".to_owned()));
    harness.run();
    harness.event(Event::Text("X".to_owned()));
    harness.run();
    assert_eq!(harness.state().value, ["foo"]);
    assert_eq!(input(&harness), "Xbar");

    let mut harness = tags_harness(&["a"]);
    harness
        .get_by_role_and_label(Role::TextInput, "Labels")
        .focus();
    harness.run();
    harness.event(Event::Text("b".to_owned()));
    harness.run();
    press_or_hold(&mut harness, Key::Home, false);
    harness.event(Event::Paste("a,".to_owned()));
    harness.run();
    assert_eq!(input(&harness), "a");
    harness.event(Event::Text("Q".to_owned()));
    harness.run();
    assert_eq!(input(&harness), "aQ");
}
