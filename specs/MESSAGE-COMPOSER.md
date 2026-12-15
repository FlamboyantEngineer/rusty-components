# Message Composer

Reference: ui-components `specs/MESSAGE-COMPOSER.md`, `labs/reference/message-composer.css`.

`MessageComposer` writes a chat message: a text box that grows with its text and sends on the
host's chords, with a banner and the message's attachments above it, a row of the host's controls
below it (a "+" menu, the attach and emoji buttons, selects, toggles, the send button) that
shrink to their icons when the row is cramped, an edit mode with Save and Cancel, recall of
earlier messages with the arrows, a draft kept in egui's memory, and a pending state that turns
Send into Stop while a reply streams, or that queues and sends at once. The host owns the
conversation: the response reports what to send, save, stop or attach, and the host answers a
sent message with `submission` (`Submission::Pending`, `Failed`, else accepted) from the next
frame on, as `onSubmit`'s promise does.

Not ported yet: the rich mode (mentions and commands as pills, record references, code blocks,
Markdown keys, the insertion handle; RC-MESSAGE-COMPOSER-4) and completions. Not ported: the
system file chooser (the host opens its own on `attach`), pasted files (egui hands over no
clipboard files), the emoji picker (the emoji button offers the quick emoji until the library
has a picker), the "+" menu's search field, the compact row wrapping its controls, IME key code
229, `Activity` hiding, hook classes and caller attributes.

## RC-MESSAGE-COMPOSER-1 Composing

- **1.1** Text box: a framed composer (6 px padding, the field's fill, border and focus ring
  while its text box has focus) holding a multi-line text box named by `label` ("Message" by
  default) with `placeholder`, controlled by `value` or starting at `default_value`, holding at
  most `max_length` characters. It grows from `min_rows` (1) to `max_rows` (8) rows, then
  scrolls.
- **1.2** Sending: the send button (a primary icon button with the paper airplane, named "Send")
  and the `send` chords report `submitted` with the text; once the host accepts it, the composer
  empties. `shortcuts` (`ComposerShortcuts`) names the chords of `send` (Enter and Ctrl+Enter by
  default), `queue` and `send_now`, as egui `KeyboardShortcut`s matched exactly; an Enter no
  chord takes breaks the line, so Shift+Enter does by default. The first chord of the action in
  use shows in the button's tooltip and keyboard shortcut. Blank text is not sent and the button
  is disabled but stays focusable, unless `allows_empty_submit`. A key that belongs to an IME
  composition is left to it. Pressing the button keeps focus in the text box.
- **1.3** Pending and stopping: while `pending` the composer sends nothing (unless
  `allows_pending_submit`) and the text stays editable. With `stoppable` the button is Stop (the
  stop glyph) and reports `stopped`; without it the button shows its spinner.
- **1.4** Disabled: with `enabled(false)` the text box, the send and Cancel buttons and the
  built-in controls are disabled, open menus close, and dropped files and insertions are refused.
- **1.5** Attachments and controls: `attachments` draws above the text box in a wrapping row,
  and the row of controls below it: `start_controls` at the start, then `end_controls` at the
  end, each laid out by a closure given the `ComposerControls`, followed by the send button
  unless a closure placed it.
- **1.7** Touch screens: with `touch` (by default on Android and iOS) a bare Enter breaks the
  line whatever `shortcuts` says; when that leaves `send` without a chord, Ctrl+Enter sends, and
  the button advertises it.

## RC-MESSAGE-COMPOSER-3 Conversations

- **3.1** Banner: `banner` draws first, in a row tinted with the accent, in small muted type, for
  the message being replied to or edited.
- **3.2** Attaching files: with `accepts_files`, `ComposerControls::attach` draws the attach
  button (paper clip, "Attach files") that reports `attach` for the host's file chooser, and files
  dropped on the composer are reported in `dropped`; while files are dragged over it the frame is
  dashed in the focus color over a tint.
- **3.3** Edit mode: `edit(key, text)` shows `text` in place of the draft (a new `key` starts
  again from its text), the frame is accented, the button is Save (a check) with the same chord,
  and Cancel before it and Escape report `cancelled`. Saving reports `saved` and leaves the draft
  as it was.
- **3.4** Editing the last message: with `edit_last`, Up in the empty composer that is not
  editing reports `edit_last`.
- **3.5** Recalling earlier messages: with `history` (oldest first) and without `edit_last`, Up in
  the empty composer shows the newest entry with the caret at its end, each further Up an older
  one, staying on the oldest; Down shows newer ones and, past the newest, empties the composer.
  The arrows recall only while the composer is empty or shows a recalled entry unchanged.
- **3.6** Draft: with `persist_key`, the uncontrolled draft is kept under that key (persisted
  with the `persistence` feature) and read again when the key changes; an empty draft removes
  the key. A controlled draft is the host's.
- **3.7** Emoji: `ComposerControls::emoji` draws the emoji button ("Insert emoji") opening a
  popover of the quick emoji; the chosen one replaces the selection and focus returns to the text
  box after it.
- **3.8** Sending while a reply is pending: with `allows_pending_submit`, a pending composer sends
  as when idle (the `queue` chords and the button), and its button is Send while there is
  something to send or a sent message waits, else Stop (with `stoppable`).
- **3.9** Accepting a message: after sending, the composer sends nothing more until the host's
  answer; after 400 ms of `Submission::Pending` the button shows its spinner, named "Sending" (or
  "Saving"). Accepted, the draft empties unless the reader changed it since; refused
  (`Submission::Failed`), it stays and can be sent again. A message sent from another
  `persist_key` empties only that stored draft, if it still holds the message.
- **3.10** Queueing and sending now: while pending, the `queue` chords (Enter) send through
  `submitted` for the host to queue (with `allows_pending_submit`), and the `send_now` chords
  (Ctrl+Enter) report `submitted_now` with `submit_now`, for a host that stops the reply and sends
  at once; without `submit_now` they act as `queue`.

## RC-MESSAGE-COMPOSER-5 Menu

- **5.1** Menu button: `ComposerControls::menu(ui, sections)` draws a ghost "+" button named "Add
  and more" opening a menu above the composer, aligned with its start (below when there is no
  room), each `ComposerMenuSection` a group under its title, scrolling past 320 points.
- **5.2** Items: each `ComposerMenuItem` draws its glyph, label, description and shortcut; one
  with `items` opens a submenu; a disabled item stays listed and shows its reason in place of its
  description.
- **5.3** Actions: choosing an item reports `menu` (`ComposerMenuEvent::Chosen`) and closes the
  menu, then does its `ComposerAction`: `InsertText` inserts at the caret in place of the
  selection and focuses the text box, `AttachFiles` reports `attach`, `FocusInput` focuses the
  text box.
- **5.4** Toggles: an item with `selected` is a check item; choosing it reports
  `ComposerMenuEvent::Toggled` with the new state and keeps the menu open.
- **5.6** The composer's own sections: `menu_sections` are added to every "+" menu among the
  controls; when no closure places a "+", the composer adds its own first in the start group.

## RC-MESSAGE-COMPOSER-6 Controls

- **6.2** Placing controls: the closures place any controls in any order: the built-in ones or the
  host's own.
- **6.3** Send button: the row ends with the send button (Cancel before it while editing) unless a
  closure calls `ComposerControls::send`, which draws it there instead.
- **6.4** Compact row: the composer turns compact when the row's content is wider than the row,
  and stays so until the row is again as wide as the content was then; while compact, selects and
  toggles with an icon show the icon alone, named by their label. `compact` reports it.
- **6.5** A host's own controls: `ComposerControls::compact` and `enabled` tell a host's control
  to drop its label or refuse interaction.

## RC-MESSAGE-COMPOSER-7 Select

- **7.1** Trigger: `ComposerSelect` draws a small ghost button with the current option's glyph,
  its label and a chevron, named "{label}: {option}" (its glyph alone while compact), disabled
  with the composer. Without options it draws nothing.
- **7.2** Menu: pressing it opens a menu of the options above it, the current one checked; a
  disabled option shows its reason and cannot be chosen; choosing one closes the menu.
- **7.3** State: the value is the chosen option's id; the current option is the one it names,
  else the first enabled, else the first.

## RC-MESSAGE-COMPOSER-8 Toggle

- **8.1** Toggle button: `ComposerToggle` draws a small ghost toggle button with its glyph and
  label (the glyph alone while compact), pressed while on, flipping on press, disabled with the
  composer.
