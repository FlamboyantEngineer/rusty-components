//! Behaviour of the chat, driven by role and label as a user would.

use egui::accesskit::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    AttachmentData, AttachmentStatus, Chat, ChatConversation, ChatMessageData, ChatPart,
    ChatParticipant, ChatPreset, ChatQueuedMessage, ChatResponse, ChatStatus, ChatTextPart,
    ChatToolGroup, ChatToolGroupLabels, ChatToolKind, ComposerInsertions, ComposerShortcuts,
    InsertOutcome, MessageToken, PresenceStatus, Submission, TokenKind, ToolApproval, ToolCallData,
    ToolCallStatus,
};

use super::drawing::{rects, segments, texts};
use super::support::{
    Drive as _, assert_stable_state, names_of, page_of, primary, window, window_of,
};

/// 2026-03-02 10:05 UTC.
const NOW: f64 = 1_772_445_900.0;

#[derive(Default)]
struct Host {
    messages: Vec<ChatMessageData>,
    preset: ChatPreset,
    typing: Vec<String>,
    submission: Submission,
    events: Vec<String>,
    queued_edits: Vec<String>,
    title: Option<&'static str>,
    disclaimer: Option<&'static str>,
    queue: Vec<ChatQueuedMessage>,
    pending: bool,
    attachments: Vec<AttachmentData>,
    every_message: bool,
    header_buttons: bool,
    recent: Option<Vec<ChatConversation>>,
    header_identity: Option<bool>,
    conversation: &'static str,
    composer: bool,
    inserts: ComposerInsertions,
    outcomes: Vec<(u64, InsertOutcome)>,
    group_labels: bool,
    shortcuts: Option<ComposerShortcuts>,
    hint: bool,
    allows_empty: bool,
    group_gap: Option<f64>,
    hooks: bool,
    clipboard: Vec<rusty_components::ChatFile>,
    drafts: Vec<String>,
    selection: Option<std::ops::Range<usize>>,
    /// Whether the host holds each send and save until the test answers.
    slow: bool,
    /// Whether the chat leaves out the assistant's updates.
    hides_updates: bool,
}

pub(super) fn text(text: &str) -> ChatPart {
    ChatPart::Text(ChatTextPart {
        text: text.to_owned(),
        ..ChatTextPart::default()
    })
}

/// A tool call shown by itself.
fn call_part(call: ToolCallData) -> ChatPart {
    ChatPart::ToolCall(rusty_components::ChatToolCallPart {
        call,
        grouping: rusty_components::ToolGrouping::Standalone,
        default_expanded: None,
    })
}

fn message(id: &str, author: Option<&str>, at: &str, body: &str) -> ChatMessageData {
    ChatMessageData::new(id, author, at, vec![text(body)])
}

fn people() -> Vec<ChatParticipant> {
    vec![
        ChatParticipant::new("me", "Sam Rivera"),
        ChatParticipant::new("ana", "Ana Lopez").status(PresenceStatus::Active),
        ChatParticipant::new("ben", "Ben Okafor"),
        ChatParticipant::assistant("bot", "Trip planner"),
    ]
}

fn host(messages: Vec<ChatMessageData>, preset: ChatPreset) -> Host {
    Host {
        messages,
        preset,
        conversation: "c1",
        composer: true,
        ..Host::default()
    }
}

fn record(host: &mut Host, out: &ChatResponse) {
    for file in &out.pasted_files {
        host.events.push(format!("pasted {}", file.name));
    }
    if let Some(id) = &out.history_selected {
        host.events.push(format!("open {id}"));
    }
    if let Some(sent) = &out.sent {
        host.events.push(format!(
            "sent {} reply_to {}",
            sent.text,
            sent.reply_to.as_deref().unwrap_or("-")
        ));
        if !sent.attachments.is_empty() {
            let names: Vec<&str> = sent.attachments.iter().map(|a| a.name.as_str()).collect();
            host.events.push(format!("files {}", names.join(" ")));
        }
    }
    if let Some(id) = &out.attachment_removed {
        host.events.push(format!("removed file {id}"));
        host.attachments.retain(|a| &a.id != id);
    }
    if let Some(id) = &out.attachment_retried {
        host.events.push(format!("retried file {id}"));
    }
    if let Some((id, edit)) = &out.edited {
        host.events.push(format!("edited {id} {}", edit.text));
    }
    if let Some(link) = &out.clicked_link {
        host.events.push(format!("followed {link}"));
    }
    if let Some(edited) = &out.queued_edit_changed {
        let id = edited.as_deref().unwrap_or("-");
        host.queued_edits.push(id.to_owned());
    }
    if let Some(id) = &out.deleted {
        host.events.push(format!("deleted {id}"));
        host.messages.retain(|m| &m.id != id);
    }
    if let Some((id, change)) = &out.reacted {
        host.events
            .push(format!("reacted {} {id} {}", change.emoji, change.reacted));
    }
    if let Some(target) = &out.approved {
        host.events
            .push(format!("approved {} {}", target.message_id, target.part_id));
    }
    if let Some(id) = &out.retried {
        host.events.push(format!("retried {id}"));
    }
    if let Some(sent) = &out.sent_now {
        host.events.push(format!("sent now {}", sent.text));
    }
    if let Some(id) = &out.steered {
        host.events.push(format!("steered {id}"));
    }
    if let Some((queue, operation)) = &out.queue_change {
        host.events.push(format!("queue {operation:?}"));
        host.queue.clone_from(queue);
    }
    if let Some(on) = out.steers_while_pending_changed {
        host.events.push(format!("steers {on}"));
    }
    for (pressed, event) in [
        (out.settings_opened, "settings"),
        (out.history_opened, "history"),
        (out.new_chat, "new chat"),
    ] {
        if pressed {
            host.events.push(event.to_owned());
        }
    }
}

fn harness(host: Host) -> Harness<'static, Host> {
    harness_at(host, 1.0)
}

fn harness_at(host: Host, pixels_per_point: f32) -> Harness<'static, Host> {
    Harness::builder()
        .with_pixels_per_point(pixels_per_point)
        .with_size(egui::vec2(720.0, 640.0))
        .build_ui_state(
            |ui, host: &mut Host| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                let participants = people();
                let mut chat = Chat::new("chat", &host.messages, &participants, "me")
                    .conversation(host.conversation)
                    .preset(host.preset)
                    .typing(&host.typing)
                    .now(NOW)
                    .composer(host.composer)
                    .insertions(&mut host.inserts)
                    .placeholder("Write a message")
                    .submission(host.submission)
                    .replies(true)
                    .reacts(true)
                    .edits(true)
                    .deletes(true)
                    .retries(true)
                    .approvals(true, true, false)
                    .searchable(true)
                    .queue(&host.queue)
                    .accepts_files(true)
                    .attachments(&host.attachments)
                    .queue_changes(true)
                    .queue_steers(true)
                    .sends_now(true)
                    .show_send_options(true)
                    .pending(host.pending)
                    .virtualized(!host.every_message)
                    .settings_button(host.header_buttons)
                    .history_button(host.header_buttons)
                    .new_chat_button(host.header_buttons)
                    .updates(!host.hides_updates);
                if let Some(chats) = &host.recent {
                    chat = chat.history_menu(chats);
                }
                if let Some(show) = host.header_identity {
                    chat = chat.show_header_identity(show);
                }
                if let Some(title) = host.title {
                    chat = chat.title(title);
                }
                if let Some(disclaimer) = host.disclaimer {
                    chat = chat.disclaimer(disclaimer);
                }
                if host.group_labels {
                    chat = chat.tool_group_labels(&inspection);
                }
                if let Some(shortcuts) = host.shortcuts.clone() {
                    chat = chat.shortcuts(shortcuts);
                }
                if host.hint {
                    chat = chat.placeholder_with(|hint| {
                        let now = hint.send_now_shortcut.as_deref().unwrap_or("-");
                        format!("{} / now {now}", hint.text)
                    });
                }
                chat = chat.allows_empty_submit(host.allows_empty);
                if let Some(gap) = host.group_gap {
                    chat = chat.group_gap(gap);
                }
                if host.hooks {
                    chat = chat
                        .composer_input_id(egui::Id::NULL.with("chat-input"))
                        .clipboard_files(|| std::mem::take(&mut host.clipboard))
                        .on_composer_paste(|paste| {
                            if paste.text.contains("secret") {
                                rusty_components::PasteAnswer::Refuse
                            } else {
                                rusty_components::PasteAnswer::Plain
                            }
                        })
                        .composer_trigger(rusty_components::ComposerTrigger::new(
                            "places",
                            '%',
                            |_| {
                                rusty_components::TriggerAnswer::Ready(vec![
                                    rusty_components::ComposerSuggestion::new("foz", "Foz"),
                                ])
                            },
                        ));
                }
                let out = chat.show(ui);
                if let Some(draft) = &out.draft_changed {
                    host.drafts.push(draft.text.clone());
                }
                if let Some(range) = &out.composer_selection {
                    host.selection = Some(range.clone());
                }
                host.outcomes.extend(out.insertions.iter().copied());
                record(host, &out);
                if host.slow && (out.sent.is_some() || out.edited.is_some()) {
                    host.submission = Submission::Pending;
                }
            },
            host,
        )
}

/// A group that only searches inspects.
fn inspection(group: &ChatToolGroup) -> Option<ChatToolGroupLabels> {
    (group.kinds == [ChatToolKind::Search]).then(|| ChatToolGroupLabels {
        running: Some("Inspecting\u{2026}".to_owned()),
        complete: Some("Inspected".to_owned()),
        glyph_kind: None,
    })
}

fn conversation() -> Vec<ChatMessageData> {
    vec![
        message(
            "m1",
            Some("ana"),
            "2026-03-02T09:40:00Z",
            "Who brings the map?",
        ),
        message("m2", Some("me"), "2026-03-02T09:50:00Z", "I will bring it."),
    ]
}

#[test]
fn rc_chat_1_1_and_5_1_layout_and_header() {
    let mut host = host(conversation(), ChatPreset::Standard);
    host.title = Some("Saturday walk");
    host.disclaimer = Some("Messages are kept for a month.");
    host.typing = vec!["ben".to_owned(), "me".to_owned()];
    let mut harness = harness(host);
    harness.run_steps(4);
    harness.get_by_role_and_label(Role::Heading, "Saturday walk");
    harness.get_by_role_and_label(Role::Feed, "Saturday walk");
    assert_eq!(harness.query_all_by_role(Role::Article).count(), 2);
    // The typing line leaves the reader out; the header's copy is kept from assistive
    // technology.
    assert_eq!(
        harness
            .query_all_by_label_contains("Ben Okafor is typing")
            .count(),
        1
    );
    harness.get_by_label("Messages are kept for a month.");
    harness.get_by_role_and_label(Role::MultilineTextInput, "Message");
}

#[test]
fn rc_chat_5_4_header_buttons_in_order_and_reported() {
    let mut harness = harness(host(conversation(), ChatPreset::Assistant));
    harness.run_steps(4);
    for label in ["AI settings", "Chat history", "New chat"] {
        assert!(!harness.shows(Role::Button, label));
    }
    harness.state_mut().header_buttons = true;
    harness.run_steps(4);
    // Left to right: search, AI settings, history, New chat at the end.
    let lefts: Vec<f32> = [
        "Search this conversation",
        "AI settings",
        "Chat history",
        "New chat",
    ]
    .iter()
    .map(|label| harness.rect_of(Role::Button, label).min.x)
    .collect();
    assert!(lefts.windows(2).all(|pair| pair[0] < pair[1]), "{lefts:?}");
    for label in ["AI settings", "Chat history", "New chat"] {
        harness.click(Role::Button, label).run_steps(2);
    }
    assert_eq!(harness.state().events, ["settings", "history", "new chat"]);
}

fn open_history(harness: &mut Harness<'_, Host>) {
    harness.click(Role::Button, "Chat history").run_steps(8);
    // AccessKit reports the active descendant. Check the actual keyboard focus too.
    let search = harness.get_by_role_and_label(Role::SearchInput, "Search recent chats");
    assert_eq!(
        harness
            .ctx
            .memory(egui::Memory::focused)
            .map(|id| id.accesskit_id()),
        Some(search.accesskit_node().locate().0),
        "events {:?}",
        harness.state().events
    );
}

#[test]
fn rc_chat_5_5_only_the_open_menu_requests_recent_chats() {
    let calls = std::cell::Cell::new(0);
    let title = std::cell::Cell::new("Tickets");
    let recent = || {
        calls.set(calls.get() + 1);
        vec![ChatConversation::new("c2", title.get())]
    };
    let messages = conversation();
    let mut h = window_of(egui::vec2(720.0, 640.0), None, |ui, selected| {
        let out = Chat::new("chat", &messages, &people(), "me")
            .preset(ChatPreset::Assistant)
            .history_menu_with(&recent)
            .show(ui);
        if out.history_selected.is_some() {
            *selected = out.history_selected;
        }
    });
    h.run_steps(4);
    assert_eq!(calls.get(), 0);
    h.click(Role::Button, "Chat history").run_steps(8);
    h.get_by_role_and_label(Role::ListBoxOption, "Tickets");
    title.set("Train tickets");
    h.run_steps(3);
    h.click(Role::ListBoxOption, "Train tickets").run_steps(4);
    assert_eq!(h.state().as_deref(), Some("c2"));
    let after_selection = calls.get();
    h.run_steps(4);
    assert_eq!(calls.get(), after_selection);
}

#[test]
fn rc_chat_5_5_search_recent_chats_and_choose_by_id() {
    let mut host = host(conversation(), ChatPreset::Assistant);
    host.recent = Some(vec![
        ChatConversation::new("c1", "Packing list").time("2026-03-02T10:02:00Z"),
        ChatConversation::new("c2", "Café by the river").time("2026-03-01T14:05:00+02:00"),
        ChatConversation::new("c3", "Café on the square").time("2026-02-26T10:05:00Z"),
        ChatConversation::new("c4", "Tickets").time("2026-02-02T10:05:00Z"),
        ChatConversation::new("c5", "Budget").time("2026-01-30T10:05:00Z"),
        ChatConversation::new("c6", "Notes").time("unknown"),
    ]);
    let mut h = harness(host);
    h.run_steps(4);
    open_history(&mut h);
    for (title, age) in [
        ("Packing list", Some("3m")),
        ("Café by the river", Some("22h")),
        ("Café on the square", Some("4d")),
        ("Tickets", Some("4w")),
        ("Budget", Some("1mo")),
        ("Notes", None),
    ] {
        let item = h.get_by_role_and_label(Role::ListBoxOption, title);
        assert_eq!(item.accesskit_node().description().as_deref(), age);
        assert_eq!(
            item.accesskit_node().is_selected(),
            Some(title == "Packing list")
        );
    }
    h.get_by_role(Role::SearchInput).type_text("CAFE");
    h.run_steps(3);
    assert_eq!(h.query_all_by_role(Role::ListBoxOption).count(), 2);
    h.press(egui::Key::ArrowDown).run_steps(3);
    assert!(h.has_focus(Role::ListBoxOption, "Café on the square"));
    h.press(egui::Key::Enter).run_steps(4);
    assert!(h.query_by_role(Role::SearchInput).is_none());
    assert_eq!(h.state().events, ["history", "open c3"]);
    open_history(&mut h);
    h.click(Role::ListBoxOption, "Tickets").run_steps(4);
    assert!(h.query_by_role(Role::SearchInput).is_none());
    assert_eq!(
        h.state().events,
        ["history", "open c3", "history", "open c4"]
    );
}

#[test]
fn rc_chat_5_5_truncation_reserves_time_and_preserves_full_title() {
    const TITLE: &str = "Compare the train and ferry schedules for our return journey on Sunday";
    let mut host = host(conversation(), ChatPreset::Assistant);
    host.recent = Some(vec![
        ChatConversation::new("train", TITLE).time("2026-03-01T12:05:00Z"),
        ChatConversation::new("boat", "Ferry tickets").time("2026-02-26T10:05:00Z"),
    ]);
    let mut h = harness(host);
    h.run_steps(4);
    open_history(&mut h);
    h.get_by_role_and_label(Role::ListBoxOption, TITLE);
    let painted = |label: &str| {
        texts(&h.output().shapes)
            .find(|t| t.galley.job.text == label)
            .map_or_else(
                || panic!("missing {label}"),
                |t| {
                    (
                        egui::Rect::from_min_size(t.pos, t.galley.size()),
                        t.galley.elided,
                    )
                },
            )
    };
    let (title, cut) = painted(TITLE);
    let (time, _) = painted("22h");
    assert!(cut && title.right() < time.left());
    assert!((time.right() - painted("4d").0.right()).abs() < 1.0);
    h.get_by_role(Role::SearchInput).type_text("Sunday");
    h.run_steps(3);
    h.get_by_role_and_label(Role::ListBoxOption, TITLE);
    assert_eq!(h.query_all_by_role(Role::ListBoxOption).count(), 1);
}

fn trip_chats(numbers: impl Iterator<Item = u32>) -> Vec<ChatConversation> {
    numbers
        .map(|i| ChatConversation::new(i.to_string(), format!("Trip {i}")))
        .collect()
}

#[test]
fn rc_chat_5_5_enter_follows_the_highlighted_id_when_recent_chats_refresh() {
    for (updated, highlighted, chosen) in [
        (trip_chats((1..=40).rev()), "Trip 2", "open 2"),
        (trip_chats(3..=40), "Trip 3", "open 3"),
    ] {
        let mut host = host(conversation(), ChatPreset::Assistant);
        host.recent = Some(trip_chats(1..=40));
        let mut h = harness(host);
        h.run_steps(4);
        open_history(&mut h);
        h.press(egui::Key::ArrowDown).run_steps(3);
        assert!(h.has_focus(Role::ListBoxOption, "Trip 2"));
        h.state_mut().recent = Some(updated);
        h.run_steps(4);
        assert!(h.has_focus(Role::ListBoxOption, highlighted));
        h.press(egui::Key::Enter).run_steps(4);
        assert_eq!(h.state().events, ["history", chosen]);
    }
}

#[test]
fn rc_chat_5_5_history_empty_search_escape_and_scroll() {
    let mut host = host(conversation(), ChatPreset::Assistant);
    host.recent = Some(vec![]);
    let mut h = harness(host);
    h.run_steps(4);
    open_history(&mut h);
    h.get_by_label("No conversations yet");
    h.state_mut().recent = Some(trip_chats(1..=40));
    h.run_steps(3);
    h.get_by_role(Role::SearchInput).type_text("missing");
    h.run_steps(3);
    h.get_by_label("No matching conversations");
    h.press(egui::Key::Escape).run_steps(4);
    assert!(h.has_focus(Role::Button, "Chat history"));
    assert_eq!(h.state().events, ["history"]);
    open_history(&mut h);
    h.press(egui::Key::ArrowUp).run_steps(4);
    h.get_by_role_and_label(Role::ListBoxOption, "Trip 40");
    h.press(egui::Key::Enter).run_steps(4);
    assert_eq!(h.state().events, ["history", "history", "open 40"]);
}

// RC-CHAT-5.4: `/settings` reports `settings_opened` from the `/` list and the "+" menu.
#[test]
fn rc_chat_5_4_settings_command() {
    let mut host = host(conversation(), ChatPreset::Assistant);
    host.header_buttons = true;
    let mut harness = harness(host);
    harness.run_steps(4);
    let input = || (Role::MultilineTextInput, "Message");
    harness.click(input().0, input().1).run_steps(2);
    harness.type_in(input().0, input().1, "/sett").run_steps(2);
    harness.get_by_role_and_label(Role::ListBox, "Suggestions");
    harness.press(egui::Key::Enter).run_steps(3);
    assert_eq!(harness.state().events, ["settings"]);
    assert_eq!(
        harness.value_of(input().0, input().1).unwrap_or_default(),
        ""
    );
    harness.click(Role::Button, "Add and more").run_steps(2);
    harness.get_by_label_contains("/settings").click();
    harness.run_steps(2);
    assert_eq!(harness.state().events, ["settings", "settings"]);
    // Without the header's AI settings there is no `/settings`.
    harness.state_mut().header_buttons = false;
    harness.run_steps(2);
    harness.click(input().0, input().1).run_steps(2);
    harness.type_in(input().0, input().1, "/sett").run_steps(2);
    assert!(!harness.shows(Role::ListBox, "Suggestions"));
}

// RC-CHAT-1.6: the assistant preset's header shows no participants unless the host asks.
#[test]
fn rc_chat_1_6_assistant_header_without_identity() {
    let mut assistant = host(conversation(), ChatPreset::Assistant);
    assistant.title = Some("Walk");
    // Ana's message names her in both; the header's avatars add her (and Ben) only when shown.
    let count = |assistant: Host| {
        let mut harness = harness(assistant);
        harness.run_steps(4);
        harness.query_all_by_label_contains("Ben Okafor").count()
    };
    let mut shown = host(conversation(), ChatPreset::Assistant);
    shown.title = Some("Walk");
    shown.header_identity = Some(true);
    assert_eq!(count(assistant), 0);
    assert!(count(shown) >= 1);
}

// RC-CHAT-1.5: a reply's code block offers Apply only when the host takes code.
#[test]
fn rc_chat_1_5_no_apply_unless_asked() {
    let reply = message(
        "r1",
        Some("bot"),
        "2026-03-02T10:00:05Z",
        "Run this:\n\n```sh\nls -la\n```",
    );
    let mut harness = harness(host(vec![reply], ChatPreset::Assistant));
    harness.run_steps(4);
    harness.get_by_role_and_label(Role::Button, "Copy code");
    assert!(!harness.shows(Role::Button, "Apply"));
}

fn long_conversation() -> Vec<ChatMessageData> {
    (0..150)
        .map(|n| {
            message(
                &format!("m{n}"),
                Some(["ana", "me"][n % 2]),
                &format!("2026-03-02T09:{:02}:{:02}Z", n / 60, n % 60),
                &format!("Note {n}"),
            )
        })
        .collect()
}

// RC-CHAT-1.8: the transcript draws only the messages near the view unless told otherwise.
#[test]
fn rc_chat_1_8_virtualized_by_default() {
    let mut windowed = harness(host(long_conversation(), ChatPreset::Standard));
    windowed.run_steps(6);
    let drawn = windowed.query_all_by_role(Role::Article).count();
    assert!((2..50).contains(&drawn), "{drawn} messages drawn");

    let mut every = host(long_conversation(), ChatPreset::Standard);
    every.every_message = true;
    let mut full = harness(every);
    full.run_steps(6);
    assert_eq!(full.query_all_by_role(Role::Article).count(), 150);
}

#[test]
fn rc_chat_1_2_authors_states_and_retry() {
    let mut failed = message("m3", Some("me"), "2026-03-02T09:51:00Z", "Did it send?");
    failed.delivery = Some(rusty_components::ChatDelivery::Failed);
    let mut messages = conversation();
    messages.push(failed);
    let mut harness = harness(host(messages, ChatPreset::Standard));
    harness.run();
    harness
        .query_all_by_role(Role::Article)
        .find(|node| {
            node.accesskit_node()
                .label()
                .is_some_and(|label| label.starts_with("Ana Lopez"))
        })
        .expect("Ana's message is labelled by its author");
    harness.click(Role::Button, "Retry").run();
    assert_eq!(harness.state().events, ["retried m3"]);
}

#[test]
fn rc_chat_2_3_reply_quotes_and_ends_on_acceptance() {
    let mut harness = harness(host(conversation(), ChatPreset::Standard));
    harness.run();
    harness.get_by_label("Who brings the map?").hover();
    harness.run();
    harness.click(Role::Button, "Reply").run();
    harness.get_by_label("Replying to");
    harness.get_by_role_and_label(Role::Button, "Cancel reply");
    harness.click(Role::MultilineTextInput, "Message").run();
    harness
        .type_in(Role::MultilineTextInput, "Message", "Me too")
        .run();
    harness.press(egui::Key::Enter).run();
    assert_eq!(harness.state().events, ["sent Me too reply_to m1"]);
    // Accepted (the host reports nothing pending): the banner goes.
    harness.run();
    assert_eq!(harness.query_all_by_label("Replying to").count(), 0);
}

#[test]
fn rc_chat_2_3_reply_cancel_and_message_leaving() {
    let mut harness = harness(host(conversation(), ChatPreset::Standard));
    harness.run();
    harness.get_by_label("Who brings the map?").hover();
    harness.run();
    harness.click(Role::Button, "Reply").run();
    harness.click(Role::Button, "Cancel reply").run();
    assert_eq!(harness.query_all_by_label("Replying to").count(), 0);

    harness.get_by_label("Who brings the map?").hover();
    harness.run();
    harness.click(Role::Button, "Reply").run();
    harness.state_mut().messages[0].deleted = true;
    harness.run();
    assert_eq!(harness.query_all_by_label("Replying to").count(), 0);
}

#[test]
fn rc_chat_2_4_edit_with_up_and_save() {
    let mut harness = harness(host(conversation(), ChatPreset::Standard));
    harness.run();
    harness.click(Role::MultilineTextInput, "Message").run();
    harness.press(egui::Key::ArrowUp).run();
    harness.get_by_label("Editing your message");
    harness
        .type_in(Role::MultilineTextInput, "Message", " Twice.")
        .run();
    harness.click(Role::Button, "Save").run();
    assert_eq!(
        harness.state().events,
        ["edited m2 I will bring it. Twice."]
    );
    harness.run();
    assert_eq!(
        harness.query_all_by_label("Editing your message").count(),
        0
    );
}

#[test]
fn rc_chat_2_2_reactions_toggle_in_a_chat_between_people() {
    let mut messages = conversation();
    messages[0].reactions = vec![rusty_components::ChatReaction::by("\u{2764}", ["ana"])];
    let mut harness = harness(host(messages, ChatPreset::Standard));
    harness.run();
    harness
        .query_all_by_role(Role::Button)
        .find(|node| {
            node.accesskit_node()
                .label()
                .is_some_and(|label| label.starts_with('\u{2764}'))
        })
        .expect("the reaction chip")
        .click();
    harness.run();
    assert_eq!(harness.state().events, ["reacted \u{2764} m1 true"]);
}

#[test]
fn rc_chat_3_2_thinking_line_and_awaiting() {
    let question = message("q1", Some("me"), "2026-03-02T10:00:00Z", "Find a route.");
    let reply = ChatMessageData::streaming_reply("r1", "bot", "2026-03-02T10:00:05Z");
    let mut harness = harness(host(vec![question, reply], ChatPreset::Assistant));
    harness.run_steps(4);
    assert!(harness.query_all_by_label_contains("Thinking").count() >= 1);

    // A call waiting for approval clears the line, and Approve reaches the host.
    let mut call = ToolCallData::new("c1", "send_mail");
    call.status = ToolCallStatus::ApprovalRequested;
    call.approval = Some(ToolApproval::default());
    harness.state_mut().messages[1].parts = vec![call_part(call)];
    harness.run_steps(4);
    assert_eq!(harness.query_all_by_label_contains("Thinking").count(), 0);
    harness.click(Role::Button, "Approve").run_steps(4);
    assert_eq!(harness.state().events, ["approved r1 c1"]);
    assert_eq!(harness.state().messages[1].status, ChatStatus::Streaming);
}

#[test]
fn rc_chat_1_6_standard_preset_hides_assistant_parts() {
    let mut reply = message("r1", Some("bot"), "2026-03-02T10:00:05Z", "Done.");
    let call = ToolCallData::new("c1", "search_notes");
    reply.parts.insert(0, call_part(call));
    let mut harness = harness(host(vec![reply.clone()], ChatPreset::Standard));
    harness.run();
    assert_eq!(
        harness.query_all_by_label_contains("Search notes").count(),
        0
    );
    let mut harness = self::harness(host(vec![reply], ChatPreset::Assistant));
    harness.run();
    assert!(harness.query_all_by_label_contains("Search notes").count() >= 1);
}

#[test]
fn rc_chat_5_3_search_steps_through_matches() {
    let mut messages = conversation();
    messages.push(message(
        "m3",
        Some("ana"),
        "2026-03-02T09:55:00Z",
        "The MAP is in my bag.",
    ));
    let mut harness = harness(host(messages, ChatPreset::Standard));
    harness.run();
    harness
        .click(Role::Button, "Search this conversation")
        .run();
    // Opening the search moves focus into its box.
    assert!(harness.has_focus(Role::SearchInput, "Search this conversation"));
    harness
        .type_in(Role::SearchInput, "Search this conversation", "map")
        .run();
    // Two messages hold "map", whatever the case; the newest is current.
    harness.get_by_label_contains("2 of 2");
    harness.press(egui::Key::Enter).run();
    harness.get_by_label_contains("1 of 2");
    // Back from the first match is the last one, and back from that the one before it.
    for place in ["2 of 2", "1 of 2"] {
        harness
            .press_with(egui::Modifiers::SHIFT, egui::Key::Enter)
            .run();
        harness.get_by_label_contains(place);
    }
    harness.press(egui::Key::Escape).run();
    assert_eq!(
        harness
            .query_all_by_role_and_label(Role::SearchInput, "Search this conversation")
            .count(),
        0
    );
}

#[test]
fn rc_chat_5_3_search_selects_late_results_and_keeps_the_current_match() {
    let mut h = harness(host(conversation(), ChatPreset::Standard));
    h.run();
    h.click(Role::Button, "Search this conversation").run();
    h.type_in(Role::SearchInput, "Search this conversation", "train")
        .run();
    h.get_by_label_contains("No results");
    let update = |id, words| message(id, Some("ana"), "2026-03-02T09:55:00Z", words);
    h.state_mut().messages.extend([
        update("m3", "Which train?"),
        update("m4", "The first train."),
    ]);
    h.run_steps(4);
    h.get_by_label_contains("2 of 2");
    h.state_mut()
        .messages
        .push(update("m5", "Train leaves at six."));
    h.run_steps(4);
    h.get_by_label_contains("2 of 3");
    h.press(egui::Key::Enter).run();
    h.get_by_label_contains("3 of 3");
}

/// Each painted text holding `part` with the parts of it drawn on a mark.
fn marked_in(harness: &Harness<'_>, part: &str) -> Vec<Vec<String>> {
    texts(&harness.output().shapes)
        .filter(|shape| shape.galley.job.text.contains(part))
        .map(|shape| {
            let job = &shape.galley.job;
            job.sections
                .iter()
                .filter(|section| section.format.background != egui::Color32::TRANSPARENT)
                .filter(|section| {
                    // Inline code keeps its own surface; a mark tints it otherwise.
                    section.format.background != rusty_theme::Theme::of_ctx(&harness.ctx).surface()
                })
                .filter_map(|section| {
                    job.text
                        .get(section.byte_range.start.0..section.byte_range.end.0)
                })
                .map(str::to_owned)
                .collect()
        })
        .collect()
}

// RC-CHAT-5.3, RC-MARKDOWN-2.21, RC-TEXT-MATCH-2.5: the search marks the words themselves wherever
// a message shows them: prose, links, inline and fenced code, table cells, reference chips and code
// parts.
#[test]
fn rc_chat_5_3_search_marks_the_words_where_they_show() {
    let mut harness = window(egui::vec2(720.0, 640.0), |ui| {
        rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
        let markdown = message(
            "m1",
            Some("ana"),
            "2026-03-02T09:40:00Z",
            "See [the harbour map](https://example.com/map) at the `harbour-pass` gate.\n\n\
                 | Stop | Note |\n| --- | --- |\n| Harbour | Ferry |\n\n\
                 ```\nberth = harbour\n```",
        );
        let question = "Is TRIP-4 near the harbour?";
        let mut token = MessageToken::new(TokenKind::Reference, "trip-4", "TRIP-4");
        token.range = 3..9;
        let mut plain = message("m2", Some("me"), "2026-03-02T09:41:00Z", "");
        plain.parts = vec![ChatPart::Text(ChatTextPart {
            text: question.to_owned(),
            tokens: vec![token],
            format: Some(rusty_components::ChatTextFormat::Plain),
            ..ChatTextPart::default()
        })];
        let mut code = message("m3", Some("ana"), "2026-03-02T09:42:00Z", "");
        code.parts = vec![ChatPart::Code(rusty_components::ChatCodePart {
            code: "stop = \"harbour\"".to_owned(),
            ..rusty_components::ChatCodePart::default()
        })];
        let messages = [markdown, plain, code];
        let participants = people();
        let lookup = |_: &rusty_components::MessageReferenceData| {
            Some(rusty_components::MessageReferencePresentation {
                name: Some("Harbour walk".to_owned()),
                ..rusty_components::MessageReferencePresentation::default()
            })
        };
        let _ = Chat::new("chat", &messages, &participants, "me")
            .now(NOW)
            .searchable(true)
            .references(&lookup)
            .show(ui);
    });
    harness.run_steps(4);
    assert_eq!(marked_in(&harness, "harbour map"), [Vec::<String>::new()]);
    harness
        .click(Role::Button, "Search this conversation")
        .run();
    harness
        .type_in(Role::SearchInput, "Search this conversation", "harbour")
        .run_steps(4);
    harness.get_by_label_contains("3 of 3");
    assert_eq!(
        marked_in(&harness, "harbour map"),
        [vec!["harbour".to_owned(), "harbour".to_owned()]],
        "the link and the inline code"
    );
    assert!(
        marked_in(&harness, "Harbour").contains(&vec!["Harbour".to_owned()]),
        "the table cell"
    );
    assert_eq!(
        marked_in(&harness, "berth ="),
        [vec!["harbour".to_owned()]],
        "the fenced code"
    );
    assert_eq!(
        marked_in(&harness, "Harbour walk"),
        [vec!["Harbour".to_owned(), "harbour".to_owned()]],
        "the chip's name and the words after it"
    );
    assert!(
        marked_in(&harness, "stop =")
            .concat()
            .contains(&"harbour".to_owned()),
        "the code part"
    );
}

fn queued() -> Vec<ChatQueuedMessage> {
    vec![
        ChatQueuedMessage::new("q1", "First follow-up"),
        ChatQueuedMessage::new("q2", "Second follow-up"),
    ]
}

/// A running assistant chat with the messages of [`queued`].
fn with_queue() -> Harness<'static, Host> {
    let mut host = host(conversation(), ChatPreset::Assistant);
    host.queue = queued();
    host.pending = true;
    let mut harness = harness(host);
    harness.run_steps(4);
    harness
}

#[test]
fn rc_chat_4_5_queue_steer_remove_and_reorder() {
    let mut harness = with_queue();
    harness.get_by_role_and_label(Role::List, "2 queued messages");
    harness
        .click(Role::Button, "Steer with queued message 2")
        .run_steps(2);
    harness
        .click(Role::Button, "Actions for queued message 1")
        .run_steps(2);
    harness.click_label("Move down").run_steps(2);
    harness
        .click(Role::Button, "Remove queued message 1")
        .run_steps(2);
    assert_eq!(
        harness.state().events,
        [
            "steered q2",
            "queue Reorder { ids: [\"q2\", \"q1\"] }",
            "queue Remove { id: \"q2\" }",
        ]
    );
    assert_eq!(harness.state().queue.len(), 1);
}

// RC-CHAT-4.14: a queued message waiting to steer shows its Steer button busy, which refuses
// presses, while its other buttons still work.
#[test]
fn rc_chat_4_14_a_waiting_steer_shows_a_busy_steer_button() {
    let mut host = host(conversation(), ChatPreset::Assistant);
    host.queue = queued();
    host.queue[0].steer = true;
    host.pending = true;
    let mut harness = harness(host);
    harness.run_steps(4);
    let waiting = harness.get_by_role_and_label(Role::Button, "Steer with queued message 1");
    assert!(
        waiting.accesskit_node().is_busy(),
        "the waiting steer is busy"
    );
    let other = harness.get_by_role_and_label(Role::Button, "Steer with queued message 2");
    assert!(!other.accesskit_node().is_busy(), "the other steer is not");
    harness
        .click(Role::Button, "Steer with queued message 1")
        .run_steps(2);
    harness
        .click(Role::Button, "Remove queued message 1")
        .run_steps(2);
    assert_eq!(harness.state().events, ["queue Remove { id: \"q1\" }"]);
}

// RC-CHAT-4.5: the count names the list but is not drawn as a label of its own.
#[test]
fn rc_chat_4_5_queue_count_names_the_list_only() {
    let harness = with_queue();
    harness.get_by_role_and_label(Role::List, "2 queued messages");
    assert_eq!(harness.query_all_by_label("2 queued messages").count(), 1);
}

// RC-CHAT-4.5, RC-CHAT-4.13: beside the handles, a pointer press reaches each row's buttons.
#[test]
fn rc_chat_4_5_queue_buttons_take_pointer_presses() {
    let mut harness = with_queue();
    let at = harness
        .get_by_role_and_label(Role::Button, "Remove queued message 2")
        .rect()
        .center();
    harness.event(egui::Event::PointerMoved(at));
    harness.run_steps(2);
    super::support::press_at(&mut harness, at, true);
    super::support::press_at(&mut harness, at, false);
    harness.run_steps(2);
    assert_eq!(harness.state().events, ["queue Remove { id: \"q2\" }"]);
}

// RC-CHAT-4.13: two chats side by side whose queues hold messages of the same ids each keep
// their own rows, and a press on the second one's button reaches it.
#[test]
fn rc_chat_4_13_two_queues_with_the_same_ids() {
    let mut harness = window_of(
        egui::vec2(720.0, 800.0),
        Vec::new(),
        |ui, removed: &mut Vec<String>| {
            rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
            let participants = people();
            let messages = conversation();
            let queue = queued();
            for name in ["first", "second"] {
                let out = Chat::new(name, &messages, &participants, "me")
                    .preset(ChatPreset::Assistant)
                    .now(NOW)
                    .height(360.0)
                    .composer(true)
                    .pending(true)
                    .queue(&queue)
                    .queue_changes(true)
                    .show(ui);
                if let Some((_, operation)) = out.queue_change {
                    removed.push(format!("{name} {operation:?}"));
                }
            }
        },
    );
    harness.run_steps(4);
    let buttons: Vec<_> = harness
        .query_all_by_role_and_label(Role::Button, "Remove queued message 1")
        .map(|node| node.rect().center())
        .collect();
    let Some(&at) = buttons.get(1) else {
        panic!("each chat lists its queue: {buttons:?}");
    };
    harness.event(egui::Event::PointerMoved(at));
    harness.run_steps(2);
    super::support::press_at(&mut harness, at, true);
    super::support::press_at(&mut harness, at, false);
    harness.run_steps(2);
    assert_eq!(*harness.state(), ["second Remove { id: \"q1\" }"]);
}

// RC-CHAT-4.13: Alt with an arrow on a queued row's handle moves it, and the focus follows it.
#[test]
fn rc_chat_4_13_alt_arrows_move_a_queued_message() {
    let mut harness = with_queue();
    harness.focus_label("Reorder queued message 1").run_steps(2);
    harness
        .press_with(egui::Modifiers::ALT, egui::Key::ArrowDown)
        .run_steps(3);
    assert_eq!(
        harness.state().events,
        ["queue Reorder { ids: [\"q2\", \"q1\"] }"]
    );
    assert!(harness.has_focus(Role::Button, "Reorder queued message 2"));
    // At the end of the queue, Alt+ArrowDown moves nothing.
    harness
        .press_with(egui::Modifiers::ALT, egui::Key::ArrowDown)
        .run_steps(3);
    assert_eq!(harness.state().events.len(), 1);
}

// RC-CHAT-4.13: dragging a queued row's handle past the next row drops it after that row.
#[test]
fn rc_chat_4_13_drag_a_queued_message_by_its_handle() {
    let mut harness = with_queue();
    let from = harness
        .get_by_role_and_label(Role::Button, "Reorder queued message 1")
        .rect()
        .center();
    let below = harness
        .get_by_role_and_label(Role::Button, "Reorder queued message 2")
        .rect()
        .center();
    let to = egui::pos2(from.x, below.y + 2.0);
    super::support::drag(&mut harness, from, to, 6);
    harness.run_steps(3);
    assert_eq!(
        harness.state().events,
        ["queue Reorder { ids: [\"q2\", \"q1\"] }"]
    );
}

#[test]
fn rc_chat_4_5_edit_a_queued_message() {
    let mut harness = with_queue();
    click_composer(&mut harness);
    // Up edits the newest queued message first.
    harness.press(egui::Key::ArrowUp).run_steps(2);
    harness.get_by_label("Editing a queued message");
    harness
        .type_in(Role::MultilineTextInput, "Message", " again")
        .run_steps(2);
    harness.click(Role::Button, "Save").run_steps(2);
    assert_eq!(
        harness.state().events,
        [
            "queue Edit { id: \"q2\", text: \"Second follow-up again\", tokens: [], attachments: [] }"
        ]
    );
    assert_eq!(harness.state().queue[1].text, "Second follow-up again");
}

#[test]
fn rc_chat_4_7_steering_sends_now_while_a_reply_runs() {
    let mut host = host(conversation(), ChatPreset::Assistant);
    host.pending = true;
    let mut harness = harness(host);
    harness.run_steps(4);
    click_composer(&mut harness);
    harness.type_in(Role::MultilineTextInput, "Message", "Queue me");
    harness.press(egui::Key::Enter).run_steps(2);
    assert_eq!(harness.state().events, ["sent Queue me reply_to -"]);
    // Turn steering on in the "+" menu: the next message goes now.
    harness.click(Role::Button, "Add and more").run_steps(2);
    harness.get_by_label_contains("Steer automatically").click();
    harness.run_steps(2);
    click_composer(&mut harness);
    harness.type_in(Role::MultilineTextInput, "Message", "Steer me");
    harness.press(egui::Key::Enter).run_steps(2);
    assert_eq!(
        harness.state().events,
        [
            "sent Queue me reply_to -",
            "steers true",
            "sent now Steer me"
        ]
    );
}

#[test]
fn rc_chat_4_6_progress_line_after_the_delay() {
    let mut harness = harness(host(conversation(), ChatPreset::Standard));
    harness.run();
    harness.click(Role::MultilineTextInput, "Message").run();
    harness.type_in(Role::MultilineTextInput, "Message", "Hello");
    harness.key_press(egui::Key::Enter);
    // The host takes the message and reports it pending on the next frame.
    harness.state_mut().submission = Submission::Pending;
    harness.step();
    assert_eq!(
        harness
            .query_all_by_role_and_label(Role::Status, "Sending\u{2026}")
            .count(),
        0
    );
    harness.run_steps(4);
    harness.get_by_role_and_label(Role::Status, "Sending\u{2026}");
    harness.state_mut().submission = Submission::Idle;
    harness.run_steps(2);
    assert_eq!(
        harness
            .query_all_by_role_and_label(Role::Status, "Sending\u{2026}")
            .count(),
        0
    );
}

fn files() -> Vec<AttachmentData> {
    let mut failed = AttachmentData::new("f2", "notes.txt", "text/plain");
    failed.error = Some("Upload failed".to_owned());
    let mut uploading = AttachmentData::new("f3", "map.pdf", "application/pdf");
    uploading.status = Some(AttachmentStatus::Uploading);
    vec![
        AttachmentData::new("f1", "route.txt", "text/plain"),
        failed,
        uploading,
    ]
}

// RC-CHAT-4.8: the composer lists the host's files with Remove and Retry; an uploaded file sends
// a message without text and goes with it, while the others stay.
#[test]
fn rc_chat_4_8_composer_files() {
    let mut host = host(conversation(), ChatPreset::Standard);
    host.attachments = files();
    let mut harness = harness(host);
    harness.run_steps(4);
    assert!(harness.query_all_by_label_contains("route.txt").count() >= 1);
    harness.click(Role::Button, "Retry").run_steps(2);
    click_composer(&mut harness);
    harness.press(egui::Key::Enter).run_steps(2);
    assert_eq!(
        harness.state().events,
        ["retried file f2", "sent  reply_to -", "files route.txt"]
    );
}

// RC-CHAT-4.8: removing a file reports it; without an uploaded file, a blank message stays.
#[test]
fn rc_chat_4_8_remove_a_file() {
    let mut host = host(conversation(), ChatPreset::Standard);
    host.attachments = vec![files().remove(2)];
    let mut harness = harness(host);
    harness.run_steps(4);
    click_composer(&mut harness);
    harness.press(egui::Key::Enter).run_steps(2);
    assert_eq!(harness.state().events, Vec::<String>::new());
    harness.get_by_label_contains("Remove map.pdf").click();
    harness.run_steps(2);
    assert_eq!(harness.state().events, ["removed file f3"]);
    assert_eq!(harness.query_all_by_label_contains("map.pdf").count(), 0);
}

// RC-CHAT-4.8: editing a queued message shows its files; a removal waits for Save.
#[test]
fn rc_chat_4_8_queued_files() {
    let mut host = host(conversation(), ChatPreset::Assistant);
    let mut queue = queued();
    queue[1].attachments = vec![
        AttachmentData::new("a1", "route.txt", "text/plain"),
        AttachmentData::new("a2", "notes.txt", "text/plain"),
    ];
    host.queue = queue;
    host.pending = true;
    let mut harness = harness(host);
    harness.run_steps(4);
    click_composer(&mut harness);
    harness.key_press(egui::Key::ArrowUp);
    // The composer grows by the files; the chat settles its heights over a few frames.
    harness.run_steps(6);
    harness.get_by_label("Editing a queued message");
    harness.get_by_label_contains("Remove notes.txt").click();
    harness.run_steps(2);
    // The removal waits for Save: the host hears nothing yet.
    assert_eq!(harness.state().events, Vec::<String>::new());
    assert_eq!(
        harness
            .query_all_by_label_contains("Remove notes.txt")
            .count(),
        0
    );
    harness.click(Role::Button, "Save").run_steps(2);
    let saved = &harness.state().queue[1];
    assert_eq!(saved.attachments.len(), 1);
    assert_eq!(saved.attachments[0].id, "a1");
}

fn mentions() -> [MessageToken; 2] {
    [
        MessageToken::new(TokenKind::Mention, "ana", "Ana Lopez"),
        MessageToken::new(TokenKind::Mention, "sheet-c4", "sheet:C4").without_trigger(),
    ]
}

// RC-CHAT-4.9: mentions from outside the chat go into the shown conversation's draft at the
// caret, keeping the reply and the composer's files, and are sent with their tokens.
#[test]
fn rc_chat_4_9_insertions_keep_the_reply_and_files() {
    let mut state = host(conversation(), ChatPreset::Standard);
    state.attachments = vec![AttachmentData::new("f1", "notes.txt", "text/plain")];
    let mut harness = harness(state);
    harness.run();
    harness.get_by_label("Who brings the map?").hover();
    harness.run();
    harness.click(Role::Button, "Reply").run();
    harness.click(Role::MultilineTextInput, "Message").run();
    harness
        .type_in(Role::MultilineTextInput, "Message", "Ask")
        .run();
    harness.state_mut().inserts.push(Some("c1"), mentions());
    harness.run();
    assert_eq!(harness.state().outcomes, [(0, InsertOutcome::Inserted)]);
    harness.get_by_label("Replying to");
    assert!(harness.query_all_by_label_contains("notes.txt").count() > 0);
    assert!(harness.has_focus(Role::MultilineTextInput, "Message"));
    harness.press(egui::Key::Enter).run();
    assert_eq!(
        harness.state().events[0],
        "sent Ask @Ana Lopez sheet:C4  reply_to m1"
    );
    assert_eq!(harness.state().events[1], "files notes.txt");
}

// RC-CHAT-4.9: a request for another conversation, or to a chat without a composer, changes
// nothing.
#[test]
fn rc_chat_4_9_insertions_refused_elsewhere() {
    let mut harness = harness(host(conversation(), ChatPreset::Standard));
    harness.run();
    harness.state_mut().inserts.push(Some("c2"), mentions());
    harness.run();
    harness.state_mut().conversation = "c2";
    harness.run();
    harness.state_mut().composer = false;
    harness.state_mut().inserts.push(Some("c2"), mentions());
    harness.run();
    assert_eq!(
        harness.state().outcomes,
        [
            (0, InsertOutcome::OtherConversation),
            (1, InsertOutcome::Unavailable)
        ]
    );
    harness.state_mut().composer = true;
    harness.run();
    assert_eq!(
        harness
            .value_of(Role::MultilineTextInput, "Message")
            .unwrap_or_default(),
        ""
    );
}

// RC-CHAT-3.2, RC-CHAT-PARTS-5.4: an assistant chat labels its inspection group with the host's
// labels, and a running group at the reply's end shows no second status line, even with a status
// text.
#[test]
fn rc_chat_3_2_a_running_group_carries_the_status() {
    let question = message("q1", Some("me"), "2026-03-02T10:00:00Z", "Find the ferry.");
    let mut reply = ChatMessageData::streaming_reply("r1", "bot", "2026-03-02T10:00:05Z");
    reply.status_text = Some("Looking around\u{2026}".to_owned());
    let mut search = ToolCallData::new("c1", "search_notes");
    search.kind = ChatToolKind::Search;
    search.status = ToolCallStatus::Running;
    reply.parts = vec![
        text("Let me check."),
        ChatPart::ToolCall(rusty_components::ChatToolCallPart {
            call: search,
            grouping: rusty_components::ToolGrouping::Auto,
            default_expanded: None,
        }),
    ];
    let mut host = host(vec![question, reply], ChatPreset::Assistant);
    host.group_labels = true;
    let mut harness = harness(host);
    harness.run_steps(4);
    harness.get_by_role_and_label(Role::Button, "Inspecting\u{2026}");
    assert_eq!(
        harness
            .query_all_by_label_contains("Looking around")
            .count(),
        0
    );
    // A reply that has text last again shows its status text.
    harness.state_mut().messages[1]
        .parts
        .push(text("Found it."));
    harness.run_steps(4);
    assert!(
        harness
            .query_all_by_label_contains("Looking around")
            .count()
            >= 1
    );
    // Once the run ends, the group reads "Inspected".
    let reply = &mut harness.state_mut().messages[1];
    reply.status = ChatStatus::Complete;
    reply.status_text = None;
    if let ChatPart::ToolCall(call) = &mut reply.parts[1] {
        call.call.status = ToolCallStatus::Succeeded;
    }
    harness.run_steps(4);
    harness.get_by_role_and_label(Role::Button, "Inspected");
}

#[test]
fn rc_chat_4_2_up_recalls_the_readers_messages_in_an_assistant_chat() {
    let messages = vec![
        message("m1", Some("me"), "2026-03-02T09:40:00Z", "Plan a walk."),
        message("m2", Some("bot"), "2026-03-02T09:41:00Z", "Here is a plan."),
        message("m3", Some("me"), "2026-03-02T09:50:00Z", "Make it shorter."),
    ];
    // Without the host's history, Up recalls the reader's own messages, newest first.
    let mut harness = harness(host(messages, ChatPreset::Assistant));
    harness.run_steps(4);
    click_composer(&mut harness);
    harness.press(egui::Key::ArrowUp).run_steps(2);
    harness.press(egui::Key::ArrowUp).run_steps(2);
    harness.press(egui::Key::Enter).run_steps(2);
    assert_eq!(harness.state().events, ["sent Plan a walk. reply_to -"]);
}

#[test]
fn rc_chat_4_2_prompts_join_text_parts_with_their_pills() {
    let mention = MessageToken {
        range: 0..4,
        kind: TokenKind::Mention,
        id: "ana".to_owned(),
        label: "Ana".to_owned(),
        bare: false,
        trigger: None,
    };
    let mut first = message("m1", Some("me"), "2026-03-02T09:40:00Z", "Hi.");
    first.parts.push(ChatPart::Text(ChatTextPart {
        text: "@Ana look".to_owned(),
        tokens: vec![mention],
        ..ChatTextPart::default()
    }));
    let mut deleted = message("m2", Some("me"), "2026-03-02T09:41:00Z", "Gone.");
    deleted.deleted = true;
    let other = message("m3", Some("ana"), "2026-03-02T09:42:00Z", "Not mine.");
    let prompts = rusty_components::chat_prompts(&[first, deleted, other], "me");
    assert_eq!(prompts.len(), 1);
    assert_eq!(prompts[0].text, "Hi.\n\n@Ana look");
    assert_eq!(prompts[0].tokens[0].range, 5..9);
    assert_eq!(prompts[0].tokens[0].label, "Ana");
}

fn placeholder(harness: &Harness<'_, Host>) -> String {
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Message")
        .accesskit_node()
        .placeholder()
        .unwrap_or_default()
        .to_owned()
}

#[test]
fn rc_chat_4_10_placeholder_names_the_send_keys() {
    let mut host = host(conversation(), ChatPreset::Assistant);
    host.hint = true;
    let mut harness = harness(host);
    harness.run_steps(4);
    assert_eq!(placeholder(&harness), "Enter to send / now Ctrl+Enter");
    harness.state_mut().pending = true;
    harness.run_steps(2);
    assert_eq!(placeholder(&harness), "Enter to queue / now Ctrl+Enter");
}

#[test]
fn rc_chat_4_10_host_shortcuts() {
    let command_enter = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::Enter);
    let mut host = host(conversation(), ChatPreset::Assistant);
    host.hint = true;
    host.shortcuts = Some(ComposerShortcuts {
        send: vec![command_enter],
        queue: vec![command_enter],
        send_now: vec![egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
            egui::Key::Enter,
        )],
    });
    let mut harness = harness(host);
    harness.run_steps(4);
    assert_eq!(
        placeholder(&harness),
        "Ctrl+Enter to send / now Ctrl+Shift+Enter"
    );
    click_composer(&mut harness);
    harness.type_in(Role::MultilineTextInput, "Message", "Hello");
    // Enter breaks the line; Ctrl+Enter sends.
    harness.press(egui::Key::Enter).run_steps(2);
    assert_eq!(harness.state().events.len(), 0);
    harness
        .press_with(egui::Modifiers::COMMAND, egui::Key::Enter)
        .run_steps(2);
    assert_eq!(harness.state().events, ["sent Hello\n reply_to -"]);
}

#[test]
fn rc_chat_4_10_blank_messages_when_the_host_allows() {
    let mut host = host(conversation(), ChatPreset::Assistant);
    host.allows_empty = true;
    let mut harness = harness(host);
    harness.run_steps(4);
    click_composer(&mut harness);
    harness.press(egui::Key::Enter).run_steps(2);
    assert_eq!(harness.state().events, ["sent  reply_to -"]);
}

#[test]
fn rc_chat_1_9_group_gap_splits_bursts() {
    let burst = vec![
        message("b1", Some("ana"), "2026-03-02T10:00:00Z", "Leaving now"),
        message("b2", Some("ana"), "2026-03-02T10:03:00Z", "On the bridge"),
    ];
    let names = |gap: Option<f64>| {
        let mut host = host(burst.clone(), ChatPreset::Standard);
        host.group_gap = gap;
        host.every_message = true;
        let mut harness = harness(host);
        harness.run_steps(4);
        harness.query_all_by_label("Ana Lopez").count()
    };
    let grouped = names(None);
    // A one-minute gap splits the three-minute pause: Ana's name leads each message.
    assert_eq!(names(Some(60.0)), grouped + 1);
}

#[test]
fn rc_chat_4_12_file_lists_take_precedence_over_their_text_preview() {
    let mut host = host(conversation(), ChatPreset::Standard);
    host.hooks = true;
    host.clipboard = vec![
        rusty_components::ChatFile::new("walk.pdf"),
        rusty_components::ChatFile::new("map.svg"),
    ];
    let mut harness = harness(host);
    harness.run_steps(3);
    click_composer(&mut harness);
    harness.event(egui::Event::Paste("walk.pdf\nmap.svg".to_owned()));
    harness.run_steps(2);
    assert_eq!(
        harness.state().events,
        ["pasted walk.pdf", "pasted map.svg"]
    );
    assert_eq!(harness.state().drafts, [""]);
    harness.event(egui::Event::Paste("a secret".to_owned()));
    harness.event(egui::Event::Paste("a plain path.txt".to_owned()));
    harness.run_steps(2);
    assert_eq!(
        harness.state().drafts.last().map(String::as_str),
        Some("a plain path.txt")
    );
}

#[test]
fn rc_chat_4_11_composer_hooks_and_draft_changes() {
    let mut host = host(conversation(), ChatPreset::Standard);
    host.hooks = true;
    let mut harness = harness(host);
    harness.run_steps(4);
    // The draft is reported when the conversation loads.
    assert_eq!(harness.state().drafts, [""]);
    harness.run_steps(1);
    harness
        .ctx
        .memory_mut(|m| m.request_focus(egui::Id::NULL.with("chat-input")));
    harness.run_steps(2);
    harness.event(egui::Event::Paste("my secret".to_owned()));
    harness.run_steps(2);
    harness.event(egui::Event::Paste("Meet in ".to_owned()));
    harness.run_steps(2);
    harness
        .type_in(Role::MultilineTextInput, "Message", "%f")
        .run_steps(2);
    harness.press(egui::Key::Enter).run_steps(3);
    assert_eq!(
        harness.state().drafts.last().map(String::as_str),
        Some("Meet in %Foz ")
    );
    assert!(!harness.state().drafts.iter().any(|d| d.contains("secret")));
    assert_eq!(harness.state().selection, Some(13..13));
}

#[test]
fn rc_chat_1_10_reference_chips_from_the_hosts_lookup() {
    let mut harness = window(egui::vec2(720.0, 640.0), |ui| {
        rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
        let text = "Please review NOTE-9 first";
        let mut token = MessageToken::new(TokenKind::Reference, "note-9", "NOTE-9");
        token.range = 14..20;
        let mut first = message("m1", Some("me"), "2026-03-02T09:40:00Z", "");
        first.parts = vec![ChatPart::Text(ChatTextPart {
            text: text.to_owned(),
            tokens: vec![token],
            ..ChatTextPart::default()
        })];
        let messages = [first];
        let participants = people();
        let lookup = |reference: &rusty_components::MessageReferenceData| {
            (reference.id == "note-9").then(|| rusty_components::MessageReferencePresentation {
                name: Some("Packing list".to_owned()),
                links: vec![rusty_components::MessageReferenceLink::new(
                    "Open in notes",
                    rusty_components::Glyph::Star,
                    "#note-9",
                )],
                ..rusty_components::MessageReferencePresentation::default()
            })
        };
        let _ = Chat::new("chat", &messages, &participants, "me")
            .now(NOW)
            .references(&lookup)
            .show(ui);
    });
    harness.run_steps(4);
    harness.get_by_role_and_label(Role::Link, "Open in notes");
}

#[test]
fn rc_chat_1_11_faded_delivery_and_embedded_transcript() {
    let shown = |fade: bool| {
        let mut harness = window(egui::vec2(720.0, 640.0), move |ui| {
            rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
            let mut sending = message("m1", Some("me"), "2026-03-02T09:40:00Z", "On my way");
            sending.delivery = Some(rusty_components::ChatDelivery::Sending);
            let messages = [sending];
            let participants = people();
            let delivery = if fade {
                rusty_components::DeliveryPresentation::Fade
            } else {
                rusty_components::DeliveryPresentation::Label
            };
            let _ = Chat::new("chat", &messages, &participants, "me")
                .now(NOW)
                .presentation(rusty_components::TranscriptPresentation::Framed)
                .delivery_presentation(delivery)
                .show(ui);
        });
        harness.run_steps(4);
        harness.query_all_by_label("Sending").count()
    };
    // The label shows the words; a faded message keeps them only in its name.
    assert_eq!(shown(false), 1);
    assert_eq!(shown(true), 0);
}

/// An assistant conversation of `count` turns, with motion on and frames 1/60 s apart, its last
/// reply streaming while the host reports it pending.
fn replying_assistant(count: usize) -> Harness<'static, Host> {
    let mut messages: Vec<ChatMessageData> = (0..count)
        .map(|n| {
            message(
                &format!("m{n}"),
                Some(["me", "bot"][n % 2]),
                &format!("2026-03-02T09:{:02}:00Z", n % 60),
                &format!("Note {n}"),
            )
        })
        .collect();
    if let Some(last) = messages.last_mut() {
        last.status = ChatStatus::Streaming;
    }
    let mut host = host(messages, ChatPreset::Assistant);
    host.pending = true;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(720.0, 640.0))
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(
            |ui, host: &mut Host| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                let participants = people();
                let _ = Chat::new("chat", &host.messages, &participants, "me")
                    .preset(host.preset)
                    .now(NOW)
                    .placeholder("Write a message")
                    .pending(host.pending)
                    .show(ui);
            },
            host,
        );
    harness
        .ctx
        .all_styles_mut(|style| style.animation_time = 1.0 / 12.0);
    harness.run_steps(8);
    harness
}

/// The reader sends `text` after the running reply ends with `status`.
fn send_after(harness: &mut Harness<'_, Host>, status: ChatStatus, text: &str) {
    let host = harness.state_mut();
    if let Some(last) = host.messages.last_mut() {
        last.status = status;
    }
    host.messages
        .push(message("sent", Some("me"), "2026-03-02T10:00:00Z", text));
    harness.run_steps(45);
}

// RC-CHAT-1.3, RC-CHAT-TRANSCRIPT-1.5: Chat tells the transcript a reply runs while the host
// reports it pending, so a message that stops it (a steer) stays at the bottom, while one sent
// after the reply completed glides to the top.
#[test]
fn rc_chat_1_3_a_steer_does_not_glide() {
    let mut steer = replying_assistant(20);
    send_after(&mut steer, ChatStatus::Cancelled, "Change of plan");
    let steered = steer.get_by_label_contains("Change of plan").rect().min.y;

    let mut turn = replying_assistant(20);
    send_after(&mut turn, ChatStatus::Complete, "Change of plan");
    let glided = turn.get_by_label_contains("Change of plan").rect().min.y;
    assert!(steered > glided + 150.0, "{steered} {glided}");
}

// RC-CHAT-5.5, RC-OVERLAY-1.1: placed from its last drawn size at a fractional scale, the panel
// moved by a pixel on every pass, so each caret blink shifted the rows and their truncation.
#[test]
fn rc_chat_5_5_history_stays_put_at_a_fractional_scale() {
    const TITLE: &str = "Compare the train and ferry schedules for our return journey on Sunday";
    let mut host = host(conversation(), ChatPreset::Assistant);
    host.recent = Some(vec![
        ChatConversation::new("train", TITLE).time("2026-03-01T12:05:00Z"),
        ChatConversation::new("boat", "Ferry tickets").time("2026-02-26T10:05:00Z"),
    ]);
    let mut h = harness_at(host, 1.25);
    h.run_steps(4);
    open_history(&mut h);
    let place = |h: &Harness<'_, Host>| {
        (
            h.rect_of(Role::ListBoxOption, TITLE),
            h.get_by_role(Role::SearchInput).rect(),
        )
    };
    let first = place(&h);
    for _ in 0..6 {
        h.step();
        assert_eq!(place(&h), first);
    }
}

const INPUT: &str = "Message";

fn value(harness: &Harness<'_, Host>) -> String {
    harness
        .value_of(Role::MultilineTextInput, INPUT)
        .unwrap_or_default()
}

pub(super) fn click_composer<S>(harness: &mut Harness<'_, S>) {
    harness.click(Role::MultilineTextInput, INPUT).run_steps(2);
}

fn write(harness: &mut Harness<'_, Host>, text: &str) {
    let input = harness.get_by_role_and_label(Role::MultilineTextInput, INPUT);
    input.focus();
    input.type_text(text);
    harness.run_steps(3);
}

/// Presses `command` in the action bar of the message that reads `text`.
fn act_on(harness: &mut Harness<'_, Host>, text: &str, command: &str) {
    harness.get_by_label(text).hover();
    harness.run_steps(3);
    harness.click(Role::Button, command).run_steps(4);
}

// RC-CHAT-4.5: a reply takes the composer from a queued message being edited.
#[test]
fn rc_chat_4_5_a_reply_ends_the_queued_edit() {
    let mut host = host(conversation(), ChatPreset::Assistant);
    host.queue = queued();
    let mut harness = harness(host);
    harness.run_steps(4);
    write(&mut harness, "");
    harness.press(egui::Key::ArrowUp).run_steps(3);
    harness.get_by_label("Editing a queued message");
    act_on(&mut harness, "Who brings the map?", "Reply");
    harness.get_by_label("Replying to");
    assert!(!harness.shows_label("Editing a queued message"));
    assert_eq!(value(&harness), "");
}

// RC-CHAT-2.7: the quote of a reply jumps to the message it answers, as often as it is pressed.
#[test]
fn rc_chat_2_7_a_quote_jumps_to_its_message() {
    let mut messages = long_conversation();
    messages[149].reply_to = Some("m3".to_owned());
    let mut harness = harness(host(messages, ChatPreset::Standard));
    harness.run_steps(8);
    assert!(!harness.shows_label("Note 3"));
    for _ in 0..2 {
        harness
            .get_by(|node| {
                node.role() == Role::Button
                    && node.label().is_some_and(|label| label.contains("Note 3"))
            })
            .click();
        harness.run_steps(12);
        let quoted = harness.rect_of_label("Note 3");
        assert!(quoted.min.y > 0.0 && quoted.max.y < 600.0, "{quoted:?}");
        // The mark lasts two seconds; then the same quote jumps again.
        harness.run_steps(12);
        harness.click(Role::Button, "Jump to latest").run_steps(12);
        assert!(!harness.shows_label("Note 3"));
    }
}

// RC-CHAT-4.4: words added while the host saves an edit stay in it for another Save.
#[test]
fn rc_chat_4_4_words_added_during_a_save_stay() {
    let mut harness = harness(host(conversation(), ChatPreset::Standard));
    harness.run_steps(4);
    act_on(&mut harness, "I will bring it.", "Edit");
    write(&mut harness, " Me");
    harness.state_mut().slow = true;
    harness.press(egui::Key::Enter).run_steps(2);
    assert_eq!(harness.state().events, ["edited m2 I will bring it. Me"]);
    write(&mut harness, " and more");
    harness.state_mut().slow = false;
    harness.state_mut().submission = Submission::Idle;
    harness.run_steps(3);
    harness.get_by_label("Editing your message");
    assert_eq!(value(&harness), "I will bring it. Me and more");
    harness.press(egui::Key::Enter).run_steps(4);
    assert_eq!(
        harness.state().events[1],
        "edited m2 I will bring it. Me and more"
    );
    assert!(!harness.shows_label("Editing your message"));
}

// RC-CHAT-4.4: an accepted send ends its own reply, not one started since.
#[test]
fn rc_chat_4_4_an_older_send_leaves_a_new_reply() {
    let mut harness = harness(host(conversation(), ChatPreset::Standard));
    harness.run_steps(4);
    write(&mut harness, "hello");
    harness.state_mut().slow = true;
    harness.press(egui::Key::Enter).run_steps(2);
    assert_eq!(harness.state().events, ["sent hello reply_to -"]);
    act_on(&mut harness, "Who brings the map?", "Reply");
    harness.get_by_label("Replying to");
    harness.state_mut().submission = Submission::Idle;
    harness.run_steps(3);
    harness.get_by_label("Replying to");
    assert_eq!(value(&harness), "");
}

// RC-CHAT-2.3, RC-CHAT-2.4: Reply and Edit put focus in the composer, by pointer and by key, so
// the reader types at once and Escape leaves.
#[test]
fn rc_chat_2_4_edit_and_reply_focus_the_composer() {
    for (text, command, banner, shown) in [
        ("Who brings the map?", "Reply", "Replying to", ""),
        (
            "I will bring it.",
            "Edit",
            "Editing your message",
            "I will bring it.",
        ),
    ] {
        for by_key in [false, true] {
            let mut harness = harness(host(conversation(), ChatPreset::Standard));
            harness.run_steps(4);
            if by_key {
                harness.get_by_label(text).hover();
                harness.run_steps(3);
                harness.focus(Role::Button, command).run_steps(2);
                harness.press(egui::Key::Enter).run_steps(4);
            } else {
                act_on(&mut harness, text, command);
            }
            harness.get_by_label(banner);
            assert!(
                harness.has_focus(Role::MultilineTextInput, INPUT),
                "{command} by key: {by_key}"
            );
            assert_eq!(value(&harness), shown);
            harness.press(egui::Key::Escape).run_steps(3);
            assert!(!harness.shows_label(banner), "{command}");
        }
    }
}

// RC-CHAT-2.1, RC-CHAT-2.4: Edit needs written text, and ends when the message has none left.
#[test]
fn rc_chat_2_4_edit_needs_written_text() {
    let mut messages = conversation();
    messages.push(ChatMessageData::new(
        "m3",
        Some("me"),
        "2026-03-02T09:55:00Z",
        vec![ChatPart::Code(rusty_components::ChatCodePart {
            id: Some("code".to_owned()),
            code: "echo ready".to_owned(),
            ..rusty_components::ChatCodePart::default()
        })],
    ));
    let code = messages[2].parts.clone();
    let mut harness = harness(host(messages, ChatPreset::Standard));
    harness.run_steps(4);
    harness
        .query_all_by(|node| {
            let shows = |text: Option<String>| text.is_some_and(|t| t.contains("echo ready"));
            shows(node.label()) || shows(node.value())
        })
        .last()
        .expect("the code")
        .hover();
    harness.run_steps(3);
    harness.get_by_role_and_label(Role::Button, "Delete");
    assert!(!harness.shows(Role::Button, "Edit"));

    act_on(&mut harness, "I will bring it.", "Edit");
    harness.get_by_label("Editing your message");
    harness.state_mut().messages[1].parts = code;
    harness.run_steps(3);
    assert!(!harness.shows_label("Editing your message"));
}

/// A chat of `messages` in New York's time, without a composer.
fn zoned(messages: Vec<ChatMessageData>) -> Harness<'static, Vec<ChatMessageData>> {
    window_of(
        egui::vec2(600.0, 500.0),
        messages,
        |ui, messages: &mut Vec<ChatMessageData>| {
            rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
            let participants = people();
            let zone = jiff::tz::TimeZone::get("America/New_York").expect("a known zone");
            let _ = Chat::new("chat", messages, &participants, "me")
                .now(NOW + 30.0 * 86_400.0)
                .time_zone(zone)
                .show(ui);
        },
    )
}

// RC-CHAT-1.4: a message's time is read in the chat's zone at the message's own instant, as its
// day is: standard time in March's first week, though the reader looks in daylight time.
#[test]
fn rc_chat_1_4_message_times_follow_the_time_zone() {
    let mut harness = zoned(vec![message(
        "m",
        Some("ana"),
        "2026-03-03T02:30:00Z",
        "Late note",
    )]);
    harness.run_steps(4);
    harness.get_by_label("Monday, March 2, 2026");
    harness.get_by_role_and_label(Role::Article, "Ana Lopez, Active, Mar 2, 2026, 9:30 PM");
}

// RC-CHAT-1.2, RC-CHAT-2.2: a rating belongs to its chat and conversation, not to the id of the
// message alone.
#[test]
fn rc_chat_2_2_ratings_stay_in_their_conversation() {
    let mut harness = window_of(
        egui::vec2(900.0, 500.0),
        "a",
        |ui, conversation: &mut &'static str| {
            rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
            let participants = people();
            ui.columns(2, |columns| {
                for (index, ui) in columns.iter_mut().enumerate() {
                    let words = format!("Answer {index} {conversation}");
                    let messages = [message("1", Some("bot"), "2026-03-02T10:00:00Z", &words)];
                    let _ = Chat::new(("chat", index), &messages, &participants, "me")
                        .conversation(conversation)
                        .preset(ChatPreset::Assistant)
                        .feedback(Vec::<String>::new())
                        .now(NOW)
                        .show(ui);
                }
            });
        },
    );
    // The rating button in the hovered message's half of the window.
    let rating = |harness: &Harness<'_, &'static str>, right: bool| {
        harness
            .query_all_by_role_and_label(Role::Button, "Good response")
            .position(|button| (button.rect().min.x > 450.0) == right)
            .expect("the rating")
    };
    let rated = |harness: &mut Harness<'_, &'static str>, text: &str| {
        harness.get_by_label(text).hover();
        harness.run_steps(3);
        let at = rating(harness, text.starts_with("Answer 1"));
        harness
            .query_all_by_role_and_label(Role::Button, "Good response")
            .nth(at)
            .expect("the rating")
            .accesskit_node()
            .toggled()
            == Some(egui::accesskit::Toggled::True)
    };
    harness.run_steps(4);
    assert!(!rated(&mut harness, "Answer 0 a"));
    harness.click(Role::Button, "Good response").run_steps(4);
    // The rating's own popover asks for a comment; leave it.
    harness.press(egui::Key::Escape).run_steps(4);
    assert!(rated(&mut harness, "Answer 0 a"));
    assert!(!rated(&mut harness, "Answer 1 a"), "the other chat");
    *harness.state_mut() = "b";
    harness.run_steps(4);
    assert!(!rated(&mut harness, "Answer 0 b"), "the next conversation");
}

// RC-CHAT-TRANSCRIPT-2.7, RC-CHAT-TRANSCRIPT-3.8: a tap on a message's text leaves its actions
// showing, though no pointer stays.
#[test]
fn rc_chat_transcript_3_8_a_tap_shows_the_actions() {
    let mut harness = harness(host(conversation(), ChatPreset::Standard));
    harness.run_steps(4);
    let pos = harness.rect_of_label("Who brings the map?").center();
    let touch = |phase| egui::Event::Touch {
        device_id: egui::TouchDeviceId(0),
        id: egui::TouchId(1),
        phase,
        pos,
        force: None,
    };
    let button = |pressed| primary(pos, pressed);
    harness.event(touch(egui::TouchPhase::Start));
    harness.event(egui::Event::PointerMoved(pos));
    harness.event(button(true));
    harness.step();
    harness.event(touch(egui::TouchPhase::End));
    harness.event(button(false));
    harness.event(egui::Event::PointerGone);
    harness.run_steps(10);
    harness.get_by_role_and_label(Role::Button, "Copy").click();
    harness.run_steps(3);
}

// RC-CHAT-1.12: a side panel dragged or animated closed passes through every narrow width.
#[test]
fn rc_chat_1_12_narrow_widths_draw() {
    for width in [0.0, 1.0, 4.0, 10.0, 16.0, 24.0, 32.0, 40.0] {
        let mut host = host(conversation(), ChatPreset::Assistant);
        host.queue = queued();
        host.title = Some("Trip");
        let mut harness = harness(host);
        harness.set_size(egui::vec2(width + 16.0, 500.0));
        harness.run_steps(3);
        harness.get_by_role_and_label(Role::MultilineTextInput, INPUT);
    }
}

// RC-CHAT-2.5: Delete reports `deleted` once the reader confirms, not before.
#[test]
fn rc_chat_2_5_delete_reports_once_confirmed() {
    let mut harness = harness(host(conversation(), ChatPreset::Standard));
    harness.run_steps(3);
    let mine = crate::drawing::painted_text(&harness, "I will bring it.").rect;
    harness.hover_at(mine.center());
    harness.run_steps(6);
    harness.click(Role::Button, "Delete").run_steps(6);
    harness.get_by_role_and_label(Role::AlertDialog, "Delete message?");
    assert_eq!(harness.state().events, Vec::<String>::new(), "asked first");
    harness
        .get_all_by_role_and_label(Role::Button, "Delete")
        .last()
        .expect("the dialog's Delete")
        .click();
    harness.run_steps(6);
    assert_eq!(harness.state().events, ["deleted m2"]);
}

// RC-CHAT-4.3: the start and end controls fill the composer's row of controls, the start ones
// before the end ones, beside Send.
#[test]
fn rc_chat_4_3_composer_controls_fill_its_row() {
    let mut harness = window(egui::vec2(720.0, 640.0), |ui| {
        rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
        let participants = people();
        let _ = Chat::new("chat", &[], &participants, "me")
            .composer(true)
            .composer_start_controls(|ui, _| {
                drop(ui.add(rusty_components::Button::new("Note")));
            })
            .composer_end_controls(|ui, _| drop(ui.add(rusty_components::Button::new("Tone"))))
            .show(ui);
    });
    harness.run_steps(3);
    let note = harness.rect_of(Role::Button, "Note");
    let tone = harness.rect_of(Role::Button, "Tone");
    let send = harness.rect_of(Role::Button, "Send");
    let input = harness.rect_of(Role::MultilineTextInput, "Message");
    assert!(
        note.right() < tone.left() && tone.right() < send.left(),
        "{note:?} {tone:?} {send:?}"
    );
    assert!((note.center().y - tone.center().y).abs() < 1.0, "one row");
    assert!(
        (send.center().y - tone.center().y).abs() < 1.0,
        "the row of Send"
    );
    assert!(
        note.top() >= input.bottom(),
        "under the text: {note:?} {input:?}"
    );
}

fn chat_header(
    width: f32,
    build: impl Fn() -> rusty_components::ChatHeader<'static> + 'static,
) -> Harness<'static, ()> {
    let mut harness = window(egui::vec2(width, 120.0), move |ui| {
        rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
        rusty_components::heading::with_section_level(ui, 2, |ui| drop(build().show(ui)));
    });
    harness.run_steps(3);
    harness
}

// RC-CHAT-5.2: one participant shows as a small avatar, several as three and a count; the title
// is a heading one level below its section's, truncated; the status line is shown but kept from
// assistive technology; the actions end the row; a border runs along the bottom.
#[test]
fn rc_chat_5_2_chat_header() {
    let theme_of = |harness: &Harness<'_, ()>| rusty_theme::Theme::of_ctx(&harness.ctx);
    let one = chat_header(600.0, || {
        rusty_components::ChatHeader::new("one")
            .title("Saturday walk")
            .status(Some("Ana is typing"))
            .people([rusty_components::Avatar::new("Ana Ruiz")])
            .actions(|ui| drop(ui.add(rusty_components::Button::new("Search"))))
    });
    let heading = one.get_by_role_and_label(Role::Heading, "Saturday walk");
    assert_eq!(heading.accesskit_node().level(), Some(2));
    one.get_by_label("Ana Ruiz");
    let status = crate::drawing::painted_text(&one, "Ana is typing");
    assert_eq!(status.color, theme_of(&one).muted());
    assert_eq!(one.query_all_by_label_contains("Ana is typing").count(), 0);
    let search = one.rect_of(Role::Button, "Search");
    assert!(
        (one.ctx.content_rect().right() - 8.0 - 4.0 - search.right()).abs() < 0.5,
        "{search:?}"
    );
    let border = theme_of(&one).border();
    assert!(
        segments(&one.output().shapes).any(|(points, stroke)| stroke.color == border
            && (points[0].y - points[1].y).abs() < 0.01
            && points[0].y > search.bottom()),
        "a bottom border"
    );

    let group = chat_header(600.0, || {
        rusty_components::ChatHeader::new("group")
            .title("Walkers")
            .people(
                ["Ana Ruiz", "Ben Okafor", "Chen Li", "Dana Park", "Eli Moss"]
                    .map(rusty_components::Avatar::new),
            )
    });
    crate::drawing::painted_text(&group, "+2");
    let hidden = chat_header(600.0, || {
        rusty_components::ChatHeader::new("hidden")
            .title("Walkers")
            .show_identity(false)
            .people([rusty_components::Avatar::new("Ana Ruiz")])
    });
    assert_eq!(
        hidden.query_all_by_label("Ana Ruiz").count(),
        0,
        "no identity"
    );
    let blank = chat_header(600.0, || {
        rusty_components::ChatHeader::new("blank").title("   ")
    });
    assert_eq!(
        blank.query_all_by_role(Role::Heading).count(),
        0,
        "a blank title is no heading"
    );

    let long = "A very long conversation title that cannot fit in a narrow header";
    let narrow = chat_header(200.0, move || {
        rusty_components::ChatHeader::new("narrow").title(long)
    });
    narrow.get_by_role_and_label(Role::Heading, long);
    let shown = crate::drawing::painted_texts(&narrow)
        .into_iter()
        .find(|text| text.text.starts_with("A very"))
        .expect("the title draws");
    let drawn: String = shown.shown;
    assert!(
        drawn.ends_with('…') && drawn.chars().count() < long.chars().count(),
        "{drawn:?}"
    );
}

// RC-CHAT-TRANSCRIPT-3.1: deleting a message from its own menu moves focus to the message now in
// its place.
#[test]
fn rc_chat_transcript_3_1_focus_after_deleting_from_the_menu() {
    let at = |n: usize| format!("2026-03-02T10:00:0{n}Z");
    let messages = (0..4)
        .map(|n| {
            let author = if n == 1 { "me" } else { "ana" };
            message(&format!("m{n}"), Some(author), &at(n), &format!("Note {n}"))
        })
        .collect();
    let mut harness = harness(host(messages, ChatPreset::Standard));
    harness.run_steps(4);
    harness.click_label("Note 1").run_steps(4);
    harness
        .press_with(egui::Modifiers::SHIFT, egui::Key::F10)
        .run_steps(4);
    harness.click(Role::MenuItem, "Delete").run_steps(6);
    // The dialog's button; the message's own bar has one too.
    let confirm = harness.query_all_by_role_and_label(Role::Button, "Delete");
    confirm.last().expect("the dialog").click();
    harness.run_steps(8);
    assert_eq!(harness.state().events, ["deleted m1"]);
    let focused = harness
        .query_all_by_role(Role::Article)
        .find(egui_kittest::Node::is_focused)
        .and_then(|node| node.accesskit_node().position_in_set());
    assert_eq!(focused, Some(1));
}

// RC-CHAT-PARTS-2.7: the chat reports the link the reader followed in a message.
#[test]
fn rc_chat_parts_2_7_a_followed_link_is_reported() {
    let messages = vec![message(
        "r1",
        Some("ana"),
        "2026-03-02T10:00:00Z",
        "See [the record](#record).",
    )];
    let mut harness = harness(host(messages, ChatPreset::Standard));
    harness.run_steps(4);
    harness.click(Role::Link, "the record").run_steps(2);
    assert_eq!(harness.state().events, ["followed #record"]);
}

// RC-CHAT-4.5: showing another conversation ends the edit of a queued message, and says so.
#[test]
fn rc_chat_4_5_another_conversation_ends_the_queued_edit() {
    let mut harness = with_queue();
    click_composer(&mut harness);
    harness.press(egui::Key::ArrowUp).run_steps(2);
    assert_eq!(harness.state().queued_edits, ["q2"]);
    harness.state_mut().conversation = "c2";
    harness.run_steps(3);
    assert_eq!(harness.state().queued_edits, ["q2", "-"]);
}

// RC-CHAT-5.5: the history starts on the current conversation, in view, so Enter stays there;
// typing starts on the first match, and a list without it on its first row.
#[test]
fn rc_chat_5_5_history_starts_on_the_current_conversation() {
    for (current, typed, chosen) in [
        ("30", "", "open 30"),
        ("30", "Trip 2", "open 2"),
        ("elsewhere", "", "open 1"),
    ] {
        let mut host = host(conversation(), ChatPreset::Assistant);
        host.conversation = current;
        host.recent = Some(trip_chats(1..=40));
        let mut h = harness(host);
        h.run_steps(4);
        open_history(&mut h);
        if current == "30" {
            h.get_by_role_and_label(Role::ListBoxOption, "Trip 30");
        }
        if !typed.is_empty() {
            h.get_by_role(Role::SearchInput).type_text(typed);
            h.run_steps(3);
        }
        h.press(egui::Key::Enter).run_steps(4);
        assert_eq!(h.state().events, ["history", chosen], "{current} {typed:?}");
    }
}

// RC-CHAT-1.6: a chat between people leaves out a message that holds only an assistant's work,
// with its day, unless it streams, failed, was deleted, has reactions or shows a status.
#[test]
fn rc_chat_1_6_standard_preset_leaves_out_messages_of_assistant_work() {
    let work = || {
        let mut reply = message("w1", Some("bot"), "2026-02-20T10:00:00Z", "");
        reply.parts = vec![call_part(ToolCallData::new("c1", "search_notes"))];
        reply
    };
    let articles = |reply: ChatMessageData, preset: ChatPreset| {
        let messages = vec![
            reply,
            message("m1", Some("ana"), "2026-03-02T10:00:00Z", "Hello"),
        ];
        let mut harness = harness(host(messages, preset));
        harness.run_steps(4);
        let days = harness.query_all_by_label_contains("February").count();
        (harness.query_all_by_role(Role::Article).count(), days > 0)
    };
    assert_eq!(articles(work(), ChatPreset::Standard), (1, false));
    assert_eq!(articles(work(), ChatPreset::Assistant), (2, true));
    let mut kept = vec![work(); 5];
    kept[0].status = ChatStatus::Streaming;
    kept[1].status = ChatStatus::Error;
    kept[2].deleted = true;
    kept[3].reactions = vec![rusty_components::ChatReaction::by("\u{1F44D}", ["ana"])];
    kept[4].status_text = Some("Looking".to_owned());
    for reply in kept {
        assert_eq!(articles(reply, ChatPreset::Standard), (2, true));
    }
}

// RC-CHAT-1.6, RC-CHAT-1.14: an update the chat leaves out does not keep a message of assistant
// work in a chat between people, where it would draw as an empty bubble.
#[test]
fn rc_chat_1_14_left_out_updates_leave_no_empty_message() {
    let articles = |hides_updates: bool| {
        let mut reply = message("w1", Some("bot"), "2026-02-20T10:00:00Z", "");
        reply.parts = vec![
            ChatPart::Text(ChatTextPart {
                text: "Looking through the notes.".to_owned(),
                update: true,
                ..ChatTextPart::default()
            }),
            call_part(ToolCallData::new("c1", "search_notes")),
        ];
        let messages = vec![
            reply,
            message("m1", Some("ana"), "2026-03-02T10:00:00Z", "Hello"),
        ];
        let mut host = host(messages, ChatPreset::Standard);
        host.hides_updates = hides_updates;
        let mut harness = harness(host);
        harness.run_steps(4);
        harness.query_all_by_role(Role::Article).count()
    };
    assert_eq!(articles(false), 2);
    assert_eq!(articles(true), 1);
}

// RC-CHAT-4.6: a wait the host began by itself does not take the next send's progress away.
#[test]
fn rc_chat_4_6_progress_line_after_the_host_was_busy() {
    let mut harness = harness(host(conversation(), ChatPreset::Standard));
    harness.run();
    harness.state_mut().submission = Submission::Pending;
    harness.run_steps(2);
    harness.state_mut().submission = Submission::Idle;
    harness.run_steps(2);
    let input = (Role::MultilineTextInput, "Message");
    harness.click(input.0, input.1).run();
    harness.type_in(input.0, input.1, "Hello");
    harness.key_press(egui::Key::Enter);
    // The host reports the wait a frame after it takes the message.
    harness.step();
    harness.state_mut().submission = Submission::Pending;
    harness.run_steps(5);
    harness.get_by_role_and_label(Role::Status, "Sending\u{2026}");
}

// RC-CHAT-TRANSCRIPT-2: a message, and a file, that is no longer drawn leaves nothing behind.
#[test]
fn rc_chat_transcript_2_messages_shown_before_leave_no_state() {
    let mut harness = harness(host(conversation(), ChatPreset::Standard));
    assert_stable_state(&mut harness, |host, topic| {
        host.messages = (0..6)
            .map(|index| {
                let id = format!("{topic}-{index}");
                message(&id, Some("ana"), "2026-03-02T09:40:00Z", "Hello")
            })
            .collect();
    });
}

/// A chat of `messages` among [`people`], read by "me", set up by `setup`; it notes Stop and
/// attach.
fn plain(
    messages: Vec<ChatMessageData>,
    setup: impl for<'a> Fn(Chat<'a>) -> Chat<'a> + 'static,
) -> Harness<'static, Vec<&'static str>> {
    let mut harness = window_of(
        egui::vec2(720.0, 640.0),
        Vec::new(),
        move |ui, events: &mut Vec<&'static str>| {
            rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
            let participants = people();
            let chat = Chat::new("chat", &messages, &participants, "me").now(NOW);
            let out = setup(chat).show(ui);
            if out.stopped {
                events.push("stopped");
            }
            if out.attach {
                events.push("attach");
            }
        },
    );
    harness.run_steps(4);
    harness
}

fn labels_containing(harness: &Harness<'_, Vec<&'static str>>, part: &str) -> Vec<String> {
    harness
        .query_all_by_label_contains(part)
        .filter_map(|node| node.accesskit_node().label())
        .collect()
}

// RC-CHAT-3.1: the typing line names the participants typing, the reader left out; the reader
// alone typing shows no line.
#[test]
fn rc_chat_3_1_the_typing_line_leaves_the_reader_out() {
    let typing: &'static [String] =
        Vec::leak(vec!["me".to_owned(), "ana".to_owned(), "ben".to_owned()]);
    let harness = plain(conversation(), move |chat| chat.typing(typing));
    assert_eq!(
        labels_containing(&harness, "typing"),
        ["Ana Lopez and Ben Okafor are typing\u{2026}"]
    );
    let alone: &'static [String] = Vec::leak(vec!["me".to_owned()]);
    let harness = plain(conversation(), move |chat| chat.typing(alone));
    assert_eq!(labels_containing(&harness, "typing"), Vec::<String>::new());
}

// RC-CHAT-3.3: under each message, the participants whose read position names it, the reader
// left out.
#[test]
fn rc_chat_3_3_read_receipts_sit_under_the_message_read() {
    let others: &'static [(String, String)] = Vec::leak(vec![("ben".to_owned(), "m1".to_owned())]);
    let with_reader: &'static [(String, String)] = Vec::leak(vec![
        ("ben".to_owned(), "m1".to_owned()),
        ("me".to_owned(), "m1".to_owned()),
    ]);
    let none = plain(conversation(), |chat| chat.virtualized(false));
    let read = plain(conversation(), move |chat| {
        chat.read_positions(others).virtualized(false)
    });
    let also_me = plain(conversation(), move |chat| {
        chat.read_positions(with_reader).virtualized(false)
    });
    assert_eq!(none.query_all_by_label("Ben Okafor").count(), 0);
    let ben = read.rect_of_label("Ben Okafor");
    let first = read.rect_of_label("Who brings the map?");
    let second = read.rect_of_label("I will bring it.");
    assert!(
        ben.top() > first.bottom() && ben.bottom() < second.top(),
        "under m1: {ben:?}"
    );
    assert_eq!(
        also_me.query_all_by_label("Sam Rivera").count(),
        read.query_all_by_label("Sam Rivera").count(),
        "the reader is left out"
    );
}

// RC-CHAT-2.6: `message_menu_icons` replaces a command's icon with a glyph or removes it.
#[test]
fn rc_chat_2_6_message_menu_icons() {
    use rusty_components::{ChatMessageMenuAction, Glyph};
    let icons: &'static [(ChatMessageMenuAction, Option<Glyph>)] = Vec::leak(vec![
        (ChatMessageMenuAction::Copy, None),
        (ChatMessageMenuAction::Reply, Some(Glyph::Star)),
    ]);
    let mut harness = plain(conversation(), move |chat| {
        chat.composer(true).replies(true).message_menu_icons(icons)
    });
    harness.click_label("Who brings the map?").run_steps(4);
    harness
        .press_with(egui::Modifiers::SHIFT, egui::Key::F10)
        .run_steps(4);
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let icon_in = |label: &str| {
        let row = harness.rect_of(Role::MenuItem, label);
        let inside: Vec<egui::epaint::ClippedShape> = harness
            .output()
            .shapes
            .iter()
            .filter(|clipped| row.contains_rect(clipped.shape.visual_bounding_rect()))
            .cloned()
            .collect();
        crate::drawing::outline(&inside, theme.text())
    };
    assert_eq!(
        icon_in("Copy"),
        Vec::<egui::Pos2>::new(),
        "Copy's icon is removed"
    );
    crate::drawing::assert_draws_glyph(&icon_in("Reply"), Glyph::Star, 16.0, theme.text(), "Reply");
}

// RC-CHAT-4.1: the composer mentions the participants other than the reader and the commands,
// takes `accepts_files` (attach) and is one box with extra-large corners.
#[test]
fn rc_chat_4_1_the_composer() {
    let commands: &'static [rusty_components::ComposerSuggestion] =
        Vec::leak(vec![rusty_components::ComposerSuggestion::new(
            "summary", "summary",
        )]);
    let mut harness = plain(conversation(), move |chat| {
        chat.composer(true)
            .commands(commands)
            .accepts_files(true)
            .conversation("c1")
    });
    let input = (Role::MultilineTextInput, "Message");
    harness.click(input.0, input.1).run_steps(2);
    harness.type_in(input.0, input.1, "/sum").run_steps(3);
    harness.get_by_label_contains("/summary");
    harness.press(egui::Key::Escape).run_steps(2);
    harness.type_in(input.0, input.1, " @").run_steps(3);
    let options: Vec<String> = names_of(&harness, Role::ListBoxOption);
    assert!(
        options.iter().any(|option| option.contains("Ana Lopez"))
            && options.iter().all(|option| !option.contains("Sam Rivera")),
        "{options:?}"
    );
    harness.press(egui::Key::Escape).run_steps(2);
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let field = harness.rect_of(input.0, input.1);
    let radius = theme.tokens.radius_xl;
    let found: Vec<_> = rects(&harness.output().shapes).collect();
    assert!(
        found.iter().any(|frame| frame.rect.contains_rect(field)
            && (f32::from(frame.corner_radius.nw) - radius).abs() < 0.5
            && frame.rect.width() > field.width()),
        "one box with extra-large corners"
    );
    harness.click(Role::Button, "Attach files").run_steps(2);
    assert_eq!(harness.state(), &["attach"]);
}

// RC-CHAT-4.1: the chat's composer keeps its border while its text box has focus, without the
// focus color or ring.
#[test]
fn rc_chat_4_1_no_focus_frame() {
    let mut harness = plain(conversation(), |chat| chat.composer(true));
    let input = (Role::MultilineTextInput, "Message");
    harness.click(input.0, input.1).run_steps(2);
    assert!(harness.get_by_role_and_label(input.0, input.1).is_focused());
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let field = harness.rect_of(input.0, input.1);
    let radius = theme.tokens.radius_xl;
    let found: Vec<_> = rects(&harness.output().shapes).collect();
    let frames: Vec<_> = found
        .iter()
        .filter(|frame| {
            frame.rect.contains_rect(field)
                && (f32::from(frame.corner_radius.nw) - radius).abs() < 0.5
        })
        .collect();
    assert!(
        frames
            .iter()
            .any(|frame| frame.stroke.color == theme.tokens.field_border.color()),
        "the rest border: {frames:?}"
    );
    assert!(
        frames
            .iter()
            .all(|frame| frame.stroke.color != theme.focus() || frame.stroke.width == 0.0),
        "no focus color or ring: {frames:?}"
    );
}

// RC-CHAT-4.1: a pending reply offers Stop, which reports `stopped`; a disabled chat's composer
// takes no words.
#[test]
fn rc_chat_4_1_stop_and_disabled() {
    let mut pending = plain(conversation(), |chat| {
        chat.composer(true)
            .preset(ChatPreset::Assistant)
            .pending(true)
    });
    pending.click(Role::Button, "Stop").run_steps(2);
    assert_eq!(pending.state(), &["stopped"]);
    let disabled = plain(conversation(), |chat| chat.composer(true).enabled(false));
    assert!(disabled.is_disabled(Role::MultilineTextInput, "Message"));
}

// RC-CHAT-5.1: with a title the chat starts with a header holding the title, the participants
// other than the reader and who is typing.
#[test]
fn rc_chat_5_1_the_header() {
    let typing: &'static [String] = Vec::leak(vec!["ben".to_owned()]);
    let harness = plain(conversation(), move |chat| {
        chat.title("Saturday walk").typing(typing)
    });
    let heading = harness.rect_of(Role::Heading, "Saturday walk");
    let first = harness.rect_of_label("Who brings the map?");
    assert!(heading.bottom() < first.top(), "the header comes first");
    for name in ["Ana Lopez", "Ben Okafor", "Trip planner"] {
        assert!(
            harness.query_all_by_label(name).count() > 0,
            "{name} is in the header"
        );
    }
    let untitled = plain(conversation(), |chat| chat);
    assert_eq!(
        harness.query_all_by_label("Sam Rivera").count(),
        untitled.query_all_by_label("Sam Rivera").count(),
        "the header leaves the reader out"
    );
    let status = crate::drawing::painted_texts(&harness)
        .into_iter()
        .find(|text| {
            text.text.contains("Ben Okafor is typing") && text.rect.center().y < first.top()
        });
    assert!(status.is_some(), "the header says who is typing");
}

// RC-CHAT-2.3: a quote gives a message's words: Markdown without its marks, plain text and code as
// written, and the names of its files when it says nothing.
#[test]
fn a_quote_gives_the_words_of_the_message() {
    let marked = "**Bring** the [map](https://x.test/a) and `rope`\n\n- one\n- two";
    let file = |id: &str, name: &str| AttachmentData::new(id, name, "application/pdf");
    let files = ChatPart::Files(rusty_components::ChatFilesPart {
        id: None,
        attachments: vec![file("f1", "map.pdf"), file("f2", "route.pdf")],
    });
    let plain = ChatPart::Text(ChatTextPart {
        text: "2 * 3 * 4".to_owned(),
        format: Some(rusty_components::ChatTextFormat::Plain),
        ..ChatTextPart::default()
    });
    for (parts, words) in [
        (vec![text(marked)], "Bring the map and rope one two"),
        (vec![plain], "2 * 3 * 4"),
        (vec![files.clone()], "map.pdf, route.pdf"),
        (vec![text("**Two** files"), files], "Two files"),
    ] {
        let quoted = ChatMessageData::new("m1", Some("ana"), "2026-03-02T09:00:00Z", parts);
        let mut answer = message("m2", Some("me"), "2026-03-02T09:05:00Z", "Will do");
        answer.reply_to = Some("m1".to_owned());
        let mut harness = harness(host(vec![quoted, answer], ChatPreset::Assistant));
        harness.run();
        let shown: Vec<_> = crate::drawing::painted_texts(&harness)
            .into_iter()
            .map(|painted| painted.text)
            .collect();
        assert!(
            shown.iter().any(|shown| shown == words),
            "{words}: {shown:?}"
        );
    }
}

// RC-CHAT-5.4: the header's own buttons are small and 4 px apart, whatever the page's spacing.
#[test]
fn the_headers_buttons_are_small_and_close() {
    let mut harness = window(egui::vec2(700.0, 600.0), |ui| {
        ui.spacing_mut().item_spacing.x = 20.0;
        let _ = Chat::new("small", &[], &people(), "me")
            .settings_button(true)
            .history_button(true)
            .new_chat_button(true)
            .show(ui);
    });
    harness.run_steps(4);
    let [settings, history, new_chat] =
        ["AI settings", "Chat history", "New chat"].map(|name| harness.rect_of(Role::Button, name));
    assert_eq!(settings.size(), egui::vec2(24.0, 24.0));
    assert!((history.left() - settings.right() - 4.0).abs() < 0.5);
    assert!((new_chat.left() - history.right() - 4.0).abs() < 0.5);
}

// RC-CHAT-5.6: a locked conversation keeps its history and New chat buttons, which say why they
// are off, and a dropdown that was open closes.
#[test]
fn rc_chat_5_6_a_locked_conversation_says_why_it_cannot_be_left() {
    const REASON: &str = "Stop the reply first.";
    let recent = trip_chats(1..=3);
    let mut h = window_of(
        egui::vec2(700.0, 600.0),
        (false, 0),
        move |ui, (locked, presses): &mut (bool, usize)| {
            let out = Chat::new("locked", &[], &people(), "me")
                .settings_button(true)
                .history_menu(&recent)
                .new_chat_button(true)
                .conversation_locked(locked.then_some(REASON))
                .show(ui);
            *presses += usize::from(out.new_chat) + usize::from(out.history_opened);
        },
    );
    h.run_steps(4);
    h.click(Role::Button, "Chat history").run_steps(4);
    assert!(h.query_by_role(Role::SearchInput).is_some());
    assert_eq!(h.state().1, 1);
    h.state_mut().0 = true;
    h.run_steps(4);
    assert!(h.query_by_role(Role::SearchInput).is_none());
    for name in ["Chat history", "New chat"] {
        assert!(h.is_disabled(Role::Button, name), "{name}");
        h.click(Role::Button, name).run_steps(4);
        let button = h.get_by_role_and_label(Role::Button, name);
        let described = button.accesskit_node().description();
        assert_eq!(described.as_deref(), Some(REASON), "{name}");
        button.hover();
        h.run_steps(60);
        assert!(h.query_by_label(&format!("{name}: {REASON}")).is_some());
    }
    assert!(!h.is_disabled(Role::Button, "AI settings"));
    assert_eq!(h.state().1, 1, "a press reports nothing");
    h.state_mut().0 = false;
    h.run_steps(4);
    h.click(Role::Button, "New chat").run_steps(4);
    assert_eq!(h.state().1, 2);
}

/// A chat with the assistant that shows `part` in a reply and logs what the reader answers it.
fn asking(part: ChatPart) -> Harness<'static, Vec<String>> {
    let messages = vec![
        message("q1", Some("me"), "2026-03-02T10:00:00Z", "Find a route."),
        ChatMessageData::new("r1", Some("bot"), "2026-03-02T10:00:05Z", vec![part]),
    ];
    let mut harness = window_of(
        egui::vec2(720.0, 640.0),
        Vec::new(),
        move |ui, log: &mut Vec<String>| {
            let participants = people();
            let out = Chat::new("chat", &messages, &participants, "me")
                .preset(ChatPreset::Assistant)
                .approvals(true, true, true)
                .questions(true, true)
                .now(NOW)
                .show(ui);
            let name = |target: &rusty_components::ChatRequestTarget| {
                format!("{} {}", target.message_id, target.part_id)
            };
            if let Some((target, denial)) = &out.denied {
                let reason = denial.reason.as_deref().unwrap_or("-");
                log.push(format!("denied {} {reason}", name(target)));
            }
            if let Some(target) = &out.always_allowed {
                log.push(format!("always {}", name(target)));
            }
            if let Some((target, answers)) = &out.answered {
                log.push(format!("answered {} {}", name(target), answers.len()));
            }
            if let Some(target) = &out.dismissed_question {
                log.push(format!("dismissed {}", name(target)));
            }
        },
    );
    harness.run_steps(4);
    harness
}

// RC-CHAT-PARTS-3.5: in a chat, an answered and a dismissed question reach the owner by their
// message and part.
#[test]
fn a_chat_reports_answered_and_dismissed_questions() {
    let question = || {
        ChatPart::Question(rusty_components::ChatQuestionData {
            id: "ask".to_owned(),
            questions: vec![rusty_components::ChatQuestionItem {
                options: vec![rusty_components::ChatQuestionOption::new("yes", "Yes")],
                ..rusty_components::ChatQuestionItem::new(
                    "go",
                    "Go ahead?",
                    rusty_components::QuestionSelection::Single,
                )
            }],
            status: rusty_components::ChatQuestionStatus::Pending,
            answers: Vec::new(),
        })
    };
    let mut harness = asking(question());
    harness.click(Role::RadioButton, "Yes").run_steps(3);
    harness.click(Role::Button, "Submit").run_steps(3);
    assert_eq!(*harness.state(), ["answered r1 ask 1"]);

    let mut harness = asking(question());
    harness.click(Role::Button, "Dismiss").run_steps(3);
    assert_eq!(*harness.state(), ["dismissed r1 ask"]);
}

// RC-CHAT-PARTS-3.5, RC-CHAT-TOOL-CALL-4.2: in a chat, a denied and an always allowed call reach
// the owner.
#[test]
fn a_chat_reports_denied_and_always_allowed_calls() {
    let call = || {
        let mut call = ToolCallData::new("c1", "send_mail");
        call.status = ToolCallStatus::ApprovalRequested;
        call.approval = Some(ToolApproval::default());
        call_part(call)
    };
    let mut harness = asking(call());
    harness.click(Role::Button, "Deny").run_steps(4);
    harness.click(Role::Button, "Send").run_steps(4);
    assert_eq!(*harness.state(), ["denied r1 c1 -"]);

    let mut harness = asking(call());
    harness.click(Role::Button, "Always allow").run_steps(4);
    assert_eq!(*harness.state(), ["always r1 c1"]);
}

// RC-CHAT-4.3: a chat between people has an emoji button in its composer; one with the
// assistant has none.
#[test]
fn a_chat_between_people_has_an_emoji_button() {
    for (preset, count) in [(ChatPreset::Standard, 1), (ChatPreset::Assistant, 0)] {
        let mut harness = harness(host(Vec::new(), preset));
        harness.run_steps(4);
        let buttons = names_of(&harness, Role::Button);
        let emoji = buttons.iter().filter(|name| name.contains("moji"));
        assert_eq!(emoji.count(), count, "{preset:?}: {buttons:?}");
    }
}

// RC-CHAT-4.1: each conversation keeps its own draft.
#[test]
fn conversations_keep_their_own_drafts() {
    let mut harness = window_of(
        egui::vec2(720.0, 640.0),
        "walk",
        |ui, open: &mut &'static str| {
            rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
            let (messages, participants) = (conversation(), people());
            let _ = Chat::new("chat", &messages, &participants, "me")
                .now(NOW)
                .composer(true)
                .conversation(open)
                .show(ui);
        },
    );
    harness.run_steps(4);
    let (role, name) = (Role::MultilineTextInput, "Message");
    let draft =
        |harness: &Harness<'_, &'static str>| harness.value_of(role, name).unwrap_or_default();
    harness.click(role, name).run_steps(2);
    harness.type_in(role, name, "Bring the map").run_steps(3);
    assert_eq!(draft(&harness), "Bring the map");
    *harness.state_mut() = "trip";
    harness.run_steps(4);
    assert_eq!(draft(&harness), "", "another conversation");
    *harness.state_mut() = "walk";
    harness.run_steps(4);
    assert_eq!(draft(&harness), "Bring the map", "back in the first");
}

// RC-CHAT-1.13: an assistant's avatar is a rounded square and a person's a circle, and each takes
// the color its name has everywhere else, in the messages, the header and the receipts.
#[test]
fn avatars_look_as_everywhere_else() {
    use rusty_components::{Avatar, AvatarShape, Size};
    // The corners and the fills of the boxes behind the initials.
    let boxes = |harness: &Harness<'_, Host>, initials: &str| -> Vec<(f32, u8, egui::Color32)> {
        let rects = crate::drawing::painted_rects(&harness.output().shapes);
        crate::drawing::painted_texts(harness)
            .into_iter()
            .filter(|run| run.text == initials)
            .filter_map(|run| {
                let around = rects.iter().rev().find(|shape| {
                    let side = shape.rect.width();
                    shape.rect.contains(run.rect.center())
                        && (side - shape.rect.height()).abs() < 0.1
                        && side <= 32.0
                })?;
                Some((around.rect.width(), around.corner_radius.nw, around.fill))
            })
            .collect()
    };
    let alone = |avatar: fn() -> Avatar| {
        let mut harness = page_of(
            host(Vec::new(), ChatPreset::Standard),
            move |ui, _: &mut Host| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                ui.add(avatar().size(Size::Sm));
            },
        );
        harness.run();
        harness
    };
    let ana = boxes(&alone(|| Avatar::new("Ana Lopez")), "AL");
    let planner = boxes(
        &alone(|| Avatar::new("Trip planner").shape(AvatarShape::Rounded)),
        "TP",
    );
    let mut shown = host(
        vec![
            message("m1", Some("ana"), "2026-03-02T09:40:00Z", "Which boat?"),
            message("m2", Some("bot"), "2026-03-02T09:50:00Z", "The later one."),
        ],
        ChatPreset::Standard,
    );
    shown.title = Some("Boat trip");
    let mut harness = harness(shown);
    harness.run();
    for (initials, expected) in [("AL", ana), ("TP", planner)] {
        let [expected] = expected.as_slice() else {
            panic!("{initials} alone: {expected:?}");
        };
        let drawn = boxes(&harness, initials);
        assert!(drawn.len() >= 2, "{initials} in the header and a message");
        for found in drawn {
            assert_eq!(found, *expected, "{initials}");
        }
    }
}

// RC-BUBBLE-1.3: while a side panel narrows, every frame draws the messages where they settle: the
// reader's own messages keep their end edge on the row's end as their text wraps anew.
#[test]
fn rc_bubble_1_3_messages_hold_still_while_the_chat_narrows() {
    let long = "is long enough to wrap over more lines as the panel narrows, so its width follows the panel.";
    let messages: Vec<ChatMessageData> = (0..8)
        .map(|i| {
            let author = if i % 2 == 0 { "ana" } else { "me" };
            message(
                &format!("m{i}"),
                Some(author),
                "2026-03-02T09:40:00Z",
                &format!("Note {i} {long}"),
            )
        })
        .collect();
    for preset in [ChatPreset::Standard, ChatPreset::Assistant] {
        let mut harness = harness(host(messages.clone(), preset));
        harness.run_steps(6);
        let notes = |harness: &Harness<'_, Host>| -> Vec<(String, egui::Rect)> {
            crate::drawing::painted_texts(harness)
                .into_iter()
                .filter(|painted| painted.text.starts_with("Note "))
                .map(|painted| (painted.text, painted.rect))
                .collect()
        };
        for step in 1..=30_u8 {
            let width = 720.0 - 9.0 * f32::from(step);
            harness.set_size(egui::vec2(width, 640.0));
            harness.step();
            let drawn = notes(&harness);
            harness.run_steps(4);
            assert_eq!(drawn, notes(&harness), "{preset:?} at {width} px wide");
        }
    }
}

const GUIDE: &str = "# Garden club guide

Welcome to the club. Read the **first steps** before your first visit, and keep this page
bookmarked: it changes with the *seasons*. Old rules are ~~struck out~~.

## First steps

1. Pick up a key from the club desk.
2. Sign the rota.
3. Choose a bed:
   - north beds get the morning sun
   - south beds stay warm late

> A garden is a friend you can visit any time.
> Keep the gate closed behind you.

| Bed | Days | Litres |
| :--- | :---: | ---: |
| North | Mon, Thu | 12 |
| South | daily | 20 |

Set the timer with `rota water --at 7:00`:

```toml
[timer]
start = \"07:00\"
minutes = 15
```

---

![The seed tray](https://example.com/tray.png)
";

/// `count` photos of the garden, shaped by their sizes before they load.
fn garden_photos(count: usize, tag: &str) -> ChatPart {
    let attachments = (0..count)
        .map(|at| {
            let name = format!("garden-{tag}-{at}.jpg");
            let mut photo = AttachmentData::new(&name, &name, "image/jpeg");
            photo.url = Some(format!("https://example.com/{name}"));
            photo.dimensions = Some(egui::vec2(1600.0, 900.0 + 100.0 * at as f32));
            photo
        })
        .collect();
    ChatPart::Files(rusty_components::ChatFilesPart {
        id: None,
        attachments,
    })
}

// RC-CHAT-TRANSCRIPT-1.9: an assistant chat of full Markdown and photos, narrowed and then
// widened by a side panel's drag, shows every frame where it settles: no frame past the end of a
// conversation that got shorter, none waiting on a third layout pass.
#[test]
fn rc_chat_transcript_1_9_markdown_and_photos_hold_still_while_resized() {
    let mut messages = Vec::new();
    for turn in 0..3 {
        messages.push(ChatMessageData::new(
            format!("ask-{turn}"),
            Some("me"),
            "2026-03-02T09:40:00Z",
            vec![
                text("Can you write the garden guide with the photos and a table, please?"),
                garden_photos(2, &format!("ask-{turn}")),
            ],
        ));
        messages.push(ChatMessageData::new(
            format!("guide-{turn}"),
            Some("bot"),
            "2026-03-02T09:41:00Z",
            vec![text(GUIDE), garden_photos(1, &format!("guide-{turn}"))],
        ));
    }
    let drawn = |harness: &Harness<'_, Host>| -> Vec<(String, egui::Rect)> {
        crate::drawing::painted_texts(harness)
            .into_iter()
            .map(|painted| (painted.text, painted.rect))
            .chain(
                crate::drawing::painted_rects(&harness.output().shapes)
                    .into_iter()
                    .map(|shape| (String::new(), shape.rect)),
            )
            .collect()
    };
    for step in [9.0, 15.0, 23.0] {
        let mut harness = harness(host(messages.clone(), ChatPreset::Assistant));
        harness.run_steps(8);
        let mut width = 720.0;
        for frame in 0..40 {
            width += if frame < 20 { -step } else { step };
            harness.set_size(egui::vec2(width, 640.0));
            harness.step();
            let first = drawn(&harness);
            harness.run_steps(4);
            assert_eq!(
                first,
                drawn(&harness),
                "{step} px a frame, at {width} px wide"
            );
        }
    }
}

// RC-MESSAGE-COMPOSER-1.5, RC-CHAT-4.8: the composer's files start at its padding, with no room
// above them, and share one row.
#[test]
fn composer_files_start_at_the_padding() {
    let mut harness = harness(host(conversation(), ChatPreset::Assistant));
    harness.run_steps(4);
    // Files the reader attaches to a composer already on screen.
    harness.state_mut().attachments = (1..=4)
        .map(|index| {
            AttachmentData::new(
                format!("f{index}"),
                format!("Connector drawing {index}.pdf"),
                "application/pdf",
            )
        })
        .collect();
    harness.run_steps(4);
    let removes: Vec<egui::Rect> = (1..=4)
        .map(|index| {
            harness.rect_of(
                Role::Button,
                &format!("Remove Connector drawing {index}.pdf"),
            )
        })
        .collect();
    let outlines = crate::drawing::outlines(&harness.output().shapes);
    let first = removes[0];
    // The chip around the first remove button, and the composer's frame around that chip.
    let smallest_around = |inside: egui::Rect| {
        outlines
            .iter()
            .filter(|outline| outline.contains_rect(inside) && **outline != inside)
            .min_by(|a, b| a.area().total_cmp(&b.area()))
            .copied()
    };
    let chip = smallest_around(first);
    let frame = chip.and_then(smallest_around);
    // `.ui-chat__composer.ui-message-composer { padding: 8px }` inside its 1px border.
    let above = chip
        .zip(frame)
        .map(|(chip, frame)| chip.top() - frame.top());
    assert!(
        above.is_some_and(|above| (above - 9.0).abs() < 0.5),
        "{above:?}: {chip:?} {frame:?}"
    );
    assert!(
        removes
            .iter()
            .all(|rect| (rect.top() - removes[0].top()).abs() < 0.5),
        "one row: {removes:?}"
    );
}

// RC-CHAT-1.17: with written_line_breaks the reader's Markdown text keeps the breaks they typed,
// and the assistant's reads as Markdown.
#[test]
fn written_line_breaks_show_in_the_messages_of_people() {
    for breaks in [false, true] {
        let mut harness = window(egui::vec2(700.0, 600.0), move |ui| {
            let messages = [
                message("q1", Some("me"), "2026-03-02T10:00:00Z", "Bread\nFigs"),
                message("r1", Some("bot"), "2026-03-02T10:00:05Z", "Pears\nPlums"),
            ];
            let _ = Chat::new("breaks", &messages, &people(), "me")
                .preset(ChatPreset::Assistant)
                .now(NOW)
                .written_line_breaks(breaks)
                .show(ui);
        });
        harness.run_steps(4);
        let drawn = crate::drawing::painted_texts(&harness);
        let shows = |text: &str| drawn.iter().any(|run| run.text.trim() == text);
        assert_eq!(shows("Bread\nFigs"), breaks);
        assert!(shows("Pears Plums"), "the assistant's");
    }
}

// RC-CHAT-MESSAGE-ACTIONS-4.1: a secondary click on the words of a message opens its menu; one on
// a code block in it opens the block's own, alone.
#[test]
fn a_secondary_click_on_a_messages_words_opens_its_menu() {
    let words = "Take the early train";
    let mut harness = harness(host(
        vec![message("m1", Some("ana"), "2026-03-02T09:00:00Z", words)],
        ChatPreset::Assistant,
    ));
    harness.run_steps(4);
    let at = harness.rect_of_label(words).center();
    crate::support::right_click(&mut harness, at);
    harness.run_steps(4);
    assert!(harness.shows(Role::MenuItem, "Copy"));
    assert!(harness.shows(Role::MenuItem, "Reply"));
}

/// RC-CHAT-TRANSCRIPT-3.8: a press on an option of a question in a message that gives a text field
/// the focus leaves it there, and typing reaches the field.
#[test]
fn another_answer_takes_the_keys_at_once() {
    let question = ChatPart::Question(rusty_components::ChatQuestionData {
        id: "ask".to_owned(),
        questions: vec![rusty_components::ChatQuestionItem {
            options: vec![rusty_components::ChatQuestionOption::new("yes", "Yes")],
            allows_other: true,
            ..rusty_components::ChatQuestionItem::new(
                "go",
                "Go ahead?",
                rusty_components::QuestionSelection::Single,
            )
        }],
        status: rusty_components::ChatQuestionStatus::Pending,
        answers: Vec::new(),
    });
    let mut harness = asking(question);
    let at = harness.rect_of(Role::RadioButton, "Other").center();
    crate::support::click_with(&mut harness, egui::PointerButton::Primary, at);
    harness.run_steps(4);
    assert!(harness.has_focus(Role::MultilineTextInput, "Other answer"));
}

// RC-MESSAGE-COMPOSER-4.4: a click into the text while the suggestions are open above it keeps the
// focus there, so the next letter is not lost; the list is no larger than its rows.
#[test]
fn a_click_into_the_text_keeps_the_focus_over_open_suggestions() {
    for (hooks, opener) in [(false, '@'), (true, '%')] {
        let mut host = host(conversation(), ChatPreset::Assistant);
        host.hooks = hooks;
        let mut harness = harness(host);
        harness.run_steps(4);
        write(&mut harness, &format!("Ask {opener}"));
        harness.run_steps(4);
        let input = harness.rect_of(Role::MultilineTextInput, "Message");
        let list = harness.get_by_role(Role::ListBox).rect();
        assert!(list.bottom() <= input.top(), "{list} over {input}");
        let at = egui::pos2(input.left() + 6.0, input.center().y);
        crate::support::click_with(&mut harness, egui::PointerButton::Primary, at);
        harness.run_steps(3);
        crate::support::type_letters(&mut harness, "x");
        harness.run_steps(2);
        assert!(value(&harness).contains('x'), "{opener}");
    }
}

// RC-CHAT-TRANSCRIPT-2.2: a reply without a bubble that ended in an error is not outlined; its
// error line says so. A bubble is.
#[test]
fn only_a_bubble_is_outlined_for_an_error() {
    for (author, outlined) in [("bot", false), ("me", true)] {
        let mut harness = window(egui::vec2(700.0, 500.0), move |ui| {
            let mut failed = message("m1", Some(author), "2026-03-02T10:00:00Z", "Half an answer");
            failed.status = ChatStatus::Error;
            failed.error = Some("The line was cut.".to_owned());
            let _ = Chat::new("failed", &[failed], &people(), "me")
                .preset(ChatPreset::Assistant)
                .now(NOW)
                .show(ui);
        });
        harness.run_steps(4);
        let theme = rusty_components::Theme::of_ctx(&harness.ctx);
        let text = crate::drawing::painted_text(&harness, "Half an answer").rect;
        let rings = crate::drawing::rings_in(&harness.output().shapes, theme.tokens.danger.color());
        let around = rings.iter().any(|(ring, _)| ring.contains_rect(text));
        assert_eq!(around, outlined, "{author}: {rings:?}");
        assert!(
            harness
                .query_all_by_label("The line was cut.")
                .next()
                .is_some()
        );
    }
}
