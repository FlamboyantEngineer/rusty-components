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

use super::support::{Drive as _, names_of};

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
    names_of(harness, Role::Row)
}

fn headings(harness: &Harness<'_, Lab>) -> Vec<String> {
    names_of(harness, Role::RowHeader)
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
    harness.focus(Role::Row, "Section sign").run();
    let focused = |harness: &Harness<'_, Lab>| {
        harness
            .get_all_by_role(Role::Row)
            .find(|node| node.accesskit_node().is_focused())
            .and_then(|node| node.accesskit_node().label())
    };
    harness.press(Key::ArrowRight).run();
    assert_eq!(focused(&harness).as_deref(), Some("Pilcrow sign"));
    harness.press(Key::ArrowDown).run();
    // Two to a row: Arrows' second row holds only "Plus-minus sign" in column 0.
    assert_eq!(focused(&harness).as_deref(), Some("Plus-minus sign"));
    harness.press(Key::ArrowDown).run();
    assert_eq!(focused(&harness).as_deref(), Some("Euro sign"));
    harness.press(Key::End).run();
    assert_eq!(
        focused(&harness).as_deref(),
        Some("Latin small letter e with acute")
    );
    harness.press(Key::Home).run();
    assert_eq!(focused(&harness).as_deref(), Some("Section sign"));
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().chosen, ["§"]);
}

// RC-CHARACTER-GRID-2.1: the search narrows by name, character or code point, Enter chooses the
// first match, and no match shows a status.
#[test]
fn search_narrows_and_enter_chooses_the_first() {
    let mut harness = harness(8, &[]);
    harness.run();
    let search = || Role::SearchInput;
    harness.focus(search(), "Search characters").run();
    harness
        .type_in(search(), "Search characters", "SIGN pound")
        .run();
    assert_eq!(cells(&harness), ["Pound sign"]);
    assert_eq!(headings(&harness), ["Currency"]);
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().chosen, ["£"]);
    harness.type_in(search(), "Search characters", "zzz").run();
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
    harness.focus(Role::Row, "Section sign").run();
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

fn styled_harness(
    build: impl Fn(CharacterGrid<'_>) -> CharacterGrid<'_> + 'static,
) -> Harness<'static, Lab> {
    let categories = categories();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(400.0, 600.0))
        .build_ui_state(
            move |ui, lab: &mut Lab| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                let grid = build(CharacterGrid::new("symbols", &categories)).show(ui);
                lab.chosen.extend(grid.chosen.map(|c| c.char));
            },
            Lab::default(),
        );
    harness.run();
    harness
}

// RC-CHARACTER-GRID-1.5: `font_family` and `color` draw the cells and the preview; `columns`
// lays each section out that many to a row, 8 by default, in a 300 px framed grid.
#[test]
fn the_grid_draws_in_the_callers_face_and_columns() {
    let red = egui::Color32::from_rgb(200, 30, 30);
    let mut harness = styled_harness(move |grid| {
        grid.font_family(egui::FontFamily::Monospace)
            .color(red)
            .columns(2)
    });
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let euro = crate::drawing::painted_text(&harness, "€");
    assert_eq!(euro.format.font_id.family, egui::FontFamily::Monospace);
    assert_eq!(euro.color, red);
    let rows = |harness: &Harness<'_, Lab>, name: &str| harness.rect_of(Role::Row, name).center().y;
    let (section, pilcrow, plus) = (
        rows(&harness, "Section sign"),
        rows(&harness, "Pilcrow sign"),
        rows(&harness, "Plus-minus sign"),
    );
    assert!((section - pilcrow).abs() < 0.5, "two to a row");
    assert!(plus > section + 10.0, "the third starts a row");
    let at = harness.rect_of(Role::Row, "Euro sign").center();
    harness.hover_at(at);
    harness.run();
    let previews: Vec<_> = crate::drawing::painted_texts(&harness)
        .into_iter()
        .filter(|text| text.text == "€")
        .collect();
    let preview = previews
        .iter()
        .find(|text| (text.format.font_id.size - theme.tokens.font_size_2xl).abs() < 0.01)
        .expect("the preview shows the character");
    assert_eq!(preview.format.font_id.family, egui::FontFamily::Monospace);
    assert_eq!(preview.color, red);

    let plain = styled_harness(|grid| grid);
    let first = plain.rect_of(Role::Row, "Section sign").center().y;
    let third = plain.rect_of(Role::Row, "Plus-minus sign").center().y;
    assert!((first - third).abs() < 0.5, "8 to a row by default");
    let frame = plain
        .output()
        .shapes
        .iter()
        .find_map(|clipped| {
            if let egui::Shape::Rect(rect) = &clipped.shape
                && rect.fill == theme.raised()
                && (rect.stroke.width - 1.0).abs() < 0.01
                && rect.stroke.color == theme.border()
            {
                Some(rect.clone())
            } else {
                None
            }
        })
        .expect("a raised frame");
    assert!((frame.rect.width() - 300.0).abs() < 1.0, "{:?}", frame.rect);
    assert_eq!(
        frame.corner_radius,
        rusty_theme::radius(theme.tokens.radius)
    );
    let search = plain.rect_of(Role::SearchInput, "Search characters");
    assert!(
        search.left() - frame.rect.left() >= 8.0,
        "8 px padding inside the border: {search:?} {:?}",
        frame.rect
    );
}

// RC-CHARACTER-GRID-2.3: `auto_focus` focuses the search when the grid first shows, and only
// then.
#[test]
fn auto_focus_focuses_the_search_once() {
    let mut harness = styled_harness(|grid| grid.auto_focus(true));
    let search = || Role::SearchInput;
    assert!(harness.has_focus(search(), "Search characters"));
    harness.click(Role::Row, "Euro sign").run();
    assert_eq!(harness.state().chosen, ["€"]);
    assert!(
        !harness.has_focus(search(), "Search characters"),
        "a later frame leaves the focus where it is"
    );
    let plain = styled_harness(|grid| grid);
    assert!(!plain.has_focus(search(), "Search characters"));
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
    long.focus(Role::Row, "Sign 0").run();
    long.press(Key::End).run();
    assert_eq!(focused(&long).as_deref(), Some("Sign 807"));
    // The cells scroll in a view of six rows and a heading under the search box.
    let search = long.get_by_role(Role::SearchInput).rect().bottom();
    let view = search..=search + 300.0;
    let last = long.rect_of(Role::Row, "Sign 807");
    assert!(
        view.contains(&last.top()) && view.contains(&last.bottom()),
        "{last:?} outside {view:?}"
    );
    long.event(egui::Event::Text("z".to_owned()));
    long.run();
    assert_eq!(focused(&long).as_deref(), Some("Zed 700"));
    long.press(Key::Enter).run();
    assert_eq!(long.state().chosen.len(), 1);
}

// RC-CHARACTER-GRID-2.1: the search is a small field, 240 px wide at most, with its own hint.
#[test]
fn the_search_is_small_and_says_what_it_searches() {
    let mut harness = harness(8, &[]);
    harness.run();
    let search = harness.get_by_role(Role::SearchInput);
    assert_eq!(
        search.accesskit_node().placeholder(),
        Some("Search characters")
    );
    assert!(search.rect().width() <= 240.0, "{:?}", search.rect());
    assert!(search.rect().height() <= 24.0, "{:?}", search.rect());
}

// RC-CHARACTER-GRID-1.3: Left goes back a cell and stops at the first; Up goes a row up, into
// the section above, and stops in the first row.
#[test]
fn left_and_up_go_back() {
    let mut harness = harness(2, &[]);
    harness.run();
    let step = |harness: &mut Harness<'_, Lab>, key: Key| {
        harness.press(key).run();
        super::support::focused_label(harness)
    };
    harness.focus(Role::Row, "Section sign").run();
    let first = Some("Section sign".to_owned());
    assert_ne!(step(&mut harness, Key::ArrowRight), first);
    assert_eq!(step(&mut harness, Key::ArrowLeft), first);
    assert_eq!(step(&mut harness, Key::ArrowLeft), first);
    assert_eq!(step(&mut harness, Key::ArrowUp), first);
    let below = step(&mut harness, Key::ArrowDown);
    assert_ne!(below, first);
    assert_eq!(step(&mut harness, Key::ArrowUp), first);
}
