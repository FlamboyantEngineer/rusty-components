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

With `mentions` or `commands` it is the rich composer (`RichMessageComposer`): its value is a
`ComposerMessage`, Markdown text with its pills (`MessageToken`: byte range, kind, id, label).

Not ported: code blocks and their keys, record reference chips (a reference is a pill of its label),
the handle's selection and range edits (insertions from outside go through a queue, 4.10), a
separate pill look for commands (all pills share the mention look), the system file chooser (the
host opens its own on `attach`), the "+" menu's search field, the compact row wrapping its controls,
a reference's links as a menu and a reference drawn as a link (UIC-MESSAGE-COMPOSER-10.6, 10.7: a
reference draws icon links only), IME key code 229, `Activity` hiding, hook classes and caller
attributes.

## RC-MESSAGE-COMPOSER-1 Composing

- **1.1** Text box: a framed composer (6 px padding, the field's fill and border, kept while
  its text box has focus: no focus color or ring, the caret shows where typing goes) holding a multi-line text box named by `label` ("Message" by
  default) with `placeholder`, controlled by `value` or starting at `default_value`, holding at
  most `max_length` characters (an insertion past them is cut between letters, or left out when
  none fits; a pill, which cannot be cut, goes in only whole with its spaces, else it is left out
  and a chosen suggestion leaves its query as typed; in the plain composer a pill's text is cut
  as text is). It grows from `min_rows` (1) to `max_rows` (8) rows, then
  scrolls. The view follows the caret, also where a paste, an insertion or a recalled message
  puts it. The text stands 6 px from the sides of its box and 4 px from its top and bottom.
- **1.2** Sending: the send button (a primary icon button with the paper airplane, named "Send")
  and the `send` chords report `submitted` with the text; once the host accepts it, the composer
  empties. `shortcuts` (`ComposerShortcuts`) names the chords of `send` (Enter and Ctrl+Enter by
  default), `queue` and `send_now`, as egui `KeyboardShortcut`s matched exactly; an Enter no
  chord takes breaks the line, so Shift+Enter does by default. The first chord of the action in
  use shows in the button's tooltip and keyboard shortcut. Blank text is not sent and the button
  is disabled but stays focusable, unless `allows_empty_submit`. A key that belongs to an IME
  composition is left to it. A chord held down sends once: its repeats do nothing, so the Enter
  that picked a completion never sends the message too. Pressing the button keeps focus in the
  text box.
- **1.3** Pending and stopping: while `pending` the composer sends nothing (unless
  `allows_pending_submit`) and the text stays editable. With `stoppable` the button is Stop (the
  stop glyph) and reports `stopped`; without it the button shows its spinner.
- **1.4** Disabled: with `enabled(false)` the text box, the send and Cancel buttons and the
  built-in controls are disabled, open menus close, and dropped files and insertions are refused.
- **1.5** Attachments and controls: `attachments` draws above the text box, its top at the
  composer's padding, in a wrapping row, where an `Attachment` without room goes to the next line,
  an `AttachmentList` keeps one row that scrolls sideways (RC-ATTACHMENT-2.6) and a picture stays
  small (RC-ATTACHMENT-1.2),
  and the row of controls below it: `start_controls` at the start, then `end_controls` at the
  end, each laid out by a closure given the `ComposerControls`, followed by the send button
  unless a closure placed it.
- **1.9** Renamed text box: when `input_id` changes while the text box has focus, as when a new
  conversation gets its id with its first message, the focus goes on to it and no typing is lost.
- **1.8** Type and sizes: the text, its placeholder and its pills are in the body size, as a sent
  message shows them. The action (Send, Stop or Save) is a medium button; the controls beside it
  are small and centred on it.
- **1.7** Touch screens: with `touch` (by default on Android and iOS) a bare Enter breaks the
  line whatever `shortcuts` says; when that leaves `send` without a chord, Ctrl+Enter sends, and
  the button advertises it.

## RC-MESSAGE-COMPOSER-3 Conversations

- **3.1** Banner: `banner` draws first, in a row tinted with the accent, in small muted type, for
  the message being replied to or edited.
- **3.2** Attaching files: with `accepts_files`, `ComposerControls::attach` draws the attach
  button (paper clip, "Attach files") that reports `attach` for the host's file chooser, and files
  dropped on the composer are reported in `dropped`; while files are dragged over it the frame is
  dashed in the focus color over a tint. RC-FILE-UPLOAD-2.9 says which widget of a page a drop
  goes to.
- **3.3** Edit mode: `edit(key, text)` shows `text` in place of the draft (a new `key` starts
  again from its text), the frame is accented, the button is Save (a check) with the same chord,
  and Cancel before it and Escape report `cancelled`. Saving reports `saved` and leaves the draft
  as it was.
- **3.4** Editing the last message: with `edit_last`, Up in the empty composer that is not
  editing reports `edit_last`.
- **3.5** Recalling earlier messages: with `history` (oldest first) and without `edit_last`, Up in
  the empty composer shows the newest entry with the caret at its end, each further Up an older
  one, staying on the oldest; Down shows newer ones and, past the newest, empties the composer, as
  it does when the entries got fewer than the one shown.
  The arrows recall only while the composer is empty or shows a recalled entry unchanged.
- **3.6** Draft: with `persist_key`, the uncontrolled draft is kept under that key (persisted
  with the `persistence` feature) and read again when the key changes; an empty draft removes
  the key. It goes by the key alone, so it is found in the next run
  whatever the composer's id salt holds. The saved drafts are one value, so a long one drops no other, and the 200 changed last
  are kept. Without it the draft lasts as long as the app and is never written to disk. A
  controlled draft is the host's.
- **3.7** Emoji: `ComposerControls::emoji` draws the emoji button ("Insert emoji") opening an
  `EmojiPicker` in a popover above it (`MessageComposerEmojiButton`); the chosen emoji replaces
  the selection and focus returns to the text box after it, held there while the popover hands
  focus back to its button. Emoji in the text box draw in color (RC-EMOJI-PICKER-5.5).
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
  (Ctrl+Enter) report `submitted_now` with `submit_now`, for a host that steers with the message
  at once; without `submit_now` they act as `queue`.
- **3.11** Pasting files requires `accepts_files` and focus in the enabled text box. The
  composer reports `pasted_files` once per paste, in order, without changing the draft. While
  editing a message or waiting for the host to accept one it takes no pasted files.
  `egui::Event::PasteImage` supplies `pasted.png` with media type `image/png` and the original
  `Arc<egui::ColorImage>` in `ChatFile::data`. This skips the host's file reader. For a text
  paste, the optional `clipboard_files` reader can supply a list of `ChatFile`s instead of the
  clipboard's text representation. An empty list leaves the text to `on_paste` (4.12) and
  normal text editing. On desktop a paste shortcut with no text or image event also asks the
  reader for files on key release. A shortcut that already delivered a paste never adds it twice.
- **3.12** A pasted picture shows at once. Its `ChatFile` carries a `thumbnail_url` under the
  `pasted-image` scheme, which an image loader the composer installs serves from a copy of the
  pixels (shrunk by a whole factor to at most 1024 pixels a side, each pixel the average of its
  block), and the picture's `dimensions`. `ChatFile::attachment(id)` gives the attachment with
  both, so its tile draws before the host stores the file. The
  address is good for the run that made it, and no other run gives it to another picture: a host
  that saves its messages stores the picture and a `thumbnail_url` of its own. The copy stays until the host calls
  `egui::Context::forget_image` with the address, which `ChatController` does for its own files
  (RC-CHAT-CONTROLLER-3.7); forgetting every image keeps it, since the
  pixels have no other source. In a web page, where eframe hands egui only a paste's text, a
  composer that accepts files listens to the page's pastes itself: a paste without text whose
  files include images, made while an egui widget has the focus, is decoded by the browser and
  reaches the focused draft as `Event::PasteImage` would, if it arrives within a second.
- **3.13** Original files: with `pastes_original_files(true)`, files pasted in a web page while the
  text box has the focus are reported in `pasted_files` as the browser gave them, any kind of file,
  in order, instead of decoded pictures: `ChatFile` holds the name (`pasted` with the extension the
  media type tells when the browser gives none), the media type, the size, a `dropped` handle that
  reads the bytes as a dropped file's (`bytes_async`, `web_file`) and the page's `web_sys::File` in
  `data`. They have no thumbnail. Files win over text pasted with them, which goes nowhere else.
  They stay with the draft they were pasted in: when the composer shows another conversation in the
  next pass, `pasted_elsewhere` reports them with the one they belong to. So does the composer drawn in
  place of the one they were pasted in, such as one with an `input_id` for each conversation. A paste without files, or
  while the composer takes none (3.11), goes on as before. `paste_files(ctx, files)` hands files of
  the host's own, such as those of a Paste command, to the composer in focus the same way, on every
  platform, and tells whether one took them.

## RC-MESSAGE-COMPOSER-4 Rich mode

- **4.2** Message: the value, `submitted`, `saved`, `history`, `edit` and the stored draft are
  `ComposerMessage`s: the text with pills as their text (`@Maria Santos`, `/summarize`) and each
  pill's range in UTF-8 bytes, `TokenKind` (`Mention`, `Command`, `Reference`), id and label. A
  pill's text is its trigger and label (`@Maria Santos`), or its label alone when `bare`
  (`MessageToken::without_trigger`, such as `sheet:C4:pin2`). A message whose pills no longer hold
  their text drops them.
- **4.3** Pills: a pill draws as one atomic pill (the accent tinted subtly, medium weight), the
  caret steps over it whole, and an edit that cuts into it (Backspace right after it, Delete
  right before it) removes it whole and announces "Maria Santos removed" politely. Pills move
  with edits before them, an edit placed where the caret is after it: typing a pill's own first
  character right before it keeps the pill. An undo, or a paste, that puts a removed pill's text back in one piece
  puts the pill back; its text typed out stays text. A pill's background covers only the rows its text reaches: a pill
  wrapped whole to the next row draws nothing at the end of the row before, and a pill broken
  across rows draws one piece a row.
- **4.4** Mention and command completions: with `mentions` or `commands`
  (`ComposerSuggestion`: id, label, description, initials, color key, `runs`), typing `@` or `/` at a
  line's start or after a space opens a list ("Suggestions") of the suggestions whose label the
  query typed after it matches (each word of the query starts a word of the label); people show
  their avatar, commands `/label` and their description. It opens only while the text box has
  focus. While it is open its keys come first: the arrows move the active option, wrapping;
  Enter or Tab insert it as a pill followed by a space in place of the trigger and query;
  Shift+Tab moves the focus back and picks nothing; Escape
  closes it until the next edit or caret move. Typing that arrives in the same frame after the
  choosing key lands after the pill, the next frame. The text box reports the list as its popup,
  expanded state and active descendant. A command that `runs` (`onRun`) inserts nothing when
  chosen: the trigger and query go, the caret stays in the text box, and the response reports
  its id in `ran`.
- **4.6** Markdown shortcuts: Ctrl+B (Cmd+B) wraps the selection in `**` and Ctrl+I in `_`,
  keeping the wrapped text selected, or puts a pair around the caret.
- **4.8** Sending: the message goes out with its pills; a message of references alone is not
  blank. During an input method composition no key sends, cancels or recalls; the composition
  ends when focus leaves the text box.
- **4.10** Inserting from outside the composer: `insertions` takes the host's
  `ComposerInsertions`, a queue that controls outside the composer push requests into
  (`push(conversation, tokens)`, returning the request's id), such as a "Mention" command for
  people picked in a directory or an element picked in a viewer. Each time the composer is shown
  it takes every waiting request, in order, so a request applies once however many frames
  follow. A request inserts its tokens (any ids and labels; no suggestion list needed) one after
  another as pills, as `ComposerAction::InsertPill` does: after the selection or at the caret,
  where the caret was when the text box lost focus, and at the end of the draft when the text
  box has had no caret since the draft was shown (on first show and after a change of
  `persist_key`); a space separates a pill from a word before it and one follows each pill
  unless one does already. The text, the other pills, the banner and the attachments stay. The
  text box then takes focus, kept for two more passes in case the control that asked takes it
  back, with the caret after the last pill. A request names the conversation it is for
  (`persist_key`; `None` for whichever is shown): for another one it changes nothing
  (`OtherConversation`), and nothing is held to apply later. It also changes nothing while the
  composer is disabled (`Disabled`), editing a message (`Editing`) or waiting for the host to
  accept a sent message (`Submitting`), nor when its pills do not all fit under `max_length`
  (`NoRoom`, 1.1); while a reply is pending it inserts. The response lists
  each request's `InsertOutcome` in `insertions`, by id. Inserted pills are ordinary pills:
  Backspace takes each one whole (4.3), and sending reports them with their byte ranges (4.8).
- **4.11** Input id and selection: `input_id` puts the host's id on the text box, apart from the
  composer's own, so a control outside it focuses it. `selection_changed` reports the
  selection, or the caret as an empty range, in bytes of the shown message's text whenever it
  moves, by the reader or an edit; a pill is atomic, so no end stands inside one.
- **4.12** Interceptable paste: with `on_paste`, pasted text goes first to the host with the range
  it replaces (`ComposerPaste`). `PasteAnswer::Plain` lets the text box paste it,
  `PasteAnswer::Refuse` drops it, and `PasteAnswer::Replace` puts a fragment (its pills in its own
  text) in place of the range, the caret after it. Pastes are not offered while editing a sent
  message or waiting for the host to accept one. Answers are synchronous: a host that resolves a
  paste later inserts the result through `insertions` (4.10).
- **4.13** Host triggers: `trigger` adds a `ComposerTrigger`: an id, the one character that opens
  it at a line's start or after a space, an optional list label and `allows_spaces`. A trigger
  with `@` or `/` takes that character from `mentions` or `commands`. Its source is asked each
  frame the list is wanted for the query up to the caret, which ends at a pill, and at a space
  unless the trigger allows spaces; it answers `TriggerAnswer::Ready` (already filtered),
  `Loading` ("Loading") or `Failed` ("The action could not be completed."), and an empty answer
  shows "No results", except for a spaced query, which closes the list. While the list shows only
  such a line, Enter and Tab wait and Escape closes it. The chosen entry replaces the character
  and query with a pill (`TokenKind::Trigger`, `MessageToken::trigger` naming the trigger and its
  character) whose text is the character and the label, followed by a space.
- **4.14** A trigger whose entries are records (`inserts_references(true)`) inserts its entry as a
  reference pill instead (`TokenKind::Reference`, still naming its trigger), with the same text and
  range, its label keeping the character (`%Bonfim`), so a transcript's reference resolver resolves
  it (RC-CHAT-PARTS-2.4) without the host rewriting the message where it is sent, queued or
  edited.
- **4.15** Web addresses, with `web_links(true)`: each web address in pasted text the host's `on_paste`
  leaves plain becomes a reference pill whose id and label are the address as written, by the rules
  of RC-MARKDOWN-2.22; the text stays as pasted. Typed addresses stay text, to be edited letter by
  letter, and become such pills in the message that is sent or saved. A paste that would pass
  `max_length` is cut as plain text. `ComposerMessage::with_web_links` does the same to a message of
  the host's. Nothing is opened or fetched.
- **4.16** Opening a link of the draft: a press in the text box edits, so with `web_links(true)` a
  button after the start controls opens the draft's web address in a new tab, "Open link in draft",
  or with several lists them, "Open a link in draft"; `opened_link` reports it. Without an address
  there is no button.

## RC-MESSAGE-COMPOSER-5 Menu

- **5.1** Menu button: `ComposerControls::menu(ui, sections)` draws a ghost "+" button named "Add
  and more" opening a menu above the composer, aligned with its start (below when there is no
  room), each `ComposerMenuSection` a group under its title, scrolling past 320 points.
- **5.2** Items: each `ComposerMenuItem` draws its glyph, label, description and shortcut; one
  with `items` opens a submenu; a disabled item (`disabled(true, reason)`) stays listed and shows its reason in place of its
  description.
- **5.3** Actions: choosing an item reports `menu` (`ComposerMenuEvent::Chosen`) and closes the
  menu, then does its `ComposerAction`: `InsertText` inserts at the caret in place of the
  selection and focuses the text box, `InsertPill` inserts a pill after the caret (a space
  before it after a word; its text in the plain composer) and focuses the text box, `AttachFiles`
  reports `attach`, `FocusInput` focuses the text box. The text box keeps that focus for two
  more passes, as the closing menu hands focus back to its button.
- **5.4** Toggles: an item with `selected` is a check item; choosing it reports
  `ComposerMenuEvent::Toggled` with the new state and keeps the menu open.
- **5.6** The composer's own sections: `menu_sections` are added to every "+" menu among the
  controls; when no closure places a "+", the composer adds its own first in the start group.

## RC-MESSAGE-COMPOSER-6 Controls

- **6.2** Placing controls: the closures place any controls in any order: the built-in ones or the
  host's own.
- **6.3** Send button: the row ends with the send button (Cancel before it while editing) unless a
  closure calls `ComposerControls::send`, which draws it there instead.
- **6.4** Compact row: the composer turns compact when the row's content at full size is wider
  than the row, and back once it fits; while compact, selects and toggles with an icon show the
  icon alone, named by their label. An approval picker keeps its level's label as long as it fits
  before the end controls (RC-CHAT-APPROVAL-PICKER-1.4). `compact` reports it. The host's control closures run once a
  pass: the row measures what it shows, and while it is compact the selects, toggles and model
  pickers tell how much they left out, so the mode follows controls that change (a list that
  loads, a shorter caption, controls that come or go). A pass that finds the row in the wrong mode
  is laid out again before it shows. A host's own control that shortens itself tells what it left
  out with `ComposerControls::left_out`; without that, the row stays compact until it also has the
  room the control gave up as the row turned compact. At a fixed width the mode does not
  alternate.
- **6.5** A host's own controls: `ComposerControls::compact` and `enabled` tell a host's control
  to drop its label or refuse interaction, and `left_out` takes the width it dropped (6.4).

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
