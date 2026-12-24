//! Behaviour of the character grid, driven through its accessibility tree.

use egui::{Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    CharacterCategory, CharacterGrid, GridCharacter, RECENT_CHARACTER_LIMIT,
    filter_character_categories, format_character_code, format_code_points,
    record_recent_character,
};

fn categories() -> Vec<CharacterCategory> {
    let set = |id: &str, label: &str, chars: &[(&str, &str)]| {
        CharacterCategory::new(
            id,
            label,
            chars.iter().map(|(c, n)| GridCharacter::new(*c, *n)),
        )
    };
    vec![
        set(
            "punc tuation",
            "Punctuation",
            &[
                ("§", "Section sign"),
                ("¶", "Pilcrow sign"),
                ("±", "Plus-minus sign"),
            ],
        ),
        set(
            "currency",
            "Currency",
            &[("€", "Euro sign"), ("£", "Pound sign"), ("¥", "Yen sign")],
        ),
        set(
            "marks",
            "Marks",
            &[
                ("©", "Copyright sign"),
                ("°", "Degree sign"),
                ("é", "Latin small letter e with acute"),
            ],
        ),
    ]
}

#[derive(Default)]
struct Lab {
    recent: Vec<String>,
    chosen: Vec<String>,
}

fn harness(columns: usize, recent: &[&str]) -> Harness<'static, Lab> {
    let categories = categories();
    Harness::builder()
        .with_size(egui::vec2(400.0, 600.0))
        .build_ui_state(
            move |ui, lab: &mut Lab| {
                let grid = CharacterGrid::new("symbols", &categories)
                    .columns(columns)
                    .recent(&mut lab.recent)
                    .show(ui);
                lab.chosen.extend(grid.chosen.map(|c| c.char));
            },
            Lab {
                recent: recent.iter().map(|c| (*c).to_owned()).collect(),
                ..Lab::default()
            },
        )
}

/// The names of the shown cells, in order.
fn cells(harness: &Harness<'_, Lab>) -> Vec<String> {
    harness
        .query_all_by_role(Role::Row)
        .filter_map(|node| node.accesskit_node().label())
        .collect()
}

fn headings(harness: &Harness<'_, Lab>) -> Vec<String> {
    harness
        .query_all_by_role(Role::RowHeader)
        .filter_map(|node| node.accesskit_node().label())
        .collect()
}

// RC-CHARACTER-GRID-1.1: a named group with a search, a grid of headed sections and named cells.
#[test]
fn grid_lists_sections_and_named_cells() {
    let mut harness = harness(8, &[]);
    harness.run();
    harness.get_by_role_and_label(Role::Group, "Special characters");
    harness.get_by_role_and_label(Role::Grid, "Special characters");
    harness.get_by_role_and_label(Role::SearchInput, "Search characters");
    assert_eq!(headings(&harness), ["Punctuation", "Currency", "Marks"]);
    assert_eq!(cells(&harness).len(), 9);
    assert_eq!(cells(&harness)[3], "Euro sign");
}

// RC-CHARACTER-GRID-1.2, RC-CHARACTER-GRID-2.2: a click chooses the character and puts it first
// in the recent section, without duplicates.
#[test]
fn click_chooses_and_records_recent() {
    let mut harness = harness(8, &["£"]);
    harness.run();
    assert_eq!(headings(&harness)[0], "Recently used");
    harness
        .get_all_by_role_and_label(Role::Row, "Euro sign")
        .next()
        .unwrap()
        .click();
    harness.run();
    assert_eq!(harness.state().chosen, ["€"]);
    assert_eq!(harness.state().recent, ["€", "£"]);
    assert_eq!(&cells(&harness)[..2], ["Euro sign", "Pound sign"]);
}

// RC-CHARACTER-GRID-1.3: one tab stop; arrows move in two dimensions across sections, Home and
// End to the ends, Enter chooses.
#[test]
fn arrow_keys_move_between_cells() {
    let mut harness = harness(2, &[]);
    harness.run();
    harness
        .get_by_role_and_label(Role::Row, "Section sign")
        .focus();
    harness.run();
    let focused = |harness: &Harness<'_, Lab>| {
        harness
            .get_all_by_role(Role::Row)
            .find(|node| node.accesskit_node().is_focused())
            .and_then(|node| node.accesskit_node().label())
    };
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(focused(&harness).as_deref(), Some("Pilcrow sign"));
    harness.key_press(Key::ArrowDown);
    harness.run();
    // Two to a row: Arrows' second row holds only "Plus-minus sign" in column 0.
    assert_eq!(focused(&harness).as_deref(), Some("Plus-minus sign"));
    harness.key_press(Key::ArrowDown);
    harness.run();
    assert_eq!(focused(&harness).as_deref(), Some("Euro sign"));
    harness.key_press(Key::End);
    harness.run();
    assert_eq!(
        focused(&harness).as_deref(),
        Some("Latin small letter e with acute")
    );
    harness.key_press(Key::Home);
    harness.run();
    assert_eq!(focused(&harness).as_deref(), Some("Section sign"));
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().chosen, ["§"]);
}

// RC-CHARACTER-GRID-2.1: the search narrows by name, character or code point, Enter chooses the
// first match, and no match shows a status.
#[test]
fn search_narrows_and_enter_chooses_the_first() {
    let mut harness = harness(8, &[]);
    harness.run();
    let search = || Role::SearchInput;
    harness
        .get_by_role_and_label(search(), "Search characters")
        .focus();
    harness.run();
    harness
        .get_by_role_and_label(search(), "Search characters")
        .type_text("SIGN pound");
    harness.run();
    assert_eq!(cells(&harness), ["Pound sign"]);
    assert_eq!(headings(&harness), ["Currency"]);
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().chosen, ["£"]);
    harness
        .get_by_role_and_label(search(), "Search characters")
        .type_text("zzz");
    harness.run();
    assert_eq!(cells(&harness), Vec::<String>::new());
    harness.get_by_role_and_label(Role::Status, "No results");
}

// RC-CHARACTER-GRID-2.1: names, the character itself and code points match; accents are
// ignored; blank queries keep everything.
#[test]
fn filter_matches_names_characters_and_code_points() {
    let all = categories();
    let names = |query: &str| -> Vec<String> {
        filter_character_categories(&all, query)
            .into_iter()
            .flat_map(|c| c.characters)
            .map(|c| c.name)
            .collect()
    };
    assert_eq!(names("degree"), ["Degree sign"]);
    assert_eq!(names("°"), ["Degree sign"]);
    assert_eq!(names("U+00B0"), ["Degree sign"]);
    assert_eq!(names("u+b0"), ["Degree sign"]);
    assert_eq!(names("ÁCUTE"), ["Latin small letter e with acute"]);
    assert_eq!(names("  ").len(), 9);
}

// RC-CHARACTER-GRID-1.4, RC-CHARACTER-GRID-1.6: code points and the typed code.
#[test]
fn codes_name_code_points() {
    assert_eq!(format_code_points("©"), "U+00A9");
    assert_eq!(format_code_points("\u{e9}"), "U+00E9");
    assert_eq!(format_code_points("e\u{301}"), "U+0065 U+0301");
    assert_eq!(format_character_code("©"), "Alt+0169");
    assert_eq!(format_character_code("€"), "U+20AC");
    assert_eq!(format_character_code("e\u{301}"), "U+0065 U+0301");
}

// RC-CHARACTER-GRID-2.2: the recent list drops characters no category offers and duplicates, and
// stops at 16.
#[test]
fn recent_list_is_ordered_and_bounded() {
    let all = categories();
    let recent: Vec<String> = ["£", "x", "£", "©"].map(String::from).to_vec();
    assert_eq!(record_recent_character(&recent, "€", &all), ["€", "£", "©"]);
    let many: Vec<CharacterCategory> = vec![CharacterCategory::new(
        "many",
        "Many",
        (0..40).map(|n| GridCharacter::new(format!("{n}"), format!("Item {n}"))),
    )];
    let long: Vec<String> = (0..30).map(|n| n.to_string()).collect();
    assert_eq!(
        record_recent_character(&long, "39", &many).len(),
        RECENT_CHARACTER_LIMIT
    );
}

// RC-CHARACTER-GRID-1.3: typed letters move focus to the next name starting with them; letters
// typed within a second add to the search, which starts at the focused cell.
#[test]
fn typed_letters_move_to_a_name() {
    let mut harness = harness(2, &[]);
    harness.run();
    harness
        .get_by_role_and_label(Role::Row, "Section sign")
        .focus();
    harness.run();
    let focused = |harness: &Harness<'_, Lab>| {
        harness
            .get_all_by_role(Role::Row)
            .find(|node| node.accesskit_node().is_focused())
            .and_then(|node| node.accesskit_node().label())
    };
    harness.event(egui::Event::Text("P".into()));
    harness.run();
    assert_eq!(focused(&harness).as_deref(), Some("Pilcrow sign"));
    harness.event(egui::Event::Text("lu".into()));
    harness.run();
    assert_eq!(focused(&harness).as_deref(), Some("Plus-minus sign"));
    harness.event(egui::Event::Text("x".into()));
    harness.run();
    assert_eq!(focused(&harness).as_deref(), Some("Plus-minus sign"));
}

// RC-CHARACTER-GRID-1.7: past 100 rows only the cells near the view exist, and keys and typed
// letters still reach the others.
#[test]
fn a_long_grid_draws_the_cells_near_the_view() {
    let set = |count: u32| {
        let characters = (0..count).map(|index| {
            let point = char::from_u32(0x4E00 + index).unwrap_or('?');
            GridCharacter::new(
                point,
                format!("{} {index}", if index == 700 { "Zed" } else { "Sign" }),
            )
        });
        [CharacterCategory::new("signs", "Signs", characters)]
    };
    let build = |count| {
        let categories = set(count);
        Harness::builder()
            .with_size(egui::vec2(400.0, 600.0))
            .build_ui_state(
                move |ui, lab: &mut Lab| {
                    // The bundled fonts have none of these signs.
                    ui.ctx()
                        .set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
                    let grid = CharacterGrid::new("symbols", &categories).show(ui);
                    lab.chosen.extend(grid.chosen.map(|c| c.char));
                },
                Lab::default(),
            )
    };
    let mut short = build(800);
    short.run();
    assert_eq!(cells(&short).len(), 800, "100 rows are all drawn");
    let mut long = build(808);
    long.run();
    assert!(cells(&long).len() < 200, "{} cells", cells(&long).len());
    let focused = |harness: &Harness<'_, Lab>| {
        harness
            .get_all_by_role(Role::Row)
            .find(|node| node.accesskit_node().is_focused())
            .and_then(|node| node.accesskit_node().label())
    };
    long.get_by_role_and_label(Role::Row, "Sign 0").focus();
    long.run();
    long.key_press(Key::End);
    long.run();
    assert_eq!(focused(&long).as_deref(), Some("Sign 807"));
    // The cells scroll in a view of six rows and a heading under the search box.
    let search = long.get_by_role(Role::SearchInput).rect().bottom();
    let view = search..=search + 300.0;
    let last = long.get_by_role_and_label(Role::Row, "Sign 807").rect();
    assert!(
        view.contains(&last.top()) && view.contains(&last.bottom()),
        "{last:?} outside {view:?}"
    );
    long.event(egui::Event::Text("z".to_owned()));
    long.run();
    assert_eq!(focused(&long).as_deref(), Some("Zed 700"));
    long.key_press(Key::Enter);
    long.run();
    assert_eq!(long.state().chosen.len(), 1);
}
