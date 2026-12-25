//! Behaviour of the completion list on its own, driven through its accessibility tree by role
//! and label as a user would: the caller owns the active option and inserts what is pressed.

use egui::{Rect, Role, pos2, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{Completion, CompletionList};

use super::support::{Drive as _, names_of};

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
    assert!(harness.shows(Role::ListBox, "Suggestions"));
    let names: Vec<String> = names_of(&harness, Role::ListBoxOption);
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
    assert!(harness.shows_label("A city in the north."));
    assert!(harness.shows_label("4 matches"));
}

// RC-COMPLETION-LIST-1.6: neighbours of one group show under its heading.
#[test]
fn groups_have_headings() {
    let harness = harness(Shown {
        items: sample(),
        ..Shown::default()
    });
    assert!(harness.shows(Role::Heading, "Functions"));
}

// RC-COMPLETION-LIST-1.4: without items the empty state shows in a status; without one the list
// stays closed.
#[test]
fn empty_state_or_nothing() {
    let harness_with = harness(Shown {
        empty: Some("No matches"),
        ..Shown::default()
    });
    assert!(harness_with.shows(Role::Status, "No matches"));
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
    harness.click(Role::ListBoxOption, "count").run();
    assert_eq!(harness.state().pressed, [3]);
}

/// A list of [`sample`] against a caret at `anchor` in a 600 by 400 window, flipping unless told
/// not to.
fn anchored(anchor: Rect, flip: bool) -> Harness<'static> {
    let items = sample();
    let mut harness = Harness::builder()
        .with_size(vec2(600.0, 400.0))
        .build_ui(move |ui| {
            let _before = ui.button("Before");
            let shown: Vec<&Completion> = items.iter().collect();
            let _ = CompletionList::new(egui::Id::unique("anchored"), anchor, &shown)
                .flip(flip)
                .show(ui.ctx());
        });
    harness.run_steps(3);
    harness
}

/// The box around the list's options.
fn options_box(harness: &Harness<'_>) -> Rect {
    harness
        .query_all_by_role(Role::ListBoxOption)
        .map(|option| option.rect())
        .reduce(egui::Rect::union)
        .unwrap_or(Rect::NOTHING)
}

// RC-COMPLETION-LIST-1.1: the list floats below the caret, aligned with its start, or above it
// when there is more room there unless `flip(false)`; it is 120 to 420 px wide and never takes
// focus.
#[test]
fn rc_completion_list_1_1_floats_at_the_caret() {
    let high = Rect::from_min_size(pos2(40.0, 30.0), vec2(1.0, 18.0));
    let mut below = anchored(high, true);
    let list = options_box(&below);
    assert!(list.top() >= high.bottom() - 0.5, "below: {list:?}");
    assert!(
        (list.left() - high.left()).abs() <= 8.0,
        "at the caret's start: {list:?}"
    );
    // The options sit inside the panel's padding, within its 120 to 420 px.
    assert!((100.0..=420.0).contains(&list.width()), "{list:?}");
    below.focus(Role::Button, "Before").run_steps(2);
    below.press(egui::Key::Tab).run_steps(2);
    assert!(
        below
            .query_all_by_role(Role::ListBoxOption)
            .all(|option| !option.is_focused()),
        "the list takes no focus"
    );
    // No room below, more above.
    let low = Rect::from_min_size(pos2(40.0, 360.0), vec2(1.0, 18.0));
    let above = anchored(low, true);
    let list = options_box(&above);
    assert!(list.bottom() <= low.top() + 0.5, "above: {list:?}");
    let kept = anchored(low, false);
    let list = options_box(&kept);
    // Kept on its side, it is cut to its least height and covers the caret rather than flip.
    assert!(list.bottom() > low.bottom(), "kept below: {list:?}");
}

// RC-FOCUS-2.5: an option says which of how many it is.
#[test]
fn options_tell_their_place() {
    let harness = harness(Shown {
        items: sample(),
        ..Shown::default()
    });
    let option = harness.get_by_role_and_label(Role::ListBoxOption, "count");
    let list = harness.get_by_role_and_label(Role::ListBox, "Suggestions");
    assert_eq!(option.accesskit_node().data().position_in_set(), Some(3));
    assert_eq!(list.accesskit_node().data().size_of_set(), Some(4));
}

// RC-COMPLETION-LIST-1.1: the list is as wide as its widest option, at least 120 and at most 420 px.
#[test]
fn a_completion_list_is_as_wide_as_its_options() {
    let width = |label: String| {
        let items = [Completion::new(label)];
        let anchor = Rect::from_min_size(pos2(40.0, 30.0), vec2(1.0, 18.0));
        let mut harness = Harness::builder()
            .with_size(vec2(900.0, 400.0))
            .build_ui(move |ui| {
                let shown: Vec<&Completion> = items.iter().collect();
                let id = egui::Id::unique("widths");
                let _ = CompletionList::new(id, anchor, &shown).show(ui.ctx());
            });
        harness.run_steps(3);
        // The panel's 4 px padding and 1 px border stand on both sides of an option.
        options_box(&harness).width()
    };
    let least = width("a".to_owned());
    let most = width("a much longer suggestion ".repeat(8));
    let between = width("a suggestion of a middling length".to_owned());
    assert!((110.0..=120.0).contains(&least), "{least}");
    assert!((410.0..=420.0).contains(&most), "{most}");
    assert!(between > least + 40.0 && between < most - 40.0, "{between}");
}

/// `count` completions: the longest is the last, and every fiftieth starts a group.
fn many(count: usize) -> Vec<Completion> {
    (0..count)
        .map(|n| {
            let label = if n + 1 == count {
                format!("a much longer name {n}")
            } else {
                format!("name {n}")
            };
            Completion::new(label)
                .kind("field")
                .group(format!("Group {}", n / 50))
        })
        .collect()
}

// RC-COMPLETION-LIST-1.7: past 100 items only the options near the view are drawn, with the place
// of each among all, at the width all of them need; a shorter list draws each.
#[test]
fn a_long_list_draws_the_options_near_the_view() {
    let shown = |count: usize| {
        let mut harness = harness(Shown {
            items: many(count),
            active: Some(0),
            ..Shown::default()
        });
        harness.run();
        harness
    };
    assert_eq!(names_of(&shown(100), Role::ListBoxOption).len(), 100);
    let long = shown(5000);
    let names = names_of(&long, Role::ListBoxOption);
    assert!((10..60).contains(&names.len()), "{} drawn", names.len());
    assert_eq!(names.first().map(String::as_str), Some("name 0"));
    let list = long.get_by_role_and_label(Role::ListBox, "Suggestions");
    assert_eq!(list.accesskit_node().data().size_of_set(), Some(5000));
    let third = long.get_by_role_and_label(Role::ListBoxOption, "name 3");
    assert_eq!(third.accesskit_node().data().position_in_set(), Some(3));
    let short = harness(Shown {
        items: vec![Completion::new("a much longer name 4999").kind("field")],
        ..Shown::default()
    });
    let width = |harness: &Harness<'_, Shown>| harness.get_by_role(Role::ListBox).rect().width();
    assert!(
        (width(&long) - width(&short)).abs() < 1.0,
        "as wide as the longest item, which is not drawn"
    );
}

// RC-COMPLETION-LIST-1.7: the active option is drawn wherever it is, and `scroll_to_active` brings
// one far from the view into it.
#[test]
fn the_active_option_of_a_long_list_scrolls_into_view() {
    let items = many(5000);
    let mut harness = Harness::builder().with_max_steps(12).build_ui_state(
        move |ui, (active, scroll): &mut (usize, bool)| {
            let shown: Vec<&Completion> = items.iter().collect();
            let anchor = Rect::from_min_size(pos2(20.0, 20.0), vec2(1.0, 18.0));
            let _ = CompletionList::new(egui::Id::unique("long"), anchor, &shown)
                .active(Some(*active))
                .scroll_to_active(std::mem::take(scroll))
                .show(ui.ctx());
        },
        (0, false),
    );
    harness.run();
    for (active, name) in [
        (4999, "a much longer name 4999"),
        (0, "name 0"),
        (2500, "name 2500"),
    ] {
        *harness.state_mut() = (active, true);
        harness.run();
        let option = harness.get_by_role_and_label(Role::ListBoxOption, name);
        assert_eq!(option.accesskit_node().is_selected(), Some(true));
        let view = harness.get_by_role(Role::ListBox).rect();
        assert!(
            view.expand(1.0).contains_rect(option.rect()),
            "{name} at {:?} in {view:?}",
            option.rect()
        );
        let drawn = names_of(&harness, Role::ListBoxOption).len();
        assert!(drawn < 60, "{drawn} drawn");
    }
}

// RC-COMPLETION-LIST-1.2: a kind reads in the text color on the tint of its category, in every look.
#[test]
fn kinds_read_on_their_tint() {
    use rusty_theme::{Flavor, Theme};
    for flavor in [Flavor::Reference, Flavor::Shadcn] {
        for mode in [egui::Theme::Light, egui::Theme::Dark] {
            let mut harness = Harness::new_ui(|ui| {
                let items = [
                    "keyword", "function", "field", "variable", "person", "other",
                ]
                .map(|kind| Completion::new("Pear").kind(kind));
                let shown: Vec<&Completion> = items.iter().collect();
                let anchor =
                    egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(2.0, 16.0));
                let _ =
                    CompletionList::new(egui::Id::unique("kinds"), anchor, &shown).show(ui.ctx());
            });
            rusty_theme::install(&harness.ctx, flavor);
            harness.ctx.set_theme(mode);
            harness.run_steps(3);
            let theme = Theme::of_ctx(&harness.ctx);
            let tokens = theme.tokens;
            for (kind, color) in [
                ("keyword", tokens.category_0.color()),
                ("function", tokens.category_2.color()),
                ("field", tokens.category_5.color()),
                ("variable", tokens.category_3.color()),
                ("person", tokens.category_6.color()),
                ("other", theme.muted()),
            ] {
                let word = crate::drawing::painted_text(&harness, kind);
                assert_eq!(word.color, theme.text(), "{flavor:?} {mode:?} {kind}");
                let tint = theme.tint(color, tokens.tint);
                let tags = crate::drawing::fills_in(&harness, tint);
                assert!(
                    tags.iter().any(|tag| tag.contains_rect(word.rect)),
                    "{flavor:?} {mode:?} {kind}: no tint behind the word"
                );
                let seen = crate::widget_drawing::contrast(word.color, tint);
                assert!(seen >= 4.5, "{flavor:?} {mode:?} {kind}: {seen}");
            }
        }
    }
}
