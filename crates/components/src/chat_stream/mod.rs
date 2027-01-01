//! The events an assistant's reply streams in, and the reducer that folds them into the reply
//! (`chat-stream.ts`, `specs/CHAT-STREAM.md`).

mod parts;

use std::fmt;

pub use parts::{ChatReplyOutcome, cancel_unfinished_calls, end_chat_reply};
use parts::{add_part, append_file, append_source, close_open_parts, find_part};

use crate::{
    AttachmentData, ChatCodePart, ChatCompactionPart, ChatCustomPart, ChatDiffPart,
    ChatMessageData, ChatPart, ChatPlanPart, ChatPlanStep, ChatQuestionData, ChatQuestionItem,
    ChatQuestionStatus, ChatReasoningPart, ChatSource, ChatTextPart, ChatToolCallPart,
    ChatToolKind, PlanStepStatus, ReasoningFormat, ReasoningStatus, TextStatus, ToolApproval,
    ToolCallData, ToolCallStatus, ToolGrouping,
};

/// How long the part or call with an id has run, in milliseconds.
pub type Elapsed<'a> = dyn Fn(&str) -> Option<u64> + 'a;

/// What the reducer reads besides the event: the reader's settings and the clock
/// (`ChatStreamContext`).
#[derive(Clone, Copy, Default)]
pub struct ChatStreamContext<'a> {
    /// The tools the reader always allows: their approval requests are approved without asking.
    pub always_allowed: &'a [String],
    /// Whether every approval request is approved without asking, as at an approval level that
    /// approves on its own (RC-CHAT-CONTROLLER-5.3).
    pub auto_approves: bool,
    /// How long the reasoning part or tool call `id` has run, in milliseconds, for those the
    /// stream does not time.
    pub elapsed: Option<&'a Elapsed<'a>>,
}

impl fmt::Debug for ChatStreamContext<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChatStreamContext")
            .field("always_allowed", &self.always_allowed)
            .field("auto_approves", &self.auto_approves)
            .field("elapsed", &self.elapsed.map(|_| ".."))
            .finish()
    }
}

impl ChatStreamContext<'_> {
    fn elapsed(&self, id: &str) -> Option<u64> {
        self.elapsed.and_then(|elapsed| elapsed(id))
    }
}

/// A tool call starting, or new fields for one (`tool-call`): each field given replaces the
/// call's; status, approval and result belong to the reducer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolCallEvent {
    /// Identifies the call.
    pub id: String,
    /// The tool's name.
    pub name: String,
    /// A label in place of the one derived from the name.
    pub label: Option<String>,
    /// What the call acts on.
    pub target: Option<String>,
    /// What the call does.
    pub kind: Option<ChatToolKind>,
    /// The arguments, as JSON text or any text.
    pub args: Option<String>,
}

/// How much of what the model can read at once a conversation takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChatContextUsage {
    /// The tokens of the conversation, with the instructions and tools sent along.
    pub tokens: u64,
    /// The most tokens the model reads, when known.
    pub window: Option<u64>,
}

/// One step of an assistant's reply, as plain data (`ChatStreamEvent`).
#[derive(Clone, Debug)]
pub enum ChatStreamEvent {
    /// Appends text to the reply's open text part, or starts a text part (`text-delta`).
    TextDelta(String),
    /// Appends text to the assistant's update `id`, or starts it: what it says about its work
    /// between its steps, which a chat can leave out (RC-CHAT-STREAM-2.9).
    UpdateDelta {
        /// The update.
        id: String,
        /// The text to append.
        text: String,
    },
    /// Appends text to the reasoning part `id`, or starts it (`reasoning-delta`).
    ReasoningDelta {
        /// The reasoning part.
        id: String,
        /// The text to append.
        text: String,
    },
    /// Completes the reasoning part `id` (`reasoning-end`).
    ReasoningEnd {
        /// The reasoning part.
        id: String,
        /// How long it took; else the context's clock.
        duration_ms: Option<u64>,
    },
    /// Starts or updates a tool call (`tool-call`).
    ToolCall(ToolCallEvent),
    /// Ends the tool call `id`: failed with an `error`, else succeeded (`tool-result`).
    ToolResult {
        /// The call.
        id: String,
        /// What it returned.
        result: Option<String>,
        /// What went wrong.
        error: Option<String>,
        /// How long it ran; else the context's clock.
        duration_ms: Option<u64>,
    },
    /// Asks the reader to approve the tool call `id` (`approval-request`).
    ApprovalRequest {
        /// The call.
        id: String,
        /// What "Always allow" covers.
        scope_label: Option<String>,
        /// The stream waits for the decision through
        /// [`ChatSendContext::wait_for`](crate::ChatSendContext::wait_for) (`await`); else the
        /// turn ends with the request waiting and the decision continues the reply.
        awaits: bool,
    },
    /// Asks the reader the questions of the card `id` (`question`).
    Question {
        /// The card.
        id: String,
        /// The questions.
        questions: Vec<ChatQuestionItem>,
        /// The stream waits for the answers through
        /// [`ChatSendContext::wait_for`](crate::ChatSendContext::wait_for) (`await`).
        awaits: bool,
    },
    /// Adds the plan `id`, or replaces its title and steps (`plan`).
    Plan {
        /// The plan.
        id: String,
        /// Its heading.
        title: Option<String>,
        /// Its steps.
        steps: Vec<ChatPlanStep>,
    },
    /// Moves a step of a plan (`plan-step`).
    PlanStep {
        /// The plan.
        plan_id: String,
        /// The step.
        step_id: String,
        /// Its new status.
        status: PlanStepStatus,
    },
    /// Marks where the host condenses the conversation so far, or moves the mark with its id on, such
    /// as from running to complete (RC-CHAT-STREAM-2.10).
    Compaction(ChatCompactionPart),
    /// How much of what the model can read the conversation takes. The reply is unchanged; a
    /// [`ChatController`](crate::ChatController) keeps it (RC-CHAT-CONTROLLER-6).
    Usage(ChatContextUsage),
    /// Names the model that writes the reply, and who serves it, for the session's details. The
    /// reply is unchanged; a [`ChatController`](crate::ChatController) keeps it
    /// (RC-CHAT-CONTROLLER-9.1).
    Model {
        /// The model's name.
        model: String,
        /// Who serves it.
        provider: Option<String>,
    },
    /// The tokens a step of the reply consumed, which a [`ChatController`](crate::ChatController)
    /// adds to the session's totals. The reply is unchanged (RC-CHAT-CONTROLLER-9.1).
    Tokens(crate::ChatSessionTokens),
    /// Adds a source, or replaces the one with its id (`source`).
    Source(ChatSource),
    /// Adds a file the reply produced (`file`).
    File(AttachmentData),
    /// Adds a block of code or terminal output, or replaces the one with its id (`code`).
    Code(ChatCodePart),
    /// Adds a diff, or replaces the one with its id (`diff`).
    Diff(ChatDiffPart),
    /// Adds a part the host draws, or replaces the one with its id (`custom`).
    Custom(ChatCustomPart),
    /// The assistant reacts to a message, or takes it back (`reaction`); the reply is unchanged.
    Reaction {
        /// The emoji.
        emoji: String,
        /// The message; by default the reader's message the reply answers.
        message_id: Option<String>,
        /// Whether the assistant now reacts with it.
        reacted: bool,
    },
    /// Says what the assistant is doing; an empty text clears it (`status`).
    Status(String),
    /// Ends the reply (`finish`).
    Finish,
    /// Ends the reply as failed, with the reason to show (`error`).
    Error(String),
}

/// A tool call changed what it does after its approval was requested (RC-CHAT-STREAM-2.3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangedApprovedCall {
    /// The call.
    pub id: String,
}

impl fmt::Display for ChangedApprovedCall {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the tool call {} changed after an approval request; a changed call needs a new id",
            self.id
        )
    }
}

impl std::error::Error for ChangedApprovedCall {}

/// Folds one stream event into the assistant's reply (`reduceChatStream`, RC-CHAT-STREAM-2).
/// Events about a part the reply does not hold change nothing. A tool call whose name, target or
/// arguments change after its approval was requested is refused, leaving the reply unchanged.
///
/// # Errors
///
/// [`ChangedApprovedCall`] when a `ToolCall` event changes an approved call's inputs.
pub fn reduce_chat_stream(
    reply: &mut ChatMessageData,
    event: &ChatStreamEvent,
    context: &ChatStreamContext<'_>,
) -> Result<(), ChangedApprovedCall> {
    let parts = &mut reply.parts;
    match event {
        ChatStreamEvent::TextDelta(text) => append_text(parts, text, context),
        ChatStreamEvent::UpdateDelta { id, text } => append_update(parts, id, text, context),
        ChatStreamEvent::ReasoningDelta { id, text } => append_reasoning(parts, id, text, context),
        ChatStreamEvent::ReasoningEnd { id, duration_ms } => {
            if let Some(ChatPart::Reasoning(part)) = find_part(parts, "reasoning", id) {
                part.status = ReasoningStatus::Complete;
                part.duration_ms = duration_ms
                    .or(part.duration_ms)
                    .or_else(|| context.elapsed(id));
            }
        }
        ChatStreamEvent::ToolCall(call) => upsert_tool_call(parts, call, context)?,
        ChatStreamEvent::ToolResult {
            id,
            result,
            error,
            duration_ms,
        } => {
            // A server that always sends the field leaves it empty on success.
            let error = error.as_ref().filter(|error| !error.is_empty());
            if let Some(call) = tool_call(parts, id) {
                if call.status != ToolCallStatus::Denied {
                    call.status = if error.is_some() {
                        ToolCallStatus::Failed
                    } else {
                        ToolCallStatus::Succeeded
                    };
                }
                call.result.clone_from(result);
                call.error = error.cloned();
                call.duration_ms = duration_ms
                    .or(call.duration_ms)
                    .or_else(|| context.elapsed(id));
            }
        }
        ChatStreamEvent::ApprovalRequest {
            id, scope_label, ..
        } => {
            if let Some(call) = tool_call(parts, id) {
                let auto = context.auto_approves || context.always_allowed.contains(&call.name);
                call.status = if auto {
                    ToolCallStatus::Running
                } else {
                    ToolCallStatus::ApprovalRequested
                };
                call.approval = Some(ToolApproval {
                    scope_label: scope_label.clone(),
                    auto_approved: auto,
                    ..ToolApproval::default()
                });
            }
        }
        ChatStreamEvent::Question { id, questions, .. } => add_part(
            parts,
            ChatPart::Question(ChatQuestionData {
                id: id.clone(),
                questions: questions.clone(),
                status: ChatQuestionStatus::Pending,
                answers: Vec::new(),
            }),
            context,
        ),
        ChatStreamEvent::Plan { id, title, steps } => add_part(
            parts,
            ChatPart::Plan(ChatPlanPart {
                id: id.clone(),
                title: title.clone(),
                steps: steps.clone(),
            }),
            context,
        ),
        ChatStreamEvent::PlanStep {
            plan_id,
            step_id,
            status,
        } => {
            if let Some(ChatPart::Plan(plan)) = find_part(parts, "plan", plan_id) {
                for step in plan.steps.iter_mut().filter(|step| step.id == *step_id) {
                    step.status = *status;
                }
            }
        }
        ChatStreamEvent::Compaction(part) => {
            add_part(parts, ChatPart::Compaction(part.clone()), context);
        }
        ChatStreamEvent::Source(source) => append_source(parts, source.clone()),
        ChatStreamEvent::File(attachment) => {
            close_open_parts(parts, context, |_| false);
            append_file(parts, attachment.clone());
        }
        ChatStreamEvent::Code(code) => add_part(parts, ChatPart::Code(code.clone()), context),
        ChatStreamEvent::Diff(diff) => add_part(parts, ChatPart::Diff(diff.clone()), context),
        ChatStreamEvent::Custom(custom) => {
            add_part(parts, ChatPart::Custom(custom.clone()), context);
        }
        ChatStreamEvent::Reaction { .. }
        | ChatStreamEvent::Usage(_)
        | ChatStreamEvent::Model { .. }
        | ChatStreamEvent::Tokens(_) => {}
        ChatStreamEvent::Status(text) => {
            reply.status_text = (!text.is_empty()).then(|| text.clone());
        }
        ChatStreamEvent::Finish => end_chat_reply(reply, &ChatReplyOutcome::Complete, context),
        ChatStreamEvent::Error(message) => {
            end_chat_reply(reply, &ChatReplyOutcome::Error(message.clone()), context);
        }
    }
    Ok(())
}

/// The tool call `id`.
fn tool_call<'p>(parts: &'p mut [ChatPart], id: &str) -> Option<&'p mut ToolCallData> {
    parts.iter_mut().find_map(|part| {
        if let ChatPart::ToolCall(tool) = part
            && tool.call.id == id
        {
            Some(&mut tool.call)
        } else {
            None
        }
    })
}

/// Appends to the open text part, the last part but for the sources list (sources arriving
/// between citations do not break the text), or starts a text part (RC-CHAT-STREAM-2.1).
fn append_text(parts: &mut Vec<ChatPart>, text: &str, context: &ChatStreamContext<'_>) {
    close_open_parts(
        parts,
        context,
        |part| matches!(part, ChatPart::Text(text) if !text.update),
    );
    let open = parts
        .iter_mut()
        .rev()
        .find(|part| !matches!(part, ChatPart::Sources(_)));
    if let Some(ChatPart::Text(open)) = open
        && !open.update
        && open.status == TextStatus::Streaming
    {
        open.text.push_str(text);
        return;
    }
    parts.push(ChatPart::Text(ChatTextPart {
        text: text.to_owned(),
        status: TextStatus::Streaming,
        ..ChatTextPart::default()
    }));
}

/// Appends to the update `id`, or starts it, completing other open parts (RC-CHAT-STREAM-2.9).
fn append_update(parts: &mut Vec<ChatPart>, id: &str, text: &str, context: &ChatStreamContext<'_>) {
    let is_it = |part: &ChatPart| part.is_update() && part.id() == Some(id);
    close_open_parts(parts, context, is_it);
    if let Some(ChatPart::Text(part)) = parts.iter_mut().find(|part| is_it(part)) {
        part.text.push_str(text);
        return;
    }
    parts.push(ChatPart::Text(ChatTextPart {
        id: Some(id.to_owned()),
        text: text.to_owned(),
        status: TextStatus::Streaming,
        update: true,
        ..ChatTextPart::default()
    }));
}

/// Appends to the reasoning part `id`, or starts it, completing other open parts
/// (RC-CHAT-STREAM-2.2).
fn append_reasoning(
    parts: &mut Vec<ChatPart>,
    id: &str,
    text: &str,
    context: &ChatStreamContext<'_>,
) {
    close_open_parts(
        parts,
        context,
        |part| matches!(part, ChatPart::Reasoning(reasoning) if reasoning.id == id),
    );
    if let Some(ChatPart::Reasoning(part)) = find_part(parts, "reasoning", id) {
        part.text.push_str(text);
        return;
    }
    parts.push(ChatPart::Reasoning(ChatReasoningPart {
        id: id.to_owned(),
        text: text.to_owned(),
        title: None,
        status: ReasoningStatus::Streaming,
        duration_ms: None,
        format: ReasoningFormat::default(),
    }));
}

/// Starts a tool call, running, or updates the one with its id (RC-CHAT-STREAM-2.3).
fn upsert_tool_call(
    parts: &mut Vec<ChatPart>,
    event: &ToolCallEvent,
    context: &ChatStreamContext<'_>,
) -> Result<(), ChangedApprovedCall> {
    let Some(call) = tool_call(parts, &event.id) else {
        let mut call = ToolCallData::new(event.id.clone(), event.name.clone());
        call.status = ToolCallStatus::Running;
        call.label.clone_from(&event.label);
        call.target.clone_from(&event.target);
        call.args.clone_from(&event.args);
        if let Some(kind) = event.kind {
            call.kind = kind;
        }
        add_part(
            parts,
            ChatPart::ToolCall(ChatToolCallPart {
                call,
                grouping: ToolGrouping::default(),
                default_expanded: None,
            }),
            context,
        );
        return Ok(());
    };
    let target = event.target.as_ref().or(call.target.as_ref());
    let args = event.args.as_ref().or(call.args.as_ref());
    let requested = call.approval.is_some() || call.status == ToolCallStatus::ApprovalRequested;
    let same =
        call.name == event.name && call.target.as_ref() == target && call.args.as_ref() == args;
    if requested && !same {
        return Err(ChangedApprovedCall {
            id: event.id.clone(),
        });
    }
    call.name.clone_from(&event.name);
    if event.label.is_some() {
        call.label.clone_from(&event.label);
    }
    if event.target.is_some() {
        call.target.clone_from(&event.target);
    }
    if event.args.is_some() {
        call.args.clone_from(&event.args);
    }
    if let Some(kind) = event.kind {
        call.kind = kind;
    }
    Ok(())
}
