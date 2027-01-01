//! One press for one key, and what a press on a link opens (specs/FOCUS.md, CARD.md, LIST-ROW.md,
//! BREADCRUMB.md, NAVIGATION-MENU.md).

use std::collections::BTreeSet;

use egui::{Key, Modifiers, Role, Ui, vec2};
use egui_kittest::{Harness, kittest::Queryable as _};
#[cfg(feature = "charts")]
use rusty_components::{BarChart, BarSeries};
use rusty_components::{
    BooleanField, BooleanVariant, Breadcrumb, Button, Card, Checkbox, Choice, Crumb, Link,
    ListView, ListViewItem, MultiChoiceGroup, NavigationLink, NavigationMenu, SelectionBehavior,
    SelectionMode, Switch,
};
#[cfg(feature = "conversation")]
use rusty_components::{
    ChatQuote, ChatSource, ChatSources, ChatToolCall, ToolCallData, ToolCallStatus,
};

#[cfg(any(feature = "charts", feature = "conversation"))]
use super::support::window;
use super::support::{Drive as _, hold, key_held, key_up, opened_so_far, page_of, window_of};

// RC-FOCUS-1.4: a held Enter or Space presses a button once; the next press counts again.
#[test]
fn a_held_key_presses_a_button_once() {
    for key in [Key::Enter, Key::Space] {
        let mut harness = page_of(0, |ui, clicks: &mut usize| {
            *clicks += usize::from(ui.add(Button::new("Save")).clicked());
        });
        harness.focus_label("Save").run();
        hold(&mut harness, Modifiers::NONE, key, |_| ());
        assert_eq!(*harness.state(), 1, "{key:?} held");
        harness.event(key_up(key, Modifiers::NONE));
        harness.step();
        hold(&mut harness, Modifiers::NONE, key, |_| ());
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
    let mut harness = page_of(Marks::default(), |ui, marks| {
        ui.add(Checkbox::new(&mut marks.check, "Active"));
        ui.add(Switch::new(&mut marks.switch, "Sounds"));
        MultiChoiceGroup::new("Days", &mut marks.group)
            .choice(Choice::new("mon", "Monday"))
            .show(ui);
    });
    for label in ["Active", "Sounds", "Monday"] {
        harness.focus_label(label).run();
        // An even number of toggles would leave the mark off, an odd one on: check every frame.
        for step in 0..4 {
            harness.event(key_held(Key::Space, Modifiers::NONE, step));
            harness.step();
            let marks = harness.state();
            let on = match label {
                "Active" => marks.check,
                "Sounds" => marks.switch,
                _ => marks.group == ["mon"],
            };
            assert!(on, "{label} after press {step}");
        }
        harness.event(key_up(Key::Space, Modifiers::NONE));
        harness.step();
    }
}

/// The links opened by a click on `label` with `modifiers`: each URL and whether in a new tab.
fn followed(
    role: Role,
    label: &str,
    modifiers: Modifiers,
    show: impl Fn(&mut Ui),
) -> Vec<(String, bool)> {
    let mut harness = window_of(
        vec2(600.0, 300.0),
        Vec::new(),
        |ui, opened: &mut Vec<(String, bool)>| {
            show(ui);
            opened.extend(opened_so_far(ui));
        },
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

/// Focuses the control named `label`, holds `key` on it and gives `read` of the state after each
/// of the five passes.
fn held<S, T>(
    harness: &mut Harness<'_, S>,
    (role, label): (Role, &str),
    key: Key,
    read: impl Fn(&S) -> T,
) -> Vec<T> {
    harness.run_steps(2);
    harness.focus(role, label).run_steps(2);
    hold(harness, Modifiers::NONE, key, |harness| {
        read(harness.state())
    })
}

// RC-FOCUS-1.4: a held Enter opens a closed select or cascader and picks nothing.
#[test]
fn a_held_enter_opens_a_list_and_picks_nothing() {
    use rusty_components::{CascaderField, CascaderOption, PickerOption, SelectField};
    let mut harness = page_of(
        (None, false),
        |ui, (value, open): &mut (Option<String>, bool)| {
            let options = ["Apple", "Pear"].map(|name| PickerOption::new(name, name));
            *open = SelectField::single("Fruit", value)
                .options(options)
                .show(ui)
                .open;
        },
    );
    let seen = held(
        &mut harness,
        (Role::ComboBox, "Fruit"),
        Key::Enter,
        Clone::clone,
    );
    assert_eq!(seen, vec![(None, true); 5]);
    let mut harness = page_of(
        (None, false),
        |ui, (value, open): &mut (Option<Vec<String>>, bool)| {
            let items = ["Apple", "Pear"].map(|name| CascaderOption::new(name, name));
            *open = CascaderField::new("Fruit", value)
                .options(&items)
                .show(ui)
                .open;
        },
    );
    let seen = held(
        &mut harness,
        (Role::Button, "Fruit"),
        Key::Enter,
        Clone::clone,
    );
    assert_eq!(seen.last(), Some(&(None, true)));
    assert!(seen.iter().all(|(value, _)| value.is_none()));
}

// RC-FOCUS-1.4: a held key acts once in a tree, a list, a tag group and a reaction bar.
#[test]
fn a_held_key_acts_once_in_a_collection() {
    use rusty_components::{Reaction, ReactionBar, Tag, TagGroup, Tree, TreeNode, TreeState};
    let nodes = [TreeNode::new("fruit", "Fruit").children(vec![TreeNode::new("pear", "Pear")])];
    let mut harness = page_of(TreeState::default(), move |ui, state| {
        let _ = Tree::new("tree", "Produce")
            .selection_mode(SelectionMode::Multiple)
            .show(ui, &nodes, state, |_, _| {});
    });
    let fruit = (Role::TreeItem, "Fruit");
    let chosen = held(&mut harness, fruit, Key::Space, |state| {
        state.selected.len()
    });
    assert_eq!(chosen, [1; 5]);

    let mut harness = page_of(BTreeSet::new(), |ui, selection: &mut BTreeSet<String>| {
        let _ = TagGroup::new("Labels")
            .selection_mode(SelectionMode::Multiple)
            .show(ui, &[Tag::new("a", "Alpha")], selection);
    });
    let chosen = held(
        &mut harness,
        (Role::Row, "Alpha"),
        Key::Space,
        BTreeSet::len,
    );
    assert_eq!(chosen, [1; 5]);

    let mut harness = page_of(0, |ui, toggled: &mut usize| {
        let reactions = [Reaction::new("👍").count(2)];
        *toggled += usize::from(ReactionBar::new(&reactions).show(ui).toggled.is_some());
    });
    let toggled = held(&mut harness, (Role::Button, "👍 2"), Key::Enter, |count| {
        *count
    });
    assert_eq!(toggled, [1; 5]);

    let mut harness = page_of(BTreeSet::new(), |ui, selection: &mut BTreeSet<String>| {
        let entries = [ListViewItem::new("a", "Alpha").into()];
        ListView::new("list")
            .selection_mode(SelectionMode::Multiple)
            .show(ui, &entries, selection, |_, _| ());
    });
    let chosen = held(
        &mut harness,
        (Role::Row, "Alpha"),
        Key::Space,
        BTreeSet::len,
    );
    assert_eq!(chosen, [1; 5]);
}

// RC-FOCUS-1.4, RC-DIALOG-6.1: a held Control+Enter runs a dialog's primary action once.
#[test]
fn a_held_submit_runs_a_dialogs_action_once() {
    use rusty_components::{Dialog, DialogAction, DialogActionKind};
    let mut harness = page_of(0, |ui, ran: &mut usize| {
        let response = Dialog::new("dialog")
            .title("New plan")
            .primary_action(DialogAction::new("Create"))
            .show(ui.ctx(), &mut true, |ui, _| {
                ui.label("Body");
            });
        *ran += usize::from(response.action == Some(DialogActionKind::Primary));
    });
    harness.run_steps(3);
    hold(&mut harness, Modifiers::COMMAND, Key::Enter, |_| ());
    assert_eq!(*harness.state(), 1);
}

// RC-LINK-1.3, RC-LIST-ROW-3.1, RC-CARD-3.1: an address that would run as script opens nothing,
// however it is written; an application's own scheme opens.
#[test]
fn a_script_address_opens_nothing() {
    fn row(url: &str) -> impl Fn(&mut Ui) {
        move |ui| {
            let entries = [ListViewItem::new("a", "Guide").url(url).into()];
            ListView::new("list").show(ui, &entries, &mut BTreeSet::new(), |_, _| ());
        }
    }
    fn link(url: &str) -> impl Fn(&mut Ui) {
        move |ui| {
            ui.add(Link::new("Guide").url(url));
        }
    }
    for url in [
        "javascript:alert(1)",
        "JavaScript:alert(1)",
        " java\tscript:alert(1)",
        "vbscript:run()",
    ] {
        let opened = followed(Role::Row, "Guide", Modifiers::NONE, row(url));
        assert!(opened.is_empty(), "a row opened {opened:?}");
        let opened = followed(Role::Link, "Guide", Modifiers::NONE, link(url));
        assert!(opened.is_empty(), "a link opened {opened:?}");
        let opened = followed(Role::Link, "Guide", Modifiers::NONE, |ui| {
            Card::new("c").title("Guide").url(url).show(ui, |_| ());
        });
        assert!(opened.is_empty(), "a card opened {opened:?}");
    }
    for url in ["notes://open/7", "/guide", "mailto:team@example.com"] {
        let opened = followed(Role::Row, "Guide", Modifiers::NONE, row(url));
        assert_eq!(opened, [(url.to_owned(), false)]);
        let opened = followed(Role::Link, "Guide", Modifiers::NONE, link(url));
        assert_eq!(opened, [(url.to_owned(), false)]);
    }
}

/// The states assistive technology reads of what is named `label`: pressed or on, and open.
#[cfg(any(feature = "charts", feature = "conversation"))]
fn told<S>(
    harness: &Harness<'_, S>,
    label: &str,
) -> Vec<(Option<egui::accesskit::Toggled>, Option<bool>)> {
    use egui_kittest::kittest::NodeT as _;

    harness
        .query_all_by_label(label)
        .map(|node| {
            let node = node.accesskit_node();
            (node.data().toggled(), node.data().is_expanded())
        })
        .collect()
}

/// Holds Space on the control named `label`: its state changes with the press and then stays.
#[cfg(any(feature = "charts", feature = "conversation"))]
fn expect_one_change(name: &str, label: &str, show: impl Fn(&mut Ui)) {
    let mut harness = window(vec2(640.0, 480.0), show);
    harness.run_steps(3);
    if let Some(control) = harness.query_all_by_label(label).next() {
        control.focus();
    }
    harness.run_steps(2);
    let before = told(&harness, label);
    let states = hold(&mut harness, Modifiers::NONE, Key::Space, |harness| {
        told(harness, label)
    });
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
    let mut harness = page_of(Some(false), move |ui, value: &mut Option<bool>| {
        let before = *value;
        let _ = BooleanField::new("Alerts", value)
            .variant(BooleanVariant::Switch)
            .show(ui);
        seen.set(seen.get() + usize::from(*value != before));
    });
    harness.focus(Role::Switch, "Alerts").run();
    hold(&mut harness, Modifiers::NONE, Key::Space, |_| ());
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
    let mut harness = page_of(0, |ui, presses: &mut usize| {
        let quote = ChatQuote::new("Ana", "See you at noon").pressable(true);
        *presses += usize::from(quote.show(ui).clicked());
    });
    harness.focus_label("Quote from Ana: See you at noon").run();
    hold(&mut harness, Modifiers::NONE, Key::Space, |_| ());
    assert_eq!(*harness.state(), 1);
}

// RC-LINK-1.1, RC-LINK-1.4: an external link says that it opens in a new tab and does; another one
// opens in the same tab, or in a new one with Ctrl or Cmd.
#[test]
fn an_external_link_says_it_opens_a_new_tab() {
    let url = "https://example.com/a";
    let plain = |ui: &mut Ui| {
        ui.add(Link::new("Guide").url(url));
    };
    let external = |ui: &mut Ui| {
        ui.add(Link::new("Guide").url(url).external(true));
    };
    let name = "Guide (opens in a new tab)";
    for (modifiers, new_tab) in [(Modifiers::NONE, false), (Modifiers::COMMAND, true)] {
        let opened = followed(Role::Link, "Guide", modifiers, plain);
        assert_eq!(opened, [(url.to_owned(), new_tab)]);
        let opened = followed(Role::Link, name, modifiers, external);
        assert_eq!(opened, [(url.to_owned(), true)]);
    }
    let disabled = Harness::new_ui(|ui| {
        ui.add_enabled(false, Link::new("Guide").url(url).external(true));
    });
    disabled.get_by_role_and_label(Role::Link, "Guide");
}

// RC-FOCUS-1.4, RC-INLINE-EDIT-1.3: a held Enter opens an inline edit and saves nothing.
#[test]
fn a_held_enter_opens_an_inline_edit_and_keeps_it() {
    let mut harness = page_of(Vec::new(), |ui, seen: &mut Vec<&'static str>| {
        let edit = rusty_components::InlineEdit::new("Title", "Plan").show(ui);
        if edit.opened {
            seen.push("opened");
        }
        if edit.closed {
            seen.push("closed");
        }
    });
    let read = (Role::Button, "Edit Title Plan");
    let seen = held(&mut harness, read, Key::Enter, Vec::len);
    assert_eq!(seen.last(), Some(&1), "{:?}", harness.state());
    assert_eq!(*harness.state(), ["opened"]);
}

// RC-FOCUS-1.4, RC-CHAT-TOOL-CALL-4.3: a held Enter on Deny asks for the reason and sends nothing;
// a held Ctrl+Enter decides once.
#[cfg(feature = "conversation")]
#[test]
fn a_held_key_decides_a_tool_call_once() {
    use rusty_components::{ChatToolCall, ToolCallData, ToolCallStatus};
    let asking = || {
        page_of(Vec::new(), |ui, decisions: &mut Vec<String>| {
            let call = ToolCallData {
                status: ToolCallStatus::ApprovalRequested,
                ..ToolCallData::new("c", "set_oven_temperature")
            };
            let shown = ChatToolCall::new(&call)
                .approvable(true)
                .deniable(true)
                .show(ui);
            if shown.approved {
                decisions.push("approved".to_owned());
            }
            if let Some(denial) = shown.denied {
                decisions.push(format!("denied {:?}", denial.reason));
            }
        })
    };
    let mut harness = asking();
    held(&mut harness, (Role::Button, "Deny"), Key::Enter, |_| ());
    assert_eq!(*harness.state(), Vec::<String>::new());
    assert!(
        harness.shows_label("Reason (optional)"),
        "the reason is asked for"
    );
    // The next press sends it.
    harness.event(key_up(Key::Enter, Modifiers::NONE));
    harness.step();
    hold(&mut harness, Modifiers::NONE, Key::Enter, |_| ());
    assert_eq!(*harness.state(), ["denied None"]);

    let mut harness = asking();
    harness.run_steps(2);
    harness.focus(Role::Button, "Approve").run_steps(2);
    hold(&mut harness, Modifiers::COMMAND, Key::Enter, |_| ());
    assert_eq!(*harness.state(), ["approved"]);
}

// RC-LINK-1.5: a link that wraps stays in its room on more lines, and is one press anywhere on it.
#[test]
fn a_link_wraps_in_its_room() {
    let name = "Measured values of the second trial, with the notes of both readers";
    let mut harness = page_of(0, move |ui, clicks: &mut usize| {
        ui.set_max_width(200.0);
        *clicks += usize::from(ui.add(Link::new("One line")).clicked());
        *clicks += usize::from(ui.add(Link::new(name).wrap(true)).clicked());
    });
    let single = harness.rect_of(Role::Link, "One line");
    let link = harness.rect_of(Role::Link, name);
    assert!(link.width() <= 200.0, "{link:?}");
    assert!(link.height() > single.height() * 1.5, "{link:?} {single:?}");
    harness.click(Role::Link, name).run();
    assert_eq!(*harness.state(), 1);
}
