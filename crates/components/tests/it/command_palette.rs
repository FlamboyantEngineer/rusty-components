//! Behaviour of the command palette and its ranking, driven by role and label as a user would.

use egui::{Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{CloseReason, Command, CommandEntry, CommandPalette, Input};

struct Host {
    notes: String,
    entries: Vec<CommandEntry>,
    open: bool,
    actions: Vec<String>,
    closed: Vec<CloseReason>,
}

fn entries() -> Vec<CommandEntry> {
    vec![
        CommandEntry::section(
            "File",
            vec![
                Command::new("new", "New file").shortcut("Ctrl+N").into(),
                Command::new("open", "Open file").into(),
                Command::new("save", "Save all").enabled(false).into(),
            ],
        ),
        CommandEntry::Separator,
        CommandEntry::section(
            "View",
            vec![
                Command::new("zoom", "Zoom in").keywords(["bigger"]).into(),
                Command::new("theme", "Change theme")
                    .page(vec![
                        Command::new("light", "Light").into(),
                        Command::new("dark", "Dark").into(),
                    ])
                    .into(),
            ],
        ),
    ]
}

fn harness() -> Harness<'static, Host> {
    Harness::builder()
        .with_size(egui::vec2(800.0, 600.0))
        .build_ui_state(
            |ui, host: &mut Host| {
                ui.add(Input::new(&mut host.notes).label("Notes").id_salt("notes"));
                let response =
                    CommandPalette::new("commands", &host.entries).show(ui.ctx(), &mut host.open);
                host.actions.extend(response.action);
                host.closed.extend(response.closed);
            },
            Host {
                notes: String::new(),
                entries: entries(),
                open: false,
                actions: Vec::new(),
                closed: Vec::new(),
            },
        )
}

fn open_from_notes(harness: &mut Harness<'_, Host>) {
    harness.run();
    harness.get_by_label("Notes").focus();
    harness.run();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();
}

/// Focus is in the search field: the field, or the command it points at as its active
/// descendant, which assistive technology reads as focused.
fn search_focused(harness: &Harness<'_, Host>) -> bool {
    harness
        .get_by_role_and_label(Role::SearchInput, "Search commands")
        .accesskit_node()
        .is_focused()
        || harness
            .query_all_by_role(Role::MenuItem)
            .any(|node| node.accesskit_node().is_focused())
}

fn highlighted(harness: &Harness<'_, Host>) -> Vec<String> {
    harness
        .query_all_by_role(Role::MenuItem)
        .filter(|node| node.accesskit_node().is_selected() == Some(true))
        .map(|node| node.accesskit_node().label().unwrap_or_default())
        .collect()
}

fn items(harness: &Harness<'_, Host>) -> Vec<String> {
    harness
        .query_all_by_role(Role::MenuItem)
        .map(|node| node.accesskit_node().label().unwrap_or_default())
        .collect()
}

// RC-COMMAND-PALETTE-1.1, 1.3, 1.4, 3.1: the chord opens a named dialog with focus in its search
// field; Escape on the empty field closes it and focus goes back.
#[test]
fn the_chord_opens_and_escape_closes() {
    let mut harness = harness();
    open_from_notes(&mut harness);
    assert!(harness.state().open);
    assert!(
        harness
            .query_by_role_and_label(Role::Dialog, "Command palette")
            .is_some()
    );
    assert!(search_focused(&harness));
    assert_eq!(items(&harness).len(), 5);
    assert_eq!(highlighted(&harness), ["New file"]);
    harness.key_press(Key::Escape);
    harness.run();
    harness.run();
    assert!(!harness.state().open);
    assert_eq!(harness.state().closed, [CloseReason::Escape]);
    assert!(harness.get_by_label("Notes").accesskit_node().is_focused());
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();
    assert!(!harness.state().open);
    assert_eq!(harness.state().closed[1], CloseReason::Trigger);
}

// RC-COMMAND-PALETTE-2.1, 2.3, 2.7: typing narrows and ranks, the arrows move the highlight over
// enabled commands and wrap, and Enter runs the highlighted command and closes.
#[test]
fn typing_narrows_and_enter_runs() {
    let mut harness = harness();
    open_from_notes(&mut harness);
    harness.get_by_role(Role::SearchInput).type_text("file");
    harness.run();
    assert_eq!(items(&harness), ["New file", "Open file"]);
    harness.key_press(Key::ArrowDown);
    harness.run();
    assert_eq!(highlighted(&harness), ["Open file"]);
    harness.key_press(Key::ArrowDown);
    harness.run();
    assert_eq!(highlighted(&harness), ["New file"]);
    harness.key_press(Key::ArrowUp);
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    harness.run();
    assert_eq!(harness.state().actions, ["open"]);
    assert!(!harness.state().open);
    assert!(harness.get_by_label("Notes").accesskit_node().is_focused());
}

// RC-COMMAND-PALETTE-2.3, 2.5, 2.7: keywords find a command; text that matches nothing shows
// "No results"; Escape clears the text before it closes.
#[test]
fn escape_clears_then_closes() {
    let mut harness = harness();
    open_from_notes(&mut harness);
    harness.get_by_role(Role::SearchInput).type_text("bigger");
    harness.run();
    assert_eq!(items(&harness), ["Zoom in"]);
    harness.get_by_role(Role::SearchInput).type_text("xyz");
    harness.run();
    assert_eq!(items(&harness).len(), 0);
    assert!(harness.query_by_label("No results").is_some());
    harness.key_press(Key::Escape);
    harness.run();
    harness.run();
    assert!(harness.state().open);
    assert_eq!(items(&harness).len(), 5);
    assert!(search_focused(&harness));
    harness.key_press(Key::Escape);
    harness.run();
    assert!(!harness.state().open);
}

// RC-COMMAND-PALETTE-2.8: a branch command opens its page, with Back and its title; Backspace on
// the empty field returns and restores the text typed there.
#[test]
fn branch_commands_open_pages() {
    let mut harness = harness();
    open_from_notes(&mut harness);
    harness.get_by_role(Role::SearchInput).type_text("theme");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    harness.run();
    assert!(harness.state().open);
    assert_eq!(harness.state().actions.len(), 0);
    assert_eq!(items(&harness), ["Light", "Dark"]);
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Back")
            .is_some()
    );
    assert!(harness.query_by_label("Change theme").is_some());
    assert!(search_focused(&harness));
    harness.key_press(Key::Backspace);
    harness.run();
    harness.run();
    assert_eq!(items(&harness), ["Change theme"]);
    harness.key_press(Key::Enter);
    harness.run();
    harness.run();
    harness
        .get_by_role_and_label(Role::MenuItem, "Dark")
        .click();
    harness.run();
    assert_eq!(harness.state().actions, ["dark"]);
    assert!(!harness.state().open);
}

// RC-COMMAND-PALETTE-1.1: a press outside the panel closes the palette.
#[test]
fn a_press_outside_closes() {
    let mut harness = harness();
    open_from_notes(&mut harness);
    let outside = egui::pos2(40.0, 560.0);
    harness.event(egui::Event::PointerMoved(outside));
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: outside,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        harness.run();
    }
    harness.run();
    assert!(!harness.state().open);
    assert_eq!(harness.state().closed, [CloseReason::Outside]);
    assert!(harness.get_by_label("Notes").accesskit_node().is_focused());
}

// RC-COMMAND-PALETTE-2.3: typing brings the match it highlights into view, wherever the list was
// scrolled before.
#[test]
fn typing_shows_the_highlighted_match() {
    let entries: Vec<CommandEntry> = (0..41)
        .map(|index| Command::new(format!("c{index}"), format!("Command {index}")).into())
        .collect();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 500.0))
        .build_ui_state(
            move |ui, open: &mut bool| {
                CommandPalette::new("commands", &entries).show(ui.ctx(), open);
            },
            true,
        );
    harness.run_steps(20);
    harness.key_press(Key::ArrowUp);
    harness.run_steps(20);
    let window = harness.ctx.content_rect();
    let row = |harness: &Harness<'_, bool>, label: &str| {
        harness.get_by_role_and_label(Role::MenuItem, label).rect()
    };
    assert!(window.contains_rect(row(&harness, "Command 40")));
    harness.event(egui::Event::Text("command".to_owned()));
    harness.run_steps(40);
    let first = row(&harness, "Command 0");
    assert!(window.contains_rect(first), "{first:?}");
}

// RC-COMMAND-PALETTE-1.1: the palette draws in a window of any size.
#[test]
fn draws_in_a_window_of_any_width() {
    let mut harness = harness();
    open_from_notes(&mut harness);
    for width in [40.0, 33.0, 30.0, 20.0, 10.0, 1.0] {
        harness.set_size(egui::vec2(width, 300.0));
        harness.run_steps(2);
        assert!(
            harness
                .query_by_role_and_label(Role::Dialog, "Command palette")
                .is_some()
        );
    }
}
