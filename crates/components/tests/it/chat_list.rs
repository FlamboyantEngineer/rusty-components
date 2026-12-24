//! Behaviour of the chat list, driven by role and label with keys and clicks as a user would.

use egui::{Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    ChatConversation, ChatList, ChatListParticipant, Glyph, ListLoading, MenuItem, PresenceStatus,
};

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
    harness
        .query_all_by_role(Role::Row)
        .map(|row| row.accesskit_node().label().unwrap_or_default())
        .collect()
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
    harness
        .get_by_role_and_label(Role::Row, "Sam Rivera")
        .click();
    harness.run_steps(2);
    assert_eq!(
        harness
            .get_by_role_and_label(Role::Row, "Sam Rivera")
            .accesskit_node()
            .is_selected(),
        Some(true)
    );
    harness
        .get_by_role_and_label(Role::Button, "New chat")
        .click();
    harness.run_steps(2);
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
    harness
        .get_by_role_and_label(Role::Button, "New chat")
        .focus();
    harness.run_steps(2);
    harness.key_press(Key::Tab);
    harness.run_steps(2);
    assert_eq!(
        focused_row(&harness).as_deref(),
        Some("Ana Lopez, Active, 2 unread messages, 30 minutes ago")
    );
    harness.key_press(Key::ArrowDown);
    harness.run_steps(2);
    assert_eq!(
        focused_row(&harness).as_deref(),
        Some("Saturday walk, muted, Typing, Yesterday")
    );
    harness.key_press(Key::End);
    harness.run_steps(2);
    assert_eq!(focused_row(&harness).as_deref(), Some("Sam Rivera"));
    harness.key_press(Key::Home);
    harness.run_steps(2);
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
    harness.key_press(Key::Enter);
    harness.run_steps(2);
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
        .get_by_role_and_label(Role::SearchInput, "Search conversations")
        .click();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::SearchInput, "Search conversations")
        .type_text("MAP");
    harness.run_steps(2);
    assert_eq!(
        row_labels(&harness),
        vec!["Ana Lopez, Active, 2 unread messages, 30 minutes ago"]
    );
    harness
        .get_by_role_and_label(Role::SearchInput, "Search conversations")
        .type_text("zzz");
    harness.run_steps(2);
    assert_eq!(row_labels(&harness), Vec::<String>::new());
    harness.get_by_label_contains("No matching conversations");

    let mut host_side = host();
    host_side.search = true;
    host_side.searches = true;
    let mut harness = self::harness(host_side);
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::SearchInput, "Search conversations")
        .click();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::SearchInput, "Search conversations")
        .type_text("x");
    harness.run_steps(2);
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
    assert!(harness.query_by_label("Load more").is_none());

    let mut more = host();
    more.load_more = true;
    let mut harness = self::harness(more);
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Button, "Load more")
        .click();
    harness.run_steps(2);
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
        .get_by_role_and_label(Role::Row, "Trip notes, Has earlier versions")
        .click();
    harness.run_steps(2);
    harness.key_press_modifiers(Modifiers::SHIFT, Key::F10);
    harness.run_steps(2);
    harness.get_by_label("Rename").click();
    harness.run_steps(2);
    assert_eq!(harness.state().log, vec!["select notes", "rename notes"]);

    harness
        .get_by_role_and_label(Role::Row, "Sam Rivera")
        .click();
    harness.run_steps(2);
    harness.key_press_modifiers(Modifiers::SHIFT, Key::F10);
    harness.run_steps(2);
    assert!(harness.query_by_label("Rename").is_none());
}

// RC-CHAT-LIST-11.2: when Load more leaves while focused, focus goes to the row listed last when
// it was pressed.
#[test]
fn rc_chat_list_load_more_hands_focus_back() {
    let mut more = host();
    more.load_more = true;
    let mut harness = harness(more);
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::Button, "Load more")
        .focus();
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    harness.run_steps(2);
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

// RC-CHAT-LIST-12.1: the menu is named by its conversation.
#[test]
fn rc_chat_list_12_1_the_menu_is_named() {
    let mut harness = harness(host());
    harness.run_steps(2);
    let row = harness.get_by_role_and_label(Role::Row, "Trip notes, Has earlier versions");
    row.click();
    harness.run_steps(2);
    harness.key_press_modifiers(Modifiers::SHIFT, Key::F10);
    harness.run_steps(2);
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
        let row = harness.get_by_role_and_label(Role::Row, title).rect();
        assert!(row.top() >= 0.0 && row.bottom() <= 520.0, "{title}: {row}");
    };
    harness.key_press(Key::End);
    harness.run_steps(3);
    expect_in_view(&harness, "Note 399");
    assert!(row_labels(&harness).len() < 40);
    harness.key_press(Key::Home);
    harness.run_steps(3);
    expect_in_view(&harness, "Note 000");
    harness.key_press(Key::PageDown);
    harness.run_steps(3);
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
    harness.key_press(Key::Enter);
    harness.run_steps(2);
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
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -4000.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    harness.run_steps(30);
    assert!(
        harness
            .query_by_role_and_label(Role::Row, "Note 001")
            .is_none(),
        "the list scrolled away from its start"
    );
    assert_eq!(focused_row(&harness).as_deref(), Some("Note 000"));
    harness.key_press(Key::ArrowDown);
    harness.run_steps(3);
    assert_eq!(focused_row(&harness).as_deref(), Some("Note 001"));
}
