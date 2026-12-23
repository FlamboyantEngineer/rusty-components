//! Pure operations on the conversation for the reader's side: their messages, the parts that
//! wait for them, their responses and the requests a reply made (`chat-reply.ts`,
//! `chat-requests.ts`).

use std::collections::{HashMap, HashSet};

use super::ChatReaderResponse;
use crate::{
    ApprovalDecision, ChatFilesPart, ChatMessageData, ChatPart, ChatQuestionStatus,
    ChatQueuedMessage, ChatRequestTarget, ChatStatus, ChatStreamEvent, ChatTextPart, ToolApproval,
    ToolCallData, ToolCallStatus,
};

/// Whether the part waits for the reader: an approval request without a decision, or a pending
/// question card (`isAwaitingReader`, RC-CHAT-CONTROLLER-2.5). A reply that holds one waits for
/// the reader rather than streaming.
pub fn is_awaiting_reader(part: &ChatPart) -> bool {
    match part {
        ChatPart::Question(question) => question.status == ChatQuestionStatus::Pending,
        ChatPart::ToolCall(tool) => {
            tool.call.status == ToolCallStatus::ApprovalRequested
                && tool
                    .call
                    .approval
                    .as_ref()
                    .is_none_or(|approval| approval.decision.is_none())
        }
        ChatPart::Text(_)
        | ChatPart::Reasoning(_)
        | ChatPart::Plan(_)
        | ChatPart::Sources(_)
        | ChatPart::Files(_)
        | ChatPart::Code(_)
        | ChatPart::Diff(_)
        | ChatPart::Custom(_) => false,
    }
}

/// What kind of response a request takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ResponseKind {
    Approval,
    Question,
}

impl ChatReaderResponse {
    pub(super) fn kind(&self) -> ResponseKind {
        match self {
            Self::Approval { .. } => ResponseKind::Approval,
            Self::Question { .. } => ResponseKind::Question,
        }
    }
}

/// Whether the response is of the kind the part asks for: a decision on a call, answers to a card.
fn fits_response(part: &ChatPart, response: &ChatReaderResponse) -> bool {
    match response.kind() {
        ResponseKind::Question => matches!(part, ChatPart::Question(_)),
        ResponseKind::Approval => matches!(part, ChatPart::ToolCall(_)),
    }
}

/// Whether the part `id` waits for the reader and the response fits it.
fn takes_response(part: &ChatPart, id: &str, response: &ChatReaderResponse) -> bool {
    part.id() == Some(id) && is_awaiting_reader(part) && fits_response(part, response)
}

/// Whether the message has ended for good: deleted, stopped or failed.
pub(super) fn is_closed(message: &ChatMessageData) -> bool {
    message.deleted || matches!(message.status, ChatStatus::Cancelled | ChatStatus::Error)
}

/// The index of the targeted message when its part waits for this response; only that message
/// accepts it.
pub(super) fn find_awaiting_message(
    messages: &[ChatMessageData],
    target: &ChatRequestTarget,
    response: &ChatReaderResponse,
) -> Option<usize> {
    let (index, message) = messages
        .iter()
        .enumerate()
        .find(|(_, m)| m.id == target.message_id)?;
    (!is_closed(message)
        && message
            .parts
            .iter()
            .any(|part| takes_response(part, &target.part_id, response)))
    .then_some(index)
}

/// The response that dismisses a part waiting for the reader: a denial, or a dismissed card.
pub(super) fn to_dismissal(part: &ChatPart) -> ChatReaderResponse {
    match part {
        ChatPart::Question(_) => ChatReaderResponse::Question {
            status: ChatQuestionStatus::Dismissed,
            answers: Vec::new(),
        },
        ChatPart::Text(_)
        | ChatPart::Reasoning(_)
        | ChatPart::ToolCall(_)
        | ChatPart::Plan(_)
        | ChatPart::Sources(_)
        | ChatPart::Files(_)
        | ChatPart::Code(_)
        | ChatPart::Diff(_)
        | ChatPart::Custom(_) => ChatReaderResponse::Approval {
            decision: ApprovalDecision::Denied,
            reason: None,
            auto_approved: false,
        },
    }
}

/// Records the reader's response on the part `id` while it waits for them: an approved or
/// always-allowed call runs, a denied one is denied, a question is answered or dismissed.
pub(super) fn record_response(
    message: &mut ChatMessageData,
    id: &str,
    response: &ChatReaderResponse,
) {
    for part in &mut message.parts {
        if !takes_response(part, id, response) {
            continue;
        }
        match (part, response) {
            (ChatPart::Question(question), ChatReaderResponse::Question { status, answers }) => {
                question.status = *status;
                if *status == ChatQuestionStatus::Answered {
                    question.answers.clone_from(answers);
                }
            }
            (
                ChatPart::ToolCall(tool),
                ChatReaderResponse::Approval {
                    decision, reason, ..
                },
            ) => {
                let approval = tool.call.approval.get_or_insert_with(ToolApproval::default);
                approval.decision = Some(*decision);
                if reason.is_some() {
                    approval.reason.clone_from(reason);
                }
                tool.call.status = if *decision == ApprovalDecision::Denied {
                    ToolCallStatus::Denied
                } else {
                    ToolCallStatus::Running
                };
            }
            _ => {}
        }
    }
}

/// The reader's message: the files it carries, then its text with the mentions and commands.
pub(super) fn create_outgoing_message(
    outgoing: ChatQueuedMessage,
    author_id: &str,
    created_at: String,
) -> ChatMessageData {
    let ChatQueuedMessage {
        id,
        text,
        tokens,
        reply_to,
        attachments,
    } = outgoing;
    let mut parts = Vec::new();
    if !attachments.is_empty() {
        parts.push(ChatPart::Files(ChatFilesPart {
            id: None,
            attachments,
        }));
    }
    if !text.is_empty() {
        parts.push(ChatPart::Text(ChatTextPart {
            text,
            tokens,
            ..ChatTextPart::default()
        }));
    }
    let mut message = ChatMessageData::new(id, Some(author_id), created_at, parts);
    message.reply_to = reply_to;
    message
}

/// What a tool call does, which a decided approval must keep.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CallInputs {
    name: String,
    target: Option<String>,
    args: Option<String>,
}

impl CallInputs {
    fn of(call: &ToolCallData) -> Self {
        Self {
            name: call.name.clone(),
            target: call.target.clone(),
            args: call.args.clone(),
        }
    }

    pub(super) fn same_as(&self, call: &ToolCallData) -> bool {
        self.name == call.name && self.target == call.target && self.args == call.args
    }
}

/// The requests each reply made, by message id then part id: a call's inputs, or none for a
/// question. Emitted and restored requests reserve their ids; a removed card keeps its id.
pub(super) type Requests = HashMap<String, HashMap<String, Option<CallInputs>>>;

fn remember(requests: &mut Requests, message_id: &str, id: &str, inputs: Option<CallInputs>) {
    requests
        .entry(message_id.to_owned())
        .or_default()
        .entry(id.to_owned())
        .or_insert(inputs);
}

/// Reserves the requests the messages already hold.
pub(super) fn remember_requests(requests: &mut Requests, messages: &[ChatMessageData]) {
    for message in messages {
        for part in &message.parts {
            match part {
                ChatPart::Question(question) => remember(requests, &message.id, &question.id, None),
                ChatPart::ToolCall(tool)
                    if tool.call.approval.is_some()
                        || tool.call.status == ToolCallStatus::ApprovalRequested =>
                {
                    remember(
                        requests,
                        &message.id,
                        &tool.call.id,
                        Some(CallInputs::of(&tool.call)),
                    );
                }
                ChatPart::Text(_)
                | ChatPart::Reasoning(_)
                | ChatPart::ToolCall(_)
                | ChatPart::Plan(_)
                | ChatPart::Sources(_)
                | ChatPart::Files(_)
                | ChatPart::Code(_)
                | ChatPart::Diff(_)
                | ChatPart::Custom(_) => {}
            }
        }
    }
}

/// The reply whose host edit changed what a requested call does, which is never published.
pub(super) fn find_changed_approval(
    requests: &Requests,
    messages: &[ChatMessageData],
) -> Option<String> {
    messages.iter().find_map(|message| {
        let reply = requests.get(&message.id)?;
        message
            .parts
            .iter()
            .any(|part| match part {
                ChatPart::ToolCall(tool) => reply
                    .get(&tool.call.id)
                    .and_then(Option::as_ref)
                    .is_some_and(|inputs| !inputs.same_as(&tool.call)),
                ChatPart::Text(_)
                | ChatPart::Reasoning(_)
                | ChatPart::Question(_)
                | ChatPart::Plan(_)
                | ChatPart::Sources(_)
                | ChatPart::Files(_)
                | ChatPart::Code(_)
                | ChatPart::Diff(_)
                | ChatPart::Custom(_) => false,
            })
            .then(|| message.id.clone())
    })
}

/// Registers the request an event makes against its reply; `false` refuses it: a repeated id, an
/// awaited request in a deleted reply, or an awaited approval of a call that is not live.
pub(super) fn register_request(
    requests: &mut Requests,
    reply: Option<&ChatMessageData>,
    event: &ChatStreamEvent,
) -> bool {
    let (id, awaits, question) = match event {
        ChatStreamEvent::ApprovalRequest { id, awaits, .. } => (id, *awaits, false),
        ChatStreamEvent::Question { id, awaits, .. } => (id, *awaits, true),
        ChatStreamEvent::TextDelta(_)
        | ChatStreamEvent::ReasoningDelta { .. }
        | ChatStreamEvent::ReasoningEnd { .. }
        | ChatStreamEvent::ToolCall(_)
        | ChatStreamEvent::ToolResult { .. }
        | ChatStreamEvent::Plan { .. }
        | ChatStreamEvent::PlanStep { .. }
        | ChatStreamEvent::Source(_)
        | ChatStreamEvent::File(_)
        | ChatStreamEvent::Code(_)
        | ChatStreamEvent::Diff(_)
        | ChatStreamEvent::Custom(_)
        | ChatStreamEvent::Reaction { .. }
        | ChatStreamEvent::Status(_)
        | ChatStreamEvent::Finish
        | ChatStreamEvent::Error(_) => return true,
    };
    let Some(reply) = reply else {
        return !awaits;
    };
    if requests
        .get(&reply.id)
        .is_some_and(|known| known.contains_key(id))
    {
        return false;
    }
    if awaits && reply.deleted {
        return false;
    }
    if question {
        remember(requests, &reply.id, id, None);
        return true;
    }
    let call = reply.parts.iter().find_map(|part| match part {
        ChatPart::ToolCall(tool) if &tool.call.id == id => Some(&tool.call),
        ChatPart::Text(_)
        | ChatPart::Reasoning(_)
        | ChatPart::ToolCall(_)
        | ChatPart::Question(_)
        | ChatPart::Plan(_)
        | ChatPart::Sources(_)
        | ChatPart::Files(_)
        | ChatPart::Code(_)
        | ChatPart::Diff(_)
        | ChatPart::Custom(_) => None,
    });
    let Some(call) = call else {
        return !awaits;
    };
    if awaits
        && !matches!(
            call.status,
            ToolCallStatus::Pending | ToolCallStatus::Running
        )
    {
        return false;
    }
    remember(requests, &reply.id, id, Some(CallInputs::of(call)));
    true
}

/// Whether the message still holds a response to one of the scheduled parts; an unrelated
/// replacement under the same id has none to continue with.
pub(super) fn has_current_response(message: &ChatMessageData, targets: &HashSet<String>) -> bool {
    message.parts.iter().any(|part| match part {
        ChatPart::Question(question) => {
            targets.contains(&question.id) && question.status != ChatQuestionStatus::Pending
        }
        ChatPart::ToolCall(tool) => {
            targets.contains(&tool.call.id)
                && tool
                    .call
                    .approval
                    .as_ref()
                    .is_some_and(|approval| approval.decision.is_some() || approval.auto_approved)
        }
        ChatPart::Text(_)
        | ChatPart::Reasoning(_)
        | ChatPart::Plan(_)
        | ChatPart::Sources(_)
        | ChatPart::Files(_)
        | ChatPart::Code(_)
        | ChatPart::Diff(_)
        | ChatPart::Custom(_) => false,
    })
}
