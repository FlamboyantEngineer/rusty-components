//! Behaviour of the chat, driven by role and label as a user would.

use egui::accesskit::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    Chat, ChatMessageData, ChatPart, ChatParticipant, ChatPreset, ChatResponse, ChatStatus,
    ChatTextPart, PresenceStatus, Submission, ToolApproval, ToolCallData, ToolCallStatus,
};

/// 2026-03-02 10:05 UTC.
const NOW: f64 = 1_772_445_900.0;

struct Host {
    messages: Vec<ChatMessageData>,
    preset: ChatPreset,
    typing: Vec<String>,
    submission: Submission,
    events: Vec<String>,
    title: Option<&'static str>,
    disclaimer: Option<&'static str>,
}

fn text(text: &str) -> ChatPart {
    ChatPart::Text(ChatTextPart {
        text: text.to_owned(),
        ..ChatTextPart::default()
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
        typing: Vec::new(),
        submission: Submission::Idle,
        events: Vec::new(),
        title: None,
        disclaimer: None,
    }
}

fn record(host: &mut Host, out: &ChatResponse) {
    if let Some(sent) = &out.sent {
        host.events.push(format!(
            "sent {} reply_to {}",
            sent.text,
            sent.reply_to.as_deref().unwrap_or("-")
        ));
    }
    if let Some((id, edit)) = &out.edited {
        host.events.push(format!("edited {id} {}", edit.text));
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
}

fn harness(host: Host) -> Harness<'static, Host> {
    Harness::builder()
        .with_size(egui::vec2(720.0, 640.0))
        .build_ui_state(
            |ui, host: &mut Host| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                let participants = people();
                let mut chat = Chat::new("chat", &host.messages, &participants, "me")
                    .conversation("c1")
                    .preset(host.preset)
                    .typing(&host.typing)
                    .now(NOW)
                    .composer(true)
                    .placeholder("Write a message")
                    .submission(host.submission)
                    .replies(true)
                    .reacts(true)
                    .edits(true)
                    .deletes(true)
                    .retries(true)
                    .approvals(true, true, false);
                if let Some(title) = host.title {
                    chat = chat.title(title);
                }
                if let Some(disclaimer) = host.disclaimer {
                    chat = chat.disclaimer(disclaimer);
                }
                let out = chat.show(ui);
                record(host, &out);
            },
            host,
        )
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
    harness.get_by_role_and_label(Role::Button, "Retry").click();
    harness.run();
    assert_eq!(harness.state().events, ["retried m3"]);
}

#[test]
fn rc_chat_2_3_reply_quotes_and_ends_on_acceptance() {
    let mut harness = harness(host(conversation(), ChatPreset::Standard));
    harness.run();
    harness.get_by_label("Who brings the map?").hover();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Reply").click();
    harness.run();
    harness.get_by_label("Replying to");
    harness.get_by_role_and_label(Role::Button, "Cancel reply");
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Message")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Message")
        .type_text("Me too");
    harness.run();
    harness.key_press(egui::Key::Enter);
    harness.run();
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
    harness.get_by_role_and_label(Role::Button, "Reply").click();
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Cancel reply")
        .click();
    harness.run();
    assert_eq!(harness.query_all_by_label("Replying to").count(), 0);

    harness.get_by_label("Who brings the map?").hover();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Reply").click();
    harness.run();
    harness.state_mut().messages[0].deleted = true;
    harness.run();
    assert_eq!(harness.query_all_by_label("Replying to").count(), 0);
}

#[test]
fn rc_chat_2_4_edit_with_up_and_save() {
    let mut harness = harness(host(conversation(), ChatPreset::Standard));
    harness.run();
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Message")
        .click();
    harness.run();
    harness.key_press(egui::Key::ArrowUp);
    harness.run();
    harness.get_by_label("Editing your message");
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Message")
        .type_text(" Twice.");
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Save").click();
    harness.run();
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
    harness.state_mut().messages[1].parts =
        vec![ChatPart::ToolCall(rusty_components::ChatToolCallPart {
            call,
            grouping: rusty_components::ToolGrouping::Standalone,
            default_expanded: None,
        })];
    harness.run_steps(4);
    assert_eq!(harness.query_all_by_label_contains("Thinking").count(), 0);
    harness
        .get_by_role_and_label(Role::Button, "Approve")
        .click();
    harness.run_steps(4);
    assert_eq!(harness.state().events, ["approved r1 c1"]);
    assert_eq!(harness.state().messages[1].status, ChatStatus::Streaming);
}

#[test]
fn rc_chat_1_6_standard_preset_hides_assistant_parts() {
    let mut reply = message("r1", Some("bot"), "2026-03-02T10:00:05Z", "Done.");
    let call = ToolCallData::new("c1", "search_notes");
    reply.parts.insert(
        0,
        ChatPart::ToolCall(rusty_components::ChatToolCallPart {
            call,
            grouping: rusty_components::ToolGrouping::Standalone,
            default_expanded: None,
        }),
    );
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
