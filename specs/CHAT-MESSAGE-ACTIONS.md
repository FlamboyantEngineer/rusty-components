# Chat Message Actions

Reference: ui-components `specs/CHAT.md` (UIC-CHAT-2, UIC-CHAT-20 and UIC-CHAT-21:
`ChatMessageActions`, `ChatMessageActionsMenu`; `chat-reactions.ts`), `labs/reference/chat.css`.

`ChatMessageActions` holds one message's commands: Copy, the ratings, Reply, React, Edit and Delete.
It draws them as an action bar (`show`, or `bar` for a [Chat Message](CHAT-TRANSCRIPT.md)'s
`actions`) and offers them in a context menu on the message (`menu`, as `ChatMessageActionsMenu`).
The bar, the menu and the overlays they open share one state. The host keeps the message: the
response reports each command, and `delete_request` tells the actions how a confirmed delete went,
as ui-components awaits `onDelete`'s promise. `ChatReaction`, `set_chat_reaction` and
`chat_reaction_entries` keep a chat's reactions by participant.

Not ported: the custom emoji, the host's recent emoji and another emoji set in React, a long touch opening the menu,
clipboard failures (egui's clipboard always takes the text), `setChatReaction` over a whole
conversation (it works on one message's reactions until the chat's message model is ported), hook
classes and caller attributes.

## RC-CHAT-MESSAGE-ACTIONS-1 Bar

- **1.1** Commands: each command shows only when enabled (`copy_text`, `ratings`, `reply`,
  `react`, `edit`, `delete`), in that order, as small ghost icon buttons with muted glyphs (2 px
  apart) in a toolbar named "Message actions" (`label`). Without commands nothing draws. The
  toolbar is one Tab stop, and the arrow keys move between the buttons (RC-FOCUS-1.6).
- **1.2** In a message: `ChatMessage::actions_held(actions.is_open(ctx))` keeps the bar shown while
  one of its overlays is open (`data-open`); the response's `open` says the same.

## RC-CHAT-MESSAGE-ACTIONS-2 Commands

- **2.1** Copy puts `copy_text` on the clipboard and reports `copied`; for two seconds its glyph is
  a success-colored check, and a polite status reads "Copied", again on a repeated copy.
- **2.2** Ratings: Good response and Bad response are toggles showing the current rating (accent
  glyph on the selected fill), controlled by `feedback` or kept by the actions. Choosing the shown
  rating clears it (reported with no rating). Without `feedback_reasons` a rating is reported at
  once; with them, even empty, choosing a rating opens the feedback details, and the toggle shows
  that rating while they are open.
- **2.3** Reply and Edit report `replied` and `edited`.

## RC-CHAT-MESSAGE-ACTIONS-3 Overlays

- **3.1** Feedback details: a popover below the rating's start, 300 px wide, titled "What went
  well?" or "What went wrong?", holding the reasons as chip toggles (a group named "Reasons", 6 px
  apart), a "Comment (optional)" text area, then Skip and Submit (primary) at the end, 10 px apart.
  Submit reports the rating with the chosen reasons in their offered order and the trimmed
  comment (none when empty); Skip, Escape or a press outside reports the rating alone.
- **3.2** React: a popover below the button's start with the [Emoji Picker](EMOJI-PICKER.md), focus
  in its search; choosing an emoji reports `reacted` with its glyph in the chosen skin tone and
  closes it; Escape or a press outside closes it. The host's `quick_emoji`, when given, are a row of
  buttons above the picker.
- **3.3** Delete: a danger confirmation titled "Delete message?", described "The message will be
  removed from the conversation.", with Cancel (focused) and Delete. Confirming reports `deleted`;
  then `delete_request(Pending)` keeps it waiting, `Failed` keeps it open with an error, and
  `Idle` closes it. Cancel or Escape closes it without deleting.
- **3.4** The buttons that open an overlay report a dialog popup and whether it is expanded. An
  open overlay whose command goes closes for good: a pending rating is dropped and the command
  coming back does not reopen it.

## RC-CHAT-MESSAGE-ACTIONS-4 Context menu

- **4.1** Menu: `menu(&message)` opens, on a secondary click anywhere on the message that no menu or
  text field inside it takes, or on Shift+F10 or the Context Menu
  key with focus inside the message, a menu of the bar's commands in its order: Copy, Good response
  and Bad response as checkable rows (checked by the shown rating, each with its glyph), Reply, Add
  reaction, Edit, and Delete in the danger tone. The bar's `label` names it too. Without commands
  there is no menu.
- **4.2** Shared state: the menu and the bar share one state; a copy, a rating or an overlay opened
  from either shows in both. Overlays opened from the menu are placed against the message.
- **4.3** `menu_icons` sets the menu's icons by `ChatMessageMenuAction` (`menuIcons`): a glyph
  replaces the command's own, `None` removes it. The bar keeps its own icons, which name its
  buttons.
- **4.4** The shared state is kept only for a message something was done with.

## RC-CHAT-MESSAGE-ACTIONS-5 Reactions

- **5.1** `set_chat_reaction(reactions, change)` returns a message's reactions with a participant's
  reaction added or taken back: the participant joins the end of the reaction's ids, a new
  reaction joins the end, an explicit count steps by one, and a reaction that no longer counts
  anyone leaves. It returns `None` when the participant already reacts that way or the reaction is
  a summary without ids.
- **5.2** `chat_reaction_entries(reactions, name, reader)` turns them into reaction bar entries:
  the participants' names first (a missing participant still counts), then `people`, counted when
  no count is given, pressed when the reader is a participant, else by a summary's `reacted`.
