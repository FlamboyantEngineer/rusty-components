//! Operations on a reply's parts: adding, updating and settling them (`chat-stream-parts.ts`).

use super::ChatStreamContext;
use crate::{
    ApprovalDecision, AttachmentData, ChatFilesPart, ChatMessageData, ChatPart, ChatQuestionStatus,
    ChatSource, ChatSourcesPart, ChatStatus, CompactionStatus, ReasoningStatus, TextStatus,
    ToolCallStatus,
};

/// How a reply ended: complete, stopped by the reader, or failed (`ChatReplyOutcome`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatReplyOutcome {
    /// The stream finished.
    Complete,
    /// The reader stopped it.
    Cancelled,
    /// It failed, with the reason to show.
    Error(String),
}

/// The id of a reply's one sources part, by which the reader's choice to open it is kept.
const SOURCES_PART_ID: &str = "sources";

/// Completes the streaming text and reasoning parts, except those `keep` matches, so a new part
/// starts after them (RC-CHAT-STREAM-2.1, RC-CHAT-STREAM-2.2).
pub(super) fn close_open_parts(
    parts: &mut [ChatPart],
    context: &ChatStreamContext<'_>,
    keep: impl Fn(&ChatPart) -> bool,
) {
    for part in parts.iter_mut() {
        if keep(part) {
            continue;
        }
        match part {
            ChatPart::Text(text) if text.status == TextStatus::Streaming => {
                text.status = TextStatus::Complete;
            }
            ChatPart::Reasoning(reasoning) if reasoning.status == ReasoningStatus::Streaming => {
                reasoning.status = ReasoningStatus::Complete;
                if reasoning.duration_ms.is_none() {
                    reasoning.duration_ms = context.elapsed(&reasoning.id);
                }
            }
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
            | ChatPart::Custom(_) => {}
        }
    }
}

/// The index of the part of `kind` with `id`.
pub(super) fn find_part<'p>(
    parts: &'p mut [ChatPart],
    kind: &str,
    id: &str,
) -> Option<&'p mut ChatPart> {
    parts
        .iter_mut()
        .find(|part| part.kind() == kind && part.id() == Some(id))
}

/// Closes the open parts and adds `part` at the end, or, when a part of its kind has its id,
/// merges it into that part in place, keeping that part's status and leaving the open parts
/// open (RC-CHAT-STREAM-2.5).
pub(super) fn add_part(parts: &mut Vec<ChatPart>, part: ChatPart, context: &ChatStreamContext<'_>) {
    let existing = part.id().and_then(|id| {
        parts
            .iter()
            .position(|other| other.kind() == part.kind() && other.id() == Some(id))
    });
    let Some(existing) = existing.and_then(|index| parts.get_mut(index)) else {
        close_open_parts(parts, context, |_| false);
        parts.push(part);
        return;
    };
    match (existing, part) {
        (ChatPart::Question(old), ChatPart::Question(new)) => {
            // Keeps its status and the reader's answers.
            old.questions = new.questions;
        }
        (ChatPart::Plan(old), ChatPart::Plan(new)) => {
            old.title = new.title;
            old.steps = new.steps;
        }
        (ChatPart::Compaction(old), ChatPart::Compaction(new)) => {
            old.status = new.status;
            old.tokens_before = new.tokens_before.or(old.tokens_before);
            old.tokens_after = new.tokens_after.or(old.tokens_after);
        }
        (slot, part) => *slot = part,
    }
}

/// Adds a source to the reply's sources part, which starts where the first source arrives, or
/// replaces the source with its id (RC-CHAT-STREAM-2.6).
pub(super) fn append_source(parts: &mut Vec<ChatPart>, source: ChatSource) {
    let sources = parts.iter_mut().find_map(|part| match part {
        ChatPart::Sources(sources) => Some(sources),
        ChatPart::Text(_)
        | ChatPart::Reasoning(_)
        | ChatPart::ToolCall(_)
        | ChatPart::Question(_)
        | ChatPart::Plan(_)
        | ChatPart::Compaction(_)
        | ChatPart::Files(_)
        | ChatPart::Code(_)
        | ChatPart::Diff(_)
        | ChatPart::Custom(_) => None,
    });
    let Some(sources) = sources else {
        parts.push(ChatPart::Sources(ChatSourcesPart {
            id: Some(SOURCES_PART_ID.to_owned()),
            sources: vec![source],
        }));
        return;
    };
    let same = source.id.as_ref().and_then(|id| {
        sources
            .sources
            .iter_mut()
            .find(|entry| entry.id.as_ref() == Some(id))
    });
    match same {
        Some(entry) => *entry = source,
        None => sources.sources.push(source),
    }
}

/// Adds a file to the files part just before it, or starts a files part.
pub(super) fn append_file(parts: &mut Vec<ChatPart>, attachment: AttachmentData) {
    if let Some(ChatPart::Files(files)) = parts.last_mut() {
        match files.attachments.iter_mut().find(|a| a.id == attachment.id) {
            Some(entry) => *entry = attachment,
            None => files.attachments.push(attachment),
        }
        return;
    }
    parts.push(ChatPart::Files(ChatFilesPart {
        id: None,
        attachments: vec![attachment],
    }));
}

/// Whether the reader approved the call, or it was approved for them.
fn is_approved(call: &crate::ToolCallData) -> bool {
    call.approval.as_ref().is_some_and(|approval| {
        approval.auto_approved
            || matches!(
                approval.decision,
                Some(ApprovalDecision::Approved | ApprovalDecision::Always)
            )
    })
}

/// Settles a part as the stream ends: approved running calls go on after a successful stream;
/// other unfinished calls are cancelled; a cut stream also cancels waiting approvals and
/// dismisses pending questions.
fn settle_part(part: &mut ChatPart, outcome: &ChatReplyOutcome) {
    let cut = *outcome != ChatReplyOutcome::Complete;
    match part {
        ChatPart::ToolCall(tool) => {
            let call = &mut tool.call;
            if !cut && call.status == ToolCallStatus::Running && is_approved(call) {
                return;
            }
            let waiting = call.approval_pending();
            let unfinished = matches!(
                call.status,
                ToolCallStatus::Pending | ToolCallStatus::Running
            );
            if unfinished || (cut && waiting) {
                call.status = ToolCallStatus::Cancelled;
            }
        }
        ChatPart::Question(question) if cut && question.status == ChatQuestionStatus::Pending => {
            question.status = ChatQuestionStatus::Dismissed;
        }
        ChatPart::Compaction(part) if part.status == CompactionStatus::Running => {
            part.status = if cut {
                CompactionStatus::Stopped
            } else {
                CompactionStatus::Complete
            };
        }
        ChatPart::Text(_)
        | ChatPart::Reasoning(_)
        | ChatPart::Question(_)
        | ChatPart::Plan(_)
        | ChatPart::Compaction(_)
        | ChatPart::Sources(_)
        | ChatPart::Files(_)
        | ChatPart::Code(_)
        | ChatPart::Diff(_)
        | ChatPart::Custom(_) => {}
    }
}

/// Ends the reply (`endChatReply`, RC-CHAT-STREAM-2.7): streaming parts complete, its status line
/// clears, and its parts settle by `outcome`. A complete or stopped reply drops an earlier
/// error; a failed one shows its reason.
pub fn end_chat_reply(
    reply: &mut ChatMessageData,
    outcome: &ChatReplyOutcome,
    context: &ChatStreamContext<'_>,
) {
    close_open_parts(&mut reply.parts, context, |_| false);
    for part in &mut reply.parts {
        settle_part(part, outcome);
    }
    reply.status_text = None;
    match outcome {
        ChatReplyOutcome::Complete => {
            reply.status = ChatStatus::Complete;
            reply.error = None;
        }
        ChatReplyOutcome::Cancelled => {
            reply.status = ChatStatus::Cancelled;
            reply.error = None;
        }
        ChatReplyOutcome::Error(error) => {
            reply.status = ChatStatus::Error;
            reply.error = Some(error.clone());
        }
    }
}

/// Cancels the reply's pending and running tool calls, once nothing will continue it
/// (`cancelUnfinishedCalls`). Returns whether any changed.
pub fn cancel_unfinished_calls(reply: &mut ChatMessageData) -> bool {
    let mut changed = false;
    for part in &mut reply.parts {
        if let ChatPart::ToolCall(tool) = part
            && matches!(
                tool.call.status,
                ToolCallStatus::Pending | ToolCallStatus::Running
            )
        {
            tool.call.status = ToolCallStatus::Cancelled;
            changed = true;
        }
    }
    changed
}
