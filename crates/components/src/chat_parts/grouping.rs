//! Folding a message's parts into groups of steps (RC-CHAT-PARTS-5), as ui-components'
//! `chat-parts-grouping.ts`.

use crate::{ChatToolKind, ReasoningStatus, StepsAction, ToolCallStatus};

use super::part::{ChatPart, ToolGrouping};

/// A part to draw on its own or a group of steps.
pub(crate) enum PartsItem<'p> {
    /// A part with its position, and where its sources' numbering starts.
    Part {
        index: usize,
        part: &'p ChatPart,
        source_start: usize,
    },
    /// Consecutive steps, keyed by the first one's id.
    Steps {
        id: &'p str,
        steps: Vec<(usize, &'p ChatPart)>,
    },
}

/// Reasoning, or a tool call that is not standalone.
fn is_step(part: &ChatPart) -> bool {
    match part {
        ChatPart::Reasoning(_) => true,
        ChatPart::ToolCall(call) => call.grouping == ToolGrouping::Auto,
        ChatPart::Text(_)
        | ChatPart::Question(_)
        | ChatPart::Plan(_)
        | ChatPart::Sources(_)
        | ChatPart::Files(_)
        | ChatPart::Code(_)
        | ChatPart::Diff(_)
        | ChatPart::Custom(_) => false,
    }
}

/// The parts in drawing order: a run of consecutive steps becomes one group when it holds a tool
/// call, even a lone one; a run of reasoning alone stays ungrouped.
pub(crate) fn group_chat_parts(parts: &[ChatPart]) -> Vec<PartsItem<'_>> {
    let mut items = Vec::new();
    let mut start = 0;
    let mut source_start = 1;
    while start < parts.len() {
        let mut end = start;
        while end < parts.len() && is_step(&parts[end]) {
            end += 1;
        }
        let steps: Vec<(usize, &ChatPart)> =
            (start..end).map(|index| (index, &parts[index])).collect();
        let grouped = steps
            .iter()
            .any(|(_, step)| matches!(step, ChatPart::ToolCall(_)));
        if let (true, Some((_, first))) = (grouped, steps.first()) {
            items.push(PartsItem::Steps {
                id: first.id().unwrap_or_default(),
                steps,
            });
        } else {
            for (index, part) in steps {
                items.push(PartsItem::Part {
                    index,
                    part,
                    source_start,
                });
            }
        }
        if let Some(next) = parts.get(end) {
            items.push(PartsItem::Part {
                index: end,
                part: next,
                source_start,
            });
            if let ChatPart::Sources(sources) = next {
                source_start += sources.sources.len();
            }
        }
        start = end + 1;
    }
    items
}

/// How many tool calls of each kind the steps made, kinds in the order they first appear.
pub(crate) fn summarize_steps(steps: &[(usize, &ChatPart)]) -> Vec<StepsAction> {
    let mut actions: Vec<StepsAction> = Vec::new();
    for (_, step) in steps {
        let ChatPart::ToolCall(call) = step else {
            continue;
        };
        let kind: ChatToolKind = call.call.kind;
        match actions.iter_mut().find(|action| action.kind == kind) {
            Some(action) => action.count += 1,
            None => actions.push(StepsAction { kind, count: 1 }),
        }
    }
    actions
}

/// What a host reads of an automatic group of tool calls to label it (`ChatToolGroup`,
/// RC-CHAT-PARTS-5.4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatToolGroup {
    /// The kinds of the group's tool calls, each once, in the order they first appear.
    pub kinds: Vec<ChatToolKind>,
    /// Each tool call's status, in order.
    pub statuses: Vec<ToolCallStatus>,
    /// The group runs: it ends a reply that streams, or a step in it is at work.
    pub running: bool,
}

/// How a host labels an automatic group of tool calls; what it leaves `None` keeps the default
/// (`ChatToolGroupLabels`, RC-CHAT-PARTS-5.4).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatToolGroupLabels {
    /// Labels the group while it runs, in place of "Working…" and its reasoning's title
    /// ("Inspecting…").
    pub running: Option<String>,
    /// Labels the group once it ended, in place of the summary of its calls ("Inspected").
    pub complete: Option<String>,
    /// The kind whose glyph leads the group: animated while it runs, still once it ended.
    /// Defaults to the group's kind when all its calls are of one kind.
    pub glyph_kind: Option<ChatToolKind>,
}

/// The labels callback a host gives (`toolGroupLabels`).
pub type ToolGroupLabelsFn<'a> = &'a dyn Fn(&ChatToolGroup) -> Option<ChatToolGroupLabels>;

/// The group of `steps` as a host reads it.
pub(crate) fn describe_tool_group(steps: &[(usize, &ChatPart)], running: bool) -> ChatToolGroup {
    ChatToolGroup {
        kinds: summarize_steps(steps)
            .iter()
            .map(|action| action.kind)
            .collect(),
        statuses: steps
            .iter()
            .filter_map(|(_, step)| match step {
                ChatPart::ToolCall(call) => Some(call.call.status),
                ChatPart::Text(_)
                | ChatPart::Reasoning(_)
                | ChatPart::Question(_)
                | ChatPart::Plan(_)
                | ChatPart::Sources(_)
                | ChatPart::Files(_)
                | ChatPart::Code(_)
                | ChatPart::Diff(_)
                | ChatPart::Custom(_) => None,
            })
            .collect(),
        running,
    }
}

/// A step still at work: reasoning that streams, or a call that waits to run or runs.
pub(crate) fn is_step_active(step: &ChatPart) -> bool {
    match step {
        ChatPart::Reasoning(reasoning) => reasoning.status == ReasoningStatus::Streaming,
        ChatPart::ToolCall(call) => matches!(
            call.call.status,
            ToolCallStatus::Pending | ToolCallStatus::Running
        ),
        ChatPart::Text(_)
        | ChatPart::Question(_)
        | ChatPart::Plan(_)
        | ChatPart::Sources(_)
        | ChatPart::Files(_)
        | ChatPart::Code(_)
        | ChatPart::Diff(_)
        | ChatPart::Custom(_) => false,
    }
}

/// A tool call whose approval waits for the reader.
pub(crate) fn is_awaiting_approval(step: &ChatPart) -> bool {
    matches!(step, ChatPart::ToolCall(call) if call.call.approval_pending())
}

/// The title of the group's latest step when it is reasoning that streams.
pub(crate) fn steps_title<'p>(steps: &[(usize, &'p ChatPart)]) -> Option<&'p str> {
    match steps.last() {
        Some((_, ChatPart::Reasoning(reasoning)))
            if reasoning.status == ReasoningStatus::Streaming =>
        {
            reasoning.title.as_deref()
        }
        _ => None,
    }
}
