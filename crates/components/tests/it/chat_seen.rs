//! What the reader has seen of a chat, new messages and tool calls apart (RC-CHAT-46), driven
//! through a real chat a host shows or hides as a tab does.

use egui::vec2;
use rusty_components::{
    Chat, ChatMessageData, ChatPart, ChatParticipant, ChatSeen, ChatSeenTracker, ChatTextPart,
    ChatToolCallPart, ChatUnseenCount, ChatUnseenItem, ChatUnseenKind, ToolCallData, ToolGrouping,
    count_chat_items, count_unseen_chat_items, list_unseen_chat_items, mark_all_chat_seen,
    mark_chat_seen,
};

use super::support::window_of;

fn text(value: &str) -> ChatPart {
    ChatPart::Text(ChatTextPart {
        text: value.to_owned(),
        ..ChatTextPart::default()
    })
}

fn tool(id: &str) -> ChatPart {
    ChatPart::ToolCall(ChatToolCallPart {
        call: ToolCallData::new(id, "search"),
        grouping: ToolGrouping::Standalone,
        default_expanded: None,
    })
}

fn message(id: &str, author: Option<&str>, parts: Vec<ChatPart>) -> ChatMessageData {
    ChatMessageData::new(id, author, "2026-03-02T10:00:00Z", parts)
}

fn history() -> Vec<ChatMessageData> {
    vec![
        message("m1", Some("ana"), vec![text("Are we still on?")]),
        message("m2", Some("me"), vec![text("Yes, at nine.")]),
    ]
}

const fn count(messages: usize, tool_calls: usize) -> ChatUnseenCount {
    ChatUnseenCount {
        messages,
        tool_calls,
    }
}

// RC-CHAT-46.1: a message is seen with everything it holds now, and the position never moves back.
#[test]
fn marks_a_message_seen_and_never_back() {
    let messages = vec![
        message("m1", Some("ana"), vec![text("Hi")]),
        message(
            "r1",
            Some("bot"),
            vec![tool("t1"), tool("t2"), text("Done")],
        ),
    ];
    let seen = mark_chat_seen(&messages, "r1", None);
    assert_eq!(
        seen,
        Some(ChatSeen {
            message_id: "r1".to_owned(),
            created_at: "2026-03-02T10:00:00Z".to_owned(),
            has_content: true,
            tool_calls: 2,
        })
    );
    assert_eq!(mark_chat_seen(&messages, "m1", seen.as_ref()), seen);
    assert_eq!(mark_chat_seen(&messages, "gone", None), None);
    assert_eq!(mark_all_chat_seen(&messages, None), seen);
}

// RC-CHAT-46.1, 46.2: a missing message leaves a position in time, even across offsets.
#[test]
fn places_a_missing_message_by_instant() {
    let seen = mark_all_chat_seen(&history(), None);
    let at = |id: &str, time: &str| ChatMessageData::new(id, Some("ana"), time, vec![text("Hi")]);
    let messages = [
        at("older", "2026-03-02T11:59:59+02:00"),
        at("same", "2026-03-02T11:00:00+01:00"),
        at("newer", "2026-03-02T10:00:00.200Z"),
        at("latest", "2026-03-02T09:00:01-01:00"),
    ];
    let unseen = list_unseen_chat_items(&messages, seen.as_ref(), "me");
    let ids: Vec<_> = unseen.iter().map(|item| item.message_id.as_str()).collect();
    assert_eq!(ids, ["newer", "latest"]);
    assert_eq!(mark_chat_seen(&messages, "older", seen.as_ref()), seen);
    assert_eq!(
        mark_all_chat_seen(&messages, seen.as_ref()),
        mark_all_chat_seen(&messages, None)
    );
}

// RC-CHAT-46.1, 46.2: keep ordering by label when a host supplies unreadable timestamps.
#[test]
fn keeps_text_order_for_unreadable_times() {
    let at = |id: &str| ChatMessageData::new(id, Some("ana"), id, vec![text("Hi")]);
    let seen = mark_all_chat_seen(&[at("b")], None);
    let messages = [at("a"), at("c")];
    assert_eq!(
        count_unseen_chat_items(&messages, seen.as_ref(), "me"),
        count(1, 0)
    );
    assert_eq!(mark_chat_seen(&messages, "a", seen.as_ref()), seen);
}

// RC-CHAT-46.2: new messages and new tool calls are told apart; a reply seen while empty turns
// unseen when its text arrives; the reader's own, system and deleted messages hold nothing.
#[test]
fn tells_new_messages_from_new_tool_calls() {
    let started = vec![
        message("m1", Some("me"), vec![text("Find a hotel")]),
        message("r1", Some("bot"), vec![text("")]),
    ];
    let seen = mark_chat_seen(&started, "r1", None);
    assert_eq!(
        count_unseen_chat_items(&started, seen.as_ref(), "me"),
        count(0, 0)
    );
    let mut deleted = message("m3", Some("ana"), vec![text("Oops")]);
    deleted.deleted = true;
    let filled = vec![
        message("m1", Some("me"), vec![text("Find a hotel")]),
        message("r1", Some("bot"), vec![tool("t1"), text("Two found")]),
        message("m2", None, vec![text("Ana joined")]),
        deleted,
    ];
    let unseen = list_unseen_chat_items(&filled, seen.as_ref(), "me");
    assert_eq!(
        unseen,
        vec![
            ChatUnseenItem {
                kind: ChatUnseenKind::Message,
                message_id: "r1".to_owned(),
                tool_call_id: None,
                author_id: "bot".to_owned(),
            },
            ChatUnseenItem {
                kind: ChatUnseenKind::ToolCall,
                message_id: "r1".to_owned(),
                tool_call_id: Some("t1".to_owned()),
                author_id: "bot".to_owned(),
            },
        ]
    );
    let tools: Vec<ChatUnseenItem> = unseen
        .into_iter()
        .filter(|item| item.kind == ChatUnseenKind::ToolCall)
        .collect();
    assert_eq!(count_chat_items(&tools), count(0, 1));
}

#[derive(Clone, Copy)]
enum Pane {
    Shown,
    Hidden,
    Measuring,
    Settling,
}

/// A host that shows a chat in a tab it can hide, with a tracker for the tab's count.
struct Host {
    messages: Vec<ChatMessageData>,
    pane: Pane,
    tracker: ChatSeenTracker,
    notified: Vec<ChatUnseenItem>,
}

fn host(tracker: ChatSeenTracker) -> Host {
    Host {
        messages: history(),
        pane: Pane::Shown,
        tracker,
        notified: Vec::new(),
    }
}

fn harness(host: Host) -> egui_kittest::Harness<'static, Host> {
    window_of(vec2(480.0, 400.0), host, |ui, host| {
        let settling = matches!(host.pane, Pane::Settling) && ui.ctx().current_pass_index() < 2;
        if settling {
            ui.ctx().request_discard("settling the chat panel");
        }
        if !matches!(host.pane, Pane::Hidden) {
            if matches!(host.pane, Pane::Measuring) {
                ui.set_invisible();
            }
            let people = [
                ChatParticipant::new("me", "Sam Rivera"),
                ChatParticipant::new("ana", "Ana Lopez"),
                ChatParticipant::assistant("bot", "Trip planner"),
            ];
            let out = Chat::new("chat", &host.messages, &people, "me")
                .composer(false)
                .seen(host.tracker.seen())
                .show(ui);
            if settling {
                assert!(
                    ui.ctx().will_discard(),
                    "the chat should get another layout pass"
                );
                assert!(
                    out.seen.is_none(),
                    "a discarded pass advanced the seen position"
                );
            }
            host.tracker.apply(out.seen);
        }
        if !ui.ctx().will_discard() {
            host.notified
                .extend(host.tracker.update(&host.messages, "me"));
        }
    })
}

fn unseen(harness: &egui_kittest::Harness<'_, Host>) -> ChatUnseenCount {
    let host = harness.state();
    host.tracker.count(&host.messages, "me")
}

fn assert_counts_while_hidden(pane: Pane) {
    let mut harness = harness(host(ChatSeenTracker::new()));
    harness.run_steps(4);
    assert_eq!(
        unseen(&harness),
        count(0, 0),
        "initial messages should be read"
    );
    harness.state_mut().pane = pane;
    harness
        .state_mut()
        .messages
        .push(message("r1", Some("bot"), vec![tool("t1"), text("Booked")]));
    harness.run_steps(3);
    assert_eq!(
        unseen(&harness),
        count(1, 1),
        "a hidden response and tool should stay unread"
    );
    assert_eq!(
        harness.state().notified.len(),
        2,
        "notify once for the hidden response and its tool"
    );
    harness.state_mut().pane = Pane::Shown;
    harness.run_steps(4);
    assert_eq!(
        unseen(&harness),
        count(0, 0),
        "showing chat should clear both badges"
    );
    harness
        .state_mut()
        .messages
        .push(message("m3", Some("ana"), vec![text("Great")]));
    if let Some(last) = harness.state_mut().messages.get_mut(2) {
        last.parts.push(tool("t2"));
    }
    harness.run_steps(4);
    assert_eq!(
        unseen(&harness),
        count(0, 0),
        "visible arrivals should be marked read"
    );
    assert_eq!(
        harness.state().notified.len(),
        2,
        "visible activity should not trigger another notification"
    );
}

// RC-CHAT-46.3, RC-CHAT-46.4, RC-CHAT-TRANSCRIPT-4.7: what arrives while the chat is hidden
// counts and is reported once, until the chat shows again.
#[test]
fn counts_what_arrives_while_hidden() {
    assert_counts_while_hidden(Pane::Hidden);
}

// RC-CHAT-46.3, RC-CHAT-TRANSCRIPT-4.7: measuring the chat invisibly cannot clear a badge.
#[test]
fn measuring_a_hidden_chat_leaves_new_messages_and_tool_calls_unseen() {
    assert_counts_while_hidden(Pane::Measuring);
}

// RC-CHAT-46.3, 46.4: extra layout passes cannot turn visible activity into a notification.
#[test]
fn a_visible_arrival_during_layout_does_not_notify() {
    let mut h = harness(host(ChatSeenTracker::new()));
    h.run_steps(4);
    h.state_mut().pane = Pane::Settling;
    h.state_mut()
        .messages
        .push(message("r1", Some("bot"), vec![tool("t1"), text("Booked")]));
    h.run_steps(3);
    assert_eq!(unseen(&h), count(0, 0));
    assert_eq!(h.state().notified.len(), 0);
}

// RC-CHAT-46.2, RC-CHAT-46.4: notifications follow the latest transcript order, and a
// message removed between updates is never reported.
#[test]
fn a_refresh_orders_the_pending_notifications() {
    let mut tracker = ChatSeenTracker::new();
    let mut messages = history();
    assert_eq!(tracker.update(&messages, "me"), []);
    messages.push(message("b", Some("ana"), vec![text("Second")]));
    messages.push(message("gone", Some("ana"), vec![text("Withdrawn")]));
    messages.push(message("a", Some("bot"), vec![tool("t1"), text("First")]));
    assert_eq!(tracker.update(&messages, "me"), []);
    messages.remove(3);
    messages.swap(2, 3);
    let fresh = tracker.update(&messages, "me");
    let ids: Vec<_> = fresh.iter().map(|item| item.message_id.as_str()).collect();
    assert_eq!(ids, ["a", "a", "b"]);
    assert_eq!(tracker.count(&messages, "me"), count(2, 1));
    assert_eq!(fresh, tracker.unseen(&messages, "me"));
    assert_eq!(tracker.update(&messages, "me"), []);
}

// RC-CHAT-46.4: a tracker starts from a stored position or from nothing, and marks all seen.
#[test]
fn starts_from_a_stored_position() {
    let messages = history();
    let stored = mark_chat_seen(&messages, "m1", None);
    let mut tracker = ChatSeenTracker::starting_at(stored);
    assert_eq!(
        tracker.update(&messages, "me"),
        Vec::<ChatUnseenItem>::new()
    );
    assert_eq!(tracker.count(&messages, "me"), count(0, 0));
    let mut fresh = ChatSeenTracker::starting_at(None);
    assert_eq!(fresh.count(&messages, "me"), count(1, 0));
    fresh.mark_all_seen(&messages);
    assert_eq!(fresh.count(&messages, "me"), count(0, 0));
    let mut first = ChatSeenTracker::new();
    let _ = first.update(&messages, "me");
    assert_eq!(first.count(&messages, "me"), count(0, 0));
}
