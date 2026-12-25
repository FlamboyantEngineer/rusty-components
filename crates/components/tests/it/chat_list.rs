//! Behaviour of the chat list, driven by role and label with keys and clicks as a user would.

use egui::{Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    ChatConversation, ChatList, ChatListParticipant, Glyph, ListLoading, MenuItem, PresenceStatus,
};

use super::support::{Drive as _, names_of, wheel_event};

/// 2025-12-15 12:00 UTC.
const NOW: f64 = 1_765_800_000.0;

#[derive(Default)]
struct Host {
    conversations: Vec<ChatConversation>,
    selected: Option<String>,
    controlled: bool,
    search: bool,
    searches: bool,
    load_more: bool,
    loading: Option<ListLoading>,
    log: Vec<String>,
}

fn conversations() -> Vec<ChatConversation> {
    vec![
        ChatConversation::new("ana", "Ana Lopez")
            .participants([
                ChatListParticipant::new("ana", "Ana Lopez").presence(PresenceStatus::Active)
            ])
            .last_message("Who brings the map?")
            .time("2025-12-15T11:30:00Z")
            .unread(2),
        ChatConversation::new("walk", "Saturday walk")
            .participants([
                ChatListParticipant::new("ben", "Ben Okafor"),
                ChatListParticipant::new("sam", "Sam Rivera"),
            ])
            .last_message("Meet at the station")
            .time("2025-12-14T09:00:00Z")
            .muted(true)
            .activity("Typing"),
        ChatConversation::new("notes", "Trip notes")
            .glyph(Glyph::ChatBubbleLeft)
            .status(Glyph::History, "Has earlier versions"),
        ChatConversation::new("sam", "Sam Rivera").last_message("See you there"),
    ]
}

fn host() -> Host {
    Host {
        conversations: conversations(),
        ..Host::default()
    }
}

fn harness(host: Host) -> Harness<'static, Host> {
    Harness::builder()
        .with_size(egui::vec2(360.0, 520.0))
        .build_ui_state(
            |ui, host: &mut Host| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                let mut log = Vec::new();
                let mut list = ChatList::new("chats", &host.conversations)
                    .heading("Recents")
                    .new_chat(true)
                    .show_search(host.search)
                    .host_search(host.searches)
                    .load_more(host.load_more)
                    .loading(host.loading)
                    .now(NOW)
                    .context_menu(|menu, conversation| {
                        if menu.add(MenuItem::new("Rename")).clicked() {
                            log.push(format!("rename {}", conversation.id));
                        }
                    })
                    .has_context_menu(|conversation| conversation.id != "sam");
                if host.controlled {
                    list = list.selected(host.selected.as_deref());
                }
                let out = list.show(ui);
                if let Some(id) = out.selected {
                    log.push(format!("select {id}"));
                    host.selected = Some(id);
                }
                if let Some(query) = out.search {
                    log.push(format!("search {query}"));
                }
                if out.new_chat {
                    log.push("new".to_owned());
                }
                if out.load_more {
                    log.push("more".to_owned());
                }
                host.log.extend(log);
            },
            host,
        )
}

fn focused_row(harness: &Harness<'_, Host>) -> Option<String> {
    harness
        .query_all_by_role(Role::Row)
        .find(egui_kittest::Node::is_focused)
        .and_then(|row| row.accesskit_node().label())
}

fn row_labels(harness: &Harness<'_, Host>) -> Vec<String> {
    names_of(harness, Role::Row)
}

// RC-CHAT-LIST-1.1, 2.1, 3.1, 1.6: the rows of a grid named by the heading, each named by what it
// shows.
#[test]
fn rc_chat_list_rows_and_names() {
    let mut harness = harness(host());
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::Grid, "Recents");
    harness.get_by_role_and_label(Role::Button, "New chat");
    assert_eq!(
        row_labels(&harness),
        vec![
            "Ana Lopez, Active, 2 unread messages, 30 minutes ago",
            "Saturday walk, muted, Typing, Yesterday",
            "Trip notes, Has earlier versions",
            "Sam Rivera",
        ]
    );
    let ana = harness.get_by_role_and_label(
        Role::Row,
        "Ana Lopez, Active, 2 unread messages, 30 minutes ago",
    );
    assert_eq!(
        ana.accesskit_node().description().as_deref(),
        Some("Who brings the map?")
    );
}

// RC-CHAT-LIST-4.1, 7.1: a press selects and reports the row; New chat reports.
#[test]
fn rc_chat_list_selection_and_new_chat() {
    let mut harness = harness(host());
    harness.run_steps(2);
    harness.click(Role::Row, "Sam Rivera").run_steps(2);
    assert_eq!(
        harness
            .get_by_role_and_label(Role::Row, "Sam Rivera")
            .accesskit_node()
            .is_selected(),
        Some(true)
    );
    harness.click(Role::Button, "New chat").run_steps(2);
    assert_eq!(harness.state().log, vec!["select sam", "new"]);

    // A controlled selection wins over the reader's.
    let mut controlled = host();
    controlled.controlled = true;
    controlled.selected = Some("notes".to_owned());
    let mut harness = self::harness(controlled);
    harness.run_steps(2);
    assert_eq!(
        harness
            .get_by_role_and_label(Role::Row, "Trip notes, Has earlier versions")
            .accesskit_node()
            .is_selected(),
        Some(true)
    );
}

// RC-CHAT-LIST-5.1, 5.2, 3.2: one tab stop; arrows, Home and End move focus without selecting,
// typed letters find a title, Enter selects.
#[test]
fn rc_chat_list_keyboard() {
    let mut harness = harness(host());
    harness.run_steps(2);
    // Tab from New chat enters the list on its first row.
    harness.focus(Role::Button, "New chat").run_steps(2);
    harness.press(Key::Tab).run_steps(2);
    assert_eq!(
        focused_row(&harness).as_deref(),
        Some("Ana Lopez, Active, 2 unread messages, 30 minutes ago")
    );
    harness.press(Key::ArrowDown).run_steps(2);
    assert_eq!(
        focused_row(&harness).as_deref(),
        Some("Saturday walk, muted, Typing, Yesterday")
    );
    harness.press(Key::End).run_steps(2);
    assert_eq!(focused_row(&harness).as_deref(), Some("Sam Rivera"));
    harness.press(Key::Home).run_steps(2);
    assert_eq!(
        focused_row(&harness).as_deref(),
        Some("Ana Lopez, Active, 2 unread messages, 30 minutes ago")
    );
    harness.event(egui::Event::Text("t".to_owned()));
    harness.run_steps(2);
    assert_eq!(
        focused_row(&harness).as_deref(),
        Some("Trip notes, Has earlier versions")
    );
    assert!(
        harness.state().log.is_empty(),
        "moving focus selects nothing"
    );
    harness.press(Key::Enter).run_steps(2);
    assert_eq!(harness.state().log, vec!["select notes"]);
}

// RC-CHAT-LIST-6.1, 6.2, 9.1: the list keeps the matching conversations; none reads as no
// match; a host search reports the text and shows the rows as given.
#[test]
fn rc_chat_list_search() {
    let mut searching = host();
    searching.search = true;
    let mut harness = harness(searching);
    harness.run_steps(2);
    harness
        .click(Role::SearchInput, "Search conversations")
        .run_steps(2);
    harness
        .type_in(Role::SearchInput, "Search conversations", "MAP")
        .run_steps(2);
    assert_eq!(
        row_labels(&harness),
        vec!["Ana Lopez, Active, 2 unread messages, 30 minutes ago"]
    );
    harness
        .type_in(Role::SearchInput, "Search conversations", "zzz")
        .run_steps(2);
    assert_eq!(row_labels(&harness), Vec::<String>::new());
    harness.get_by_label_contains("No matching conversations");

    let mut host_side = host();
    host_side.search = true;
    host_side.searches = true;
    let mut harness = self::harness(host_side);
    harness.run_steps(2);
    harness
        .click(Role::SearchInput, "Search conversations")
        .run_steps(2);
    harness
        .type_in(Role::SearchInput, "Search conversations", "x")
        .run_steps(2);
    assert_eq!(harness.state().log, vec!["search x"]);
    assert_eq!(row_labels(&harness).len(), 4);
}

// RC-CHAT-LIST-8.1, 9.1, 11.1: placeholders and a status while loading; the empty state; Load
// more reports and reads Loading while more load.
#[test]
fn rc_chat_list_loading_empty_and_load_more() {
    let mut loading = host();
    loading.loading = Some(ListLoading::Loading);
    loading.load_more = true;
    let mut harness = harness(loading);
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::Status, "Loading conversations");
    assert_eq!(row_labels(&harness), Vec::<String>::new());
    assert!(!harness.shows_label("Load more"));

    let mut more = host();
    more.load_more = true;
    let mut harness = self::harness(more);
    harness.run_steps(2);
    harness.click(Role::Button, "Load more").run_steps(2);
    assert_eq!(harness.state().log, vec!["more"]);
    harness.state_mut().loading = Some(ListLoading::LoadingMore);
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::Status, "Loading more conversations");
    harness.get_by_role_and_label(Role::Button, "Loading more conversations");
    assert_eq!(row_labels(&harness).len(), 4);

    let mut empty = host();
    empty.conversations.clear();
    let mut harness = self::harness(empty);
    harness.run_steps(2);
    harness.get_by_label_contains("No conversations yet");
}

// RC-CHAT-LIST-12.1, 12.2: Shift+F10 on a row opens the host's menu for it; a row without one
// keeps the keys.
#[test]
fn rc_chat_list_context_menu() {
    let mut harness = harness(host());
    harness.run_steps(2);
    harness
        .click(Role::Row, "Trip notes, Has earlier versions")
        .run_steps(2);
    harness.press_with(Modifiers::SHIFT, Key::F10).run_steps(2);
    harness.click_label("Rename").run_steps(2);
    assert_eq!(harness.state().log, vec!["select notes", "rename notes"]);

    harness.click(Role::Row, "Sam Rivera").run_steps(2);
    harness.press_with(Modifiers::SHIFT, Key::F10).run_steps(2);
    assert!(!harness.shows_label("Rename"));
}

// RC-CHAT-LIST-11.2: when Load more leaves while focused, focus goes to the row listed last when
// it was pressed.
#[test]
fn rc_chat_list_load_more_hands_focus_back() {
    let mut more = host();
    more.load_more = true;
    let mut harness = harness(more);
    harness.run_steps(2);
    harness.focus(Role::Button, "Load more").run_steps(2);
    harness.press(Key::Enter).run_steps(2);
    assert_eq!(harness.state().log, vec!["more"]);
    let host = harness.state_mut();
    host.conversations
        .push(ChatConversation::new("extra", "Extra plans"));
    host.load_more = false;
    harness.run_steps(3);
    assert_eq!(focused_row(&harness).as_deref(), Some("Sam Rivera"));
}

// RC-CHAT-LIST-5.2: a space typed within a title goes on with the search; it chooses nothing.
#[test]
fn a_space_in_a_typed_title_chooses_nothing() {
    let mut harness = harness(Host {
        conversations: vec![
            ChatConversation::new("a", "Budget"),
            ChatConversation::new("b", "New Year"),
            ChatConversation::new("c", "New York trip"),
        ],
        ..Host::default()
    });
    harness.run_steps(2);
    harness
        .query_all_by_role(Role::Row)
        .next()
        .expect("a row")
        .focus();
    harness.run_steps(2);
    let letter = |harness: &mut Harness<'_, Host>, text: &str| {
        harness.event(egui::Event::Text(text.to_owned()));
        harness.step();
    };
    for text in ["n", "e", "w"] {
        letter(&mut harness, text);
    }
    harness.key_press(Key::Space);
    letter(&mut harness, " ");
    for text in ["y", "o"] {
        letter(&mut harness, text);
    }
    assert_eq!(harness.state().log, Vec::<String>::new());
    assert!(focused_row(&harness).is_some_and(|label| label.contains("New York trip")));
    // Once the search is over, Space chooses the row again.
    harness.run_steps(8);
    harness.key_press(Key::Space);
    letter(&mut harness, " ");
    assert_eq!(harness.state().log, ["select c"]);
}

// RC-CHAT-LIST-1.6: a list in a panel dragged closed draws at every narrow width.
#[test]
fn narrow_widths_draw() {
    for width in [0.0, 1.0, 4.0, 10.0, 16.0, 24.0, 32.0, 40.0] {
        let mut harness = harness(Host {
            search: true,
            load_more: true,
            ..host()
        });
        harness.set_size(egui::vec2(width + 16.0, 400.0));
        harness.run_steps(3);
        assert!(
            harness
                .query_all_by_label_contains("Recents")
                .next()
                .is_some(),
            "the list is still named at {width}"
        );
    }
}

fn row_rect(harness: &Harness<'_, Host>, starts: &str) -> egui::Rect {
    harness
        .query_all_by_role(Role::Row)
        .find(|row| {
            row.accesskit_node()
                .label()
                .is_some_and(|label| label.starts_with(starts))
        })
        .map_or_else(|| panic!("a row for {starts}"), |row| row.rect())
}

/// The fill of the last rectangle painted over `rect`, inside any group.
fn fill_over(harness: &Harness<'_, Host>, rect: egui::Rect) -> Option<egui::Color32> {
    crate::drawing::frame_over(&harness.output().shapes, rect).map(|(fill, _)| fill)
}

// RC-CHAT-LIST-2.2: rows are at least 34 px tall with 2 px by 10 px padding, 1 px apart; an
// unread row's title is strong and its last message in the text color unless muted; a muted
// row's count sits on the surface.
#[test]
fn rc_chat_list_2_2_rows_and_unread() {
    let mut chats = host();
    if let Some(walk) = chats.conversations.get_mut(1) {
        walk.unread_count = 3;
    }
    let mut harness = harness(chats);
    harness.run_steps(2);
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let rows: Vec<egui::Rect> = harness
        .query_all_by_role(Role::Row)
        .map(|row| row.rect())
        .collect();
    assert_eq!(rows.len(), 4);
    for pair in rows.windows(2) {
        assert!(pair[0].height() >= 34.0, "{:?}", pair[0]);
        assert!(
            (pair[1].top() - pair[0].bottom() - 1.0).abs() < 0.01,
            "1 px apart: {pair:?}"
        );
    }
    // The last row has no avatar or glyph: its title starts 10 px in.
    let sam = row_rect(&harness, "Sam Rivera");
    let title = crate::drawing::painted_text(&harness, "Sam Rivera");
    assert!(
        (title.rect.left() - sam.left() - 10.0).abs() < 0.5,
        "{:?} {sam:?}",
        title.rect
    );
    assert!(title.rect.top() - sam.top() >= 2.0);
    assert_eq!(
        title.format.font_id,
        theme.font(theme.tokens.font_size, rusty_theme::Weight::Regular)
    );
    assert_eq!(
        crate::drawing::painted_text(&harness, "Ana Lopez")
            .format
            .font_id,
        theme.font(theme.tokens.font_size, rusty_theme::Weight::Strong),
        "an unread title is strong"
    );
    assert_eq!(
        crate::drawing::painted_text(&harness, "Who brings the map?").color,
        theme.text()
    );
    assert_eq!(
        crate::drawing::painted_text(&harness, "Meet at the station").color,
        theme.muted(),
        "muted"
    );
    assert_eq!(
        crate::drawing::painted_text(&harness, "See you there").color,
        theme.muted(),
        "read"
    );
    // Count badges: the subtle wash, or the surface for a muted conversation.
    let badge = |count: &str| {
        let at = crate::drawing::painted_text(&harness, count).rect.center();
        harness.output().shapes.iter().rev().find_map(|clipped| {
            if let egui::Shape::Rect(badge) = &clipped.shape
                && badge.rect.contains(at)
                && badge.rect.height() <= 18.5
            {
                Some(badge.fill)
            } else {
                None
            }
        })
    };
    assert_eq!(
        badge("2"),
        Some(rusty_theme::Theme::mix(theme.canvas(), theme.muted(), 0.12))
    );
    assert_eq!(badge("3"), Some(theme.surface()));
}

// RC-CHAT-LIST-2.3: hovered, a row takes the hover fill; selected, a fill between hover and
// pressed; focus moved by keys draws an inset ring.
#[test]
fn rc_chat_list_2_3_row_states() {
    let mut harness = harness(host());
    harness.run_steps(2);
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let ana = row_rect(&harness, "Ana Lopez");
    assert_eq!(fill_over(&harness, ana), None, "a row at rest has no fill");
    harness.hover_at(ana.center());
    harness.run_steps(2);
    assert_eq!(fill_over(&harness, ana), Some(theme.hover()));
    let walk = row_rect(&harness, "Saturday walk");
    harness.hover_at(walk.center());
    harness.drag_at(walk.center());
    harness.drop_at(walk.center());
    harness.hover_at(egui::pos2(ana.center().x, 500.0));
    harness.run_steps(2);
    assert_eq!(
        fill_over(&harness, walk),
        Some(rusty_theme::Theme::mix(theme.hover(), theme.pressed(), 0.5)),
        "selected"
    );
    assert_eq!(
        crate::drawing::rings_in(&harness.output().shapes, theme.focus()),
        Vec::new(),
        "no ring after a press"
    );
    harness.press(Key::ArrowDown).run_steps(2);
    let notes = row_rect(&harness, "Trip notes");
    assert_eq!(
        crate::drawing::rings_in(&harness.output().shapes, theme.focus()),
        vec![(notes, 2.0)],
        "an inset ring on the row focus moved to"
    );
}

// RC-CHAT-LIST-11.3: edge fades veil the last two rows with the canvas, 20 % then 38 %, while the
// Load more row shows; they are off by default.
#[test]
fn rc_chat_list_11_3_edge_fades() {
    let veiled = |fades: bool, more: bool| {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(360.0, 520.0))
            .build_ui(move |ui| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                let chats = conversations();
                let _ = ChatList::new("chats", &chats)
                    .load_more(more)
                    .edge_fades(fades)
                    .now(NOW)
                    .show(ui);
            });
        harness.run_steps(2);
        let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
        let rows: Vec<egui::Rect> = harness
            .query_all_by_role(Role::Row)
            .map(|row| row.rect())
            .collect();
        rows.iter()
            .map(|row| {
                harness.output().shapes.iter().rev().find_map(|clipped| {
                    if let egui::Shape::Rect(veil) = &clipped.shape
                        && veil.rect == *row
                        && (veil.fill == theme.canvas().gamma_multiply(0.2)
                            || veil.fill == theme.canvas().gamma_multiply(0.38))
                    {
                        Some((f32::from(veil.fill.a()) / 255.0 * 100.0).round() as u8)
                    } else {
                        None
                    }
                })
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(veiled(true, true), [None, None, Some(20), Some(38)]);
    assert_eq!(veiled(true, false), [None; 4], "only while Load more shows");
    assert_eq!(veiled(false, true), [None; 4], "off by default");
}

// RC-CHAT-LIST-12.1: the menu is named by its conversation.
#[test]
fn rc_chat_list_12_1_the_menu_is_named() {
    let mut harness = harness(host());
    harness.run_steps(2);
    let row = harness.get_by_role_and_label(Role::Row, "Trip notes, Has earlier versions");
    row.click();
    harness.run_steps(2);
    harness.press_with(Modifiers::SHIFT, Key::F10).run_steps(2);
    harness.get_by_role_and_label(Role::Menu, "Actions for Trip notes");
}

/// Types `text` a letter a frame on the first of the rows titled `titles`; gives the title focused
/// after it.
fn title_after_typing(titles: &[&str], text: &str) -> Option<String> {
    let mut harness = harness(Host {
        conversations: titles
            .iter()
            .map(|title| ChatConversation::new(*title, *title))
            .collect(),
        ..Host::default()
    });
    harness.run_steps(2);
    let first = harness.query_all_by_role(Role::Row).next();
    first?.focus();
    harness.run_steps(2);
    for letter in text.chars() {
        harness.event(egui::Event::Text(letter.to_string()));
        harness.step();
    }
    harness.run_steps(2);
    focused_row(&harness)
}

// RC-CHAT-LIST-3.2, RC-LIST-ROW-3.2: typed letters ignore accents, and a letter that matches no
// title ends the search, so the next one starts another.
#[test]
fn rc_chat_list_3_2_typeahead_ignores_accents_and_starts_over_after_a_miss() {
    let titles = ["Apples", "\u{c9}clairs", "Notes"];
    assert_eq!(
        title_after_typing(&titles, "e").as_deref(),
        Some("\u{c9}clairs")
    );
    assert_eq!(title_after_typing(&titles, "xn").as_deref(), Some("Notes"));
}

/// `count` conversations with a last message, "Note 000" and so on.
fn many(count: usize) -> Host {
    Host {
        conversations: (0..count)
            .map(|n| ChatConversation::new(format!("n{n}"), format!("Note {n:03}")))
            .map(|note| note.last_message("Bring the map"))
            .collect(),
        ..Host::default()
    }
}

// RC-CHAT-LIST-1.7: past 100 conversations only the rows in view and the tab stop are drawn, and
// keys, typed letters and focus still reach every row and scroll it in.
#[test]
fn rc_chat_list_1_7_a_long_list_draws_the_rows_in_view() {
    let mut short = harness(many(100));
    short.run_steps(2);
    assert_eq!(row_labels(&short).len(), 100);

    let mut harness = harness(many(400));
    harness.run_steps(2);
    let rows = row_labels(&harness).len();
    assert!((5..40).contains(&rows), "{rows} rows drawn");
    let first = harness.query_all_by_role(Role::Row).next();
    first.expect("a row").focus();
    harness.run_steps(2);
    let expect_in_view = |harness: &Harness<'_, Host>, title: &str| {
        assert_eq!(focused_row(harness).as_deref(), Some(title));
        let row = harness.rect_of(Role::Row, title);
        assert!(row.top() >= 0.0 && row.bottom() <= 520.0, "{title}: {row}");
    };
    harness.press(Key::End).run_steps(3);
    expect_in_view(&harness, "Note 399");
    assert!(row_labels(&harness).len() < 40);
    harness.press(Key::Home).run_steps(3);
    expect_in_view(&harness, "Note 000");
    harness.press(Key::PageDown).run_steps(3);
    let page = focused_row(&harness).expect("a focused row");
    assert!(
        page.as_str() > "Note 005" && page.as_str() < "Note 020",
        "{page}"
    );
    for letter in "note 25".chars() {
        harness.event(egui::Event::Text(letter.to_string()));
        // The scroll to a row ends before the next letter.
        harness.run_steps(3);
    }
    expect_in_view(&harness, "Note 250");
    harness.press(Key::Enter).run_steps(2);
    assert_eq!(harness.state().log, ["select n250"]);
}

// RC-CHAT-LIST-1.7: the row with focus stays in the tree while it is scrolled out of view, so the
// keys go on from it.
#[test]
fn rc_chat_list_1_7_the_focused_row_stays_out_of_view() {
    let mut harness = harness(many(400));
    harness.run_steps(2);
    let first = harness.query_all_by_role(Role::Row).next();
    first.expect("a row").focus();
    harness.run_steps(2);
    harness.hover_at(egui::pos2(150.0, 300.0));
    harness.event(wheel_event(egui::vec2(0.0, -4000.0)));
    harness.run_steps(30);
    assert!(
        !harness.shows(Role::Row, "Note 001"),
        "the list scrolled away from its start"
    );
    assert_eq!(focused_row(&harness).as_deref(), Some("Note 000"));
    harness.press(Key::ArrowDown).run_steps(3);
    assert_eq!(focused_row(&harness).as_deref(), Some("Note 001"));
}

// RC-FOCUS-2.5: a conversation says which of how many it is.
#[test]
fn conversations_tell_their_place() {
    let mut harness = harness(host());
    harness.run();
    let count = harness.state().conversations.len();
    let places: Vec<_> = harness
        .query_all_by_role(Role::Row)
        .map(|row| row.accesskit_node().data().position_in_set())
        .collect();
    assert_eq!(places, (0..count).map(Some).collect::<Vec<_>>());
    let list = harness.get_by_role(Role::Grid);
    assert_eq!(list.accesskit_node().data().size_of_set(), Some(count));
}

// RC-CHAT-LIST-6.2: the words of a search are found in any order, across the title and the last
// message together and without accents.
#[test]
fn a_search_finds_words_of_the_title_and_the_message() {
    let mut searching = host();
    searching.search = true;
    let last = searching.conversations.pop().expect("Sam's conversation");
    searching.conversations = vec![last.last_message("See you at the café")];
    let mut harness = harness(searching);
    harness.run_steps(2);
    let search = "Search conversations";
    harness.click(Role::SearchInput, search).run_steps(2);
    harness
        .type_in(Role::SearchInput, search, "cafe rivera")
        .run_steps(2);
    assert_eq!(row_labels(&harness).len(), 1);
    harness
        .type_in(Role::SearchInput, search, " tea")
        .run_steps(2);
    assert_eq!(row_labels(&harness), Vec::<String>::new());
}

/// The filled boxes of a loading list `tall` points tall and at least `wide` wide, in order.
fn placeholders(rows: rusty_components::ChatListLoadingRows, size: egui::Vec2) -> Vec<egui::Rect> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(360.0, 520.0))
        .build_ui(move |ui| {
            let _ = ChatList::new("chats", &[])
                .loading(Some(ListLoading::Loading))
                .loading_rows(rows)
                .now(NOW)
                .show(ui);
        });
    harness.run_steps(2);
    super::drawing::painted_rects(&harness.output().shapes)
        .into_iter()
        .filter(|rect| rect.stroke.width <= 0.0 && rect.fill.a() > 0)
        .map(|rect| rect.rect)
        .filter(|rect| (rect.height() - size.y).abs() < 0.1 && rect.width() >= size.x - 0.1)
        .filter(|rect| rect.width() < 330.0)
        .collect()
}

// RC-CHAT-LIST-8.1: the placeholder rows stand where the rows they stand for will: as far apart,
// each text bar in the middle of its row.
#[test]
fn rc_chat_list_placeholders_stand_like_rows() {
    use rusty_components::ChatListLoadingRows;
    let titled = |id: &str| ChatConversation::new(id, id).glyph(Glyph::ChatBubbleLeft);
    let mut real = harness(Host {
        conversations: vec![titled("maps"), titled("tents")],
        ..Host::default()
    });
    real.run_steps(2);
    let tops: Vec<f32> = real
        .query_all_by_role(Role::Row)
        .map(|row| row.rect().top())
        .collect();
    let apart = tops[1] - tops[0];

    let middle = |rect: &egui::Rect| rect.center().y;
    let icons = placeholders(ChatListLoadingRows::Icons, egui::vec2(18.0, 18.0));
    // `height: 0.8em` of 14 or 13 px type.
    let line = 0.8 * rusty_theme::Theme::of_ctx(&real.ctx).tokens.font_size;
    let bars = placeholders(ChatListLoadingRows::Icons, egui::vec2(60.0, line));
    assert!(icons.len() > 1, "{icons:?}");
    assert_eq!(icons.len(), bars.len(), "{icons:?} {bars:?}");
    for (icon, bar) in icons.iter().zip(&bars) {
        assert!((middle(icon) - middle(bar)).abs() < 1.0, "{icon:?} {bar:?}");
    }
    for pair in icons.windows(2) {
        let step = middle(&pair[1]) - middle(&pair[0]);
        assert!((step - apart).abs() < 0.5, "{step}, rows {apart}");
    }
    // Two lines beside an avatar stand above and below its middle.
    let avatars = placeholders(ChatListLoadingRows::Avatars, egui::vec2(32.0, 32.0));
    let first_lines = placeholders(ChatListLoadingRows::Avatars, egui::vec2(60.0, line));
    let previews = placeholders(ChatListLoadingRows::Avatars, egui::vec2(60.0, line * 0.8));
    assert!(avatars.len() > 1, "{avatars:?}");
    for ((avatar, title), preview) in avatars.iter().zip(&first_lines).zip(&previews) {
        assert!(
            (title.bottom() + 1.0 - middle(avatar)).abs() < 0.5,
            "{avatar:?} {title:?}"
        );
        assert!(
            (preview.top() - 3.0 - middle(avatar)).abs() < 0.5,
            "{avatar:?} {preview:?}"
        );
    }
    for pair in avatars.windows(2) {
        let step = middle(&pair[1]) - middle(&pair[0]);
        assert!((step - 37.0).abs() < 0.5, "36 px and the 1 px gap: {step}");
    }
}

// RC-CHAT-LIST-2.3: a row held by the pointer, or with its menu open, keeps the hover fill where
// the pointer is elsewhere.
#[test]
fn a_held_row_and_one_with_its_menu_keep_the_fill() {
    let mut harness = harness(host());
    harness.run_steps(2);
    let hover = rusty_theme::Theme::of_ctx(&harness.ctx).hover();
    let ana = row_rect(&harness, "Ana Lopez");
    let away = egui::pos2(ana.center().x, 500.0);
    // Held at its edge, then 3 px outside: still the row's press.
    let edge = ana.center_top() + egui::vec2(0.0, 1.0);
    let outside = edge - egui::vec2(0.0, 4.0);
    harness.hover_at(edge);
    harness.drag_at(edge);
    harness.run_steps(2);
    harness.hover_at(outside);
    harness.run_steps(2);
    assert_eq!(fill_over(&harness, ana), Some(hover), "held");
    harness.drop_at(outside);
    harness.run_steps(2);
    assert_eq!(fill_over(&harness, ana), None, "let go");

    harness.hover_at(ana.center());
    harness.run_steps(2);
    for pressed in [true, false] {
        harness.event(super::support::button_event(
            ana.center(),
            egui::PointerButton::Secondary,
            pressed,
        ));
        harness.run_steps(2);
    }
    harness.get_by_role_and_label(Role::MenuItem, "Rename");
    harness.hover_at(away);
    harness.run_steps(2);
    assert_eq!(fill_over(&harness, ana), Some(hover), "its menu is open");
}
