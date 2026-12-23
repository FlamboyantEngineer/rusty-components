//! One press for one key, and what a press on a link opens (specs/FOCUS.md, CARD.md, LIST-ROW.md,
//! BREADCRUMB.md, NAVIGATION-MENU.md).

use std::collections::BTreeSet;

use egui::{Event, Key, Modifiers, OutputCommand, Role, Ui, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
#[cfg(feature = "charts")]
use rusty_components::{BarChart, BarSeries};
use rusty_components::{
    BooleanField, BooleanVariant, Breadcrumb, Button, Card, Checkbox, Choice, Crumb, ListView,
    ListViewItem, MultiChoiceGroup, NavigationLink, NavigationMenu, SelectionBehavior,
    SelectionMode, Switch,
};
#[cfg(feature = "conversation")]
use rusty_components::{
    ChatQuote, ChatSource, ChatSources, ChatToolCall, ToolCallData, ToolCallStatus,
};

/// Presses `key` and holds it for five frames: one press, four repeats, no release.
fn hold<S>(harness: &mut Harness<'_, S>, key: Key) {
    for step in 0..5 {
        harness.input_mut().events.push(Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: step > 0,
            modifiers: Modifiers::NONE,
        });
        harness.step();
    }
}

fn release<S>(harness: &mut Harness<'_, S>, key: Key) {
    harness.input_mut().events.push(Event::Key {
        key,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    harness.step();
}

// RC-FOCUS-1.4: a held Enter or Space presses a button once; the next press counts again.
#[test]
fn a_held_key_presses_a_button_once() {
    for key in [Key::Enter, Key::Space] {
        let mut harness = Harness::new_ui_state(
            |ui, clicks: &mut usize| {
                *clicks += usize::from(ui.add(Button::new("Save")).clicked());
            },
            0,
        );
        harness.get_by_label("Save").focus();
        harness.run();
        hold(&mut harness, key);
        assert_eq!(*harness.state(), 1, "{key:?} held");
        release(&mut harness, key);
        hold(&mut harness, key);
        assert_eq!(*harness.state(), 2, "{key:?} pressed again");
    }
}

#[derive(Default)]
struct Marks {
    check: bool,
    switch: bool,
    group: Vec<&'static str>,
}

// RC-FOCUS-1.4: a held Space turns a checkbox, a switch and a choice of a group once.
#[test]
fn a_held_space_turns_a_mark_once() {
    let mut harness = Harness::new_ui_state(
        |ui, marks: &mut Marks| {
            ui.add(Checkbox::new(&mut marks.check, "Active"));
            ui.add(Switch::new(&mut marks.switch, "Sounds"));
            MultiChoiceGroup::new("Days", &mut marks.group)
                .choice(Choice::new("mon", "Monday"))
                .show(ui);
        },
        Marks::default(),
    );
    for label in ["Active", "Sounds", "Monday"] {
        harness.get_by_label(label).focus();
        harness.run();
        // An even number of toggles would leave the mark off, an odd one on: check every frame.
        for step in 0..4 {
            harness.input_mut().events.push(Event::Key {
                key: Key::Space,
                physical_key: None,
                pressed: true,
                repeat: step > 0,
                modifiers: Modifiers::NONE,
            });
            harness.step();
            let marks = harness.state();
            let on = match label {
                "Active" => marks.check,
                "Sounds" => marks.switch,
                _ => marks.group == ["mon"],
            };
            assert!(on, "{label} after press {step}");
        }
        release(&mut harness, Key::Space);
    }
}

/// The links opened by a click on `label` with `modifiers`: each URL and whether in a new tab.
fn followed(
    role: Role,
    label: &str,
    modifiers: Modifiers,
    show: impl Fn(&mut Ui),
) -> Vec<(String, bool)> {
    let mut harness = Harness::builder()
        .with_size(vec2(600.0, 300.0))
        .build_ui_state(
            |ui, opened: &mut Vec<(String, bool)>| {
                show(ui);
                ui.ctx().output(|output| {
                    for command in &output.commands {
                        if let OutputCommand::OpenUrl(open) = command {
                            opened.push((open.url.clone(), open.new_tab));
                        }
                    }
                });
            },
            Vec::new(),
        );
    harness.run();
    harness
        .get_by_role_and_label(role, label)
        .click_modifiers(modifiers);
    harness.run();
    std::mem::take(harness.state_mut())
}

fn card(ui: &mut Ui) {
    Card::new("c")
        .title("Guide")
        .url("https://example.com/a")
        .show(ui, |_| ());
}

fn crumbs(ui: &mut Ui) {
    let first = Crumb::new("Guide").url("https://example.com/a");
    Breadcrumb::new(vec![first, Crumb::new("Here")]).show(ui);
}

fn menu(ui: &mut Ui) {
    NavigationMenu::new("Main").show(ui, |menu| {
        menu.link(NavigationLink::new("Guide").url("https://example.com/a"));
    });
}

fn list(ui: &mut Ui, mode: SelectionMode) {
    let entries = [ListViewItem::new("a", "Guide")
        .url("https://example.com/a")
        .into()];
    ListView::new("list")
        .selection_mode(mode)
        .selection_behavior(SelectionBehavior::Replace)
        .show(ui, &entries, &mut BTreeSet::new(), |_, _| ());
}

// RC-CARD-3.1, RC-BREADCRUMB-1.3, RC-NAVIGATION-MENU-1.3, RC-LIST-ROW-3.1: Ctrl or Cmd with a press
// on a link opens a new tab, a plain press the same one.
#[test]
fn a_command_press_opens_a_link_in_a_new_tab() {
    type Show = fn(&mut Ui);
    let links: [(&str, Role, Show); 4] = [
        ("card", Role::Link, card),
        ("breadcrumb", Role::Link, crumbs),
        ("navigation menu", Role::Link, menu),
        ("list view", Role::Row, |ui| list(ui, SelectionMode::None)),
    ];
    for (name, role, show) in links {
        for (modifiers, new_tab) in [(Modifiers::NONE, false), (Modifiers::COMMAND, true)] {
            assert_eq!(
                followed(role, "Guide", modifiers, show),
                [("https://example.com/a".to_owned(), new_tab)],
                "{name} with {modifiers:?}"
            );
        }
    }
}

// RC-LIST-ROW-3.1: where Ctrl or Cmd selects rows, it opens nothing.
#[test]
fn a_command_press_still_selects_a_row() {
    let opened = followed(Role::Row, "Guide", Modifiers::COMMAND, |ui| {
        list(ui, SelectionMode::Multiple);
    });
    assert!(opened.is_empty(), "{opened:?}");
}

/// The states assistive technology reads of what is named `label`: pressed or on, and open.
fn told<S>(
    harness: &Harness<'_, S>,
    label: &str,
) -> Vec<(Option<egui::accesskit::Toggled>, Option<bool>)> {
    harness
        .query_all_by_label(label)
        .map(|node| {
            let node = node.accesskit_node();
            (node.data().toggled(), node.data().is_expanded())
        })
        .collect()
}

/// Holds Space on the control named `label`: its state changes with the press and then stays.
fn expect_one_change(name: &str, label: &str, show: impl Fn(&mut Ui)) {
    let mut harness = Harness::builder()
        .with_size(vec2(640.0, 480.0))
        .build_ui(show);
    harness.run_steps(3);
    if let Some(control) = harness.query_all_by_label(label).next() {
        control.focus();
    }
    harness.run_steps(2);
    let before = told(&harness, label);
    let mut states = Vec::new();
    for step in 0..5 {
        harness.input_mut().events.push(Event::Key {
            key: Key::Space,
            physical_key: None,
            pressed: true,
            repeat: step > 0,
            modifiers: Modifiers::NONE,
        });
        harness.step();
        states.push(told(&harness, label));
    }
    let after = &states[1];
    assert_ne!(*after, before, "{name}: the press changes it");
    assert!(
        states[1..].iter().all(|state| state == after),
        "{name}: {states:?}"
    );
}

// RC-FOCUS-1.4: a held Space turns a boolean field's switch once.
#[test]
fn a_held_space_turns_a_boolean_switch_once() {
    let changes = std::rc::Rc::new(std::cell::Cell::new(0));
    let seen = std::rc::Rc::clone(&changes);
    let mut harness = Harness::new_ui_state(
        move |ui, value: &mut Option<bool>| {
            let before = *value;
            let _ = BooleanField::new("Alerts", value)
                .variant(BooleanVariant::Switch)
                .show(ui);
            seen.set(seen.get() + usize::from(*value != before));
        },
        Some(false),
    );
    harness
        .get_by_role_and_label(Role::Switch, "Alerts")
        .focus();
    harness.run();
    hold(&mut harness, Key::Space);
    assert_eq!(changes.get(), 1);
    assert_eq!(*harness.state(), Some(true));
}

// RC-FOCUS-1.4: a held Space hides a series, and turns a chart to its table, once.
#[cfg(feature = "charts")]
#[test]
fn a_held_space_turns_a_charts_buttons_once() {
    let chart = |ui: &mut Ui| {
        BarChart::new("fruit", "Crates sold")
            .categories(["Q1", "Q2"])
            .series(BarSeries::new("apples", "Apples", [42.0, 55.0]))
            .series(BarSeries::new("pears", "Pears", [24.0, 28.0]))
            .show(ui);
    };
    expect_one_change("legend item", "Apples", chart);
    expect_one_change("view toggle", "Show as table", chart);
}

// RC-FOCUS-1.4: a held Space opens a tool call, its sources and who read a message once, and
// presses a quote once.
#[cfg(feature = "conversation")]
#[test]
fn a_held_space_turns_the_disclosures_of_a_chat_once() {
    let call = ToolCallData {
        status: ToolCallStatus::Succeeded,
        ..ToolCallData::new("c1", "search_recipes")
    };
    expect_one_change("tool call", "Search recipes Done", move |ui| {
        ChatToolCall::new(&call).show(ui);
    });
    expect_one_change("sources", "Sources (1)", |ui| {
        ChatSources::new("sources", &[ChatSource::new("Field guide")]).show(ui);
    });
    let mut harness = Harness::new_ui_state(
        |ui, presses: &mut usize| {
            let quote = ChatQuote::new("Ana", "See you at noon").pressable(true);
            *presses += usize::from(quote.show(ui).clicked());
        },
        0,
    );
    harness
        .get_by_label("Quote from Ana: See you at noon")
        .focus();
    harness.run();
    hold(&mut harness, Key::Space);
    assert_eq!(*harness.state(), 1);
}
