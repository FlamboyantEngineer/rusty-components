//! One press for one key, and what a press on a link opens (specs/FOCUS.md, CARD.md, LIST-ROW.md,
//! BREADCRUMB.md, NAVIGATION-MENU.md).

use std::collections::BTreeSet;

use egui::{Event, Key, Modifiers, OutputCommand, Role, Ui, vec2};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{
    Breadcrumb, Button, Card, Checkbox, Choice, Crumb, Link, ListView, ListViewItem,
    MultiChoiceGroup, NavigationLink, NavigationMenu, SelectionBehavior, SelectionMode, Switch,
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
        assert_eq!(opened, [(url.to_owned(), true)]);
    }
}
