# Chat

Reference: ui-components `specs/CHAT.md` (UIC-CHAT-1 to UIC-CHAT-5), `labs/reference/chat.css`.

`Chat` is a conversation in one widget over the host's messages ([`ChatMessageData`](CHAT-STREAM.md)):
a header, the transcript ([CHAT-TRANSCRIPT](CHAT-TRANSCRIPT.md)) with each message's parts
([CHAT-PARTS](CHAT-PARTS.md)), actions ([CHAT-MESSAGE-ACTIONS](CHAT-MESSAGE-ACTIONS.md)),
reactions and read receipts, a thinking line on a streaming reply, the typing line, a composer
([MESSAGE-COMPOSER](MESSAGE-COMPOSER.md)) that replies to and edits messages, and a disclaimer.
The host owns the conversation: `ChatResponse` reports what the reader did (sent, edited,
reacted, deleted, rated, approved…) and the host applies it, answering sends with
`.submission(…)`, or hands it to a [Chat Controller](CHAT-CONTROLLER.md), which sets the chat up
with `ChatController::chat` and applies the response with `ChatController::apply`.

Not ported: storing the sending options through a storage adapter
(the host keeps them), the composer handle and range API, host promises (sends settle through
`Submission`), a controlled rating of `None` (an absent rating keeps the chat's own), custom emoji,
the transcript overlay, hook classes and caller attributes.

## RC-CHAT-1 Conversation

- **1.1** Layout, top to bottom: the header (RC-CHAT-5.1), the transcript filling the space left,
  the typing line while someone types, the composer and the disclaimer; 8 px apart. The
  transcript's feed is named by `label`, else the title, else "Conversation".
- **1.2** Each message draws as a `ChatMessage`: sent for the reader's (`current_user`), a notice
  without an author, received otherwise, authored by its participant (their name and presence),
  with its time against `now`, status, delivery, error, edited and deleted marks; Retry
  (`retries`) on a message whose status is error or whose delivery failed reports `retried`. A
  streaming reply waiting for the reader (a call asking approval, a pending question) is not
  busy. A message whose `reply_to` is loaded shows its quote. The reply, the edit and the
  reader's open parts belong to the `conversation`: another conversation starts afresh, and so
  does another `session` key (`sessionKey`), even when the conversation and its message ids
  stay the same. A draft without a `conversation` ends with its session too; one kept under a
  `conversation` stays with it. `can_retry` narrows Retry to the messages it accepts (`canRetry`).
- **1.3** An assistant chat is the assistant preset's, else `assistant(…)`, else a chat with an
  assistant participant: it scrolls anchored, recalls `history` on Up and offers no React, Edit
  or Delete. `pending` tells the transcript a reply runs (`replying`), so a steer does not glide
  (RC-CHAT-TRANSCRIPT-1.5).
- **1.4** Display: `show_avatars`, `show_author_names`, `time_placement` (footer by default),
  `activity_time_placement` for messages without written text, a time only on the last
  message of a group unless `shows_every_time`, `collapse_footer_time`, `variants` and
  `widths` for the reader's messages and everyone else's, and `streaming_caret` while a reply's
  latest part is text and no thinking line shows. Messages group by day (in `time_zone`) and
  author, with the unread divider before `first_unread`. A message's own time reads in
  `time_zone` too, by the zone's offset when it was written. Without `now` no time reads as
  relative and no day as Today or Yesterday.
- **1.5** Parts: each message's parts draw with `ChatParts`, streaming while it streams, with
  the chat's text format, `expands_activity`, approvals, questions and Apply (only with
  `apply_code`, `onApplyCode`); the reader's open
  and closed choices are kept per message. Decisions come out in the response with their
  message and part.
- **1.6** Presets: `Standard` is a chat between people: no thinking line, approvals, questions,
  ratings or Apply, no reasoning, tool call, question, plan or compaction parts, every message inset. A message
  with no other part is left out, before the days and groups are made, unless it streams, failed,
  was deleted, has reactions or shows a status text.
  `Assistant` hides avatars and names, in the messages and the header (`show_header_identity`
  defaults to false, so a header shows only a title the host gives and its buttons), keeps the reader's messages inset in bubbles and replies plain and full
  width (`variants` wins), shows Thinking… until the reply has content and keeps activity closed,
  labels its groups of steps with `tool_group_labels` (RC-CHAT-PARTS-5.4); a model picker
  placed with `controls.model_picker` takes the submenus menu style (RC-CHAT-MODEL-PICKER-5.1).
  A host's own option wins.
- **1.7** A non-empty `disclaimer` draws last, in small muted text, centred and wrapping.
- **1.8** The transcript is virtualized (RC-CHAT-TRANSCRIPT-1.6) unless `virtualized(false)`:
  only messages near the view draw, plus the one whose action menu or dialog is open. The chat's
  search reads the history whole. Off, every message draws every frame, at a cost that grows
  with the conversation.
- **1.9** Messages group by author while each is within `group_gap` seconds of the one before
  (five minutes by default, `groupGap`): a longer pause starts a new group, and the time
  placement's footer time shows on the last message of each group.
- **1.10** `references` (`getReference`) draws each reference token in the transcript as a
  record chip from what the host's lookup returns for its id (RC-CHAT-PARTS-2.4): the record's
  name, icon, links and description, or a replaced label such as "Missing item"; without it, or
  when it returns nothing, a reference draws as a pill of its label. The composer's pills keep
  their labels.
- **1.11** `presentation` draws the transcript directly on the host's surface without a frame
  (`Embedded`, the default) or frames it on its own canvas (`Framed`, RC-CHAT-TRANSCRIPT); the reader's
  sending messages show their delivery as a label, or faded with the words only in the message's
  name (`delivery_presentation`, `Fade`).
- **1.12** The chat draws at any width, down to none, as in a panel dragged or animated closed.
- **1.13** An assistant's avatar is a rounded square (`AvatarShape::Rounded`), a person's a circle,
  in the messages, the header and the read receipts. The name picks its color, as everywhere else
  a person is drawn.
- **1.14** `updates(false)` leaves out the assistant's updates between its steps
  (RC-CHAT-PARTS-1.2), which show by default: the chat draws none, Copy, quotes and the search
  skip them, and the thinking line and the caret go by the latest part that shows. A standard chat
  leaves out a message that holds only an assistant's work besides them (1.6). The host's
  messages keep them, so `updates(true)` shows them again in their place.
- **1.15** `link_schemes` keeps the links of the host's own schemes in the messages, which are only
  reported in `clicked_link` (RC-LINK-3.1).
- **1.16** `web_links(true)` makes web addresses written as plain text links in the messages
  (RC-CHAT-PARTS-2.9) and in the composer (RC-MESSAGE-COMPOSER-4.15, 4.16): a sent address is a
  chip in the reader's message. `clicked_link` reports one opened from the draft too.
- **1.17** `written_line_breaks(true)` draws people's messages with the line breaks they typed also
  where text is Markdown (RC-CHAT-PARTS-2.10): the reader's, and between people everyone's. An
  assistant's replies keep to Markdown. Off by default.

## RC-CHAT-2 Message commands

- **2.1** Offered, never on a deleted message or a notice: Copy (`copies`, on by default) and
  the ratings (`feedback(reasons)`, an assistant's messages) once complete; Reply (`replies`,
  with a composer: every message between people, complete messages with text in an assistant
  chat); between people, React (`reacts`), Edit (`edits`, the reader's messages with written text) and
  Delete (`deletes`, the reader's messages). Each comes as the bar and the context menu.
- **2.2** Copy reports `copied`; a rating reports `feedback`; reactions show whoever reacted,
  named by participants, and between people with `reacts` a chip toggle or React reports
  `reacted` as a `ChatReactionChange` for the reader, which the host applies with
  `set_message_reaction`. A rating, an open menu and the copied mark belong to the message of
  this chat and conversation, even where another holds the same message id.
- **2.3** Reply shows a banner above the input: "Replying to", the quote and Cancel reply.
  A quote gives the message's words, Markdown without its marks and plain text and code as written,
  else the names of its files.
  Sending reports `sent` with `reply_to`; the reply ends once the host accepts the send (not
  `Pending`, not `Failed`). Cancel reply, or Escape in the composer, ends it; so does the
  message leaving or being deleted. With a `conversation` the reply is saved with the draft
  (RC-CHAT-4.1) and comes back with it, in a later run too, once its message is listed: under its
  id or, when the host lists it under another, as the last message of its author whose quote says
  the same. Reply moves focus to the composer, also from a menu that hands focus back to its
  button.
- **2.4** Edit, or Up in the empty composer between people (the reader's last message with
  text), puts the composer in edit mode with the message's first text part under "Editing your
  message"; Save reports `edited` and the edit ends once accepted; Cancel or Escape leaves it,
  and so does the message leaving, being deleted or keeping no written text. Edit moves focus to
  the composer as Reply does. A reply, an edit and a queued edit take each other's place.
- **2.5** Delete reports `deleted` once the reader confirms.
- **2.6** `message_menu_icons` sets the context menu's icons by command (Copy, Good response,
  Bad response, Reply, Add reaction, Edit, Delete; `messageMenuIcons`): a glyph replaces the
  command's own and `None` removes it; the bar keeps its icons.
- **2.7** Pressing the quote of a reply jumps to the message it answers: the transcript scrolls
  to it, focuses it and marks it for two seconds (`jumpTo`), after which the same quote jumps
  again. The search's current match comes first.

## RC-CHAT-3 Activity and receipts

- **3.1** Typing: the typing line names the participants in `typing`, the reader left out.
- **3.2** Thinking: a streaming reply from someone else ends with a `ChatStatusLine` while it
  has no parts or has a status text; while its latest part is not text, unless
  `thinking_until` is `Content`; with `End` also while its text streams, as the writing
  indicator. With `Content`, a reply whose latest part is in a group of steps shows no line, even
  with a status text: the running group's label says what the assistant does. A compaction (RC-CHAT-ACTIVITY-5) that runs
  at the reply's end shows no line either, since it says so itself; one that ended shows the line
  again until more comes. The line reads the reply's status text, else `thinking_text`, else "Thinking…", and is
  gone while the reply waits for the reader.
- **3.3** Read receipts: under each message, the participants whose `read_positions` name it,
  the reader left out.
- **3.4** A question card in the chat marks an answered tab as `question_answered_mark` says
  (`questionAnsweredMark`): a check (`Icon`, the default) or the style alone (`Style`).

## RC-CHAT-4 Composer

- **4.1** With `composer(true)` the chat ends with a `MessageComposer`: `@` mentions the
  participants other than the reader, `/` the `commands`; it takes `placeholder`, `enabled`,
  `pending` (Stop reports `stopped`), `rows` and `accepts_files` (`attach`); with a
  `conversation` its draft persists under `chat-draft:<conversation>`. It is one rounded box
  (`.ui-chat__composer`): `radius_xl` corners and 8px padding, its "+", attach, send and Cancel
  buttons fully round, the "+" and attach buttons outlined. Like every composer it keeps its
  border while its text box has focus (RC-MESSAGE-COMPOSER-1.1); while editing it keeps the accent.
- **4.2** Up in the empty composer recalls `history` in an assistant chat and edits the reader's
  last message between people (RC-CHAT-2.4). Without `history`, an assistant chat recalls the
  reader's own messages that are not deleted, oldest first, as `chat_prompts` lists them (the
  controller's `composer.history`, UIC-CHAT-12.6): a message's text parts joined by a blank line,
  its pills moved to their place in the joined text, so a recalled message sends the same pills.
- **4.3** `composer_start_controls` and `composer_end_controls` fill the row of controls. Without
  `composer_start_controls` the row starts with the attach button (with `accepts_files`) and,
  between people, the emoji button.
- **4.4** A send waits for the host: while `submission` is `Pending` the reply or edit stays; on
  `Idle` it ends; on `Failed` it stays for another try. It ends only while it is still the reply
  or edit that was sent and the composer still shows what was sent: words the reader added
  meanwhile stay, with their banner, for another Save or Send, and so does a reply or an edit
  begun since.
- **4.5** An assistant chat with `queue` lists the queued follow-ups above the composer, in a list
  named "N queued messages" (the count is not drawn): each row shows its text on one line, a Steer button (with
  `queue_steers`; reports `steered`), a menu of Edit, Move up and Move down, and Remove. With
  `queue_changes`, a send while the reply runs is a follow-up the host queues; Edit loads the
  message into the composer under "Editing a queued message", and Up in the empty composer edits
  the newest one. Each change reports `queue_change` with the next queue and the operation
  (`Edit`, `Remove`, `Reorder`). The edit's start and its end (Save, Cancel, Escape, Remove, the
  message leaving the queue, another edit or reply, another conversation) report `queued_edit_changed`
  (`onQueuedEditChange`), only when it changes, so the host holds that message back meanwhile.
- **4.6** While the host answers a send, a queue change or a steer (`submission` `Pending`), a
  progress line ("Sending…", "Queuing…", "Steering…", "Saving…", "Removing…") shows above the
  composer after 400 ms, as a status, with a clock, or the library's spinner with
  `progress_spinner` (`progressIcon`).
- **4.7** The composer's "+" menu lists the `commands` as pills to insert
  (`show_command_menu`, on by default in the Assistant preset) and, in an assistant chat, the
  sending options (`show_send_options`): "Steer automatically", which turns a send while the
  reply runs into a steer (`sent_now`), and "Send with Ctrl+Enter", which moves sending to the
  modifier. `steers_while_pending` and `sends_with_modifier` control them; changes report
  `steers_while_pending_changed` and `sends_with_modifier_changed`. With `sends_now`, the
  composer offers sending now while a reply runs.
- **4.8** `attachments` lists the host's composer files in an `AttachmentList` above the input,
  with Remove and Retry while the composer is enabled and no save is pending (`attachment_removed`,
  `attachment_retried`); files dropped on the composer report `dropped`. Removing the last file
  returns focus to the text box. A complete file lets an empty message send. A send, a queued
  follow-up and a steer carry the complete files, without upload status. Editing a sent message
  hides the files; editing a queued message shows its files with the new ones: removing one of its
  files applies on Save, Cancel discards it, and Save keeps the files added and completed during
  the edit. Queued rows list their files.

- **4.9** `insertions` hands a `ComposerInsertions` queue to the composer (RC-MESSAGE-COMPOSER-4.10)
  for the host's controls outside the chat, such as mentioning people picked in a directory or an
  element of a viewer. A request naming a conversation inserts only while the chat shows that
  `conversation` (`None` matches whichever is shown, and a chat without a `conversation` only
  takes `None`); the reply being written, the composer's files and every other conversation's
  draft stay. Editing a message or a queued message refuses it (`Editing`), as does a pending
  send (`Submitting`) or `enabled(false)` (`Disabled`). A chat without a composer refuses every
  request as `Unavailable`. `ChatResponse::insertions` lists the outcomes by request id.
- **4.10** `shortcuts` sets the composer's chords for sending, queuing and sending now
  (`shortcuts`); with sending with a modifier on, Ctrl+Enter sends and queues and the host's
  send-now chords stay. `placeholder_with` makes the placeholder from a `ChatComposerHint`
  (`placeholder` as a function): what sending does now (`Send`, `Queue` while a reply runs,
  `Steer` when steering, `Save` while editing), its first chord in words (none while the
  composer is disabled or a reply runs without queuing), the first send-now chord when sending
  now is offered, and the text "<chord> to <action>". `allows_empty_submit` lets a message go
  without text or files (`allowsEmptySubmit`).
- **4.11** Composer hooks: `composer_input_id` gives the composer's text box an id apart from
  the chat's, which a control outside the chat focuses; `on_composer_paste` sees each text paste first
  (RC-MESSAGE-COMPOSER-4.12); `composer_trigger` adds a host vocabulary
  (RC-MESSAGE-COMPOSER-4.13); `composer_selection` reports the selection as it moves
  (RC-MESSAGE-COMPOSER-4.11). `draft_changed` (`onDraftChange`) reports the conversation's draft
  when it loads and after each edit, as when a pill is added or removed, but not the text of a
  message being edited.
- **4.12** With `accepts_files`, the chat passes its `clipboard_files` reader to the composer
  and returns pasted images and files in `ChatResponse::pasted_files`
  (RC-MESSAGE-COMPOSER-3.11). A file paste leaves the text selection intact and bypasses
  `on_composer_paste`. A host without a controller can add the files to that conversation's
  `attachments` (4.8) with `ChatFile::attachment`, which keeps a pasted picture's thumbnail
  (RC-MESSAGE-COMPOSER-3.12).
- **4.13** With `queue_changes`, each queued row starts with a drag handle named "Reorder queued
  message N" (`.ui-chat__queue-handle`). Dragging it shows an accent line where the message lands
  (after the row under the pointer when dragged down, before it when dragged up) and the drop
  reports `queue_change` with a `Reorder`; Escape abandons the drag. Alt+ArrowUp and
  Alt+ArrowDown on the focused handle move the message one place, and the focus stays on its
  handle. The dragged row fades to the dragging opacity.
- **4.14** A queued message with `steer` (UIC-CHAT-3.4), one the reader steered with while the
  running reply could not take it (RC-CHAT-CONTROLLER-1.9), shows its Steer button pending at
  once until it leaves the queue or no reply runs any more: the send glyph gives way to the library spinner, the button is
  busy and refuses presses, and its menu and Remove stay available.
- **4.15** `approval(ChatApproval)` places an [approval picker](CHAT-APPROVAL-PICKER.md) after the
  composer's start controls, the host's or the chat's own, over the host's levels: `label` names
  the choice, `enabled(false)` locks it, and none shows without levels. A choice is reported in
  `approval_level_changed` and shows once the host passes it back; a controller does so
  (RC-CHAT-CONTROLLER-5).
- **4.16** `pastes_original_files(true)` reports files pasted in a web page as the browser gave them
  (RC-MESSAGE-COMPOSER-3.13). `pasted_files` holds those of the conversation shown;
  `pasted_elsewhere` those pasted in the draft of another just before the host switched, with its
  id.
- **4.17** `session_info(Some(&info))` adds a section headed "Session" to the composer's "+" menu,
  after the host's and the chat's other sections, holding a "Session info" item with a circled i
  (UIC-CHAT-3.17); the composer adds its "+" button for it when the host draws none. Choosing it
  opens a popover of that title above the composer, at its start, listing the provider, the model
  (each distinct one, or "Not reported"), the model work time in hours, minutes and seconds as of
  the choice, and the input, thinking and output tokens with grouped digits; Escape or a press
  outside closes it. A controller passes its details (RC-CHAT-CONTROLLER-9).

## RC-CHAT-5 Header

- **5.1** With a title, header actions, `searchable` or one of the header buttons (5.4), the chat
  starts with a `ChatHeader`: the title, the participants other than the reader, who is typing or
  else the status text of the reply that streams, and the actions: the host's header actions,
  then the search button, then the header buttons, so from the right they read New chat,
  history, AI settings, search.
- **5.2** `ChatHeader`: one participant as a small avatar, several as a group of three and a
  count (`show_identity`, true by default); a non-blank title as a heading one level below its
  section's, truncated; the status line under it, shown but kept from assistive technology; the
  actions at the end; a bottom border.
- **5.3** With `searchable`, a search button after the host's header actions opens a find bar under
  the header, focused: matching ignores case and accents and skips deleted messages; the newest
  match is current first, including when results arrive after an empty search result. The
  current match stays selected while it still matches as messages change.
  Enter and Next step to newer ones (wrapping), Shift+Enter and Previous
  to older ones, and the current match scrolls into view tinted without taking focus. While the bar
  is open its terms are marked in the messages themselves (RC-TEXT-MATCH-2.5): in prose, headings,
  lists, quotes, links, table cells, inline and fenced code, code parts, mentions and reference
  chips. Escape or Close clears the search and returns focus to the button. The messages are
  searched again only when they or the query change.
- **5.4** Header buttons, each opt-in and icon-only (ghost, small): `settings_button` (the
  `cog-6-tooth` glyph, named "AI settings"), `history_button` (the `history` glyph, "Chat
  history") and `new_chat_button` (the `chat-bubble-left-plus` glyph, "New chat"), in that order
  after the search. Pressing one reports `settings_opened`, `history_opened` or `new_chat`; the
  host opens its settings or custom history, or starts the conversation. For the built-in
  history dropdown see 5.5. With `settings_button` the
  composer's commands also offer `/settings` ("Open the AI settings") after the host's, unless
  the host has a command labelled `settings`: choosing it from the `/` list or the "+" menu
  reports `settings_opened` as the button does and inserts nothing. A host command that `runs`
  is reported in `command_ran` from either place.
- **5.5** `history_menu(&[ChatConversation])` shows Chat history and opens a dropdown at the
  header's end. `history_menu_with(&rows)` asks the host for the same list only when drawing
  the dropdown. Opening reports `history_opened` and focuses an empty "Search recent chats"
  field above the scrolling rows. Each row shows just its title and optional time in the order
  supplied. The current `conversation` is selected. The title fits on one line with an ellipsis
  where needed, reserving space for the muted, right-aligned time. The full title stays available
  to search and assistive technology. Times use the chat's `now` (the system clock when omitted)
  and `time_zone`, in whole
  elapsed units (`now`, `3m`, `22h`, `4d`, `4w`, `1mo`, `1y`, using 30-day months and 365-day
  years). Missing or unreadable times leave no gap.
  Typing matches every term anywhere in the title, ignoring case and accents. An empty list
  reads "No conversations yet" or, while filtering, "No matching conversations". The
  current conversation starts highlighted and scrolled into view, or the first row when the list
  does not hold it. Typing highlights the first match. When the host refreshes the rows, the
  highlight follows the conversation id into view or moves to the first result if that id has
  left the list. Up and Down wrap through results and scroll the highlight into view while
  focus stays in the search field. Enter or a click reports `history_selected` with
  the conversation id for the host to open. Selection, Escape and outside clicks close the menu.
  This dropdown is separate from searching the open conversation (5.3) and prompt recall (4.2).
- **5.6** `conversation_locked(Some(reason))` keeps the reader in the open conversation, for
  example while its reply runs. The history and New chat buttons stay in place, disabled and
  focusable, and their tooltips read the button's name and the reason ("New chat: Stop the reply
  first."), which also describes them to assistive technology. Pressing them reports nothing, and
  an open history dropdown closes. AI settings and the search keep working.

## RC-CHAT-46 Seen messages and tool calls

As ui-components' UIC-CHAT-46, for a host that badges the tab or dock pane a chat sits in, or
raises a notification. The `chat-seen` lab shows three chats in a dock panel whose tabs count what
the reader has not seen, filtered to messages, tool calls or both, with the notifications logged.

- **46.1** `ChatSeen` says how far the reader has seen a conversation, as plain data a host can
  store: every message up to `message_id`, and of that message whether its content had arrived
  (`has_content`) and how many of its tool calls (`tool_calls`), with its `created_at` to place the
  position once the message is gone. `mark_chat_seen(messages, through, seen)` gives the position
  once the reader has seen `through` with everything it holds now and every message before it; it
  never moves back, and an id that is not among the messages leaves `seen`. `mark_all_chat_seen`
  marks through the last message. When the seen message is gone, both marking and counting
  compare the instants in `created_at`, including offsets and fractional seconds. If either
  timestamp is unreadable, they compare the original strings.
- **46.2** `list_unseen_chat_items(messages, seen, current_user)` lists, oldest first, what the
  reader has not seen past `seen` (everything without one), each a `ChatUnseenItem` of a `kind`
  (`Message` for a message whose content, any part but a tool call, reasoning, a compaction or
  blank text, is unseen; `ToolCall` for each unseen tool call), `message_id`, `author_id` and, for
  a tool call, `tool_call_id`, so a host tells new messages from new tool calls. A reply seen while
  it held only tool calls, or nothing yet, turns unseen once its text arrives; a tool call added to
  a seen message is unseen. The reader's own messages, system notices and deleted messages hold
  nothing unseen; when the seen message is gone, what was written after its `created_at` is
  unseen. `count_unseen_chat_items` counts them as `ChatUnseenCount { messages, tool_calls }`, and
  `count_chat_items` counts a filtered list.
- **46.3** With `seen(position)`, the chat reports in `ChatResponse::seen` the position it moves on
  to whenever the reader sees more: the newest message the transcript has in view
  (RC-CHAT-TRANSCRIPT-4.7) with everything it holds now, so a reply streaming at the bottom of a
  drawn chat stays seen. When the host omits the chat, measures it invisibly or clips it out,
  or while the window is minimized, arrivals stay unseen until the reader shows the chat again.
- **46.4** `ChatSeenTracker` keeps the position for a host: `seen()` to pass to the chat,
  `apply(response.seen)`, `count(messages, current_user)` for a tab's count (a dock pane's
  `count`), `unseen(..)` to filter by kind, and `mark_all_seen(messages)`. `new()` counts the first
  messages it gets (the history) as seen; `starting_at(stored)` starts from a stored position, or
  from nothing seen with `None`. Call `update(messages, current_user)` once per frame, even when
  the chat is hidden. Skip passes where `Context::will_discard()` is true. The tracker returns
  fresh unseen items for notifications, oldest first and each item once. An item must remain
  unseen for two consecutive updates. The tracker skips items visible on their first frame and
  items already unseen when the tracker started. If the host reorders or removes messages
  between updates, only items still unseen are reported, in the current transcript order.
