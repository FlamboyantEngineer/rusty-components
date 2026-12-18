//! Behaviour of the chat transcript and its messages, driven by role and label with keys and
//! clicks as a user would.

use egui::{Key, Role, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    ChatAuthor, ChatDelivery, ChatMessage, ChatOrigin, ChatQuoteData, ChatStatus, ChatTranscript,
    ScrollMode, TranscriptEntry, TranscriptMessage,
};

/// The clock the samples read their times against.
const NOW: f64 = 1_765_800_000.0;

#[derive(Clone)]
struct Item {
    id: String,
    author: &'static str,
    origin: ChatOrigin,
    text: String,
    status: ChatStatus,
}

fn item(id: &str, author: &'static str, text: &str) -> Item {
    Item {
        id: id.to_owned(),
        author,
        origin: if author == "Ana" {
            ChatOrigin::Sent
        } else {
            ChatOrigin::Received
        },
        text: text.to_owned(),
        status: ChatStatus::Complete,
    }
}

#[derive(Default)]
struct Host {
    items: Vec<Item>,
    height: f32,
    has_older: bool,
    load_requests: u32,
    reads: Vec<String>,
    escapes: u32,
    anchor: bool,
    virtualized: bool,
    kept: Option<String>,
}

fn host(count: usize) -> Host {
    Host {
        items: (0..count)
            .map(|n| {
                item(
                    &format!("m{n}"),
                    ["Ben", "Cleo"][n % 2],
                    &format!("Note {n}"),
                )
            })
            .collect(),
        height: 300.0,
        ..Host::default()
    }
}

fn harness(host: Host) -> Harness<'static, Host> {
    Harness::builder()
        .with_size(vec2(600.0, 500.0))
        .build_ui_state(
            |ui, host: &mut Host| {
                let entries: Vec<TranscriptEntry> = host
                    .items
                    .iter()
                    .map(|i| {
                        TranscriptEntry::message(
                            i.id.clone(),
                            TranscriptMessage::new(i.origin, i.text.clone())
                                .author(i.author)
                                .status(i.status),
                        )
                    })
                    .collect();
                let items = host.items.clone();
                let out = ChatTranscript::new("chat", &entries)
                    .virtualized(host.virtualized)
                    .keep(host.kept.as_deref())
                    .height(host.height)
                    .has_older(host.has_older)
                    .scroll_mode(if host.anchor {
                        ScrollMode::Anchor
                    } else {
                        ScrollMode::Follow
                    })
                    .show(ui, |ui, row| {
                        let i = &items[row.index];
                        let _ = ChatMessage::new(i.id.clone())
                            .row(row)
                            .origin(i.origin)
                            .status(i.status)
                            .author(ChatAuthor::new(i.author))
                            .show_text(ui, &i.text);
                    });
                if out.load_older {
                    host.load_requests += 1;
                }
                host.reads.extend(out.read);
                if out.escaped {
                    host.escapes += 1;
                }
            },
            host,
        )
}

fn focused_label(harness: &Harness<'_, Host>) -> Option<String> {
    harness
        .query_all_by_role(Role::Article)
        .find(|node| node.accesskit_node().is_focused())
        .and_then(|node| node.accesskit_node().label())
}

// RC-CHAT-TRANSCRIPT-1.1, 3.1, 3.2: a feed named "Conversation" of articles named by their
// authors; it is one tab stop, at the newest message, and Up, Down, Home and End move between
// messages.
#[test]
fn one_tab_stop_and_arrow_keys() {
    let mut harness = harness(host(4));
    harness.run_steps(4);
    harness.get_by_role_and_label(Role::Feed, "Conversation");
    assert_eq!(harness.query_all_by_role(Role::Article).count(), 4);
    harness.key_press(Key::Tab);
    harness.run_steps(4);
    assert_eq!(focused_label(&harness).as_deref(), Some("Cleo"));
    harness.key_press(Key::ArrowUp);
    harness.run_steps(4);
    assert_eq!(focused_label(&harness).as_deref(), Some("Ben"));
    harness.key_press(Key::Home);
    harness.run_steps(4);
    harness.key_press(Key::ArrowDown);
    harness.run_steps(4);
    assert_eq!(focused_label(&harness).as_deref(), Some("Cleo"));
    harness.key_press(Key::End);
    harness.run_steps(4);
    assert_eq!(focused_label(&harness).as_deref(), Some("Cleo"));
}

// RC-CHAT-TRANSCRIPT-1.6: a virtualized transcript draws the rows near the view, the newest
// two and the kept row; Home still reaches the oldest message, which is drawn to take focus.
#[test]
fn virtualized_draws_the_rows_near_the_view() {
    let mut full = harness(host(200));
    full.run_steps(4);
    assert_eq!(full.query_all_by_role(Role::Article).count(), 200);

    let mut windowed = host(200);
    windowed.virtualized = true;
    let mut harness = harness(windowed);
    harness.run_steps(4);
    let near = harness.query_all_by_role(Role::Article).count();
    assert!((2..40).contains(&near), "{near} rows drawn");
    harness.state_mut().kept = Some("m100".to_owned());
    harness.run_steps(4);
    assert_eq!(harness.query_all_by_role(Role::Article).count(), near + 1);
    harness.state_mut().kept = None;
    harness.key_press(Key::Tab);
    harness.run_steps(4);
    harness.key_press(Key::Home);
    harness.run_steps(8);
    let focused = harness
        .query_all_by_role(Role::Article)
        .find(|node| node.accesskit_node().is_focused())
        .and_then(|node| node.accesskit_node().position_in_set());
    assert_eq!(focused, Some(1));
    assert!(harness.query_all_by_role(Role::Article).count() < 60);
}

// RC-CHAT-TRANSCRIPT-1.6: undrawn rows keep their room, so the view shows the same rows in the
// same places with and without the window.
#[test]
fn virtualized_keeps_the_rows_in_place() {
    let place = |virtualized: bool| {
        let mut host = host(120);
        host.virtualized = virtualized;
        host.anchor = true;
        let mut harness = harness(host);
        harness.run_steps(12);
        let tops: Vec<(usize, i32)> = (90..120)
            .filter_map(|n| {
                let rect = harness.query_by_label(&format!("Note {n}"))?.rect();
                (rect.bottom() > 0.0 && rect.top() < 420.0).then(|| (n, rect.top().round() as i32))
            })
            .collect();
        tops
    };
    let full = place(false);
    assert!(full.len() >= 3, "{full:?}");
    assert_eq!(place(true), full);
}

// RC-CHAT-TRANSCRIPT-3.4: Escape on a focused message reports it, for the composer.
#[test]
fn escape_leaves_for_the_composer() {
    let mut harness = harness(host(3));
    harness.run_steps(4);
    harness.key_press(Key::Tab);
    harness.run_steps(4);
    harness.key_press(Key::Escape);
    harness.run_steps(4);
    assert_eq!(harness.state().escapes, 1);
}

// RC-CHAT-TRANSCRIPT-3.6: a message from someone else that arrives is announced; the history
// present at first, and the reader's own messages, are not; a streaming reply is announced once
// it completes.
#[test]
fn announces_arrivals() {
    let mut harness = harness(host(2));
    harness.run_steps(4);
    assert!(harness.query_by_label_contains("New message").is_none());
    harness.state_mut().items.push(item("a", "Ana", "Mine"));
    harness.run_steps(4);
    assert!(harness.query_by_label_contains("New message").is_none());
    let mut reply = item("r", "Ben", "Half");
    reply.status = ChatStatus::Streaming;
    harness.state_mut().items.push(reply);
    harness.run_steps(40);
    assert!(harness.query_by_label_contains("New message").is_none());
    let last = harness.state_mut().items.last_mut().map(|i| {
        i.text = "Whole reply".to_owned();
        i.status = ChatStatus::Complete;
    });
    assert!(last.is_some());
    harness.run_steps(6);
    harness.get_by_label_contains("New message from Ben: Whole reply");
}

// RC-CHAT-TRANSCRIPT-4.1: near the top with older messages left, it asks for them once.
#[test]
fn asks_for_older_history_once() {
    let mut host = host(3);
    host.has_older = true;
    let mut harness = harness(host);
    harness.run_steps(10);
    assert_eq!(harness.state().load_requests, 1);
}

// RC-CHAT-TRANSCRIPT-4.6: the newest message in view is reported read after half a second.
#[test]
fn reports_the_read_position() {
    let mut harness = harness(host(3));
    harness.run_steps(8);
    assert_eq!(harness.state().reads, vec!["m2".to_owned()]);
}

// RC-CHAT-TRANSCRIPT-1.2, 1.3, 4.4: scrolled away, a jump button returns to the latest, counting
// messages that arrived meanwhile.
#[test]
fn jumps_to_the_latest() {
    let mut harness = harness(host(30));
    harness.run_steps(6);
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Jump to latest")
            .is_none()
    );
    harness.key_press(Key::Tab);
    harness.run_steps(4);
    harness.key_press(Key::Home);
    harness.run_steps(8);
    harness.get_by_role_and_label(Role::Button, "Jump to latest");
    harness
        .state_mut()
        .items
        .push(item("new", "Ben", "Fresh news"));
    harness.run_steps(6);
    harness
        .get_by_role_and_label(Role::Button, "1 new message")
        .click();
    harness.run_steps(8);
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "1 new message")
            .is_none()
    );
    assert_eq!(focused_label(&harness).as_deref(), Some("Ben"));
}

// RC-CHAT-TRANSCRIPT-2.4, 2.8, 2.9, 2.10, 2.11: a message is named by its author and time, shows
// its delivery in words, Retry and an alert outside a transcript, its markers and a quote.
#[test]
fn message_parts() {
    #[derive(Default)]
    struct State {
        retries: u32,
        quotes: Vec<String>,
    }
    let mut harness = Harness::builder()
        .with_size(vec2(600.0, 500.0))
        .build_ui_state(
            |ui, state: &mut State| {
                let sent = ChatMessage::new("1")
                    .origin(ChatOrigin::Sent)
                    .author(ChatAuthor::new("Ana Lopez"))
                    .time("2025-12-15T11:00:00Z")
                    .now(NOW)
                    .delivery(ChatDelivery::Failed)
                    .retry(true)
                    .edited(true)
                    .show_text(ui, "Hello");
                if sent.retry {
                    state.retries += 1;
                }
                let reply = ChatMessage::new("2")
                    .author(ChatAuthor::new("Ben Okafor"))
                    .quote(ChatQuoteData::new("Ana Lopez", "Hello").message_id("1"))
                    .error(Some("Could not load the reply."))
                    .show_text(ui, "Hi");
                state.quotes.extend(reply.quote_pressed);
            },
            State::default(),
        );
    harness.run_steps(4);
    harness.get_by_role_and_label(Role::Article, "Ana Lopez, Dec 15, 2025, 11:00 AM");
    harness.get_by_label("Not sent");
    harness.get_by_label("Edited");
    harness.get_by_role(Role::Alert);
    if let Some(button) = harness
        .get_all_by_role_and_label(Role::Button, "Retry")
        .next()
    {
        button.click();
    }
    harness.run_steps(2);
    assert_eq!(harness.state().retries, 1);
    harness
        .get_by_role_and_label(Role::Button, "Quote from Ana Lopez: Hello")
        .click();
    harness.run_steps(2);
    assert_eq!(harness.state().quotes, vec!["1".to_owned()]);
}

// RC-CHAT-TRANSCRIPT-1.5: in anchor mode the reader's new message is held at the top of the
// view while the reply streams in below it, even when the content grows past last frame's end.
#[test]
fn holds_the_sent_message_while_the_reply_streams() {
    let mut host = host(20);
    host.anchor = true;
    let mut harness = harness(host);
    harness.run_steps(6);
    harness
        .state_mut()
        .items
        .push(item("mine", "Ana", "My question"));
    let mut reply = item("reply", "Ben", "Short");
    reply.status = ChatStatus::Streaming;
    harness.state_mut().items.push(reply);
    harness.run_steps(6);
    // The transcript starts at the top of the window, 300 points tall.
    let top =
        |harness: &Harness<'_, Host>| harness.get_by_label_contains("My question").rect().min.y;
    let held = top(&harness);
    assert!(held < 60.0, "{held}");
    if let Some(reply) = harness.state_mut().items.last_mut() {
        reply.text = "A longer reply that keeps growing as it streams in.".to_owned();
    }
    harness.run_steps(6);
    assert!((top(&harness) - held).abs() < 0.5);
}

#[test]
fn rc_chat_transcript_2_7_actions_stay_while_the_pointer_is_on_them() {
    // The bar floats above the bubble, outside the message's own rect: moving the pointer from
    // the message onto the bar keeps it shown, so its actions can be used.
    let mut harness = Harness::builder()
        .with_size(vec2(600.0, 300.0))
        .build_ui_state(
            |ui, clicks: &mut u32| {
                ui.add_space(80.0);
                let _ = ChatMessage::new("1")
                    .origin(ChatOrigin::Sent)
                    .actions(|ui| {
                        if ui.button("Copy").clicked() {
                            *clicks += 1;
                        }
                    })
                    .show_text(ui, "Hello there");
            },
            0,
        );
    harness.run_steps(4);
    harness.get_by_label("Hello there").hover();
    harness.run_steps(4);
    let bar = harness.get_by_role_and_label(Role::Button, "Copy");
    let message = harness.get_by_label("Hello there").rect();
    assert!(
        bar.rect().center().y < message.min.y,
        "the bar floats above the bubble"
    );
    bar.hover();
    harness.run_steps(4);
    harness.get_by_role_and_label(Role::Button, "Copy").click();
    harness.run_steps(2);
    assert_eq!(*harness.state(), 1);
    // Leaving both the message and the bar hides it again.
    harness.event(egui::Event::PointerMoved(egui::pos2(590.0, 290.0)));
    harness.run_steps(4);
    assert_eq!(
        harness
            .query_all_by_role_and_label(Role::Button, "Copy")
            .count(),
        0
    );
}
