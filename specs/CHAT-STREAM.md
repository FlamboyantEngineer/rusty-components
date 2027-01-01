# Chat Stream

Reference: ui-components `specs/CHAT.md` (Reducer, UIC-CHAT-11; the message model of
UIC-CHAT-1 and UIC-CHAT-2.3), `src/components/chat/chat-stream.ts`, `chat-stream-parts.ts`,
`chat-conversation.ts`.

`ChatMessageData` is one message of a conversation as plain data: its parts (`ChatPart`), status,
delivery, error, edits, reply target, reactions and the assistant's status text. A host streams an
assistant's reply as `ChatStreamEvent`s and folds each into the reply with `reduce_chat_stream`,
a pure function of the reply, the event and a `ChatStreamContext` (the tools the reader always
allows and a clock for durations). `end_chat_reply` settles a reply that finished, was stopped or
failed; `cancel_unfinished_calls` cancels its running calls once nothing will continue it.

The [Chat Controller](CHAT-CONTROLLER.md) folds a host's stream with this reducer and keeps the
conversation; a host that keeps it itself uses the reducer directly. `Reaction` events leave the
reply unchanged: the controller, or the host, applies them with `set_message_reaction`.
`ApprovalRequest` and `Question` carry `awaits` (`await`), which only the controller reads.

## RC-CHAT-STREAM-1 Message model

- **1.1** `ChatMessageData::new(id, author, created_at, parts)` is a complete message;
  `streaming_reply` is an empty assistant reply with status `Streaming`, as a reply starts.
- **1.2** `set_message_reaction(messages, id, change)` adds or takes back a participant's
  reaction on the message with that id, as `set_chat_reaction` does, and reports whether anything
  changed (an unknown id, a repeated reaction and a summary reaction change nothing).

## RC-CHAT-STREAM-2 Reducer

- **2.1** Text: `TextDelta` appends to the reply's open text part (the last part other than its
  sources list) while it streams, else starts a streaming text part. Adding any other part except a
  source completes the open text part, so text after a tool call starts a new part while sources
  arriving between citations do not split the text.
- **2.2** Reasoning: `ReasoningDelta` appends to the reasoning part with its id, or adds it
  streaming, completing other streaming text or reasoning. `ReasoningEnd`, or any part added after
  it, completes it with the event's duration, else the context's elapsed time for its id.
- **2.3** Tool calls: `ToolCall` adds a running call, or merges the given fields (name, label,
  target, kind, arguments) into the call with its id, keeping its status, approval and result.
  Once its approval was requested, a change of name, target or arguments is refused with
  `ChangedApprovedCall` and the reply is unchanged; labels may still change. `ToolResult` makes the
  call `Failed` with its error (an empty one is none), else `Succeeded` with its result, with the event's duration, else
  the context's; a denied call keeps its status and takes the result or error.
- **2.4** Approvals: `ApprovalRequest` asks the reader to approve the call
  (`ApprovalRequested`, with the scope "Always allow" covers), or, when the reader always allows
  the tool, records the approval as automatic and keeps the call running.
- **2.5** Questions and plans: `Question` adds a pending question card, and `Plan` a plan; when a
  part of that kind has the id, it is merged in place instead: a card keeps its status and the
  reader's answers and takes the new questions, a plan takes the new title and steps, and the open
  parts stay open. `PlanStep` moves one step of a plan. Code, diffs and custom parts are added the
  same way, replacing the part with their id.
- **2.6** Sources and files: `Source` adds to the reply's one sources part (id `sources`), started
  where the first source arrives, replacing a source with the same id. `File` adds to the files
  part just before it, or starts one, replacing an attachment with the same id.
- **2.7** Ending: `Finish` and `Error` end the reply (`end_chat_reply`): streaming parts complete,
  the status text clears, and the reply becomes `Complete`, `Cancelled` or `Error` with the reason
  (a complete or stopped reply drops an earlier error). After a complete stream an approved
  running call goes on; every other pending or running call is cancelled, and a stopped or failed
  stream also cancels approvals still waiting and dismisses pending questions.
- **2.8** `Status` sets the reply's status text, which an empty text clears. Events about a part
  the reply does not hold change nothing.
- **2.9** Updates: `UpdateDelta` appends to the update with its id, or adds it as a streaming text
  part with `update` (RC-CHAT-PARTS-1.2), completing other streaming text or reasoning. Any part
  added after it completes it, a `TextDelta` too: the answer never joins an update.
- **2.10** Compaction: `Compaction` adds the mark of a compaction (RC-CHAT-PARTS-3.6), completing
  streaming text and reasoning, or moves the one with its id on, keeping the tokens the event leaves
  out. One still running when the reply ends becomes `Complete`, or `Stopped` when the reply was
  stopped or failed. `Usage`, `Model` and `Tokens` leave the reply unchanged (RC-CHAT-CONTROLLER-6.1, 9.1).
