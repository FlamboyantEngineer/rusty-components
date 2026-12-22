//! Behaviour of the completion list on its own, driven through its accessibility tree by role
//! and label as a user would: the caller owns the active option and inserts what is pressed.

use egui::{Rect, Role, pos2, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{Completion, CompletionList};

#[derive(Default)]
struct Shown {
    items: Vec<Completion>,
    active: Option<usize>,
    empty: Option<&'static str>,
    footer: Option<&'static str>,
    pressed: Vec<usize>,
}

fn harness(shown: Shown) -> Harness<'static, Shown> {
    Harness::new_ui_state(
        |ui, shown: &mut Shown| {
            ui.label("Anchor");
            let anchor = Rect::from_min_size(pos2(20.0, 20.0), vec2(1.0, 18.0));
            let items: Vec<&Completion> = shown.items.iter().collect();
            let mut list = CompletionList::new(ui.make_persistent_id("list"), anchor, &items)
                .active(shown.active);
            if let Some(empty) = shown.empty {
                list = list.empty_state(empty);
            }
            if let Some(footer) = shown.footer {
                list = list.footer(footer);
            }
            if let Some(response) = list.show(ui.ctx()) {
                if let Some(index) = response.hovered {
                    shown.active = Some(index);
                }
                if let Some(index) = response.action {
                    shown.pressed.push(index);
                }
            }
        },
        shown,
    )
}

fn sample() -> Vec<Completion> {
    vec![
        Completion::new("Lyon").description("France").kind("value"),
        Completion::new("Lille")
            .description("France")
            .documentation("A city in the north."),
        Completion::new("sum").kind("function").group("Functions"),
        Completion::new("count").kind("function").group("Functions"),
    ]
}

// RC-COMPLETION-LIST-1.2: options in a listbox named "Suggestions", named by label and
// description, the active one selected.
#[test]
fn options_are_named_and_one_is_active() {
    let harness = harness(Shown {
        items: sample(),
        active: Some(1),
        ..Shown::default()
    });
    assert!(
        harness
            .query_by_role_and_label(Role::ListBox, "Suggestions")
            .is_some()
    );
    let names: Vec<String> = harness
        .query_all_by_role(Role::ListBoxOption)
        .map(|node| node.accesskit_node().label().unwrap_or_default())
        .collect();
    assert_eq!(names, ["Lyon France", "Lille France", "sum", "count"]);
    let lille = harness.get_by_role_and_label(Role::ListBoxOption, "Lille France");
    assert_eq!(lille.accesskit_node().is_selected(), Some(true));
    let lyon = harness.get_by_role_and_label(Role::ListBoxOption, "Lyon France");
    assert_eq!(lyon.accesskit_node().is_selected(), Some(false));
}

// RC-COMPLETION-LIST-1.4: the active option's documentation shows under the list, and the
// footer after it.
#[test]
fn documentation_and_footer() {
    let harness = harness(Shown {
        items: sample(),
        active: Some(1),
        footer: Some("4 matches"),
        ..Shown::default()
    });
    assert!(harness.query_by_label("A city in the north.").is_some());
    assert!(harness.query_by_label("4 matches").is_some());
}

// RC-COMPLETION-LIST-1.6: neighbours of one group show under its heading.
#[test]
fn groups_have_headings() {
    let harness = harness(Shown {
        items: sample(),
        ..Shown::default()
    });
    assert!(
        harness
            .query_by_role_and_label(Role::Heading, "Functions")
            .is_some()
    );
}

// RC-COMPLETION-LIST-1.4: without items the empty state shows in a status; without one the list
// stays closed.
#[test]
fn empty_state_or_nothing() {
    let harness_with = harness(Shown {
        empty: Some("No matches"),
        ..Shown::default()
    });
    assert!(
        harness_with
            .query_by_role_and_label(Role::Status, "No matches")
            .is_some()
    );
    let harness_without = harness(Shown::default());
    assert!(harness_without.query_by_role(Role::ListBox).is_none());
    assert!(harness_without.query_by_role(Role::Status).is_none());
}

// RC-COMPLETION-LIST-1.3: moving the pointer over an option makes it active; pressing one
// reports it.
#[test]
fn pointer_activates_and_presses() {
    let mut harness = harness(Shown {
        items: sample(),
        active: Some(0),
        ..Shown::default()
    });
    harness
        .get_by_role_and_label(Role::ListBoxOption, "Lille France")
        .hover();
    harness.run();
    harness
        .get_by_role_and_label(Role::ListBoxOption, "sum")
        .hover();
    harness.run();
    assert_eq!(harness.state().active, Some(2));
    harness
        .get_by_role_and_label(Role::ListBoxOption, "count")
        .click();
    harness.run();
    assert_eq!(harness.state().pressed, [3]);
}
