# Inline edit

Reference: ui-components `specs/INLINE-EDIT.md`, `labs/reference/inline-edit.css`.

Not ported: a caller's own editor (`renderEditor`, the editor is a one-line text box), a caller's
value drawing (`renderValue`), and values other than text. The caller saves: a promise becomes
`pending` and `error` passed back.

## RC-INLINE-EDIT-1 Reading and editing

- **1.1** `InlineEdit::new(label, &value)` draws a read view: a button named "Edit", the label and
  the value (or `placeholder`, muted and italic, while the value is blank), `min-height` of a
  medium control and 8 pixels of padding. Hover gives it a light fill and a 12 pixel pencil;
  keyboard focus draws a focus border and a thin ring. It takes one scope whichever view shows, so
  the widgets after it keep their ids.
- **1.2** A press, Enter, Space or F2 on the read view opens the editor (`opened`), a one-line text
  box named by the label, focused with its text selected. `editing(&mut bool)` controls whether it
  is open and `default_editing` opens it at first; each opening starts again from the value.
- **1.3** The editor's value starts at the saved value each time it opens; its changes stay in
  the inline edit until saved.
- **1.4** Enter in the editor, or focus leaving it, saves: an unchanged value only closes the
  editor; a changed one is reported in `save`, which settles on the next frame unless the caller
  then passes `pending` (it settles once that ends) or `error`. A settled save closes the editor
  on the value the caller passes, be it the text saved, a trimmed one or the old one; text typed
  since the save keeps the editor open for the next save. A press inside the editor saves on leaving only after the pointer is released and
  focus is outside. Closing after Enter or the save button returns focus to the read view; closing
  because focus left keeps focus where it went. An Enter inside an input method composition saves
  nothing.
- **1.5** Escape closes the editor without saving (`cancelled`), consumes the key and returns focus
  to the read view.
- **1.6** While `pending`, the editor stays open and editable, says "Saving" with a spinner, and
  ignores cancels; a save asked for meanwhile waits for it, then saves what was asked if it
  changed. The editor closes when the last save settled and the draft equals what it saved. `error` keeps the
  editor open with the draft, an invalid frame and an Inline Error after it; `strings::SAVE_FAILED`
  is the message of a failure without one.
- **1.7** `show_actions` draws two small secondary icon buttons after the editor: save (check,
  "Save"), pending while a save runs, and cancel (close, "Cancel"), disabled while a save runs.
  Focus moving to them does not save. Enter activates the focused button, and cancel never saves.
- **1.8** `enabled(false)` makes the read view a disabled button without the pencil that never
  opens. An open editor stays open with its draft, saves nothing and takes no typing; Escape still
  closes it.
- **1.9** The pencil fades in and out over `--ref-duration-fast` ([MOTION](MOTION.md)).

## RC-INLINE-EDIT-2 Accessibility

- **2.1** The read view is named by `strings::edit_value(label)` and the text it shows; the
  editor's text box is named by the label, invalid after a failed save and busy while saving.
