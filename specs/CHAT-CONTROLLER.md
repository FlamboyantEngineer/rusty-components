# Chat Controller

Reference: ui-components `specs/CHAT.md` (Chat Controller: UIC-CHAT-12 to UIC-CHAT-15),
`src/components/chat/chat-controller.ts`, `chat-engine.ts`, `chat-run.ts`, `chat-turns.ts`,
`chat-reply.ts`, `chat-requests.ts`, `chat-responses.ts`, `chat-uploads.ts`.

`ChatController` turns a host's send function, which streams an assistant's reply as
[`ChatStreamEvent`s](CHAT-STREAM.md), into a chat's state: the messages with their streaming
reply, stop, retry, errors, a queue of follow-ups, approvals, questions, the reader's prompt
history and uploads. It has no backend of its own. `ChatController::new(current_user, assistant,
send)` takes the reader's and the assistant's participant ids and the send function;
`messages_at_first`, `upload`, `clock` and `on_always_allowed_change` set the rest.

Each frame the host polls it, draws the chat it sets up and hands the chat's response back:

```rust
controller.poll(ui.ctx());
let response = controller.chat("assistant", &participants).height(560.0).show(ui);
controller.apply(&response);
```

The React hook's promises and async iterables become a channel: the send function receives the
conversation and a `ChatSendContext` (`Send + Sync`, cheap to clone) to stream from anywhere: a
thread, an async task or the host's own frame loop. Each event wakes the polled
`egui::Context`, and the controller folds what arrived when it polls, so a burst of events in one
frame draws once.

Not ported: unmounting (dropping the controller stops its reply and uploads instead), React
`Activity`, the props' callback identities (a response is applied in the frame it comes from),
and the stream adapter examples of UIC-CHAT-15.2.

## RC-CHAT-CONTROLLER-1 Runs

- **1.1** Sending (UIC-CHAT-12.1): `send(message, options)` adds the reader's message (its
  uploaded files as a files part, then a text part with its pills as `tokens`, quoting
  `reply_to`) and an empty assistant reply with status `Streaming`, sets `is_pending`, and calls
  the send function with the conversation ending with the reader's message. `poll` folds every
  event received since the last poll into the reply in order; `Finish`, or every clone of the
  context being dropped, completes it and clears `is_pending`. `ChatSendContext::emit` returns
  `false` once the reply has ended, and later events change nothing. Stop, Send now, Steer, a
  response and `update_messages` first fold what arrived. A blank message without uploaded
  files sends nothing unless `ChatSendOptions { allows_empty: true }`, which the chat's composer
  sends with. New message ids are a counter after 16 random hexadecimal digits, unique across
  sessions, also on the web, where they come from the time the session starts at; an id the
  conversation, the queue or a turn still being spoken already holds is skipped.
- **1.2** Status line (UIC-CHAT-12.2): while a reply runs, `status_text` is its status line,
  which `Status` events set; none once it ends.
- **1.3** Stop (UIC-CHAT-12.3): `stop()` ends the reply at once as `Cancelled`, keeping what it
  streamed, cancelling unfinished calls and approvals and dismissing pending questions; the
  context's stop signal fires (`is_stopped`, `on_stop`). If the reply finished just before
  Stop, its queued successor keeps running. Dropping the controller stops the running reply
  and the uploads.
- **1.4** Errors and retry (UIC-CHAT-12.4): an `Error` event ends the reply as `Error` with its
  message, or "The reply could not be finished." when it has none. `retry()` runs the failed
  turn again: a new reply in place of the failed one, streamed to the conversation before it,
  or, when the failed run continued an earlier reply, that reply as it stood, continued again.
  It does nothing while a reply runs or when the controller's reply did not fail;
  `retry_message(Some(id))` retries only that reply. `can_retry(message)` is true only for the
  current failed reply while idle. After restoring a conversation, only a failed last message
  from the controller's assistant can be retried. The controller finds its reply by id, so
  messages the host adds after it stay after it.
- **1.5** Queue (UIC-CHAT-12.5): a message sent while a reply runs waits in `queue`, and when a
  reply finishes the first queued message goes out, and so on. A stopped or failed reply, or a
  finished one still waiting for the reader, holds the queue: the reader's next message joins
  its end and the first goes out. `send_now` steers with the reader's message at once, ahead of
  the queue, and never stops the running reply (1.9); with no reply running it goes out now.
  `steer(id)` does the same with a queued message, except the one being edited.
  `set_queue(queue, operation)` replaces the queue; `set_editing_queued(id)` holds the edited
  message back, so when it is next the queue waits and goes on once the edit ends. A queue change
  the chat reports applies to the queue as it stands: a message sent since the chat drew it does
  not come back. When the same frame ends an edit, the row is saved or removed before the
  next message goes out. Reordering preserves newer changes to the rows and keeps messages
  added since the redraw in their arrival order after the reordered rows.
- **1.6** History (UIC-CHAT-12.6): `history` lists the reader's messages that are not deleted,
  oldest first, as `chat_prompts` does, for the composer's Up-arrow recall; streaming a reply
  leaves it as it is.
- **1.7** Timing (UIC-CHAT-12.7): the controller times each reasoning part and tool call from
  its first event on its `clock` (`jiff::Timestamp::now` by default; give one on the web) and
  gives the reducer that duration where the stream gives none; unfinished calls keep their
  start across continuations of the same reply. The clock dates the messages it adds.
- **1.8** Reactions (UIC-CHAT-12.8): a `Reaction` event adds or takes back the assistant's
  reaction on the message it names, by default the reader's last message before the reply.
  `set_reaction` does the same at any time, as another participant with `participant_id`.
- **1.9** Steering without stopping (UIC-CHAT-12.9): a steer (`steer`, `send_now`) never stops
  the running reply, its calls or its stop signal. When the host gave the run a handler with
  `ChatSendContext::on_steer`, the reply so far stays where it is, complete, the reader's message
  follows it with `steer: true` (so the chat's view stays where it is, RC-CHAT-TRANSCRIPT-1.5), the handler receives that message, and the run streams on into a new reply after
  it: events naming a reasoning part, tool call or plan an earlier reply of the run holds (a
  call's result, an approval request, a plan step) land there, and the rest in the new reply.
  Responses to requests in an earlier reply reach the run's waiters as before. When the run
  ends, the earlier replies stay complete; a stop or a failure cancels their unfinished calls
  and shows on the current reply. After a run that finished, an earlier reply that waits for the
  reader or has a response to continue with does so as in 2.2, and holds the queue meanwhile. A
  message sent (1.5) dismisses what an earlier reply still asks, as it does for the current one. Without a handler, the steer waits first in the queue, marked
  `steer: true` so its row shows that it waits (RC-CHAT-4.14), and goes out as soon as the reply
  finishes. A stopped or failed reply, or one that waits for the reader, holds it as any queued
  message, without the mark. The handler ends with the run.
- **1.10** Preparing a steer: `try_send_now` and `try_steer` let the host prepare the exact
  message once before it goes into a running reply whose host takes steers, including completed
  files (3.2), even without text. On success 1.9 applies. On error the host gets the reason, a
  new message waits first in the queue, as a steer the reply cannot take does, and a queued one
  keeps its place. Nothing reaches the handler or transcript until sent. An idle send, a steer
  without a handler (it waits in the queue and goes out as the next turn), an ignored blank, a
  missing row or the row being edited skips preparation.
- **1.11** Updates: `UpdateDelta` events stream what the assistant says between its steps
  (RC-CHAT-STREAM-2.9); one an earlier reply of the run holds goes on there after a steer, as
  reasoning does (1.9). `set_shows_updates(false)` leaves the updates out of the chat
  (RC-CHAT-1.14), at any time, also while a reply runs, and `set_shows_updates(true)`, the state
  at first, shows them again in their place. `messages`, `update_messages` and the send function
  always have them, marked with `update`, so parts keep their positions either way. A reset
  keeps the choice. (ui-components' controller has no such option.)

## RC-CHAT-CONTROLLER-2 Reader responses

- **2.1** Awaited responses (UIC-CHAT-13.1): each approval request or question in a reply needs
  a unique id across all replies of a run, including those before a steer. A repeated id fails
  the run. With `awaits: true` the stream stays open and the
  host waits on `ChatSendContext::wait_for(id)`, a `ChatWaiter` it can poll (`try_take`), block
  a thread on (`wait`) or `.await`. The reader's response (`approve`, `deny`, `always_allow`,
  `answer_question`, `dismiss_question`) is recorded on the part and hands the waiter a
  `ChatReaderResponse`; the reply streams on. A waiter still open when the reply ends fails
  with `ChatReplyEnded`. A host update that takes away an awaited part, or a result for a call
  the stream awaits approval of, fails the run. The controller discards that premature result
  and marks the call cancelled.
- **2.2** Responses that continue the reply (UIC-CHAT-13.2): without `awaits` the turn ends with
  the part waiting; once nothing in the reply waits any more, the send function runs again with
  the conversation ending with that reply, which streams on in place. A response that does not
  fit the part (a decision for a card, answers for a call) or a part that does not wait changes
  nothing. A response given while another reply runs continues its reply once that one
  finishes, ahead of the queue; stop or failure cancels it.
- **2.3** Always allow (UIC-CHAT-13.3): `always_allow` adds the call's tool to the tools always
  allowed, kept until `reset_conversation` unless the host holds them with
  `set_always_allowed(Some(…))`, and reports the list to `on_always_allowed_change`. Later
  requests for that tool run without asking: an awaited one hands its waiter an automatic
  approval, another continues the reply once it finishes. A host edit that changes a requested
  call's name, target or arguments is refused, and that reply fails with the call unchanged.
- **2.4** Sending dismisses (UIC-CHAT-13.4): sending a message dismisses the questions and
  denies the approval requests waiting in the controller's reply, without continuing it, and
  cancels its unfinished calls.
- **2.5** `is_awaiting_reader(part)` tells whether a part waits for the reader (UIC-CHAT-13.5).
- **2.6** Answers steer (UIC-CHAT-13.6): answering or dismissing a question card that does not
  await, in the running reply whose host takes steers (1.9), records the response on the card
  and hands the steer handler a message at once: by the reader, `steer: true`, `reply_to` the
  reply holding the card, its one part the card as answered or dismissed. That message joins no
  transcript, where the card shows the answer, the reply does not split, and nothing continues
  the reply for the answer once it ends. Without a handler, or for an approval, 2.2 applies.

## RC-CHAT-CONTROLLER-3 Files and integration

- **3.1** Uploads (UIC-CHAT-14.1): with `upload`, `attach(files)` adds each file to
  `attachments` as uploading at 0 and calls the upload function with a `ChatFile` and a
  `ChatUploadContext`; `progress` updates it, `complete(ChatUploadResult)` merges the host's
  metadata (such as `remote_id`) and marks it complete, and `fail(reason)`, or dropping every
  clone of the context unsettled, marks it failed. `retry_attachment(id)` uploads a failed file
  again; `remove_attachment(id)` removes it and fires its context's stop signal. Reports from a
  stopped or replaced attempt change nothing. Without `upload` nothing is attached and the chat
  accepts no files.
- **3.2** Files on the next message (UIC-CHAT-14.2): the next message sent or queued carries the
  complete files without their upload status and takes them out of the composer; files still
  uploading or failed stay. Files send a message without text. The `attachments` of the
  message given to `send` or `send_now` go too, those that are complete, each id once. A saved queued edit takes only
  the completed files it names. An edit of a row that has left the queue leaves those files
  in the composer.
- **3.3** Replacing the conversation (UIC-CHAT-15.3): `update_messages(f)` edits the
  conversation as it stands, such as to add a reaction or older messages; the running reply,
  queue and uploads carry on. `reset_conversation(messages)` replaces it and drops at once what
  the old one owned: the running reply (its signal fires, its waiters fail, nothing it streams
  later arrives), the queue and its edit, the composer's files and their uploads, the retry
  record and the tools always allowed. `session_key` changes on every reset, even when every
  id repeats.
- **3.4** Chat (UIC-CHAT-15.1): `chat(id_salt, participants)` returns a `Chat` set up with the
  messages, the session key, the controller's clock as `now`, the composer with the pending reply, queue changes, Steer, Send
  now, `history` and the files (accepted only with `upload`), Retry on the failed reply only,
  approvals with Always allow, and question cards. `Chat::messages` can show a different view
  of the same message ids while keeping the controller's messages and the rest of this setup.
  `apply(response)` applies sends, Send now,
  Stop, Retry, Steer, queue changes and queued edits, decisions, answers, and files dropped,
  removed or retried. Edits, deletions, the reader's reactions, copies, ratings, the "+" menu
  and the file chooser that `attach` asks for stay with the host.
- **3.5** With `upload`, `apply(response)` attaches each file in `response.pasted_files`
  (RC-CHAT-4.12) through the same upload handler as a drop. Progress, failure, retry, removal
  and sending follow 3.1 and 3.2. The host can read pasted image pixels from `ChatFile::data`
  before encoding them. Without `upload` the controller accepts no pasted files.
- **3.6** An attached file shows from its `thumbnail_url` and `dimensions` while it uploads
  (`ChatFile::attachment`), so a pasted picture's tile appears at once (RC-MESSAGE-COMPOSER-3.12)
  and the sent message keeps it. An upload result's own `thumbnail_url` replaces it.
- **3.7** The controller frees the copy of a pasted picture (RC-MESSAGE-COMPOSER-3.12) at the
  `poll` after its file was removed from the composer or the queue, was given a `thumbnail_url` of
  its own by its upload, or was dropped unsent by `reset_conversation`, once no file of the
  composer, the queue or the conversation shows it. Messages that were sent keep theirs, also when
  another conversation replaces them.

## RC-CHAT-CONTROLLER-5 Approval levels

Not in ui-components.

- **5.1** `approval_levels(levels)` offers the reader the host's own approval levels
  ([`ChatApprovalLevel`](CHAT-APPROVAL-PICKER.md)) in the chat's composer. The first available one
  is in force until the reader chooses, `apply` puts their choice in force, and `approval_level()`
  reads it, such as to store it with the conversation. `set_approval_level(id)` puts a stored one
  back; an unlisted id changes nothing. `set_approval_levels` replaces the levels and keeps the
  choice while listed. Without levels no menu shows and every request asks as before.
  `chat.approval(controller.approval().label("Permissions").enabled(false))` renames or locks it.
- **5.2** The send function reads the level in force as its reply starts from
  `ChatSendContext::approval_level`. It stays the same for that reply; the next one gets the
  current level.
- **5.3** At a level with `auto_approves(true)` the controller approves each approval request as it
  arrives without asking, as for a tool always allowed (2.3): an awaited one hands its waiter an
  automatic approval, another continues the reply once it finishes. This follows the level in force
  now, also during a running reply. A request already waiting still waits for the reader. Questions
  always ask. A level the host made unavailable approves nothing on its own, even while it stays in
  force, so turning off an automatic level makes the assistant ask again.
- **5.4** The level stays when `reset_conversation` replaces the conversation, as the composer keeps
  showing it; a host that keeps one per conversation sets it then.

## RC-CHAT-CONTROLLER-6 Room in the model's window

ui-components: UIC-CHAT-12.13. The host condenses the conversation, since only it knows what the
model is sent; the controller tells it when, and marks where in the chat.

- **6.1** A `Usage` event tells how many tokens the conversation takes and, when known, how many the
  model reads. `context_usage()` returns the last one, `set_context_usage` puts a stored one back or
  forgets it, and `reset_conversation` forgets it. A completed compaction sets the tokens to its
  `tokens_after`, or forgets the usage when it has none, until the next `Usage`.
- **6.2** `needs_compaction()` is true once the tokens reach a share of the window, 0.8 unless
  `compacts_at(share)` sets another. It is false while either figure is unknown and while a compaction
  runs. The host asks before each request to the model, also between the steps of one reply.
- **6.3** The host marks its compaction with `Compaction` events (RC-CHAT-STREAM-2.10), and
  `is_compacting()` is true while the running reply holds one that runs. `messages()` keeps every
  message: a compaction changes only what the host sends.

## RC-CHAT-CONTROLLER-7 Voice session

Not in ui-components. The controls are in [CHAT-VOICE.md](CHAT-VOICE.md).

- **7.1** `voice(handler)` offers live voice. The handler gets each `ChatVoiceCommand` with the
  `ChatVoiceContext` of its session. Without a handler nothing of voice shows, starts or is sent, and
  `apply_voice` refuses requests without changing the setup. Muting, interrupting, ending, losing
  or failing voice leaves the running reply, its calls, its approvals and the queue alone, and Stop
  leaves voice alone.
- **7.2** `set_voice_setup` replaces what is on offer at any time and sends no command.
  `voice_setup().*.selected` holds what the reader chose, for the host to store.
- **7.3** `ChatVoiceContext` goes to any thread. `emit` reports to its own session only: once that
  has ended or was replaced it returns false and changes nothing. Between two polls the controller
  keeps the last two distinct active states and any terminal event, so a transition back to the
  starting state still clears an error. It keeps the newest level, activity, devices and metrics,
  joins the pieces of a turn, and accepts at most
  1024 turns and tasks wait. State and meter events take none of those places. A further new turn
  or task is refused with false. A partial transcript keeps up to 64 KiB of its latest text,
  including the first piece and replacements waiting for a poll. Final words stay whole. Dropping
  every clone of the context disconnects the session, or ends it when the reader had ended it.
- **7.4** `start_voice` opens a session with what is chosen, unless voice is unavailable or on.
  `end_voice` puts it in `Ending`, where it still takes turns and metrics and no state but an end.
  `Off`, `Disconnected`, `Failed` and a fatal `Error` end it: the microphone and the activity are
  then off, and the metrics and the error stay. Ending voice puts an older error away. Choosing
  another provider, model or voice while a session is active sends `End`, the choice and a new
  `Start`, in that order, and the old context is closed at once. Another provider clears the models
  and voices, which the host lists again. `reset_conversation` and dropping the controller end the
  session the same way.
- **7.5** `apply_voice(request)` does what a control reported, when the setup offers it and the
  session is there for it, and says whether it did. `apply` does so with `ChatResponse::voice`.
  Muting sends the command only. A device shows as chosen at once. Retry sends `Retry` while
  reconnecting and starts a new session after a disconnection or a failure.
- **7.6** `Renewed` tells that another connection took over. The session, its turns and its number
  stay, and a session that was reconnecting is live. `Interrupted` tells that speech stopped, and
  only that. An `Error` that is not fatal shows until the state changes or it is dismissed;
  the same state told again leaves it.
- **7.7** `Progress` sets the words of a task that goes on, or removes it without words. The bar shows
  them, and they end with the session.

## RC-CHAT-CONTROLLER-8 Spoken turns

- **8.1** A final turn becomes one message with the turn's id, `spoken` and plain text, by the reader
  or the assistant. A second final of the same id and a late piece change nothing. A turn using an
  existing message or queue id shows no partial transcript and grants no right to send that message
  through voice. A blank final leaves no message. A turn still being spoken is not in
  `messages()`, and goes with its session.
- **8.2** Turns stand in the order they began, also when they overlap or a transcript comes late.
  A turn a session left unsaid holds no place once it ended, so a later session may use its id.
- **8.3** `take_spoken_turns` gives each new spoken message once for the host to store, with its
  session and whether it was interrupted.
- **8.4** `send_spoken(id)` runs the send function for a spoken message, once, without adding it
  again. The reply follows the message, and the function gets the conversation up to it. While a
  reply runs, the message steers it when the host takes steers. Otherwise it waits ahead of the
  queue, as it does while a reply waits for the reader: speech approves, denies, answers and
  dismisses nothing. `waiting_spoken` lists those that wait and `cancel_spoken` takes one back for
  good. The message must still be the reader's, present, undeleted and eligible for voice when it
  leaves the queue. Blank text requires `allows_empty` on the original request. A steer that
  `try_send_spoken` cannot prepare waits.
- **8.5** A typed message goes to the session instead of the send function only when `text_steering`
  is available, the session is live or on standby, nothing runs, waits or is queued, and the message
  is plain text without files, tokens or a quote. It joins the conversation, and `SendText` carries
  its id, which `send_spoken` takes. In every other case the send function gets it as before, so one
  message never starts two answers. What the session reported before the message counts first: its
  turns stand before it, and a session that has ended takes no text.

## RC-CHAT-CONTROLLER-9 Session details

ui-components: UIC-CHAT-12.17. The controller keeps what the conversation used, for the chat's
Session info item in the "+" menu (RC-CHAT-4.17).

- **9.1** A `Model` event names the model that answers and, when known, its provider; `session_info()`
  lists each distinct pair once, in the order they first answered, and ignores an empty name. A
  `Tokens` event adds the input, thinking and output tokens one request to the model took. Neither
  changes the reply.
- **9.2** The work time runs on the controller's clock from a reply's start to its end, summed over
  the replies. It stops while the reply waits for the reader (an awaited approval or question) and
  goes on once nothing awaited is left. `working_since` is the start of the stretch that runs, and
  `work_ms_at(now)` counts it in.
- **9.3** `set_session_info` puts stored details back, or forgets them; a reply that runs goes on
  counting from then. `reset_conversation` starts them over.
- **9.4** The chat the controller sets up offers the Session info item only after
  `show_session_info(true)`, which `set_shows_session_info` changes at any time; the details are
  kept either way.
