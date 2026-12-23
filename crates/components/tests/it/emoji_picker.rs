//! Behaviour of the emoji picker and its catalog, driven through the accessibility tree.

use std::sync::Arc;

use egui::{Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Button, Columns, CustomEmoji, EMOJI_SEARCH_LIMIT, EmojiArt, EmojiCategory, EmojiEntry,
    EmojiFilter, EmojiPicker, EmojiSelection, Grid, NativeEmoji, Placement, RECENT_EMOJI_LIMIT,
    SkinTone, add_recent_emoji, apply_skin_tone, bundled_emoji, filter_native_emoji,
    is_country_flag, parse_emoji_data, plain_glyph, resolve_emoji_keys, search_emoji,
    to_emoji_selection, to_hexcode,
};

const SAMPLE: &str = "smileys\n\
😀||grinning face|grinning,grinning_face|happy,smile|1\n\
😃||grinning face with big eyes|smiley|happy,mouth|0.6\n\
people\n\
👋|1|waving hand|wave|hello,hand|0.6\n\
🫱🏼‍🫲🏽|2|handshake: medium-light skin tone, medium skin tone|||14\n\
☝️|1|index pointing up|point_up|finger|0.6\n\
food\n\
☕||hot beverage|coffee|café,drink|0.6\n\
flags\n\
🇫🇷||flag: France|flag_fr|FR,flag|2\n\
not a category\n";

fn sample() -> Vec<Arc<NativeEmoji>> {
    parse_emoji_data(SAMPLE).into_iter().map(Arc::new).collect()
}

fn native(set: &[Arc<NativeEmoji>], label: &str) -> EmojiEntry {
    EmojiEntry::Native(set.iter().find(|e| e.label == label).unwrap().clone())
}

fn labels(entries: &[EmojiEntry]) -> Vec<String> {
    entries.iter().map(EmojiEntry::label).collect()
}

// RC-EMOJI-PICKER-4.1: the compact data reads glyphs, categories, codes, keywords, versions and
// toned glyphs; the bundled set holds every standard emoji in the nine categories.
#[test]
fn data_parses_and_bundles_every_category() {
    let set = sample();
    assert_eq!(set.len(), 7);
    let wave = &set[2];
    assert_eq!(wave.category, EmojiCategory::People);
    assert_eq!(wave.shortcodes, ["wave"]);
    assert_eq!(wave.keywords, ["hello", "hand"]);
    assert_eq!(wave.version, Some(0.6));
    assert_eq!(wave.hexcode, "1F44B");
    assert_eq!(
        wave.skins.as_ref().unwrap()[2],
        "\u{1F44B}\u{1F3FD}",
        "rule 1 puts the modifier after the first code point"
    );
    let point = &set[4];
    assert_eq!(point.skins.as_ref().unwrap()[0], "\u{261D}\u{1F3FB}");
    assert_eq!(
        set[3].skins.as_ref().unwrap()[4]
            .matches('\u{1F3FF}')
            .count(),
        2
    );
    assert_eq!(set[5].category, EmojiCategory::Food);

    let bundled = bundled_emoji();
    assert!(bundled.len() > 1800, "{} emoji", bundled.len());
    for category in EmojiCategory::ALL {
        assert!(
            bundled.iter().any(|e| e.category == category),
            "{category:?}"
        );
    }
}

// RC-EMOJI-PICKER-4.3: a tone applies only to an emoji that takes one; hexcodes drop the
// variation selector, plain glyphs drop tones too.
#[test]
fn skin_tones_apply_only_where_taken() {
    let set = sample();
    let wave = native(&set, "waving hand");
    let coffee = native(&set, "hot beverage");
    let EmojiSelection::Native {
        unicode,
        hexcode,
        skin_tone,
        ..
    } = to_emoji_selection(&wave, SkinTone::Dark)
    else {
        panic!("a standard emoji");
    };
    assert_eq!(unicode, "\u{1F44B}\u{1F3FF}");
    assert_eq!(hexcode, "1F44B-1F3FF");
    assert_eq!(skin_tone, SkinTone::Dark);
    let EmojiSelection::Native { skin_tone, .. } = to_emoji_selection(&coffee, SkinTone::Dark)
    else {
        panic!("a standard emoji");
    };
    assert_eq!(skin_tone, SkinTone::Default);
    assert_eq!(apply_skin_tone(&set[0], SkinTone::Light), "😀");
    assert_eq!(to_hexcode("☝️"), "261D");
    assert_eq!(plain_glyph("☝🏻"), "☝");
    assert_eq!(SkinTone::ALL.len(), 6);
}

// RC-EMOJI-PICKER-2.2, RC-EMOJI-PICKER-1.4: recent keys resolve once per emoji in any tone, and
// a choice moves to the front of a list of at most 24.
#[test]
fn recent_keys_resolve_and_stay_bounded() {
    let set = sample();
    let custom = vec![Arc::new(CustomEmoji::new("party", "lab://badge/0"))];
    let keys: Vec<String> = ["👋🏽", "👋", "nope", ":party:", "☕"]
        .map(String::from)
        .to_vec();
    assert_eq!(
        labels(&resolve_emoji_keys(&keys, &set, &custom)),
        ["waving hand", ":party:", "hot beverage"]
    );
    assert_eq!(
        add_recent_emoji(&keys, "👋🏿", RECENT_EMOJI_LIMIT),
        ["👋🏿", "nope", ":party:", "☕"]
    );
    let long: Vec<String> = (0..40).map(|n| format!(":{n}:")).collect();
    assert_eq!(add_recent_emoji(&long, ":x:", RECENT_EMOJI_LIMIT).len(), 24);
}

// RC-EMOJI-PICKER-5.2, RC-EMOJI-PICKER-5.3, RC-EMOJI-PICKER-5.4: categories in the order given,
// a newest version, country flags and the caller's filter.
#[test]
fn filters_choose_the_offered_emoji() {
    let set = sample();
    let names = |filter: &EmojiFilter| -> Vec<String> {
        filter_native_emoji(&set, filter)
            .iter()
            .map(|e| e.label.clone())
            .collect()
    };
    let food_first = EmojiFilter {
        categories: Some(vec![EmojiCategory::Food, EmojiCategory::Smileys]),
        ..EmojiFilter::default()
    };
    assert_eq!(
        names(&food_first),
        [
            "hot beverage",
            "grinning face",
            "grinning face with big eyes"
        ]
    );
    let old = EmojiFilter {
        max_version: Some(1.0),
        hide_country_flags: true,
        keep: Some(Arc::new(|e: &NativeEmoji| e.label != "waving hand")),
        ..EmojiFilter::default()
    };
    assert_eq!(
        names(&old),
        [
            "grinning face",
            "grinning face with big eyes",
            "index pointing up",
            "hot beverage"
        ]
    );
    assert!(is_country_flag("🇫🇷"));
    assert!(!is_country_flag("🇫"));
}

// RC-EMOJI-PICKER-4.2: the emoji itself, then shortcode, label and keyword matches; colons,
// case and accents are ignored and a blank query matches nothing.
#[test]
fn search_ranks_by_glyph_shortcode_label_keyword() {
    let set = sample();
    let entries: Vec<EmojiEntry> = set.iter().map(|e| EmojiEntry::Native(e.clone())).collect();
    let find = |query: &str| labels(&search_emoji(&entries, query, EMOJI_SEARCH_LIMIT));
    assert_eq!(find("👋🏾"), ["waving hand"]);
    assert_eq!(
        find(":GRINNING:"),
        ["grinning face", "grinning face with big eyes"]
    );
    assert_eq!(find("smiley")[0], "grinning face with big eyes");
    assert_eq!(
        &find("hand")[..2],
        [
            "handshake: medium-light skin tone, medium skin tone",
            "waving hand"
        ],
        "a label prefix outranks an exact keyword"
    );
    assert_eq!(find("cafe"), ["hot beverage"]);
    assert_eq!(find("  "), Vec::<String>::new());
    assert_eq!(search_emoji(&entries, "a", 2).len(), 2);
}

#[derive(Default)]
struct Lab {
    recent: Vec<String>,
    tone: SkinTone,
    chosen: Vec<EmojiSelection>,
    active: Option<EmojiSelection>,
}

fn harness(recent: &[&str], custom: bool) -> Harness<'static, Lab> {
    harness_drawn(recent, custom, EmojiArt::default())
}

fn harness_drawn(recent: &[&str], custom: bool, art: EmojiArt) -> Harness<'static, Lab> {
    Harness::builder()
        .with_size(egui::vec2(360.0, 420.0))
        .build_ui_state(
            move |ui, lab: &mut Lab| {
                let mut picker = EmojiPicker::new("emoji")
                    .art(art)
                    .recent(&mut lab.recent)
                    .skin_tone(&mut lab.tone);
                if custom {
                    picker = picker
                        .custom_emoji([CustomEmoji::new("orbit", "lab://missing").label("Orbit")]);
                }
                let shown = picker.show(ui);
                lab.chosen.extend(shown.chosen);
                lab.active = shown.active;
            },
            Lab {
                recent: recent.iter().map(|k| (*k).to_owned()).collect(),
                ..Lab::default()
            },
        )
}

fn tabs<S>(harness: &Harness<'_, S>) -> Vec<String> {
    harness
        .query_all_by_role(Role::Tab)
        .filter_map(|node| node.accesskit_node().label())
        .collect()
}

fn selected_tab(harness: &Harness<'_, Lab>) -> Option<String> {
    harness
        .query_all_by_role(Role::Tab)
        .find(|node| node.accesskit_node().is_selected() == Some(true))
        .and_then(|node| node.accesskit_node().label())
}

fn chosen_text(harness: &Harness<'_, Lab>) -> Vec<String> {
    harness
        .state()
        .chosen
        .iter()
        .map(EmojiSelection::text)
        .collect()
}

// RC-EMOJI-PICKER-1.1, RC-EMOJI-PICKER-1.2, RC-EMOJI-PICKER-1.3: a named dialog with a search,
// category tabs and a named grid of named cells, the first tab selected.
#[test]
fn picker_shows_tabs_and_a_grid() {
    let mut harness = harness(&[], false);
    harness.run();
    harness.get_by_role_and_label(Role::Dialog, "Emoji picker");
    harness.get_by_role_and_label(Role::SearchInput, "Search emoji");
    harness.get_by_role_and_label(Role::TabList, "Emoji categories");
    let names = tabs(&harness);
    assert_eq!(names[0], "Smileys & Emotion");
    assert!(names.contains(&"Food & Drink".to_owned()));
    assert_eq!(selected_tab(&harness).as_deref(), Some("Smileys & Emotion"));
    harness.get_by_role_and_label(Role::Grid, "Smileys & Emotion");
    harness.get_by_role_and_label(Role::Row, "grinning face");
}

// RC-EMOJI-PICKER-1.4, RC-EMOJI-PICKER-1.2: a click chooses once and records it; the recently
// used tab arrives first without taking the selection.
#[test]
fn click_chooses_and_adds_the_recent_tab() {
    let mut harness = harness(&[], false);
    harness.run();
    harness
        .get_by_role_and_label(Role::Row, "grinning face")
        .click();
    harness.run();
    assert_eq!(chosen_text(&harness), ["😀"]);
    assert_eq!(harness.state().recent, ["😀"]);
    assert_eq!(tabs(&harness)[0], "Recently used");
    assert_eq!(selected_tab(&harness).as_deref(), Some("Smileys & Emotion"));
    harness
        .get_by_role_and_label(Role::Tab, "Recently used")
        .click();
    harness.run();
    harness.get_by_role_and_label(Role::Grid, "Recently used");
}

// RC-EMOJI-PICKER-1.3, RC-EMOJI-PICKER-1.5, RC-EMOJI-PICKER-1.6: the grid is one stop; arrows
// move the active emoji in two dimensions and the preview with it, End and Home go to the ends
// and scroll them into view, Enter chooses.
#[test]
fn keys_move_the_active_emoji() {
    let mut harness = harness(&[], false);
    harness.run();
    harness
        .get_by_role_and_label(Role::SearchInput, "Search emoji")
        .focus();
    harness.run();
    harness.key_press(Key::ArrowDown);
    harness.run();
    // The grid holds focus and names its active cell, which assistive technology reads as
    // focused.
    assert!(
        harness
            .get_by_role_and_label(Role::Row, "grinning face")
            .accesskit_node()
            .is_focused()
    );
    let active = |harness: &Harness<'_, Lab>| match &harness.state().active {
        Some(EmojiSelection::Native { emoji, .. }) => emoji.label.clone(),
        _ => String::new(),
    };
    assert_eq!(active(&harness), "grinning face");
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(active(&harness), "grinning face with big eyes");
    harness.key_press(Key::ArrowDown);
    harness.run();
    let ninth = harness
        .query_all_by_role(Role::Row)
        .nth(9)
        .and_then(|node| node.accesskit_node().label())
        .unwrap();
    assert_eq!(active(&harness), ninth);
    let rows_before = harness.query_all_by_role(Role::Row).count();
    assert!(rows_before < 100, "only the rows in view are drawn");
    harness.key_press(Key::End);
    harness.run();
    let last = active(&harness);
    assert!(
        harness
            .get_by_role_and_label(Role::Row, &last)
            .accesskit_node()
            .is_focused(),
        "the last emoji is scrolled into view"
    );
    harness.key_press(Key::Home);
    harness.run();
    assert_eq!(active(&harness), "grinning face");
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(chosen_text(&harness), ["😀"]);
}

// RC-EMOJI-PICKER-2.1: a query replaces the tabs with ranked results, Enter chooses the first,
// and no match shows a status.
#[test]
fn search_shows_results_and_enter_chooses() {
    let mut harness = harness(&[], false);
    harness.run();
    let search = |harness: &Harness<'_, Lab>| {
        harness
            .get_by_role_and_label(Role::SearchInput, "Search emoji")
            .focus();
    };
    search(&harness);
    harness.run();
    harness
        .get_by_role_and_label(Role::SearchInput, "Search emoji")
        .type_text(":coffee:");
    harness.run();
    assert_eq!(harness.query_all_by_role(Role::Tab).count(), 0);
    harness.get_by_role_and_label(Role::Grid, "Search results");
    harness.get_by_role_and_label(Role::Row, "hot beverage");
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(chosen_text(&harness), ["☕"]);
    search(&harness);
    harness
        .get_by_role_and_label(Role::SearchInput, "Search emoji")
        .type_text("zzzz");
    harness.run();
    harness.get_by_role_and_label(Role::Status, "No results");
}

// RC-EMOJI-PICKER-2.3, RC-EMOJI-PICKER-1.3: custom emoji have their own tab and are chosen like
// any other; an image that cannot load leaves its name.
#[test]
fn custom_emoji_have_a_tab() {
    let mut harness = harness(&[], true);
    harness.run();
    assert_eq!(tabs(&harness)[0], "Custom");
    harness.get_by_role_and_label(Role::Grid, "Custom");
    harness.get_by_role_and_label(Role::Row, "Orbit").click();
    harness.run();
    assert_eq!(chosen_text(&harness), [":orbit:"]);
    assert_eq!(harness.state().recent, [":orbit:"]);
}

/// Chooses the dark waving hand and finds a joined sequence, as a picker that draws tones does.
#[cfg(any(feature = "color-emoji", feature = "system-emoji"))]
fn choose_toned_hand_and_find_a_sequence(mut harness: Harness<'_, Lab>) {
    harness.run();
    harness.get_by_role_and_label(Role::RadioGroup, "Skin tone");
    harness
        .get_by_role_and_label(Role::RadioButton, "Dark")
        .click();
    harness.run();
    assert_eq!(
        harness.state().tone,
        SkinTone::Dark,
        "the chosen tone is kept"
    );
    harness
        .get_by_role_and_label(Role::Tab, "People & Body")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(Role::Row, "waving hand")
        .click();
    harness.run();
    assert_eq!(
        chosen_text(&harness),
        ["\u{1F44B}\u{1F3FF}"],
        "the hand is chosen in the dark tone"
    );
    // The recent key is the plain glyph, whatever the tone.
    assert_eq!(
        harness.state().recent,
        ["\u{1F44B}"],
        "recents keep the plain glyph"
    );
    harness
        .get_by_role_and_label(Role::SearchInput, "Search emoji")
        .focus();
    harness.run();
    harness
        .get_by_role_and_label(Role::SearchInput, "Search emoji")
        .type_text("man student");
    harness.run();
    harness.get_by_role_and_label(Role::Row, "man student");
}

// RC-EMOJI-PICKER-5.1, RC-EMOJI-PICKER-2.4: drawn from the color images, every bundled emoji
// with an image is offered, sequences included, and a tone applies to the grid and the choice.
#[test]
#[cfg(feature = "color-emoji")]
fn color_images_offer_sequences_and_tones() {
    assert_eq!(EmojiArt::Twemoji.available(), EmojiArt::Twemoji);
    choose_toned_hand_and_find_a_sequence(harness_drawn(&[], false, EmojiArt::Twemoji));
}

// RC-EMOJI-PICKER-5.1: by default the picker draws in the system's color emoji font, as
// ui-components does, offering what it draws as one glyph, sequences and tones included. CI
// installs Noto Color Emoji; elsewhere install a color emoji font to run this test.
#[test]
#[cfg(feature = "system-emoji")]
fn system_font_draws_sequences_and_tones() {
    assert!(
        rusty_components::system_emoji_font().is_some(),
        "no color emoji font is installed (install Noto Color Emoji)"
    );
    assert_eq!(EmojiArt::default(), EmojiArt::System);
    assert_eq!(EmojiArt::System.available(), EmojiArt::System);
    choose_toned_hand_and_find_a_sequence(harness_drawn(&[], false, EmojiArt::System));
}

// RC-EMOJI-PICKER-5.1: the font's glyphs need no feature or font.
#[test]
fn font_art_is_always_available() {
    assert_eq!(EmojiArt::Font.available(), EmojiArt::Font);
}

// RC-EMOJI-PICKER-5.1, RC-EMOJI-PICKER-2.4: in monochrome, egui's built-in fonts draw no tone
// modifiers, so the tone choice is hidden; only emoji drawn as one glyph are offered.
#[test]
fn monochrome_leaves_out_undrawable_emoji_and_tones() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(360.0, 420.0))
        .build_ui(|ui| {
            let _ = EmojiPicker::new("mono").art(EmojiArt::Font).show(ui);
        });
    harness.run();
    assert_eq!(harness.query_all_by_role(Role::RadioGroup).count(), 0);
    harness
        .get_by_role_and_label(Role::Tab, "People & Body")
        .click();
    harness.run();
    // A sequence joined by a zero-width joiner draws as two glyphs here.
    assert!(
        harness
            .query_by_role_and_label(Role::Row, "man student")
            .is_none()
    );
    harness.get_by_role_and_label(Role::Row, "waving hand");
}

// RC-EMOJI-PICKER-3.1: the trigger opens the picker in a popover with focus in its search, and a
// choice closes it.
#[test]
fn popover_opens_searches_and_closes_on_choice() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(420.0, 520.0))
        .build_ui_state(
            |ui, lab: &mut Lab| {
                let trigger = ui.add(Button::new("React"));
                let popover = EmojiPicker::new("react").popover(&trigger, Placement::BOTTOM);
                lab.chosen.extend(popover.chosen);
            },
            Lab::default(),
        );
    harness.run();
    harness.get_by_role_and_label(Role::Button, "React").click();
    harness.run();
    harness.run();
    harness.get_by_role_and_label(Role::Dialog, "Emoji picker");
    assert!(
        harness
            .get_by_role_and_label(Role::SearchInput, "Search emoji")
            .accesskit_node()
            .is_focused()
    );
    harness
        .get_by_role_and_label(Role::SearchInput, "Search emoji")
        .type_text("wave");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    harness.run();
    assert_eq!(chosen_text(&harness), ["👋"]);
    assert!(harness.query_by_role(Role::Dialog).is_none());
}

// RC-EMOJI-PICKER-3.2: `auto_focus` focuses the search field when the picker first shows.
#[test]
fn auto_focus_focuses_the_search() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(360.0, 420.0))
        .build_ui(|ui| {
            let _ = EmojiPicker::new("focus").auto_focus(true).show(ui);
        });
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::SearchInput, "Search emoji")
            .accesskit_node()
            .is_focused()
    );
}

/// The width `text` lays out at 20 points in `ctx`.
fn text_width(ctx: &egui::Context, text: &str) -> f32 {
    ctx.fonts_mut(|fonts| {
        fonts
            .layout_no_wrap(
                text.to_owned(),
                egui::FontId::proportional(20.0),
                egui::Color32::WHITE,
            )
            .size()
            .x
    })
}

// RC-EMOJI-PICKER-5.5: once installed, an emoji in any text draws as one color glyph 1.25 em
// wide; text presentation (U+FE0E) and plain text stay with the fonts.
#[test]
fn color_emoji_draw_in_text() {
    let mut harness = Harness::new_ui(|ui| {
        rusty_components::install_color_emoji(ui.ctx());
        ui.label("ready");
    });
    harness.run();
    let ctx = harness.ctx.clone();
    let colored = |text: &str| {
        let galley = ctx.fonts_mut(|fonts| {
            fonts.layout_no_wrap(
                text.to_owned(),
                egui::FontId::proportional(20.0),
                egui::Color32::BLACK,
            )
        });
        galley
            .rows
            .iter()
            .flat_map(|row| row.glyphs.iter())
            .map(|glyph| glyph.is_color)
            .collect::<Vec<_>>()
    };
    if cfg!(any(feature = "color-emoji", feature = "system-emoji")) {
        for emoji in [
            "\u{1F44D}",
            "\u{2764}\u{FE0F}",
            "\u{1F469}\u{200D}\u{1F373}",
        ] {
            let width = text_width(&ctx, emoji);
            assert!((width - 25.0).abs() < 1.0, "{emoji} is {width} wide");
        }
        let mono = text_width(&ctx, "\u{1F44D}\u{FE0E}");
        assert!(
            (mono - 25.0).abs() > 1.0,
            "text presentation keeps the font glyph"
        );
        assert_eq!(
            colored("a\u{1F44D}")[..2],
            [false, true],
            "only the emoji is in color"
        );
    } else {
        // The host supplies monochrome glyphs. Installing color support is a no-op.
        assert_eq!(EmojiArt::default(), EmojiArt::Font);
        assert_eq!(EmojiArt::System.available(), EmojiArt::Font);
        assert_eq!(EmojiArt::Twemoji.available(), EmojiArt::Font);
        assert_eq!(colored("a\u{1F44D}"), [false, false]);
    }
    assert!(
        !colored("\u{1F44D}\u{FE0E}").contains(&true),
        "text presentation stays monochrome"
    );
}

/// A picker over a set and a filter the test changes between frames.
#[derive(Default)]
struct Swapped {
    set: Vec<Arc<NativeEmoji>>,
    categories: Option<Vec<EmojiCategory>>,
    recent: Vec<String>,
}

// RC-EMOJI-PICKER-1.2, RC-EMOJI-PICKER-5, RC-EMOJI-PICKER-2.1: the tabs and the search results
// follow a set, a filter or a recent list the owner changes while the picker stays open.
#[test]
fn tabs_and_results_follow_a_changed_set_and_filter() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(360.0, 420.0))
        .build_ui_state(
            |ui, lab: &mut Swapped| {
                let mut picker = EmojiPicker::new("swapped")
                    .emoji(&lab.set)
                    .recent(&mut lab.recent);
                if let Some(categories) = lab.categories.clone() {
                    picker = picker.categories(categories);
                }
                let _ = picker.show(ui);
            },
            Swapped {
                set: sample(),
                ..Swapped::default()
            },
        );
    harness.run();
    assert!(tabs(&harness).contains(&"Food & Drink".to_owned()));

    harness.state_mut().categories = Some(vec![EmojiCategory::Smileys]);
    harness.run();
    assert_eq!(tabs(&harness), ["Smileys & Emotion"]);

    harness.state_mut().categories = None;
    harness.state_mut().set = sample()
        .into_iter()
        .filter(|emoji| emoji.category == EmojiCategory::Food)
        .collect();
    harness.run();
    assert_eq!(tabs(&harness), ["Food & Drink"]);

    harness.state_mut().recent = vec!["☕".to_owned()];
    harness.run();
    assert_eq!(tabs(&harness), ["Recently used", "Food & Drink"]);

    harness
        .get_by_role_and_label(Role::SearchInput, "Search emoji")
        .focus();
    harness.run();
    harness
        .get_by_role_and_label(Role::SearchInput, "Search emoji")
        .type_text("coffee");
    harness.run();
    harness.get_by_role_and_label(Role::Row, "hot beverage");
    harness.state_mut().set = sample()
        .into_iter()
        .filter(|emoji| emoji.category == EmojiCategory::Smileys)
        .collect();
    harness.run();
    assert!(harness.query_by_label("hot beverage").is_none());
    harness.get_by_role_and_label(Role::Status, "No results");
}

// RC-EMOJI-PICKER-1.3: typed letters move the active emoji to the next label starting with them;
// letters typed within a second add to the search, which starts at the active emoji.
#[test]
fn typed_letters_move_the_active_emoji() {
    let mut harness = harness(&[], false);
    harness.run();
    harness
        .get_by_role_and_label(Role::SearchInput, "Search emoji")
        .focus();
    harness.run();
    harness.key_press(Key::ArrowDown);
    harness.run();
    let active = |harness: &Harness<'_, Lab>| match &harness.state().active {
        Some(EmojiSelection::Native { emoji, .. }) => emoji.label.clone(),
        _ => String::new(),
    };
    assert_eq!(active(&harness), "grinning face");
    harness.event(egui::Event::Text("G".into()));
    harness.run();
    assert_eq!(active(&harness), "grinning face with big eyes");
    harness.event(egui::Event::Text("rinning face with s".into()));
    harness.run();
    assert_eq!(active(&harness), "grinning face with smiling eyes");
}

// RC-EMOJI-PICKER-1.3: a picker in a side panel dragged closed draws at every width down to none.
#[test]
fn draws_at_any_width() {
    let mut harness = Harness::new_ui_state(
        |ui, width: &mut u8| {
            let size = egui::vec2(f32::from(*width), 300.0);
            let area = egui::Rect::from_min_size(egui::pos2(8.0, 8.0), size);
            ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
                let _ = EmojiPicker::new("narrow").show(ui);
            });
        },
        60_u8,
    );
    for width in (0..60).rev() {
        *harness.state_mut() = width;
        harness.run_steps(2);
    }
    assert_ne!(tabs(&harness).len(), 0);
}

// RC-EMOJI-PICKER-1.2: Left, Right, Home and End move between the category tabs and take the
// focus along.
#[test]
fn keys_on_the_tabs_keep_the_focus() {
    let mut harness = harness(&[], false);
    let names = tabs(&harness);
    harness
        .get_by_role_and_label(Role::Tab, "Smileys & Emotion")
        .focus();
    harness.run();
    for (key, at) in [
        (Key::ArrowRight, 1),
        (Key::ArrowRight, 2),
        (Key::ArrowLeft, 1),
        (Key::End, names.len() - 1),
        (Key::ArrowRight, 0),
        (Key::ArrowLeft, names.len() - 1),
        (Key::Home, 0),
    ] {
        harness.key_press(key);
        harness.run();
        assert_eq!(selected_tab(&harness).as_deref(), Some(names[at].as_str()));
        assert!(
            harness
                .get_by_role_and_label(Role::Tab, &names[at])
                .is_focused(),
            "{key:?} to {}",
            names[at]
        );
    }
}

// RC-EMOJI-PICKER-3.1, RC-EMOJI-PICKER-3.2: a picker shown again after it was away starts
// without the last search and focuses its search field again.
#[test]
fn a_picker_starts_afresh_when_shown_again() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(360.0, 420.0))
        .build_ui_state(
            |ui, shown: &mut bool| {
                if *shown {
                    let _ = EmojiPicker::new("again").auto_focus(true).show(ui);
                }
            },
            true,
        );
    harness.run();
    harness
        .get_by_role_and_label(Role::SearchInput, "Search emoji")
        .type_text("cat");
    harness.run();
    assert!(harness.query_all_by_role(Role::Tab).next().is_none());
    *harness.state_mut() = false;
    harness.run_steps(4);
    *harness.state_mut() = true;
    harness.run();
    assert!(harness.query_all_by_role(Role::Tab).next().is_some());
    let search = harness.get_by_role_and_label(Role::SearchInput, "Search emoji");
    assert_eq!(search.value().unwrap_or_default(), "");
    assert!(search.is_focused());
}

// RC-EMOJI-PICKER-5.1: two regional letters that name no country draw as text, and a black flag
// with tags that name no region as the plain flag, instead of stopping the shaper.
#[test]
#[cfg(any(feature = "color-emoji", feature = "system-emoji"))]
fn impossible_flags_are_drawn() {
    let mut harness = Harness::new_ui(|ui| {
        rusty_components::install_color_emoji(ui.ctx());
        ui.label("\u{1F1F5}\u{1F1F5} \u{1F1EA}\u{1F1F5} \u{1F1EB}");
        ui.label("\u{1F3F4}\u{E0067}\u{E0062}\u{E0078}\u{E007F}");
        ui.label(
            "\u{1F1EB}\u{1F1F7} \u{1F3F4}\u{E0067}\u{E0062}\u{E0065}\u{E006E}\u{E0067}\u{E007F}",
        );
    });
    harness.run();
    assert_eq!(harness.query_all_by_role(Role::Label).count(), 3);
}

// RC-EMOJI-PICKER-1.1: the picker draws at its own size where its container offers no bounded
// height, framed or not.
#[test]
fn the_picker_draws_in_unbounded_containers() {
    for framed in [true, false] {
        let mut harness = Harness::new_ui(|ui| {
            Grid::new(Columns::Count(2)).show(ui, |grid| {
                grid.cell(|ui| drop(EmojiPicker::new("emoji").framed(framed).show(ui)));
            });
        });
        harness.run();
        let rows = harness.query_all_by_role(Role::Row).count();
        assert!((40..=80).contains(&rows), "{rows} emoji drawn");
    }
}
