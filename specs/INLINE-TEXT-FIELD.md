# Inline text field

Reference: ui-components `specs/INLINE-TEXT-FIELD.md`, `labs/reference/inline-text-field.css`.

## RC-INLINE-TEXT-FIELD-1 Editing in place

- **1.1** `InlineTextField::new(label, &value)` is a borderless one-line text box, named by
  `label`, its text 5 px from the sides, showing a draft of the committed `value`. It draws a border on hover, the focus border
  and thin ring on keyboard focus, and the dirty border while the draft differs from `value`
  (`InlineTextFieldResponse::dirty`). It never takes focus on its own.
- **1.2** Enter commits the draft, changed or not (`committed`), and keeps focus; focus leaving
  commits it only when it differs from `value` and is not the draft Enter has just committed. A
  press elsewhere commits it as the pointer goes down, so a button drawn before the field acts on
  the typed text, and the focus leaving after it commits nothing more. A text that
  assistive technology sets without focus commits at once. An
  Enter inside an input method composition commits nothing.
- **1.3** Escape puts the draft back to `value`, keeps focus and reports `cancelled`; the blur
  after it commits nothing. With an unchanged draft it still reports `cancelled`, but the key goes
  on, so a dialog or drawer around the field closes, and egui takes the focus.
- **1.4** A new `value` replaces the draft while the reader has not changed it; a changed draft
  is kept until committed or cancelled. A draft that still holds the text it last committed
  takes the new value, so a host that stores the text changed (trimmed) shows what it stored.
- **1.5** The field consumes the Enter, and the Escape that puts a changed draft back, so a host reading keys after it
  does not act on them; Tab still moves focus. egui delivers text, clipboard and select-all keys
  to the focused text edit only, so they never reach the host.
- **1.6** `read_only` shows the text without letting it change, and commits or cancels nothing. In a
  disabled container the field takes no focus and no text, one that assistive technology sets
  included.
