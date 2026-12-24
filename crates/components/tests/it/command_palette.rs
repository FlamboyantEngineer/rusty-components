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

/// What a configured palette showed and reported.
#[derive(Default)]
struct Configured {
    notes: String,
    presses: u32,
    open: bool,
    queries: Vec<String>,
}

/// A palette over [`entries`] with `build` setting its options, opened from the notes field.
fn configured(
    build: for<'a> fn(CommandPalette<'a>) -> CommandPalette<'a>,
) -> Harness<'static, Configured> {
    let entries = entries();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(800.0, 600.0))
        .build_ui_state(
            move |ui, host: &mut Configured| {
                ui.add(Input::new(&mut host.notes).label("Notes").id_salt("notes"));
                if ui.button("Count").clicked() {
                    host.presses += 1;
                }
                let response =
                    build(CommandPalette::new("commands", &entries)).show(ui.ctx(), &mut host.open);
                host.queries.push(response.query);
            },
            Configured::default(),
        );
    harness.run();
    harness.get_by_label("Notes").focus();
    harness.run();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run();
    harness
}

fn labels_of(harness: &Harness<'_, Configured>) -> Vec<String> {
    harness
        .query_all_by_role(Role::MenuItem)
        .map(|node| node.accesskit_node().label().unwrap_or_default())
        .collect()
}

// RC-COMMAND-PALETTE-1.2: while open, Tab keeps focus in the palette and a button on the page
// beneath takes no press.
#[test]
fn the_page_beneath_takes_no_press_or_focus() {
    let mut harness = configured(|palette| palette);
    for _ in 0..6 {
        harness.key_press(Key::Tab);
        harness.run();
        assert!(
            !harness.get_by_label("Notes").accesskit_node().is_focused(),
            "Tab stays in the palette"
        );
    }
    harness.get_by_role_and_label(Role::Button, "Count").click();
    harness.run();
    assert_eq!(
        harness.state().presses,
        0,
        "the button beneath took no press"
    );
}

// RC-COMMAND-PALETTE-1.5: `size` sets the panel width and the search field's height.
#[test]
fn size_sets_the_panel_and_field() {
    // The field is centred in its row, which ends where the list starts.
    let field = |build: for<'a> fn(CommandPalette<'a>) -> CommandPalette<'a>| {
        let harness = configured(build);
        let input = harness
            .get_by_role_and_label(Role::SearchInput, "Search commands")
            .rect();
        let first = harness
            .get_by_role_and_label(Role::MenuItem, "New file")
            .rect();
        (input, first.top() - input.center().y)
    };
    let small = field(|palette| palette.size(rusty_components::Size::Sm));
    let medium = field(|palette| palette);
    let large = field(|palette| palette.size(rusty_components::Size::Lg));
    assert!(
        (medium.0.width() - small.0.width() - 80.0).abs() < 1.0,
        "{small:?} {medium:?}"
    );
    assert!(
        (large.0.width() - medium.0.width() - 80.0).abs() < 1.0,
        "{medium:?} {large:?}"
    );
    // Half of 38, 44 and 50.
    assert!(
        (medium.1 - small.1 - 3.0).abs() < 0.5,
        "{small:?} {medium:?}"
    );
    assert!(
        (large.1 - medium.1 - 3.0).abs() < 0.5,
        "{medium:?} {large:?}"
    );
}

fn starts_with(text: &str, typed: &str) -> bool {
    text.to_lowercase().starts_with(&typed.to_lowercase())
}

fn unfiltered(palette: CommandPalette<'_>) -> CommandPalette<'_> {
    palette.no_filter()
}

// RC-COMMAND-PALETTE-2.2: a custom filter decides which commands stay; `no_filter` keeps them all.
#[test]
fn custom_filters_and_no_filter() {
    let mut harness = configured(|palette| palette.filter(&starts_with));
    harness.get_by_role(Role::SearchInput).type_text("o");
    harness.run();
    assert_eq!(labels_of(&harness), ["Open file"]);
    let mut harness = configured(unfiltered);
    harness.get_by_role(Role::SearchInput).type_text("xyz");
    harness.run();
    assert_eq!(labels_of(&harness).len(), 5);
}

// RC-COMMAND-PALETTE-2.6: a loading palette ends the list with "Loading", alone when nothing
// matches, and reports the typed text.
#[test]
fn loading_shows_a_spinner_and_reports_the_query() {
    let mut harness = configured(|palette| palette.loading(true));
    harness.get_by_role(Role::SearchInput).type_text("file");
    harness.run();
    assert_eq!(labels_of(&harness), ["New file", "Open file"]);
    assert!(
        harness
            .query_by_role_and_label(Role::ProgressIndicator, "Loading")
            .is_some()
    );
    assert_eq!(
        harness.state().queries.last().map(String::as_str),
        Some("file")
    );
    harness.get_by_role(Role::SearchInput).type_text("xyz");
    harness.run();
    assert_eq!(labels_of(&harness), Vec::<String>::new());
    assert!(
        harness
            .query_by_role_and_label(Role::ProgressIndicator, "Loading")
            .is_some()
    );
    assert!(harness.query_by_label("No results").is_none());
}

/// The parts of `label`'s painted text drawn on a mark, with the mark's color.
fn marked(harness: &Harness<'_, Host>, label: &str) -> Vec<(String, egui::Color32)> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Text(text) = &clipped.shape
                && text.galley.text() == label
            {
                Some(text.galley.clone())
            } else {
                None
            }
        })
        .flat_map(|galley| {
            let text = galley.text().to_owned();
            galley
                .job
                .sections
                .iter()
                .filter(|section| section.format.background != egui::Color32::TRANSPARENT)
                .map(|section| {
                    let range = section.byte_range.start.0..section.byte_range.end.0;
                    (
                        text.get(range).unwrap_or_default().to_owned(),
                        section.format.background,
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

// RC-COMMAND-PALETTE-2.4: each label marks the typed words with the text match marks.
#[test]
fn labels_mark_the_typed_words() {
    let mut harness = harness();
    open_from_notes(&mut harness);
    harness.event(egui::Event::Text("fi op".to_owned()));
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    assert_eq!(items(&harness), ["Open file"]);
    let marks = marked(&harness, "Open file");
    let first = marks.iter().find(|(text, _)| text == "fi").map(|m| m.1);
    let second = marks.iter().find(|(text, _)| text == "Op").map(|m| m.1);
    assert_eq!(first, Some(theme.selected()), "{marks:?}");
    assert!(
        second.is_some_and(|color| color != theme.selected()),
        "{marks:?}"
    );
    assert_eq!(
        marked(&harness, "Zoom in"),
        Vec::new(),
        "not listed, not marked"
    );
}

/// Commands of every kind of row: plain, described, in sections and between lines.
fn many(count: usize) -> Vec<CommandEntry> {
    (0..count)
        .map(|index| {
            let command = Command::new(format!("c{index}"), format!("Command {index}"));
            match index % 10 {
                3 => command.description("What it does").into(),
                6 => CommandEntry::section(format!("Group {index}"), vec![command.into()]),
                9 => CommandEntry::Separator,
                _ => command.into(),
            }
        })
        .collect()
}

// RC-COMMAND-PALETTE-2.9: a page of more than 100 commands makes only the rows in view, whether the
// text is blank or narrows them; one of up to 100 makes every row.
#[test]
fn a_long_page_makes_only_the_rows_in_view() {
    for (count, windowed) in [(100, false), (5_000, true)] {
        let mut harness = harness();
        harness.state_mut().entries = many(count);
        open_from_notes(&mut harness);
        let made = items(&harness).len();
        assert_eq!(made < 30, windowed, "{made} of {count}");
        assert_eq!(highlighted(&harness), ["Command 0"]);
        harness.get_by_role(Role::SearchInput).type_text("command");
        harness.run();
        let made = items(&harness).len();
        assert_eq!(made < 30, windowed, "{made} of {count} typed");
    }
}

// RC-COMMAND-PALETTE-2.3, RC-COMMAND-PALETTE-2.9: on a long page the arrows and typing show the
// highlighted command in the panel, however the rows between differ in height, and Enter runs it.
#[test]
fn a_long_page_shows_the_highlighted_command() {
    let mut harness = harness();
    harness.state_mut().entries = many(2_000);
    open_from_notes(&mut harness);
    let shown = |harness: &Harness<'_, Host>, label: &str| {
        let row = harness.get_by_role_and_label(Role::MenuItem, label).rect();
        let search = harness.get_by_role(Role::SearchInput).rect();
        let bottom = 600.0 * 0.12 + 600.0_f32 * 0.76;
        assert!(row.min.y >= search.max.y - 0.5, "{label}: {row:?}");
        assert!(row.max.y <= bottom, "{label}: {row:?}");
        assert_eq!(highlighted(harness), [label]);
    };
    harness.key_press(Key::ArrowUp);
    harness.run();
    shown(&harness, "Command 1998");
    for _ in 0..12 {
        harness.key_press(Key::ArrowUp);
        harness.run();
    }
    shown(&harness, "Command 1985");
    harness
        .get_by_role(Role::SearchInput)
        .type_text("command 77");
    harness.run();
    shown(&harness, "Command 77");
    harness.key_press(Key::ArrowDown);
    harness.run();
    shown(&harness, "Command 177");
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().actions, ["c177"]);
}

// RC-COMMAND-PALETTE-2.9: a wheel turn over a long page brings its later rows, each where its
// neighbours end.
#[test]
fn a_long_page_scrolls_without_gaps() {
    let mut harness = harness();
    harness.state_mut().entries = many(2_000);
    open_from_notes(&mut harness);
    harness.hover_at(egui::pos2(400.0, 300.0));
    for _ in 0..20 {
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -400.0),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        });
        harness.run();
    }
    let mut rows: Vec<(f32, f32)> = harness
        .query_all_by_role(Role::MenuItem)
        .chain(harness.query_all_by_role(Role::Heading))
        .map(|node| (node.rect().min.y, node.rect().max.y))
        .filter(|(top, bottom)| *bottom > 150.0 && *top < 500.0)
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert!(rows.len() > 8, "{} rows", rows.len());
    for pair in rows.windows(2) {
        let gap = pair[1].0 - pair[0].1;
        // A line between groups is nine points tall.
        assert!((0.5..=11.5).contains(&gap), "{rows:?}");
    }
}
