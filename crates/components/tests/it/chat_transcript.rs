//! Behaviour of the chat transcript and its messages, driven by role and label with keys and
//! clicks as a user would.

use egui::{Key, Role, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    Avatar, ChatAuthor, ChatDelivery, ChatMessage, ChatOrigin, ChatQuote, ChatQuoteData,
    ChatReadReceipts, ChatStatus, ChatTranscript, ChatTypingIndicator, ChatUnreadDivider,
    ScrollMode, TranscriptEntry, TranscriptMessage,
};

use super::drawing::{fill_around, fills_in, rects};
use super::support::{Drive as _, primary, wheel_event, window, window_of};

/// The clock the samples read their times against.
const NOW: f64 = 1_765_800_000.0;

struct Item {
    id: String,
    author: &'static str,
    origin: ChatOrigin,
    text: String,
    status: ChatStatus,
    steer: bool,
    divider: bool,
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
        steer: false,
        divider: false,
    }
}

#[derive(Default)]
struct Host {
    items: Vec<Item>,
    height: f32,
    has_older: bool,
    load_requests: u32,
    reads: Vec<String>,
    in_view: Option<String>,
    /// A tall part below the last message pushes it out of view.
    trailing_part: bool,
    hidden: bool,
    clip: Option<egui::Rect>,
    relayout: bool,
    after: bool,
    escapes: u32,
    anchor: bool,
    replying: bool,
    virtualized: bool,
    kept: Option<String>,
    highlighted: Option<String>,
    first_unread: Option<String>,
    inert: bool,
    actions: bool,
    conversation: Option<u32>,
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
    harness_stepping(host, 1.0 / 4.0)
}

/// A harness whose frames are `step` seconds apart.
fn harness_stepping(host: Host, step: f32) -> Harness<'static, Host> {
    Harness::builder()
        .with_size(vec2(600.0, 500.0))
        .with_step_dt(step)
        .build_ui_state(
            |ui, host: &mut Host| {
                if host.hidden {
                    host.in_view = None;
                    return;
                }
                if let Some(clip) = host.clip {
                    ui.shrink_clip_rect(clip);
                }
                let settling = host.relayout && ui.ctx().current_pass_index() == 0;
                if settling {
                    ui.ctx().request_discard("settling the parent panel");
                }
                let mut entries: Vec<TranscriptEntry> = host
                    .items
                    .iter()
                    .map(|i| {
                        if i.divider {
                            return TranscriptEntry::part(i.id.as_str());
                        }
                        TranscriptEntry::message(
                            i.id.as_str(),
                            TranscriptMessage::new(i.origin, i.text.as_str())
                                .author(i.author)
                                .status(i.status)
                                .steer(i.steer),
                        )
                    })
                    .collect();
                if host.trailing_part {
                    entries.push(TranscriptEntry::part("extra"));
                }
                let items = &host.items;
                let actions = host.actions;
                let mut transcript = ChatTranscript::new("chat", &entries);
                if let Some(conversation) = host.conversation {
                    transcript = transcript.conversation(conversation);
                }
                let out = transcript
                    .virtualized(host.virtualized)
                    .keep(host.kept.as_deref())
                    .highlighted(host.highlighted.as_deref())
                    .first_unread(host.first_unread.as_deref())
                    .inert(host.inert)
                    .height(host.height)
                    .has_older(host.has_older)
                    .replying(host.replying)
                    .scroll_mode(if host.anchor {
                        ScrollMode::Anchor
                    } else {
                        ScrollMode::Follow
                    })
                    .show(ui, |ui, row| {
                        if row.index == items.len() {
                            ui.set_min_height(host.height);
                            return;
                        }
                        let i = &items[row.index];
                        if i.divider {
                            ui.label(&i.text);
                            return;
                        }
                        let mut message = ChatMessage::new(i.id.as_str())
                            .row(row)
                            .origin(i.origin)
                            .status(i.status)
                            .author(ChatAuthor::new(i.author));
                        if actions {
                            message = message.actions(|ui| {
                                let _copy = ui.button("Copy");
                            });
                        }
                        let _ = message.show_text(ui, &i.text);
                    });
                if settling {
                    assert!(
                        ui.ctx().will_discard(),
                        "the transcript should get another layout pass"
                    );
                    assert_eq!(
                        out.in_view, None,
                        "a discarded pass reported a visible message"
                    );
                    assert_eq!(out.read, None, "a discarded pass marked a message as read");
                }
                if host.after {
                    let _after = ui.button("After");
                }
                if out.load_older {
                    host.load_requests += 1;
                }
                host.reads.extend(out.read);
                host.in_view = out.in_view;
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
    harness.press(Key::Tab).run_steps(4);
    assert_eq!(focused_label(&harness).as_deref(), Some("Cleo"));
    harness.press(Key::ArrowUp).run_steps(4);
    assert_eq!(focused_label(&harness).as_deref(), Some("Ben"));
    harness.press(Key::Home).run_steps(4);
    harness.press(Key::ArrowDown).run_steps(4);
    assert_eq!(focused_label(&harness).as_deref(), Some("Cleo"));
    harness.press(Key::End).run_steps(4);
    assert_eq!(focused_label(&harness).as_deref(), Some("Cleo"));
}

// RC-CHAT-TRANSCRIPT-3.1: leaving for a control outside the feed keeps the last tab stop.
#[test]
fn tab_returns_to_the_message_the_reader_left() {
    let mut feed = host(3);
    feed.after = true;
    let mut h = harness(feed);
    h.press(Key::Tab).run_steps(4);
    h.press(Key::ArrowUp).run_steps(4);
    assert_eq!(focused_position(&h), Some(2));
    h.press(Key::Tab).run_steps(4);
    assert!(h.has_focus(Role::Button, "After"));
    h.press_with(egui::Modifiers::SHIFT, Key::Tab).run_steps(4);
    assert_eq!(focused_position(&h), Some(2));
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
    harness.press(Key::Tab).run_steps(4);
    harness.press(Key::Home).run_steps(8);
    let focused = harness
        .query_all_by_role(Role::Article)
        .find(|node| node.accesskit_node().is_focused())
        .and_then(|node| node.accesskit_node().position_in_set());
    assert_eq!(focused, Some(0));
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
    harness.press(Key::Tab).run_steps(4);
    harness.press(Key::Escape).run_steps(4);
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

fn assert_read_restarts(pause: impl Fn(&mut Harness<'_, Host>, bool)) {
    let mut feed = host(1);
    feed.inert = true;
    let mut h = harness_stepping(feed, 0.1);
    h.state_mut().inert = false;
    h.run_steps(2);
    assert_eq!(
        h.state().in_view.as_deref(),
        Some("m0"),
        "the message must be visible before the interruption"
    );

    pause(&mut h, true);
    h.run_steps(8);
    assert_eq!(
        h.state().in_view,
        None,
        "the interruption must remove the message from view"
    );
    assert_eq!(
        h.state().reads,
        Vec::<String>::new(),
        "time out of view must not count toward a read"
    );

    pause(&mut h, false);
    h.run_steps(3);
    assert_eq!(
        h.state().in_view.as_deref(),
        Some("m0"),
        "the message must return to view"
    );
    assert_eq!(
        h.state().reads,
        Vec::<String>::new(),
        "the read delay must start again when the message returns"
    );
    h.run_steps(5);
    assert_eq!(
        h.state().reads,
        ["m0"],
        "continuous visibility must produce exactly one read"
    );
}

// RC-CHAT-TRANSCRIPT-4.6, 4.7: time out of sight cannot complete a read.
#[test]
fn a_read_needs_half_a_second_without_interruption() {
    assert_read_restarts(|h, covered| h.state_mut().trailing_part = covered);
    assert_read_restarts(|h, minimize| {
        h.input_mut()
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .minimized = Some(minimize);
    });
}

// RC-CHAT-TRANSCRIPT-4.6, 4.7: changing tabs omits the entire feed for several frames.
#[test]
fn a_hidden_tab_restarts_the_read_delay() {
    assert_read_restarts(|h, hidden| {
        if !hidden {
            assert!(h.query_by_role(Role::Feed).is_none());
        }
        h.state_mut().hidden = hidden;
    });
}

// RC-CHAT-TRANSCRIPT-4.6, 4.7: a parent can clip most or all of a drawn message.
#[test]
fn a_clipped_message_restarts_the_read_delay() {
    for fraction in [vec2(1.0, 0.25), vec2(0.25, 1.0), vec2(0.6, 0.6)] {
        assert_read_restarts(|h, covered| {
            let clip = covered.then(|| {
                let rect = h.get_by_role(Role::Article).rect();
                egui::Rect::from_min_size(rect.min, rect.size() * fraction)
            });
            h.state_mut().clip = clip;
        });
    }
    assert_read_restarts(|h, covered| h.state_mut().clip = covered.then_some(egui::Rect::NOTHING));
}

// RC-CHAT-TRANSCRIPT-4.6, 4.7: an extra layout pass per frame is no interruption.
#[test]
fn settling_the_layout_preserves_the_read_delay() {
    let mut feed = host(1);
    feed.inert = true;
    let mut h = harness(feed);
    h.state_mut().inert = false;
    h.state_mut().relayout = true;
    // All passes of a frame share a timestamp.
    let start = h.ctx.input(|i| i.time);
    for elapsed in [0.0, 0.49, 0.51, 0.8] {
        h.input_mut().time = Some(start + elapsed);
        h.step();
        assert_eq!(h.state().in_view.as_deref(), Some("m0"));
        if elapsed < 0.5 {
            assert_eq!(h.state().reads, Vec::<String>::new());
        } else {
            assert_eq!(h.state().reads, ["m0"]);
        }
    }
}

// RC-CHAT-TRANSCRIPT-3.1, 4.6: the last tab stop counts only while it still has focus.
#[test]
fn a_message_out_of_view_needs_actual_focus_to_count_as_read() {
    for escape in [false, true] {
        let mut h = harness_stepping(host(1), 0.025);
        h.press(Key::Tab).run_steps(3);
        assert_eq!(focused_label(&h).as_deref(), Some("Ben"));
        h.state_mut().trailing_part = true;
        if escape {
            h.press(Key::Escape);
        }
        h.run_steps(24);
        assert_eq!(h.state().in_view, None);
        if escape {
            assert_eq!(focused_label(&h), None);
            assert_eq!(h.state().reads, Vec::<String>::new());
        } else {
            assert_eq!(h.state().reads, ["m0"]);
        }
    }
}

fn with_unread(key: &str) -> Harness<'static, Host> {
    let mut harness = harness(host(30));
    harness.run_steps(6);
    assert!(
        !harness.shows(Role::Button, "Jump to latest"),
        "a feed at the end must not offer a jump to the latest message"
    );
    harness.press(Key::Tab).run_steps(4);
    harness.press(Key::Home).run_steps(8);
    harness.get_by_role_and_label(Role::Button, "Jump to latest");
    harness
        .state_mut()
        .items
        .push(item(key, "Ben", "Fresh news"));
    harness.run_steps(6);
    harness
}

// RC-CHAT-TRANSCRIPT-1.2, 1.3, 4.4: scrolled away, a jump button returns to the latest, counting
// messages that arrived meanwhile.
#[test]
fn jumps_to_the_latest() {
    let mut harness = with_unread("new");
    harness.click(Role::Button, "1 new message").run_steps(8);
    assert!(!harness.shows(Role::Button, "1 new message"));
    assert_eq!(focused_label(&harness).as_deref(), Some("Ben"));
}

// RC-CHAT-TRANSCRIPT-4.4, 6.1: a divider taking a departed message's key is never unread.
#[test]
fn a_part_cannot_inherit_an_unread_message() {
    let mut h = with_unread("extra");
    h.get_by_role_and_label(Role::Button, "1 new message");
    h.state_mut().items.pop();
    h.state_mut().trailing_part = true;
    h.run_steps(4);
    h.get_by_role_and_label(Role::Button, "Jump to latest");
    assert!(!h.shows(Role::Button, "1 new message"));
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
    let mut harness = window_of(vec2(600.0, 500.0), State::default(), |ui, state| {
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
    });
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
        .click(Role::Button, "Quote from Ana Lopez: Hello")
        .run_steps(2);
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
    harness.run_steps(45);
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
    let mut harness = window_of(vec2(600.0, 300.0), 0, |ui, clicks: &mut u32| {
        ui.add_space(80.0);
        let _ = ChatMessage::new("1")
            .origin(ChatOrigin::Sent)
            .actions(|ui| {
                if ui.button("Copy").clicked() {
                    *clicks += 1;
                }
            })
            .show_text(ui, "Hello there");
    });
    harness.run_steps(4);
    harness.get_by_label("Hello there").hover();
    harness.run_steps(4);
    let bar = harness.get_by_role_and_label(Role::Button, "Copy");
    let message = harness.rect_of_label("Hello there");
    assert!(
        bar.rect().center().y < message.min.y,
        "the bar floats above the bubble"
    );
    bar.hover();
    harness.run_steps(4);
    harness.click(Role::Button, "Copy").run_steps(2);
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

/// The top of the message reading `text`, in window points.
fn top_of(harness: &Harness<'_, Host>, text: &str) -> f32 {
    harness.get_by_label_contains(text).rect().min.y
}

/// Turns motion on: `egui_kittest` turns it off, as reduced motion asks (RC-MOTION-1.3).
fn with_motion(harness: &Harness<'_, Host>) {
    harness
        .ctx
        .all_styles_mut(|style| style.animation_time = 1.0 / 12.0);
}

/// An anchored transcript of `count` notes, with motion, and the reader's question just sent.
fn sent_question(count: usize) -> Harness<'static, Host> {
    let mut host = host(count);
    host.anchor = true;
    let mut harness = harness_stepping(host, 1.0 / 60.0);
    with_motion(&harness);
    harness.run_steps(6);
    harness
        .state_mut()
        .items
        .push(item("mine", "Ana", "My question"));
    harness
}

fn wheel(harness: &Harness<'_, Host>, delta: f32) {
    harness.event(egui::Event::PointerMoved(egui::pos2(300.0, 150.0)));
    harness.event(wheel_event(vec2(0.0, delta)));
}

// RC-CHAT-TRANSCRIPT-1.5: the sent message glides to the top, speeding up then slowing down,
// with no jump button while it moves, and ends below the padding.
#[test]
fn glides_the_sent_message_to_the_top() {
    let mut harness = sent_question(20);
    harness.run_steps(1);
    let start = top_of(&harness, "My question");
    let mut tops = vec![start];
    for _ in 0..40 {
        harness.run_steps(1);
        tops.push(top_of(&harness, "My question"));
        if tops.len() == 6 {
            assert!(!harness.shows(Role::Button, "Jump to latest"));
        }
    }
    let end = *tops.last().unwrap_or(&start);
    assert!(end < 60.0 && start > end + 100.0, "{start} -> {end}");
    let steps: Vec<f32> = tops.windows(2).map(|w| w[0] - w[1]).collect();
    let fastest = steps.iter().copied().fold(0.0, f32::max);
    assert!(steps[1] < fastest && fastest > 10.0, "{steps:?}");
    assert!(steps.iter().all(|step| *step >= -0.5), "{steps:?}");
    // Between 18 and 32 frames of 1/60 s: the glide lasts 292.5 to 520 ms.
    let moving = steps.iter().filter(|step| **step > 0.5).count();
    assert!((15..=32).contains(&moving), "{moving} {steps:?}");
}

// RC-CHAT-TRANSCRIPT-1.5, RC-MOTION-1.3: with reduced motion the sent message jumps to the top.
#[test]
fn jumps_with_reduced_motion() {
    let mut harness = sent_question(20);
    harness
        .ctx
        .all_styles_mut(|style| style.animation_time = 0.0);
    harness.run_steps(3);
    assert!(top_of(&harness, "My question") < 60.0);
}

// RC-CHAT-TRANSCRIPT-1.5: once the reader scrolls up out of the space below the message,
// scrolling back down stops at the end of the conversation.
#[test]
fn scrolling_back_down_stops_at_the_conversation() {
    let mut harness = sent_question(20);
    harness.run_steps(45);
    for _ in 0..6 {
        wheel(&harness, 120.0);
        harness.run_steps(2);
    }
    harness.run_steps(30);
    for _ in 0..10 {
        wheel(&harness, -400.0);
        harness.run_steps(2);
    }
    harness.run_steps(30);
    // The log is 300 points tall from the top of the window, with 12 points of padding.
    let bottom = harness.get_by_label_contains("My question").rect().max.y;
    assert!((bottom - (300.0 - 1.0 - 12.0)).abs() < 8.0, "{bottom}");
}

// RC-CHAT-TRANSCRIPT-1.5: a wheel turn during the glide stops it where the reader took over.
#[test]
fn the_reader_stops_the_glide() {
    let mut harness = sent_question(20);
    harness.run_steps(6);
    wheel(&harness, 60.0);
    harness.run_steps(40);
    let top = top_of(&harness, "My question");
    assert!(top > 100.0, "{top}");
}

// RC-CHAT-TRANSCRIPT-1.5: a reply taller than the space below the message is followed down.
#[test]
fn follows_a_reply_that_fills_the_view() {
    let mut harness = sent_question(20);
    let mut reply = item("reply", "Ben", "Start");
    reply.status = ChatStatus::Streaming;
    harness.state_mut().items.push(reply);
    harness.run_steps(45);
    let long = (0..40)
        .map(|n| format!("Line {n} of a reply that keeps going."))
        .collect::<Vec<_>>()
        .join("\n");
    if let Some(reply) = harness.state_mut().items.last_mut() {
        reply.text = long;
    }
    harness.run_steps(10);
    let bottom = harness.get_by_label_contains("Line 39").rect().max.y;
    assert!(bottom <= 300.0 && bottom > 250.0, "{bottom}");
}

fn anchored_reply() -> (Harness<'static, Host>, f32) {
    let mut harness = sent_question(20);
    let mut reply = item("reply", "Ben", "Half a reply");
    reply.status = ChatStatus::Streaming;
    harness.state_mut().items.push(reply);
    harness.state_mut().replying = true;
    harness.run_steps(45);
    let held = top_of(&harness, "My question");
    (harness, held)
}

// RC-CHAT-TRANSCRIPT-1.5: a message that stops the running reply (a steer) keeps the view, and
// the message held at the top, where they are; one sent after the reply completed, such as a
// queued one, glides.
#[test]
fn a_steer_stays_and_a_queued_message_glides() {
    let (mut harness, held) = anchored_reply();
    assert!(held < 60.0, "{held}");
    let state = harness.state_mut();
    if let Some(reply) = state.items.last_mut() {
        reply.status = ChatStatus::Cancelled;
    }
    state.items.push(item("steer", "Ana", "Change of plan"));
    let mut next = item("next", "Ben", "New reply");
    next.status = ChatStatus::Streaming;
    state.items.push(next);
    harness.run_steps(45);
    assert!((top_of(&harness, "My question") - held).abs() < 0.5);
    assert!(top_of(&harness, "Change of plan") > held + 40.0);
    let state = harness.state_mut();
    if let Some(reply) = state.items.last_mut() {
        reply.status = ChatStatus::Complete;
    }
    state.items.push(item("queued", "Ana", "Queued question"));
    harness.run_steps(45);
    assert!(top_of(&harness, "Queued question") < 60.0);
}

// RC-CHAT-TRANSCRIPT-1.5: a steer the running reply takes, which goes on after it, keeps the
// view too, though the reply before it completed.
#[test]
fn a_steer_into_the_running_reply_stays() {
    let (mut harness, held) = anchored_reply();
    let state = harness.state_mut();
    if let Some(reply) = state.items.last_mut() {
        reply.status = ChatStatus::Complete;
    }
    let mut steer = item("steer", "Ana", "Also check tomorrow");
    steer.steer = true;
    state.items.push(steer);
    let mut next = item("next", "Ben", "Going on");
    next.status = ChatStatus::Streaming;
    state.items.push(next);
    harness.run_steps(45);
    assert!((top_of(&harness, "My question") - held).abs() < 0.5);
    assert!(top_of(&harness, "Also check tomorrow") > held + 40.0);
}

// RC-CHAT-TRANSCRIPT-2.13: the caret of a streaming message is painted, so it needs no font that holds
// one; the harness panics for a character without a glyph.
#[test]
fn a_streaming_caret_needs_no_font_for_it() {
    let mut harness = Harness::new_ui(|ui| {
        let _ = ChatMessage::new("text")
            .status(ChatStatus::Streaming)
            .streaming_caret(true)
            .show_text(ui, "Hello");
        let _ = ChatMessage::new("content")
            .status(ChatStatus::Streaming)
            .streaming_caret(true)
            .show(ui, |ui| ui.label("Hello again"));
    });
    harness.run_steps(3);
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let carets = rects(&harness.output().shapes)
        .filter(|rect| rect.fill == theme.muted() && rect.rect.width() < 8.0)
        .count();
    assert_eq!(carets, 2);
}

/// The top of the newest message, below the view while it is scrolled away.
fn top_of_note(harness: &Harness<'_, Host>, note: usize) -> f32 {
    harness.rect_of_label(&format!("Note {note}")).top()
}

// RC-CHAT-TRANSCRIPT-3.5: Page Up scrolls towards older messages and Page Down back towards the
// newest.
#[test]
fn page_keys_scroll_both_ways() {
    let mut harness = harness(host(60));
    harness.run_steps(4);
    harness.press(Key::Tab).run_steps(4);
    let rest = top_of_note(&harness, 59);
    for _ in 0..2 {
        harness.press(Key::PageUp).run_steps(8);
    }
    let away = top_of_note(&harness, 59);
    assert!(away > rest + 300.0, "{rest} {away}");
    harness.press(Key::PageDown).run_steps(8);
    let back = top_of_note(&harness, 59);
    assert!(back < away - 100.0, "{away} {back}");
    harness.press(Key::PageDown).run_steps(8);
    assert!((top_of_note(&harness, 59) - rest).abs() < 1.0);
}

// RC-CHAT-TRANSCRIPT-1.2, 3.2: a key that leaves the view at the bottom keeps following the
// reply that grows there.
#[test]
fn keys_at_the_bottom_keep_following() {
    for key in [Key::End, Key::ArrowDown] {
        let mut harness = harness(host(30));
        harness.run_steps(4);
        harness.press(Key::Tab).run_steps(4);
        harness.press(key).run_steps(4);
        for _ in 0..5 {
            harness.state_mut().items[29]
                .text
                .push_str("\nmore\nand more");
            harness.run_steps(3);
        }
        assert!(!harness.shows(Role::Button, "Jump to latest"), "{key:?}");
    }
    // Leaving the bottom still lets the reply grow out of view.
    let mut harness = harness(host(30));
    harness.run_steps(4);
    harness.press(Key::Tab).run_steps(4);
    harness.press(Key::Home).run_steps(4);
    harness.get_by_role_and_label(Role::Button, "Jump to latest");
}

// RC-BUBBLE-1.2: a message just sent is never shown at the other side of the transcript.
#[test]
fn a_sent_message_appears_in_its_place() {
    let mut harness = harness(host(6));
    harness.run_steps(6);
    harness
        .state_mut()
        .items
        .push(item("mine", "Ana", "On my way"));
    harness.step();
    let first = harness.rect_of_label("On my way").min.x;
    harness.run_steps(4);
    let settled = harness.rect_of_label("On my way").min.x;
    assert!((first - settled).abs() < 1.0, "{first} then {settled}");
}

// RC-CHAT-TRANSCRIPT-2.12: reactions and readers of a sent message appear at its end.
#[test]
fn reactions_and_readers_appear_in_their_place() {
    let mut harness = window_of(vec2(600.0, 300.0), false, |ui, marked: &mut bool| {
        let mut message = ChatMessage::new("m").origin(ChatOrigin::Sent);
        if *marked {
            message = message
                .reactions(|ui| {
                    ui.label("Two thumbs");
                })
                .readers(|ui| {
                    ui.label("Two readers");
                });
        }
        let _ = message.show_text(ui, "On my way");
    });
    harness.run_steps(4);
    *harness.state_mut() = true;
    harness.step();
    let places = |harness: &Harness<'_, bool>| {
        ["Two thumbs", "Two readers"].map(|label| harness.rect_of_label(label).min.x)
    };
    let first = places(&harness);
    harness.run_steps(4);
    let settled = places(&harness);
    for (first, settled) in first.into_iter().zip(settled) {
        assert!((first - settled).abs() < 1.0, "{first} then {settled}");
    }
}

// RC-CHAT-TRANSCRIPT-3.8: a click on a message focuses it, so the arrows go on from it; a drag
// that selects its text does not.
#[test]
fn a_click_focuses_the_message() {
    let mut harness = harness(host(6));
    harness.run_steps(6);
    let text = harness.rect_of_label("Note 3");
    harness.drag_at(text.left_center());
    harness.step();
    harness.hover_at(text.right_center());
    harness.step();
    harness.drop_at(text.right_center());
    harness.run_steps(3);
    assert!(focused_label(&harness).is_none());
    for _ in 0..2 {
        harness.click_label("Note 3").run_steps(6);
        assert_eq!(focused_label(&harness).as_deref(), Some("Cleo"));
    }
    harness.press(Key::ArrowUp).run_steps(3);
    assert_eq!(focused_label(&harness).as_deref(), Some("Ben"));
}

// RC-CHAT-TRANSCRIPT-5.2: Today and Yesterday ask for a frame at the next midnight.
#[test]
fn a_day_separator_moves_on_at_midnight() {
    // 2026-12-18 23:59:55 one hour east of UTC.
    let now = 1_797_634_795.0;
    let wait = |date: &str| {
        let ctx = egui::Context::default();
        let mut delay = std::time::Duration::ZERO;
        for _ in 0..3 {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.add(rusty_components::ChatDateSeparator::new(date, now).utc_offset_minutes(60));
            });
            out.textures_delta.clear();
            delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        }
        delay
    };
    let day = |days: f64| {
        rusty_components::chat_day_label("2026-12-18", now + days * 86_400.0, 3_600).expect("a day")
    };
    assert_eq!([day(0.0), day(1.0)], ["Today", "Yesterday"]);
    assert_eq!(wait("2026-12-18").as_secs(), 5);
    assert_eq!(wait("2026-12-17").as_secs(), 5);
    assert!(wait("2026-12-10").as_secs() > 86_400);
}

// RC-FOCUS-2.2: a message tells assistive technology where it is.
#[test]
fn a_message_says_where_it_is() {
    let mut harness = harness(host(2));
    harness.run_steps(4);
    let rects: Vec<_> = harness
        .query_all_by_role(Role::Article)
        .map(|node| node.rect())
        .collect();
    assert_eq!(rects.len(), 2);
    for rect in &rects {
        assert!(rect.is_finite() && rect.is_positive(), "{rect:?}");
    }
    assert!(rects[0].bottom() <= rects[1].top());
}

/// The log's view, `height` points tall at the top of the window, and the rect of the message
/// reading `text`.
fn in_feed(harness: &Harness<'_, Host>, text: &str) -> (egui::Rect, egui::Rect) {
    let height = harness.state().height;
    (
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), vec2(600.0, height)),
        harness.rect_of_label(text),
    )
}

// RC-CHAT-TRANSCRIPT-4.3: `highlighted` brings that message to the middle of the view and
// focuses it.
#[test]
fn a_highlighted_message_comes_to_the_middle_and_takes_focus() {
    let mut harness = harness(host(30));
    harness.run_steps(6);
    harness.state_mut().highlighted = Some("m4".to_owned());
    harness.run_steps(12);
    let (feed, note) = in_feed(&harness, "Note 4");
    assert!(
        (note.center().y - feed.center().y).abs() < 30.0,
        "{note:?} is not in the middle of {feed:?}"
    );
    assert_eq!(focused_label(&harness).as_deref(), Some("Ben"));
}

// RC-CHAT-TRANSCRIPT-4.5: while the first unread message is above the view, a bar counts the
// unread messages, and its Jump button brings the first of them to the top and focuses it.
#[test]
fn the_unread_bar_counts_and_jumps_to_the_first_unread() {
    let mut host = host(30);
    host.first_unread = Some("m5".to_owned());
    let mut harness = harness(host);
    harness.run_steps(6);
    harness.get_by_label_contains("25 unread");
    harness.click(Role::Button, "Jump").run_steps(12);
    let (feed, note) = in_feed(&harness, "Note 5");
    assert!(
        note.top() >= feed.top() && note.top() < feed.top() + feed.height() / 3.0,
        "{note:?} is not at the top of {feed:?}"
    );
    assert_eq!(focused_label(&harness).as_deref(), Some("Cleo"));
    assert!(harness.query_by_label_contains("25 unread").is_none());
}

// RC-CHAT-TRANSCRIPT-1.8: an inert log neither scrolls nor offers its jump controls, and reports
// nothing read until it ends.
#[test]
fn an_inert_log_holds_still_and_reports_nothing() {
    let mut host = host(30);
    host.inert = true;
    let mut harness = harness(host);
    harness.run_steps(8);
    assert_eq!(harness.state().reads, Vec::<String>::new());
    let before = top_of(&harness, "Note 29");
    wheel(&harness, 400.0);
    harness.run_steps(6);
    assert!((top_of(&harness, "Note 29") - before).abs() < 0.5);
    assert!(!harness.shows(Role::Button, "Jump to latest"));
    harness.state_mut().inert = false;
    harness.run_steps(8);
    assert_eq!(harness.state().reads, vec!["m29".to_owned()]);
}

// RC-CHAT-TRANSCRIPT-2.2: a streaming message is busy unless it awaits its response, and a
// cancelled one says "Stopped".
#[test]
fn streaming_is_busy_and_cancelled_says_stopped() {
    let mut harness = window(vec2(600.0, 400.0), |ui| {
        let _ = ChatMessage::new("1")
            .author(ChatAuthor::new("Ben"))
            .status(ChatStatus::Streaming)
            .show_text(ui, "Half a reply");
        let _ = ChatMessage::new("2")
            .author(ChatAuthor::new("Cleo"))
            .status(ChatStatus::Streaming)
            .awaiting_response(true)
            .show_text(ui, "Thinking");
        let _ = ChatMessage::new("3")
            .author(ChatAuthor::new("Dana"))
            .status(ChatStatus::Cancelled)
            .show_text(ui, "Cut short");
    });
    harness.run_steps(4);
    let busy = |name: &str| harness.is_busy(Role::Article, name);
    assert!(busy("Ben"));
    assert!(!busy("Cleo"));
    assert!(!busy("Dana"));
    harness.get_by_label("Stopped");
}

// RC-CHAT-TRANSCRIPT-2.15: the absolute time is read on the reader's clock.
#[test]
fn the_time_follows_the_readers_clock() {
    let harness = window(vec2(600.0, 300.0), |ui| {
        let _ = ChatMessage::new("1")
            .author(ChatAuthor::new("Ana Lopez"))
            .time("2025-12-15T11:00:00Z")
            .now(NOW)
            .show_text(ui, "On UTC");
        let _ = ChatMessage::new("2")
            .author(ChatAuthor::new("Ben Okafor"))
            .time("2025-12-15T11:00:00Z")
            .now(NOW)
            .utc_offset_minutes(90)
            .show_text(ui, "An hour and a half east");
    });
    harness.get_by_role_and_label(Role::Article, "Ana Lopez, Dec 15, 2025, 11:00 AM");
    harness.get_by_role_and_label(Role::Article, "Ben Okafor, Dec 15, 2025, 12:30 PM");
}

// RC-CHAT-TRANSCRIPT-3.3: Enter in a focused message moves to its first control, and Escape in
// that control comes back to the message.
#[test]
fn enter_goes_into_a_message_and_escape_comes_back() {
    let mut host = host(3);
    host.actions = true;
    let mut harness = harness(host);
    harness.run_steps(6);
    harness.click_label("Note 2").run_steps(4);
    assert_eq!(focused_label(&harness).as_deref(), Some("Ben"));
    harness.press(Key::Enter).run_steps(4);
    assert!(
        harness
            .query_all_by_role_and_label(Role::Button, "Copy")
            .any(|button| button.accesskit_node().is_focused()),
        "a control of the message has focus"
    );
    assert_eq!(focused_label(&harness), None);
    harness.press(Key::Escape).run_steps(4);
    assert_eq!(focused_label(&harness).as_deref(), Some("Ben"));
    assert_eq!(
        harness.state().escapes,
        0,
        "coming back is not leaving the log"
    );
}

// RC-CHAT-TRANSCRIPT-5.1: a pressable quote is a button named by its author and excerpt; a plain
// one is text.
#[test]
fn a_pressable_quote_is_a_named_button() {
    let mut harness = window_of(vec2(400.0, 200.0), 0, |ui, presses: &mut u32| {
        if ChatQuote::new("Ana", "See you at noon")
            .pressable(true)
            .show(ui)
            .clicked()
        {
            *presses += 1;
        }
        let _ = ChatQuote::new("Ben", "Fine by me").show(ui);
    });
    harness.run_steps(2);
    harness
        .click(Role::Button, "Quote from Ana: See you at noon")
        .run_steps(2);
    assert_eq!(*harness.state(), 1);
    assert!(!harness.shows(Role::Button, "Quote from Ben: Fine by me"));
    harness.get_by_label("Ben: Fine by me");
}

// RC-CHAT-TRANSCRIPT-5.3, 5.4: the unread divider reads "New messages"; the typing indicator
// names who types, as a polite status that stays, empty, when nobody does.
#[test]
fn the_divider_and_who_is_typing() {
    for (names, words) in [
        (vec!["Ana"], "Ana is typing…"),
        (vec!["Ana", "Ben"], "Ana and Ben are typing…"),
        (vec!["Ana", "Ben", "Cleo"], "Ana and 2 others are typing…"),
        (vec![], ""),
    ] {
        let harness = window(vec2(400.0, 200.0), move |ui| {
            ui.add(ChatUnreadDivider);
            ui.add(ChatTypingIndicator::new(names.clone()));
        });
        harness.get_by_label("New messages");
        let status = harness.get_by_role(Role::Status);
        assert_eq!(status.accesskit_node().label().unwrap_or_default(), words);
        assert_eq!(
            status.accesskit_node().live(),
            egui::accesskit::Live::Polite
        );
    }
}

// RC-CHAT-TRANSCRIPT-5.5: the read receipts are one button naming the readers, which opens a
// list of every reader.
#[test]
fn read_receipts_name_and_list_the_readers() {
    let names = ["Ana", "Ben", "Cleo", "Dana", "Eli"];
    let mut harness = window(vec2(400.0, 400.0), move |ui| {
        ui.add(ChatReadReceipts::new(
            names.iter().map(|name| Avatar::new(*name)),
        ));
        ui.add(ChatReadReceipts::new(
            names.iter().take(3).map(|name| Avatar::new(*name)),
        ));
    });
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::Button, "Seen by Ana, Ben, and Cleo");
    harness
        .click(Role::Button, "Seen by Ana, Ben and 3 others")
        .run_steps(4);
    for name in names {
        assert!(
            harness.query_all_by_label(name).next().is_some(),
            "{name} is not listed"
        );
    }
    harness.get_by_label("Eli");
}

// RC-CHAT-TRANSCRIPT-5.5: two receipts of the same readers in one Ui are two buttons, each
// opening its own popover.
#[test]
fn read_receipts_of_the_same_readers_keep_apart() {
    let mut harness = window(vec2(400.0, 400.0), |ui| {
        ui.add(ChatReadReceipts::new([Avatar::new("Ana")]));
        ui.add(ChatReadReceipts::new([Avatar::new("Ana")]));
    });
    harness.run_steps(2);
    let buttons = harness.query_all_by_role_and_label(Role::Button, "Seen by Ana");
    assert_eq!(buttons.count(), 2);
    let second = harness
        .query_all_by_role_and_label(Role::Button, "Seen by Ana")
        .nth(1);
    second.expect("the second receipt").click();
    harness.run_steps(4);
    assert_eq!(harness.query_all_by_role(Role::Dialog).count(), 1);
}

/// Two messages drawn on their own, as a host places them.
fn two_messages(
    build: impl Fn(ChatMessage<'_>, bool) -> ChatMessage<'_> + 'static,
) -> Harness<'static, ()> {
    let mut harness = window(vec2(600.0, 400.0), move |ui| {
        rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
        let _ = build(
            ChatMessage::new("1")
                .origin(ChatOrigin::Received)
                .author(ChatAuthor::new("Ben")),
            false,
        )
        .show_text(ui, "Who brings the map?");
        let _ = build(
            ChatMessage::new("2")
                .origin(ChatOrigin::Sent)
                .author(ChatAuthor::new("Ana")),
            true,
        )
        .show_text(ui, "I will.");
    });
    harness.run_steps(3);
    harness
}

// RC-CHAT-TRANSCRIPT-2.1: an article with a 28 px avatar slot and an 8 px gap on the author's
// side, the name in the strong weight 4 px in, the content in a bubble (Secondary sent, Muted
// received), at most 85 % of the row, sent ones at the end.
#[test]
fn rc_chat_transcript_2_1_message_layout() {
    let harness = two_messages(|message, _| message);
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    assert_eq!(harness.query_all_by_role(Role::Article).count(), 2);
    let row = harness.ctx.content_rect().shrink(8.0);
    let name = crate::drawing::painted_text(&harness, "Ben");
    assert_eq!(
        name.format.font_id,
        theme.font(theme.tokens.font_size_sm, rusty_theme::Weight::Strong)
    );
    assert!(
        (name.rect.left() - (row.left() + 28.0 + 8.0 + 4.0)).abs() < 0.5,
        "{:?}",
        name.rect
    );
    let received = crate::drawing::painted_text(&harness, "Who brings the map?").rect;
    let (bubble, fill) = fill_around(&harness, received.center()).expect("a received bubble");
    assert_eq!(fill, theme.surface(), "Muted");
    assert!(
        (bubble.left() - (row.left() + 36.0)).abs() < 0.5,
        "{bubble:?}"
    );
    let sent = crate::drawing::painted_text(&harness, "I will.").rect;
    let (bubble, fill) = fill_around(&harness, sent.center()).expect("a sent bubble");
    assert_eq!(
        fill,
        rusty_theme::Theme::mix(theme.canvas(), theme.text(), theme.tokens.tint_subtle),
        "Secondary"
    );
    assert!(
        (bubble.right() - (row.right() - 36.0)).abs() < 0.5,
        "at the end: {bubble:?}"
    );

    // A long message stops at 85 % of the row.
    let mut long = window(vec2(600.0, 400.0), |ui| {
        rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
        let _ = ChatMessage::new("1")
            .origin(ChatOrigin::Received)
            .show_text(ui, &"A long line of words. ".repeat(20));
    });
    long.run_steps(3);
    let text = crate::drawing::painted_texts(&long)
        .into_iter()
        .find(|text| text.text.starts_with("A long"))
        .expect("the text");
    let (bubble, _) = fill_around(&long, text.rect.center()).expect("its bubble");
    assert!(
        (0.0..60.0).contains(&(row.left() + row.width() * 0.85 + 0.5 - bubble.right())),
        "{bubble:?} in {row:?}"
    );
}

// RC-CHAT-TRANSCRIPT-2.5: an author with a presence status draws it on the avatar.
#[test]
fn rc_chat_transcript_2_5_presence_on_the_avatar() {
    let harness = two_messages(|message, sent| {
        if sent {
            message
        } else {
            message.author(ChatAuthor::new("Ben").status(rusty_components::PresenceStatus::Active))
        }
    });
    assert!(
        harness.query_all_by_label("Ben, Active").count() >= 1,
        "the avatar names its status"
    );
    assert_eq!(
        harness.query_all_by_label_contains("Ana,").count(),
        0,
        "no status, no node"
    );
}

// RC-CHAT-TRANSCRIPT-2.6: a middle or last message sits 8 px closer, has no avatar or name, and
// shows its time beside the bubble while hovered.
#[test]
fn rc_chat_transcript_2_6_grouped_messages() {
    let tops = |position: rusty_components::GroupPosition| {
        let mut harness = window(vec2(600.0, 400.0), move |ui| {
            rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
            for (id, text, position) in [
                ("1", "First note", rusty_components::GroupPosition::First),
                ("2", "Second note", position),
            ] {
                let _ = ChatMessage::new(id)
                    .origin(ChatOrigin::Received)
                    .author(ChatAuthor::new("Ben"))
                    .time("2026-03-02T09:40:00Z")
                    .now(1_772_445_000.0)
                    .group_position(position)
                    .show_text(ui, text);
            }
        });
        harness.run_steps(3);
        harness
    };
    let single = tops(rusty_components::GroupPosition::Single);
    let middle = tops(rusty_components::GroupPosition::Middle);
    let top = |harness: &Harness<'_, ()>| {
        crate::drawing::painted_text(harness, "Second note")
            .rect
            .top()
    };
    let names = |harness: &Harness<'_, ()>| {
        crate::drawing::painted_texts(harness)
            .into_iter()
            .filter(|text| text.text == "Ben")
            .count()
    };
    assert_eq!(names(&single), 2);
    assert_eq!(names(&middle), 1, "no name inside a run");
    // The header row: 18 px and the body's 2 px gap.
    let header = 18.0 + 2.0;
    assert!(
        (top(&single) - top(&middle) - header - 8.0).abs() <= 1.0,
        "no header and 8 px closer: {} {} {header}",
        top(&single),
        top(&middle)
    );
    let times = |harness: &Harness<'_, ()>| {
        crate::drawing::painted_texts(harness)
            .into_iter()
            .filter(|text| text.text.contains(':') || text.text.contains("ago"))
            .count()
    };
    let mut middle = middle;
    let before = times(&middle);
    let second = crate::drawing::painted_text(&middle, "Second note").rect;
    middle.hover_at(second.center());
    middle.run_steps(6);
    assert_eq!(
        times(&middle),
        before + 1,
        "its time shows beside it while hovered"
    );
    let shown = crate::drawing::painted_texts(&middle)
        .into_iter()
        .filter(|text| text.text.contains(':') || text.text.contains("ago"))
        .map(|text| text.rect)
        .find(|rect| rect.top() >= second.top() - 12.0)
        .expect("the side time");
    assert!(
        shown.left() > second.right(),
        "beside the bubble: {shown:?} {second:?}"
    );
}

// RC-CHAT-TRANSCRIPT-1.7: embedded (the default) draws no frame and washes received bubbles with
// half the subtle tint of the text color; framed draws the canvas in a 1 px border with the radius.
#[test]
fn rc_chat_transcript_1_7_presentation() {
    let shown = |framed: bool| {
        let mut harness = window(vec2(600.0, 400.0), move |ui| {
            rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
            let entries = vec![TranscriptEntry::message(
                "m1",
                TranscriptMessage::new(ChatOrigin::Received, "Who brings the map?"),
            )];
            let mut transcript = ChatTranscript::new("chat", &entries).height(300.0);
            if framed {
                transcript =
                    transcript.presentation(rusty_components::TranscriptPresentation::Framed);
            }
            let _ = transcript.show(ui, |ui, row| {
                let _ = ChatMessage::new("m1")
                    .row(row)
                    .origin(ChatOrigin::Received)
                    .show_text(ui, "Who brings the map?");
            });
        });
        harness.run_steps(3);
        harness
    };
    let embedded = shown(false);
    let theme = rusty_theme::Theme::of_ctx(&embedded.ctx);
    let text = crate::drawing::painted_text(&embedded, "Who brings the map?").rect;
    assert_eq!(
        fill_around(&embedded, text.center()).map(|(_, fill)| fill),
        Some(rusty_theme::Theme::mix(
            egui::Color32::TRANSPARENT,
            theme.text(),
            theme.tokens.tint_subtle / 2.0
        )),
        "a faint wash"
    );
    let bordered = |harness: &Harness<'_, ()>| {
        rects(&harness.output().shapes).any(|frame| {
            frame.fill == theme.canvas()
                && frame.stroke == egui::Stroke::new(1.0, theme.border())
                && frame.corner_radius.nw == theme.tokens.radius.round() as u8
        })
    };
    assert!(!bordered(&embedded), "no frame");
    let framed = shown(true);
    assert!(bordered(&framed), "the canvas in a border");
    let text = crate::drawing::painted_text(&framed, "Who brings the map?").rect;
    assert_eq!(
        fill_around(&framed, text.center()).map(|(_, fill)| fill),
        Some(theme.surface())
    );
}

// RC-CHAT-TRANSCRIPT-2.14: the actions bar fades in over the fast duration and a footer time over
// the base duration, both easing out.
#[test]
fn rc_chat_transcript_2_14_bar_and_time_fade_in() {
    let mut harness = Harness::builder()
        .with_size(vec2(600.0, 300.0))
        .with_step_dt(0.01)
        .build_ui(|ui| {
            rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
            ui.add_space(60.0);
            let _ = ChatMessage::new("1")
                .origin(ChatOrigin::Received)
                .time("2026-03-02T09:40:00Z")
                .now(1_772_445_000.0)
                .time_placement(rusty_components::TimePlacement::Footer)
                .actions(|ui| drop(ui.button("Copy")))
                .show_text(ui, "Who brings the map?");
            ui.add_space(100.0);
            ui.label("Elsewhere");
        });
    let tokens = rusty_theme::Theme::of_ctx(&harness.ctx).tokens;
    harness
        .ctx
        .all_styles_mut(|style| style.animation_time = tokens.duration_fast);
    harness.run_steps(3);
    let text = crate::drawing::painted_text(&harness, "Who brings the map?").rect;
    let before: Vec<String> = crate::drawing::painted_texts(&harness)
        .into_iter()
        .map(|text| text.text)
        .collect();
    harness.hover_at(text.center());
    let alpha = |harness: &Harness<'_, ()>, pick: &dyn Fn(&str) -> bool| {
        crate::drawing::painted_texts(harness)
            .into_iter()
            .find(|text| pick(&text.text))
            .map_or(0, |text| text.color.a())
    };
    let is_copy = |text: &str| text == "Copy";
    let is_time = |text: &str| !before.iter().any(|seen| seen == text) && text != "Copy";
    let mut copy = Vec::new();
    let mut time = Vec::new();
    // Twice the longer fade, so that a slower one is still seen running at its end.
    let steps = (2.0 * tokens.duration / 0.01).ceil() as usize + 4;
    for _ in 0..steps {
        harness.step();
        copy.push(alpha(&harness, &is_copy));
        time.push(alpha(&harness, &is_time));
    }
    let full_copy = *copy.last().unwrap_or(&0);
    let full_time = rusty_theme::Theme::of_ctx(&harness.ctx).muted().a();
    assert!(
        full_copy > 0 && full_time > 0,
        "both show: {copy:?} {time:?}"
    );
    let reached = |series: &[u8], full: u8| series.iter().position(|alpha| *alpha >= full);
    let copy_at = reached(&copy, full_copy).unwrap_or(steps) as f32 * 0.01;
    let time_at = reached(&time, full_time).unwrap_or(steps) as f32 * 0.01;
    assert!(
        copy.iter().any(|alpha| *alpha > 0 && *alpha < full_copy),
        "the bar fades: {copy:?}"
    );
    assert!(
        time.iter().any(|alpha| *alpha > 0 && *alpha < full_time),
        "the time fades: {time:?}"
    );
    assert!(
        (copy_at - tokens.duration_fast).abs() <= 0.03,
        "the bar over the fast duration: {copy_at} {copy:?}"
    );
    assert!(
        (time_at - tokens.duration).abs() <= 0.03,
        "the time over the duration: {time_at} {time:?}"
    );
    // Eased out: past halfway in value before halfway in time.
    for (series, full, duration) in [
        (&copy, full_copy, tokens.duration_fast),
        (&time, full_time, tokens.duration),
    ] {
        let half = (duration / 0.01 / 2.0) as usize;
        assert!(
            series
                .get(half)
                .is_some_and(|alpha| f32::from(*alpha) > f32::from(full) / 2.0),
            "{series:?}"
        );
    }
}

// RC-CHAT-TRANSCRIPT-3.2, 4.2: Home includes a divider, but the message holds the place.
#[test]
fn loading_history_above_a_divider_keeps_the_first_message_in_place() {
    let mut feed = host(12);
    let mut day = item("day", "Ben", "Today");
    day.divider = true;
    feed.items.insert(0, day);
    let mut h = harness(feed);
    h.press(Key::Tab).run_steps(4);
    h.press(Key::Home).run_steps(4);
    assert_eq!(focused_position(&h), Some(1));
    let before = top_of_note(&h, 0);
    let divider = h.rect_of_label("Today");
    assert!(divider.top() >= 0.0 && divider.bottom() < before);
    h.state_mut()
        .items
        .insert(0, item("old", "Cleo", "Yesterday"));
    h.run_steps(4);
    assert_eq!(focused_position(&h), Some(2));
    assert!((top_of_note(&h, 0) - before).abs() < 1.0);
}

// RC-CHAT-TRANSCRIPT-4.2: away from the bottom with nothing anchored, the first message in view
// keeps its place as rows above it are added or grow.
#[test]
fn rc_chat_transcript_4_2_the_message_in_view_keeps_its_place() {
    let mut harness = harness(host(40));
    harness.run_steps(4);
    for _ in 0..3 {
        wheel(&harness, 200.0);
        harness.run_steps(6);
    }
    // The first note wholly in view, under the window's 8 px margin.
    let view_top = 8.0;
    let first = (0..40)
        .filter_map(|n| {
            harness
                .query_by_label(&format!("Note {n}"))
                .map(|node| (n, node.rect().top()))
        })
        .find(|(_, top)| *top >= view_top)
        .map(|(n, _)| n)
        .expect("a note in view");
    let before = top_of_note(&harness, first);
    assert!(first > 0, "away from the top");

    // Older messages arrive above it.
    for n in 0..5 {
        harness
            .state_mut()
            .items
            .insert(0, item(&format!("o{n}"), "Ben", &format!("Older {n}")));
    }
    harness.run_steps(6);
    assert!(
        (top_of_note(&harness, first) - before).abs() < 1.0,
        "after rows above were added"
    );

    // A row above it grows.
    let above = first.saturating_sub(1);
    if let Some(row) = harness
        .state_mut()
        .items
        .iter_mut()
        .find(|item| item.text == format!("Note {above}"))
    {
        row.text = format!("Note {above}\nwith\nmore\nlines");
    }
    harness.run_steps(6);
    assert!(
        (top_of_note(&harness, first) - before).abs() < 1.0,
        "after a row above grew"
    );
}

// RC-CHAT-TRANSCRIPT-1.6: a run of undrawn rows keeps its whole height below the history line or
// a kept row, so a slow wheel moves the view as far as it does without them, and then it rests.
#[test]
fn a_slow_wheel_moves_a_virtualized_history() {
    let travel = |has_older: bool, kept: Option<&str>, step: f32| {
        let mut host = host(60);
        host.virtualized = true;
        host.has_older = has_older;
        host.kept = kept.map(str::to_owned);
        let mut harness = harness_stepping(host, 1.0 / 60.0);
        harness.run_steps(10);
        let from = top_of_note(&harness, 59);
        for _ in 0..20 {
            wheel(&harness, step);
            harness.run_steps(1);
        }
        harness.run_steps(60);
        let moved = top_of_note(&harness, 59) - from;
        let resting = (0..20).all(|_| {
            harness.run_steps(1);
            !repaints(&harness)
        });
        (moved, resting)
    };
    for step in [8.0, 30.0] {
        let (plain, _) = travel(false, None, step);
        assert!(plain > 15.0 * step, "{plain}");
        for (has_older, kept) in [(true, None), (false, Some("m0"))] {
            let (moved, resting) = travel(has_older, kept, step);
            assert!((moved - plain).abs() < 1.0, "{moved} for {plain}, {kept:?}");
            assert!(resting, "it keeps repainting: {has_older} {kept:?} {step}");
        }
    }
}

/// Whether the last frame asked for another at once.
fn repaints(harness: &Harness<'_, Host>) -> bool {
    harness.output().viewport_output[&egui::ViewportId::ROOT]
        .repaint_delay
        .is_zero()
}

/// Where the focused message stands among the messages, from 1.
fn focused_position(harness: &Harness<'_, Host>) -> Option<usize> {
    harness
        .query_all_by_role(Role::Article)
        .find(|node| node.accesskit_node().is_focused())
        .and_then(|node| node.accesskit_node().position_in_set())
        // accesskit counts from 0.
        .map(|place| place + 1)
}

// RC-CHAT-TRANSCRIPT-3.1: when the message that holds focus leaves, focus moves to the message
// now in its place, else to the one before it, and the arrows go on from there.
#[test]
fn focus_moves_on_when_its_message_leaves() {
    for reused in [false, true] {
        let mut host = host(6);
        if reused && let Some(last) = host.items.last_mut() {
            last.id = "extra".to_owned();
        }
        let mut harness = harness(host);
        harness.run_steps(6);
        harness.click_label("Note 4").run_steps(6);
        assert_eq!(focused_position(&harness), Some(5));
        harness.state_mut().items.remove(4);
        harness.run_steps(6);
        assert_eq!(focused_position(&harness), Some(5));
        assert_eq!(focused_label(&harness).as_deref(), Some("Cleo"));
        // Note 5 was the last. A divider may now use its key.
        harness.state_mut().trailing_part = reused;
        harness.state_mut().items.remove(4);
        harness.run_steps(6);
        assert_eq!(focused_position(&harness), Some(4));
        harness.press(Key::ArrowUp).run_steps(4);
        assert_eq!(focused_position(&harness), Some(3));
    }
}

// RC-CHAT-TRANSCRIPT-3.1: the same when a control inside the message holds focus.
#[test]
fn focus_moves_on_from_a_control_of_a_message_that_leaves() {
    let mut host = host(6);
    host.actions = true;
    let mut harness = harness(host);
    harness.run_steps(6);
    harness.click_label("Note 2").run_steps(6);
    harness.press(Key::Enter).run_steps(4);
    assert_eq!(focused_position(&harness), None);
    harness.state_mut().items.remove(2);
    harness.run_steps(6);
    assert_eq!(focused_position(&harness), Some(3));
}

// RC-CHAT-TRANSCRIPT-1.5: when the server's id replaces a sent message's temporary one, it is
// the same message: the view stays where the reader left it, and nothing glides.
#[test]
fn a_sent_message_keeps_its_place_under_its_new_id() {
    let mut harness = sent_question(12);
    harness.run_steps(45);
    for _ in 0..3 {
        wheel(&harness, 40.0);
        harness.run_steps(2);
    }
    harness.run_steps(30);
    let left = top_of(&harness, "My question");
    assert!(left > 100.0, "{left}");
    if let Some(sent) = harness.state_mut().items.last_mut() {
        sent.id = "srv".to_owned();
    }
    for _ in 0..30 {
        harness.run_steps(1);
        let top = top_of(&harness, "My question");
        assert!((top - left).abs() < 1.0, "{left} -> {top}");
    }
}

// RC-CHAT-TRANSCRIPT-1.5: a message held at the top stays held under its new id, and the reply
// that comes with the id fills in below it.
#[test]
fn a_held_message_stays_held_under_its_new_id() {
    let mut harness = sent_question(12);
    harness.run_steps(45);
    let held = top_of(&harness, "My question");
    assert!(held < 60.0, "{held}");
    let state = harness.state_mut();
    if let Some(sent) = state.items.last_mut() {
        sent.id = "srv".to_owned();
    }
    state.items.push(item("reply", "Ben", "On it"));
    for _ in 0..30 {
        harness.run_steps(1);
        let top = top_of(&harness, "My question");
        assert!((top - held).abs() < 1.0, "{held} -> {top}");
    }
}

// RC-CHAT-TRANSCRIPT-1.5, 3.7: the only message under a new id is known again in a named
// conversation, so what comes with it is an arrival; without a name the conversation starts over.
#[test]
fn an_only_message_is_known_again_in_a_named_conversation() {
    for (conversation, announced) in [(Some(1), true), (None, false)] {
        let mut host = host(0);
        host.anchor = true;
        host.conversation = conversation;
        let mut harness = harness(host);
        harness.run_steps(4);
        let state = harness.state_mut();
        state.items.push(item("temp", "Ana", "My question"));
        harness.run_steps(4);
        let state = harness.state_mut();
        state.items = vec![
            item("srv", "Ana", "My question"),
            item("reply", "Ben", "On it"),
        ];
        harness.run_steps(6);
        assert_eq!(
            harness
                .query_by_label_contains("New message from Ben: On it")
                .is_some(),
            announced,
            "{conversation:?}"
        );
    }
}

// RC-CHAT-TRANSCRIPT-1.5: older messages that load during the glide move it along, so the sent
// message only ever comes closer to the top.
#[test]
fn older_messages_move_the_glide_along() {
    let mut harness = sent_question(20);
    harness.run_steps(12);
    let mut last = top_of(&harness, "My question");
    assert!(last > 100.0, "in mid glide: {last}");
    let state = harness.state_mut();
    let older = (0..20).map(|n| item(&format!("old{n}"), "Ben", &format!("Older {n}")));
    state.items.splice(0..0, older);
    for _ in 0..40 {
        harness.run_steps(1);
        let top = top_of(&harness, "My question");
        assert!(top <= last + 0.5 && top > 0.0, "{last} -> {top}");
        last = top;
    }
    assert!(last < 60.0, "{last}");
}

// RC-CHAT-TRANSCRIPT-4.4: a counted message the host takes out again leaves the count.
#[test]
fn the_count_of_new_messages_forgets_those_removed() {
    let mut harness = harness(host(20));
    harness.run_steps(6);
    wheel(&harness, 200.0);
    harness.run_steps(6);
    for n in 0..3 {
        let id = format!("new{n}");
        harness.state_mut().items.push(item(&id, "Ben", "News"));
    }
    harness.run_steps(4);
    harness.get_by_role_and_label(Role::Button, "3 new messages");
    harness.state_mut().items.truncate(21);
    harness.run_steps(4);
    harness.get_by_role_and_label(Role::Button, "1 new message");
}

// RC-CHAT-TRANSCRIPT-1.5: a press on the log stops the glide where it is, so what the reader
// presses does not move away; one beside the log does not.
#[test]
fn a_press_stops_the_glide() {
    for (pressed, stops) in [
        (egui::pos2(300.0, 150.0), true),
        (egui::pos2(300.0, 450.0), false),
    ] {
        let mut harness = sent_question(20);
        harness.run_steps(9);
        harness.event(egui::Event::PointerMoved(pressed));
        harness.event(primary(pressed, true));
        harness.run_steps(1);
        let at = top_of(&harness, "My question");
        assert!(at > 100.0, "in mid glide: {at}");
        harness.run_steps(30);
        let top = top_of(&harness, "My question");
        assert_eq!((top - at).abs() < 1.0, stops, "{at} -> {top}");
    }
}

// RC-CHAT-TRANSCRIPT-2.8, RC-CHAT-TRANSCRIPT-2.9, RC-CHAT-TRANSCRIPT-2.10: each delivery reads its
// word, an error its text, and a deleted message keeps neither quote, error nor Retry.
#[test]
fn a_messages_footer_reads_its_state() {
    let message = |delivery, deleted| {
        let mut harness = window(vec2(600.0, 400.0), move |ui| {
            let _ = ChatMessage::new("1")
                .origin(ChatOrigin::Sent)
                .author(ChatAuthor::new("Ana Lopez"))
                .quote(ChatQuoteData::new("Ben Okafor", "Noon?"))
                .delivery(delivery)
                .error(Some("The line is busy."))
                .retry(true)
                .deleted(deleted)
                .show_text(ui, "Hello");
        });
        harness.run_steps(4);
        harness
    };
    for (delivery, word) in [
        (ChatDelivery::Sending, "Sending"),
        (ChatDelivery::Sent, "Sent"),
        (ChatDelivery::Delivered, "Delivered"),
        (ChatDelivery::Read, "Read"),
        (ChatDelivery::Failed, "Not sent"),
    ] {
        let harness = message(delivery, false);
        assert!(harness.shows_label(word), "{word}");
        let error = harness.query_all_by_label("The line is busy.").next();
        assert!(error.is_some(), "the error's text");
        assert!(harness.shows(Role::Button, "Retry"));
    }
    let gone = message(ChatDelivery::Failed, true);
    assert!(gone.shows_label("Message deleted"));
    assert!(
        gone.query_all_by_label("The line is busy.")
            .next()
            .is_none()
    );
    assert!(!gone.shows(Role::Button, "Retry"));
    assert!(gone.query_by_label_contains("Noon?").is_none());
}

// RC-CHAT-TRANSCRIPT-3.3: a control under the log is in no message, though the last one, half
// scrolled out of view, runs on under it: Escape there moves no focus into the log.
#[test]
fn escape_under_the_log_stays_out_of_it() {
    let texts: Vec<String> = (0..2)
        .map(|n| format!("Note {n} {}", "with many words ".repeat(80)))
        .collect();
    let mut harness = window(vec2(400.0, 500.0), move |ui| {
        let entries: Vec<TranscriptEntry> = texts
            .iter()
            .enumerate()
            .map(|(n, text)| {
                TranscriptEntry::message(
                    n.to_string(),
                    TranscriptMessage::new(ChatOrigin::Received, text.clone()).author("Ben"),
                )
            })
            .collect();
        let _ = ChatTranscript::new("chat", &entries)
            .height(200.0)
            .show(ui, |ui, row| {
                let text = texts.get(row.index).cloned().unwrap_or_default();
                let _ = ChatMessage::new(row.index.to_string())
                    .row(row)
                    .author(ChatAuthor::new("Ben"))
                    .show_text(ui, &text);
            });
        // In from the edge, as in a composer: inside the messages' own width.
        ui.horizontal(|ui| {
            ui.add_space(80.0);
            let _attach = ui.button("Attach files");
        });
    });
    harness.run_steps(6);
    // Up the log: the last message now runs on under the button.
    harness.event(egui::Event::PointerMoved(egui::pos2(100.0, 100.0)));
    harness.event(wheel_event(vec2(0.0, 150.0)));
    harness.run_steps(6);
    let button = harness.rect_of(Role::Button, "Attach files");
    let under = harness
        .query_all_by_role(Role::Article)
        .any(|message| message.rect().bottom() > button.bottom());
    assert!(under, "a message runs on under the button");
    harness.focus(Role::Button, "Attach files").run_steps(4);
    harness.press(Key::Escape).run_steps(4);
    let in_log = harness
        .query_all_by_role(Role::Article)
        .any(|message| message.is_focused());
    assert!(!in_log, "the focus went into the log");
}

// RC-CHAT-TRANSCRIPT-3.1: a clock out of every range names the day by its date.
#[test]
fn a_clock_without_a_day_names_the_date() {
    for now in [f64::NEG_INFINITY, f64::INFINITY] {
        for offset in [-3_600, 3_600] {
            let label = rusty_components::chat_day_label("2026-12-18", now, offset).expect("a day");
            assert!(label.contains("2026"), "{label}");
        }
    }
}

/// The bubble of the one message `harness` shows.
fn bubble_of(harness: &Harness<'_>) -> egui::Rect {
    let bubble = rects(&harness.output().shapes).find_map(|rect| {
        (rect.stroke.width > 0.0 && rect.rect.height() > 20.0).then_some(rect.rect)
    });
    bubble.unwrap_or_else(|| panic!("no bubble"))
}

// RC-BUBBLE-1.1: a message written in Markdown is as wide as its text, as a plain one is, and
// stands at its side; a long one wraps at the limit.
#[test]
fn a_markdown_bubble_fits_its_text() {
    let shown = |origin: ChatOrigin, text: &'static str, markdown: bool| {
        let mut harness = window(vec2(700.0, 400.0), move |ui| {
            let message = ChatMessage::new("m").origin(origin);
            let _ = if markdown {
                message.show(ui, |ui| {
                    rusty_components::Markdown::new("text", text).show(ui);
                })
            } else {
                message.show_text(ui, text)
            };
        });
        harness.run_steps(6);
        bubble_of(&harness)
    };
    for origin in [ChatOrigin::Received, ChatOrigin::Sent] {
        let (plain, marked) = (
            shown(origin, "Hi there", false),
            shown(origin, "Hi there", true),
        );
        assert!(
            (plain.left() - marked.left()).abs() < 1.0,
            "{plain:?} {marked:?}"
        );
        assert!(
            (plain.right() - marked.right()).abs() < 1.0,
            "{plain:?} {marked:?}"
        );
        let quoted = shown(origin, "- one\n- two\n\n> three\n", true);
        assert!(quoted.width() < 120.0, "{quoted:?}");
        let long = "Water the beds in the morning before the sun is over the wall, and again in the evening once it has gone behind the shed.";
        let (plain, marked) = (shown(origin, long, false), shown(origin, long, true));
        assert!(
            (plain.width() - marked.width()).abs() < 2.0,
            "{plain:?} {marked:?}"
        );
        assert!(marked.height() > 50.0, "{marked:?}");
    }
}

/// What the message of [`holding`] holds.
#[derive(Default)]
struct Held {
    text: String,
    picked: Option<String>,
    escapes: usize,
}

/// A transcript whose one message holds a text field, a list to pick from and an approval.
fn holding() -> Harness<'static, Held> {
    use rusty_components::{
        ChatToolCall, SelectField, TextField, ToolApproval, ToolCallData, ToolCallStatus,
    };
    let mut harness = window_of(
        vec2(700.0, 600.0),
        Held {
            text: "old".to_owned(),
            ..Held::default()
        },
        |ui, held| {
            let message = TranscriptMessage::new(ChatOrigin::Received, "hello");
            let entries = [TranscriptEntry::message("m1", message)];
            let shown = ChatTranscript::new("chat", &entries)
                .height(560.0)
                .show(ui, |ui, row| {
                    let _ = ChatMessage::new("m1").row(row).show(ui, |ui| {
                        let _ = TextField::new("Name", &mut held.text).show(ui);
                        let _ = SelectField::single("Tree", &mut held.picked)
                            .options(super::support::fruits())
                            .show(ui);
                        let call = ToolCallData {
                            status: ToolCallStatus::ApprovalRequested,
                            approval: Some(ToolApproval::default()),
                            ..ToolCallData::new("c1", "read_file")
                        };
                        let room = egui::Rect::from_min_size(ui.cursor().min, vec2(450.0, 160.0));
                        let room = egui::UiBuilder::new().max_rect(room);
                        ui.scope_builder(room, |ui| {
                            ChatToolCall::new(&call)
                                .approvable(true)
                                .deniable(true)
                                .show(ui)
                        });
                    });
                });
            held.escapes += usize::from(shown.escaped);
        },
    );
    harness.run_steps(6);
    harness
}

// RC-CHAT-TRANSCRIPT-3.3, RC-TEXT-FIELD-2.2: Escape in a field drops its draft and in an open list
// closes it, as outside a transcript; the next Escape goes to the message.
#[test]
fn a_control_in_a_message_uses_escape_first() {
    let mut harness = holding();
    harness.focus(Role::TextInput, "Name").run_steps(3);
    harness.event(egui::Event::Text("new".to_owned()));
    harness.run_steps(3);
    assert_ne!(harness.state().text, "old");
    harness.press(Key::Escape).run_steps(4);
    assert_eq!(harness.state().text, "old");

    let mut harness = holding();
    harness.focus(Role::ComboBox, "Tree").run_steps(3);
    harness.press(Key::Enter).run_steps(6);
    assert!(harness.shows(Role::ListBoxOption, "Apple"));
    harness.press(Key::Escape).run_steps(6);
    assert!(!harness.shows(Role::ListBoxOption, "Apple"));
    assert!(harness.has_focus(Role::ComboBox, "Tree"));
    harness.press(Key::Escape).run_steps(4);
    assert!(harness.get_by_role(Role::Article).is_focused());
    assert_eq!(harness.state().escapes, 0);
}

// RC-CHAT-TOOL-CALL-4.3, RC-CHAT-TRANSCRIPT-3.3: in a conversation Escape moves from an approval's
// controls to Deny, cancels its form, and from Deny goes to the message.
#[test]
fn an_approval_in_a_message_uses_escape_first() {
    let mut harness = holding();
    harness.focus(Role::Button, "Approve").run_steps(3);
    harness.press(Key::Escape).run_steps(4);
    assert!(harness.has_focus(Role::Button, "Deny"));
    harness.click(Role::Button, "Deny").run_steps(4);
    assert!(harness.shows(Role::Button, "Send"));
    harness.press(Key::Escape).run_steps(4);
    assert!(!harness.shows(Role::Button, "Send"));
    assert!(harness.has_focus(Role::Button, "Deny"));
    harness.press(Key::Escape).run_steps(4);
    assert!(harness.get_by_role(Role::Article).is_focused());
}

/// The bubble of the short message and the rects of its reactions, in order.
fn reacted(harness: &Harness<'_, usize>) -> (egui::Rect, Vec<egui::Rect>) {
    let bubble = harness.rect_of_label("Hi").expand2(vec2(15.0, 9.0));
    let row = harness.query_all_by_role(Role::Button);
    (bubble, row.map(|button| button.rect()).collect())
}

fn reacting(origin: ChatOrigin, count: usize) -> Harness<'static, usize> {
    let mut harness = window_of(vec2(620.0, 300.0), count, move |ui, count: &mut usize| {
        let shown = *count;
        let message = ChatMessage::new("m").origin(origin).reactions(move |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.horizontal_wrapped(|ui| {
                for name in ["Heart", "Thumb", "Star", "Leaf"].iter().take(shown) {
                    ui.add(egui::Button::new(*name));
                }
            });
        });
        let _ = message.show_text(ui, "Hi");
    });
    harness.run_steps(6);
    harness
}

// RC-CHAT-TRANSCRIPT-2.12: a reaction added later stands where it would have stood from the
// start, on the same line.
#[test]
fn a_reaction_added_later_stays_on_the_line() {
    for origin in [ChatOrigin::Received, ChatOrigin::Sent] {
        let mut later = reacting(origin, 2);
        *later.state_mut() = 4;
        later.run_steps(6);
        let (_, grown) = reacted(&later);
        let (_, first) = reacted(&reacting(origin, 4));
        assert_eq!(grown.len(), 4);
        for (grown, first) in grown.iter().zip(&first) {
            assert!(
                (grown.min - first.min).length() < 1.0,
                "{grown:?} {first:?}"
            );
        }
        assert!((grown[0].top() - grown[3].top()).abs() < 1.0, "{grown:?}");
    }
}

// RC-CHAT-TRANSCRIPT-2.12: the reactions end where the message's bubble does; a row wider than a
// received bubble starts where the bubble starts.
#[test]
fn reactions_stand_at_their_own_bubble() {
    let (bubble, row) = reacted(&reacting(ChatOrigin::Received, 4));
    assert!(
        (row[0].left() - bubble.left()).abs() < 2.0,
        "{bubble:?} {row:?}"
    );
    let mut wide = window(vec2(620.0, 300.0), |ui| {
        let message = ChatMessage::new("m").reactions(|ui| {
            ui.add(egui::Button::new("Heart"));
        });
        let _ = message.show_text(ui, "The two in the afternoon one works for me");
    });
    wide.run_steps(6);
    let bubble = bubble_of(&wide);
    let chip = wide.rect_of(Role::Button, "Heart");
    assert!(
        (chip.right() - bubble.right()).abs() < 1.5,
        "{bubble:?} {chip:?}"
    );
}

// RC-CHAT-TRANSCRIPT-2.10: "Edited" in a received message's footer starts at its bubble, and stays
// there when the time shows beside it.
#[test]
fn edited_stays_in_place_when_the_time_shows() {
    let mut harness = window(vec2(600.0, 300.0), |ui| {
        let _ = ChatMessage::new("1")
            .author(ChatAuthor::new("Ben Okafor"))
            .group_position(rusty_components::GroupPosition::Last)
            .time("2025-12-15T11:00:00Z")
            .now(NOW)
            .edited(true)
            .show_text(ui, "Noon works");
    });
    harness.run_steps(4);
    let edited = harness.rect_of_label("Edited");
    let text = harness.rect_of_label("Noon works");
    assert!(
        (0.0..20.0).contains(&(text.left() - edited.left())),
        "{edited} {text}"
    );
    harness.hover_at(text.center());
    harness.run_steps(6);
    assert!(harness.query_by_label_contains("11:00").is_some());
    assert_eq!(harness.rect_of_label("Edited"), edited);
}

// RC-CHAT-TRANSCRIPT-1.3: the jump button stands on an opaque ground, so that no message shows
// through it.
#[test]
fn the_jump_button_covers_what_is_under_it() {
    let harness = with_unread("new");
    let button = harness.rect_of(Role::Button, "1 new message");
    let surface = rusty_components::Theme::of_ctx(&harness.ctx).surface();
    assert!(surface.is_opaque());
    assert!(
        fills_in(&harness, surface)
            .iter()
            .any(|ground| ground.contains_rect(button.shrink(1.0)) && ground.width() < 300.0)
    );
}
