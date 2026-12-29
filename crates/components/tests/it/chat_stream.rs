//! The chat message model and the reducer that folds a streamed reply into it.

use rusty_components::{
    ApprovalDecision, AttachmentData, ChangedApprovedCall, ChatCodePart, ChatMessageData, ChatPart,
    ChatPlanStep, ChatQuestionAnswer, ChatQuestionItem, ChatQuestionStatus, ChatReaction,
    ChatReactionChange, ChatReplyOutcome, ChatSource, ChatStatus, ChatStreamContext,
    ChatStreamEvent, PlanStepStatus, QuestionSelection, ReasoningStatus, TextStatus, ToolCallEvent,
    ToolCallStatus, cancel_unfinished_calls, end_chat_reply, reduce_chat_stream,
    set_message_reaction,
};

fn reply() -> ChatMessageData {
    ChatMessageData::streaming_reply("r1", "assistant", "2026-03-02T10:00:00Z")
}

fn fold(reply: &mut ChatMessageData, events: &[ChatStreamEvent]) {
    for event in events {
        reduce_chat_stream(reply, event, &ChatStreamContext::default()).expect("event folds");
    }
}

fn text(s: &str) -> ChatStreamEvent {
    ChatStreamEvent::TextDelta(s.to_owned())
}

fn call(id: &str, name: &str, args: Option<&str>) -> ChatStreamEvent {
    ChatStreamEvent::ToolCall(ToolCallEvent {
        id: id.to_owned(),
        name: name.to_owned(),
        args: args.map(str::to_owned),
        ..ToolCallEvent::default()
    })
}

fn kinds(reply: &ChatMessageData) -> Vec<&'static str> {
    reply.parts.iter().map(ChatPart::kind).collect()
}

fn texts(reply: &ChatMessageData) -> Vec<(String, TextStatus)> {
    reply
        .parts
        .iter()
        .filter_map(|part| match part {
            ChatPart::Text(text) => Some((text.text.clone(), text.status)),
            ChatPart::Reasoning(_)
            | ChatPart::ToolCall(_)
            | ChatPart::Question(_)
            | ChatPart::Plan(_)
            | ChatPart::Compaction(_)
            | ChatPart::Sources(_)
            | ChatPart::Files(_)
            | ChatPart::Code(_)
            | ChatPart::Diff(_)
            | ChatPart::Custom(_) => None,
        })
        .collect()
}

fn tool(reply: &ChatMessageData, id: &str) -> rusty_components::ToolCallData {
    reply
        .parts
        .iter()
        .find_map(|part| match part {
            ChatPart::ToolCall(tool) if tool.call.id == id => Some(tool.call.clone()),
            ChatPart::Text(_)
            | ChatPart::Reasoning(_)
            | ChatPart::ToolCall(_)
            | ChatPart::Question(_)
            | ChatPart::Plan(_)
            | ChatPart::Compaction(_)
            | ChatPart::Sources(_)
            | ChatPart::Files(_)
            | ChatPart::Code(_)
            | ChatPart::Diff(_)
            | ChatPart::Custom(_) => None,
        })
        .expect("the call is in the reply")
}

// RC-CHAT-STREAM-1.1, 1.2: replies start streaming; reactions are added, taken back, or left
// alone for an unknown id, a repeat or a summary.
#[test]
fn rc_chat_stream_1_1_and_1_2_messages_and_reactions() {
    let started = reply();
    assert_eq!(started.status, ChatStatus::Streaming);
    assert_eq!(started.author_id.as_deref(), Some("assistant"));
    assert_eq!(started.parts.len(), 0);

    let mut messages = vec![ChatMessageData::new(
        "m1",
        Some("reader"),
        "2026-03-02T09:59:00Z",
        vec![],
    )];
    messages[0].reactions = vec![ChatReaction::by("👍", ["ana"])];
    let change = ChatReactionChange {
        emoji: "👍".to_owned(),
        participant_id: "assistant".to_owned(),
        reacted: true,
    };
    assert!(set_message_reaction(&mut messages, "m1", &change));
    assert_eq!(
        messages[0].reactions[0].participant_ids,
        Some(vec!["ana".to_owned(), "assistant".to_owned()])
    );
    assert!(
        !set_message_reaction(&mut messages, "m1", &change),
        "already reacts"
    );
    assert!(!set_message_reaction(&mut messages, "missing", &change));
    // Taken back, the participant leaves the reaction.
    let back = ChatReactionChange {
        reacted: false,
        ..change.clone()
    };
    assert!(set_message_reaction(&mut messages, "m1", &back));
    assert_eq!(
        messages[0].reactions[0].participant_ids,
        Some(vec!["ana".to_owned()])
    );
    // A summary reaction has no participants to change.
    messages[0].reactions = vec![ChatReaction::summary("👍", 4, false)];
    assert!(!set_message_reaction(&mut messages, "m1", &change));
    assert_eq!(
        messages[0].reactions,
        [ChatReaction::summary("👍", 4, false)]
    );
}

#[test]
fn rc_chat_stream_2_1_text_appends_until_another_part() {
    let mut r = reply();
    fold(
        &mut r,
        &[
            text("Hello"),
            text(", world [1]"),
            ChatStreamEvent::Source(ChatSource::new("Guide").id("s1")),
            text(" and more"),
            call("c1", "search", None),
            text("After the call"),
        ],
    );
    assert_eq!(kinds(&r), ["text", "sources", "tool-call", "text"]);
    assert_eq!(
        texts(&r),
        [
            ("Hello, world [1] and more".to_owned(), TextStatus::Complete),
            ("After the call".to_owned(), TextStatus::Streaming),
        ]
    );
}

#[test]
fn rc_chat_stream_2_2_reasoning_streams_and_completes() {
    let elapsed = |id: &str| (id == "think").then_some(1500);
    let context = ChatStreamContext {
        elapsed: Some(&elapsed),
        ..ChatStreamContext::default()
    };
    let mut r = reply();
    for event in [
        ChatStreamEvent::ReasoningDelta {
            id: "think".to_owned(),
            text: "Look ".to_owned(),
        },
        ChatStreamEvent::ReasoningDelta {
            id: "think".to_owned(),
            text: "closer".to_owned(),
        },
        text("Answer"),
        ChatStreamEvent::ReasoningDelta {
            id: "again".to_owned(),
            text: "Hm".to_owned(),
        },
        ChatStreamEvent::ReasoningEnd {
            id: "again".to_owned(),
            duration_ms: Some(20),
        },
    ] {
        reduce_chat_stream(&mut r, &event, &context).expect("folds");
    }
    let reasoning: Vec<_> = r
        .parts
        .iter()
        .filter_map(|part| match part {
            ChatPart::Reasoning(part) => Some((part.text.clone(), part.status, part.duration_ms)),
            ChatPart::Text(_)
            | ChatPart::ToolCall(_)
            | ChatPart::Question(_)
            | ChatPart::Plan(_)
            | ChatPart::Compaction(_)
            | ChatPart::Sources(_)
            | ChatPart::Files(_)
            | ChatPart::Code(_)
            | ChatPart::Diff(_)
            | ChatPart::Custom(_) => None,
        })
        .collect();
    assert_eq!(
        reasoning,
        [
            (
                "Look closer".to_owned(),
                ReasoningStatus::Complete,
                Some(1500)
            ),
            ("Hm".to_owned(), ReasoningStatus::Complete, Some(20)),
        ]
    );
    assert_eq!(texts(&r), [("Answer".to_owned(), TextStatus::Complete)]);
}

#[test]
fn rc_chat_stream_2_3_tool_calls_merge_and_finish() {
    let mut r = reply();
    fold(
        &mut r,
        &[
            call("c1", "read_file", Some("{\"path\":")),
            call("c1", "read_file", Some("{\"path\":\"notes.md\"}")),
            ChatStreamEvent::ToolResult {
                id: "c1".to_owned(),
                result: Some("# Notes".to_owned()),
                error: None,
                duration_ms: Some(40),
            },
            call("c2", "fetch", None),
            ChatStreamEvent::ToolResult {
                id: "c2".to_owned(),
                result: None,
                error: Some("Timed out".to_owned()),
                duration_ms: None,
            },
            ChatStreamEvent::ToolResult {
                id: "missing".to_owned(),
                result: None,
                error: None,
                duration_ms: None,
            },
        ],
    );
    let first = tool(&r, "c1");
    assert_eq!(first.status, ToolCallStatus::Succeeded);
    assert_eq!(first.args.as_deref(), Some("{\"path\":\"notes.md\"}"));
    assert_eq!(first.result.as_deref(), Some("# Notes"));
    assert_eq!(first.duration_ms, Some(40));
    let second = tool(&r, "c2");
    assert_eq!(second.status, ToolCallStatus::Failed);
    assert_eq!(second.error.as_deref(), Some("Timed out"));
    assert_eq!(
        r.parts.len(),
        2,
        "a result for an unknown call adds nothing"
    );
}

#[test]
fn rc_chat_stream_2_3_approved_inputs_are_fixed() {
    let mut r = reply();
    fold(
        &mut r,
        &[
            call("c1", "delete_file", Some("{\"path\":\"a.txt\"}")),
            ChatStreamEvent::ApprovalRequest {
                id: "c1".to_owned(),
                scope_label: None,
                awaits: false,
            },
        ],
    );
    let changed = reduce_chat_stream(
        &mut r,
        &call("c1", "delete_file", Some("{\"path\":\"b.txt\"}")),
        &ChatStreamContext::default(),
    );
    assert_eq!(
        changed,
        Err(ChangedApprovedCall {
            id: "c1".to_owned()
        })
    );
    assert_eq!(tool(&r, "c1").args.as_deref(), Some("{\"path\":\"a.txt\"}"));

    let relabel = ChatStreamEvent::ToolCall(ToolCallEvent {
        id: "c1".to_owned(),
        name: "delete_file".to_owned(),
        label: Some("Delete a.txt".to_owned()),
        ..ToolCallEvent::default()
    });
    fold(&mut r, &[relabel]);
    let relabelled = tool(&r, "c1");
    assert_eq!(relabelled.label.as_deref(), Some("Delete a.txt"));
    assert_eq!(relabelled.status, ToolCallStatus::ApprovalRequested);
}

#[test]
fn rc_chat_stream_2_4_approvals_ask_or_pass() {
    let allowed = vec!["search".to_owned()];
    let context = ChatStreamContext {
        always_allowed: &allowed,
        ..ChatStreamContext::default()
    };
    let mut r = reply();
    for event in [
        call("c1", "search", None),
        ChatStreamEvent::ApprovalRequest {
            id: "c1".to_owned(),
            scope_label: None,
            awaits: false,
        },
        call("c2", "send_mail", None),
        ChatStreamEvent::ApprovalRequest {
            id: "c2".to_owned(),
            scope_label: Some("Sending mail".to_owned()),
            awaits: false,
        },
    ] {
        reduce_chat_stream(&mut r, &event, &context).expect("folds");
    }
    let auto = tool(&r, "c1");
    assert_eq!(auto.status, ToolCallStatus::Running);
    assert!(auto.approval.expect("recorded").auto_approved);
    let asked = tool(&r, "c2");
    assert_eq!(asked.status, ToolCallStatus::ApprovalRequested);
    let approval = asked.approval.expect("requested");
    assert!(!approval.auto_approved);
    assert_eq!(approval.scope_label.as_deref(), Some("Sending mail"));
}

#[test]
fn rc_chat_stream_2_5_questions_and_plans_merge_in_place() {
    let question = |label: &str| ChatQuestionItem::new("q", label, QuestionSelection::Single);
    let mut r = reply();
    fold(
        &mut r,
        &[
            text("Before"),
            ChatStreamEvent::Question {
                id: "card".to_owned(),
                questions: vec![question("Which?")],
                awaits: false,
            },
            ChatStreamEvent::Plan {
                id: "plan".to_owned(),
                title: None,
                steps: vec![ChatPlanStep::new("a", "Read", PlanStepStatus::InProgress)],
            },
            text("Working"),
        ],
    );
    if let Some(ChatPart::Question(card)) = r.parts.iter_mut().find(|p| p.kind() == "question") {
        card.status = ChatQuestionStatus::Answered;
        card.answers = vec![ChatQuestionAnswer::default()];
    }
    fold(
        &mut r,
        &[
            ChatStreamEvent::Question {
                id: "card".to_owned(),
                questions: vec![question("Which one?")],
                awaits: false,
            },
            ChatStreamEvent::Plan {
                id: "plan".to_owned(),
                title: Some("Steps".to_owned()),
                steps: vec![
                    ChatPlanStep::new("a", "Read", PlanStepStatus::InProgress),
                    ChatPlanStep::new("b", "Write", PlanStepStatus::Pending),
                ],
            },
            ChatStreamEvent::PlanStep {
                plan_id: "plan".to_owned(),
                step_id: "a".to_owned(),
                status: PlanStepStatus::Done,
            },
            text(" on"),
        ],
    );
    assert_eq!(kinds(&r), ["text", "question", "plan", "text"]);
    assert_eq!(
        texts(&r)[1],
        ("Working on".to_owned(), TextStatus::Streaming),
        "stays open"
    );
    let Some(ChatPart::Question(card)) = r.parts.get(1) else {
        panic!("question card")
    };
    assert_eq!(card.status, ChatQuestionStatus::Answered);
    assert_eq!(card.answers.len(), 1);
    assert_eq!(card.questions[0].question, "Which one?");
    let Some(ChatPart::Plan(plan)) = r.parts.get(2) else {
        panic!("plan")
    };
    assert_eq!(plan.title.as_deref(), Some("Steps"));
    let statuses: Vec<_> = plan.steps.iter().map(|s| s.status).collect();
    assert_eq!(statuses, [PlanStepStatus::Done, PlanStepStatus::Pending]);
}

#[test]
fn rc_chat_stream_2_6_sources_files_and_code() {
    let code = |body: &str| {
        ChatStreamEvent::Code(ChatCodePart {
            id: Some("snippet".to_owned()),
            code: body.to_owned(),
            ..ChatCodePart::default()
        })
    };
    let mut r = reply();
    fold(
        &mut r,
        &[
            ChatStreamEvent::Source(ChatSource::new("First").id("s1")),
            ChatStreamEvent::Source(ChatSource::new("Second").id("s2")),
            ChatStreamEvent::Source(ChatSource::new("First, revised").id("s1")),
            ChatStreamEvent::File(AttachmentData::new("f1", "a.csv", "text/csv")),
            ChatStreamEvent::File(AttachmentData::new("f2", "b.csv", "text/csv")),
            code("let a = 1;"),
            code("let a = 2;"),
        ],
    );
    assert_eq!(kinds(&r), ["sources", "files", "code"]);
    let ChatPart::Sources(sources) = &r.parts[0] else {
        panic!("sources")
    };
    assert_eq!(sources.id.as_deref(), Some("sources"));
    let titles: Vec<_> = sources.sources.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(titles, ["First, revised", "Second"]);
    let ChatPart::Files(files) = &r.parts[1] else {
        panic!("files")
    };
    assert_eq!(files.attachments.len(), 2);
    let ChatPart::Code(code) = &r.parts[2] else {
        panic!("code")
    };
    assert_eq!(code.code, "let a = 2;");
}

#[test]
fn rc_chat_stream_2_7_finish_settles_the_reply() {
    let mut r = reply();
    fold(
        &mut r,
        &[
            ChatStreamEvent::Status("Searching…".to_owned()),
            call("approved", "search", None),
            ChatStreamEvent::ApprovalRequest {
                id: "approved".to_owned(),
                scope_label: None,
                awaits: false,
            },
            call("running", "fetch", None),
            text("Done"),
        ],
    );
    assert_eq!(r.status_text.as_deref(), Some("Searching…"));
    if let Some(ChatPart::ToolCall(tool)) = r.parts.first_mut() {
        tool.call.status = ToolCallStatus::Running;
        if let Some(approval) = tool.call.approval.as_mut() {
            approval.decision = Some(ApprovalDecision::Approved);
        }
    }
    r.error = Some("earlier".to_owned());
    fold(&mut r, &[ChatStreamEvent::Finish]);
    assert_eq!(r.status, ChatStatus::Complete);
    assert_eq!(r.error, None);
    assert_eq!(r.status_text, None);
    assert_eq!(
        tool(&r, "approved").status,
        ToolCallStatus::Running,
        "goes on"
    );
    assert_eq!(tool(&r, "running").status, ToolCallStatus::Cancelled);
    assert_eq!(texts(&r), [("Done".to_owned(), TextStatus::Complete)]);
    assert!(cancel_unfinished_calls(&mut r));
    assert_eq!(tool(&r, "approved").status, ToolCallStatus::Cancelled);
    assert!(!cancel_unfinished_calls(&mut r));
}

#[test]
fn rc_chat_stream_2_7_a_cut_stream_cancels_waiting_requests() {
    let mut r = reply();
    fold(
        &mut r,
        &[
            call("c1", "send_mail", None),
            ChatStreamEvent::ApprovalRequest {
                id: "c1".to_owned(),
                scope_label: None,
                awaits: false,
            },
            ChatStreamEvent::Question {
                id: "card".to_owned(),
                questions: Vec::new(),
                awaits: false,
            },
            ChatStreamEvent::Error("The service is busy".to_owned()),
        ],
    );
    assert_eq!(r.status, ChatStatus::Error);
    assert_eq!(r.error.as_deref(), Some("The service is busy"));
    assert_eq!(tool(&r, "c1").status, ToolCallStatus::Cancelled);
    let Some(ChatPart::Question(card)) = r.parts.get(1) else {
        panic!("card")
    };
    assert_eq!(card.status, ChatQuestionStatus::Dismissed);

    let mut stopped = reply();
    fold(&mut stopped, &[text("Partial")]);
    end_chat_reply(
        &mut stopped,
        &ChatReplyOutcome::Cancelled,
        &ChatStreamContext::default(),
    );
    assert_eq!(stopped.status, ChatStatus::Cancelled);
    assert_eq!(
        texts(&stopped),
        [("Partial".to_owned(), TextStatus::Complete)]
    );
}

#[test]
fn rc_chat_stream_2_8_status_and_unknown_parts() {
    let mut r = reply();
    fold(
        &mut r,
        &[
            ChatStreamEvent::Status("Reading…".to_owned()),
            ChatStreamEvent::Status(String::new()),
            ChatStreamEvent::ReasoningEnd {
                id: "none".to_owned(),
                duration_ms: None,
            },
            ChatStreamEvent::PlanStep {
                plan_id: "none".to_owned(),
                step_id: "a".to_owned(),
                status: PlanStepStatus::Done,
            },
            ChatStreamEvent::Reaction {
                emoji: "👍".to_owned(),
                message_id: None,
                reacted: true,
            },
        ],
    );
    assert_eq!(r.status_text, None);
    assert_eq!(r.parts.len(), 0);
    assert_eq!(r.status, ChatStatus::Streaming);
}

// RC-CHAT-STREAM-2.3: a tool result with an empty error text succeeded.
#[test]
fn an_empty_error_is_none() {
    let mut reply = reply();
    fold(
        &mut reply,
        &[
            call("c1", "read_file", Some("{}")),
            ChatStreamEvent::ToolResult {
                id: "c1".to_owned(),
                result: Some("ok".to_owned()),
                error: Some(String::new()),
                duration_ms: None,
            },
        ],
    );
    let call = tool(&reply, "c1");
    assert_eq!(call.status, ToolCallStatus::Succeeded);
    assert_eq!(call.error, None);
}
