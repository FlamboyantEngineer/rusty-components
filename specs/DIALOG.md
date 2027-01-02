# Dialog and confirmation

## RC-DIALOG-1 Panel

- **1.1** A dialog is a raised panel with a header (title, optional description, header actions
  and close button), a scrolling body and a footer of actions. A modal dialog dims the page with
  the scrim and blocks it.
- **1.2** The header pads 16 px 16 px 8 px and its title is a large strong heading; the body pads
  8 px 16 px 16 px (4 px on top under a header); the footer pads 12 px 16 px under a border, its
  actions at least 72 px wide and 8 px apart at the end.
- **1.3** The body scrolls when the dialog would grow past 800 px or the screen, keeping the
  header and footer in view. A non-modal dialog and a sheet grow with their content up to that limit
  too (a sheet up to the screen). `BodyLayout::Column` lays the body out as a column of fields.
- **1.4** Sizes `Sm`, `Md` (the default), `Lg`, `Xl` and `Full` are 400, 560, 800, 1120 px wide
  and the whole screen; a dialog stays 16 px inside the screen and centred.

## RC-DIALOG-2 Dismissal

- **2.1** Escape, a press on the scrim, Cancel and the close button close it, reporting why;
  focus returns to the opener (RC-OVERLAY-3.3).
- **2.2** `escape_dismiss_disabled` and `outside_dismiss_disabled` refuse one way each. An alert
  dialog refuses outside presses by default.
- **2.3** `dismiss_disabled` refuses every way of dismissing it: Cancel and the close button are
  disabled, Escape and outside presses ignored; actions and the content can still close it.
- **2.4** A pending action keeps the dialog open against a press outside. Cancel, the close button
  and Escape still close it, so a reader is never held by work that hangs; a caller whose work goes
  on after that ignores its late answer.
- **2.5** An Escape the dialog refuses, because of 2.2 or 2.3, leaves keyboard focus where it
  was.

## RC-DIALOG-3 Focus

- **3.1** Opening moves focus to the first focus stop in the body, then the footer, then the
  header (`DialogFocus::First`, the default), to the dialog itself, to Cancel or to the primary
  action. Asked for a button that does not show or is disabled, it starts at the first stop.
- **3.2** A modal dialog traps focus (RC-OVERLAY-3.2).

## RC-DIALOG-4 Naming

- **4.1** The title, a level 2 heading, names the dialog; without one, `label` does. Headings in
  the content start at level 3. The description describes it.
- **4.2** The close button is an icon button named "Close".
- **4.3** A tone draws its glyph before the title (info, success and warning by default; `icon`
  replaces or removes it), and danger makes the primary action destructive.

## RC-DIALOG-5 Actions

- **5.1** The primary action is rightmost, the secondary before it and Cancel first. Cancel shows
  by default whenever another action does; `cancel_action(None)` leaves it out.
- **5.2** A pending action shows a spinner and refuses presses; the other action is disabled,
  and so is the shortcut of the primary one, meanwhile.
- **5.3** An error shows in the footer, in the danger color, announced as an assertive alert.
- **5.4** Pressing an action reports it; the dialog stays open until the caller closes it, except
  Cancel, which closes it.
- **5.5** A status shows in the footer, announced politely.
- **5.6** `footer_content` draws the caller's content at the start of the footer, before the
  actions.

## RC-DIALOG-6 Keyboard

- **6.1** Control+Enter (Command+Enter on macOS) runs the primary action when it can run, once
  however long it is held, and does nothing to the control that has focus: no button is pressed
  and no list, menu or calendar opens. A text box reads its keys first. In a text of several lines
  (a textarea, a code editor, a rich text editor, a composer) the chord belongs to the text and
  never runs the action.
- **6.4** With `submit_on_enter(true)`, Enter without a modifier in a single-line text (a text, number
  or pin field, a tags input with no text left to add, an egui single-line edit) runs the primary
  action when it can run, once however long it is held, as a browser submits a form; the field
  commits its value first and keeps focus. It does nothing in a text of several lines, a search
  field or a rich text, while an input method composes, while a list the field opened shows, and in
  a `Form` inside the dialog, which the Enter submits instead.
- **6.3** `DialogControl::run_primary_action` runs it from the content as a press would, and
  `DialogControl::close` closes the dialog.

## RC-DIALOG-8 Placement

- **8.1** A non-modal dialog, 360 px wide, floats at the bottom end corner over a page it leaves
  usable: no scrim, no focus trap.
- **8.3** A sheet sits flush against a viewport edge at its size's width (or the full width
  against the top or bottom).

## RC-DIALOG-9 Drafts

- **9.1** `draft(true)` says that the dialog holds what would be lost with it, such as typed text.
  Escape, Cancel and the close button then ask "Discard what you typed?" over the dialog instead of
  closing it, with "Keep editing" and a destructive "Discard"; a press outside does nothing. The primary
  action, the secondary action and the content work as before.
- **9.2** Escape asks before a field reads it, which would put its text back; an open list or menu and
  an input method keep the key. "Keep editing", or Escape on the question, goes back to the text that
  had focus. "Discard" closes the dialog, which reports the way the reader had tried to close it.
- **9.3** `ask_about_draft` has the open dialog with a draft ask the same, for a host whose window is
  about to close, and returns whether there is one. `has_draft` only says whether there is one.
  `is_draft_asked_about` says while the question waits for its answer. Once it was answered,
  `has_draft` is false at once when the draft was discarded, so that the host can go on closing.

## RC-DIALOG-21 Confirmation

- **21.1** `ConfirmDialog` asks for a decision: a small alert dialog named by its title and
  described by its message below, with Cancel and a confirm action. Pressing either reports the outcome; Cancel
  closes it, and the host closes it after confirming, once its work is done (or keeps it open
  with an error).
- **21.2** Danger makes the confirm action destructive; other tones keep it primary and draw the
  tone's glyph.
- **21.3** Focus starts on Cancel, the safe choice; `auto_focus_confirm` starts it on the confirm
  action.
- **21.4** Escape cancels; an outside press cancels only with `outside_dismiss_disabled(false)`.
- **21.5** `pending` holds the confirm action pending (RC-DIALOG-5.2); `error` shows a failure.
- **21.6** A secondary action may sit between Cancel and confirm.
- **21.8** Without a Cancel label, the dialog only needs acknowledging: the confirm action alone,
  where focus starts.

Differences from ui-components: there is no imperative `confirm()` promise or dialog controller;
a caller keeps the open flag and reads the outcome the pass it is chosen. The body is drawn only
while the dialog is open; what it keeps while closed is the caller's own data.

Not ported: a dialog or confirmation anchored to its trigger (UIC-DIALOG-8.2, 21.9), the ready-made
alert and prompt with a text field (22.2, 22.3), focus starting on or returning to an element of
the caller's choice (3.4; `DialogFocus` has four fixed places), and a report once the exit
animation has ended (1.5).
