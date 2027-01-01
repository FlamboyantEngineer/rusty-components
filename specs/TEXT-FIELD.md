# Input and text field

Reference: ui-components `specs/INPUT.md`, `specs/TEXT-FIELD.md`, `labs/reference/input.css`,
`labs/reference/text-field.css`, `labs/shadcn/input.css`, `labs/shadcn/text-field.css`. Editing is
egui's `TextEdit`: typing, the caret, selection by pointer and keyboard, the clipboard, undo
within an edit and input method composition behave as egui's text edit does.

Not ported: completions, `transformInput`, `displayValue`, the field menu and the `pattern`
rule (no regular expressions in the library: a caller checks a format with `validate`).

## RC-INPUT-1 Input

- **1.1** `Input` is a framed text input with no label, description or message of its own,
  named for assistive technology by `label`. It takes a placeholder, a size, a width, `invalid`
  (danger border, marked invalid), `masked`, `read_only` and `enabled`. Its frame is the field
  frame (RC-FIELD-2.1), with the focus ring only on keyboard focus, as `data-focus-visible` draws
  it.

## RC-TEXT-FIELD-1 Contract

- **1.1** `TextField::new(label, &mut value)` is a [field](FIELD.md) around a text box editing
  the caller's `value`. Typing changes it; `TextFieldResponse::changed` says so.
- **1.2** One line by default, several with `multiline`, which shows `rows(min, max)` rows (3 and
  no limit by default; 64 px at least) and scrolls past the maximum; rows set with `rows` size the
  area by its text alone, without the 64 px minimum. `kind` is the single line's
  type: text, email, password, search, tel or URL.
- **1.3** A read-only field keeps its text selectable and copyable and refuses every change; a
  disabled one takes no focus or text. Neither commits, reverts or shows dirty state.
- **1.4** Each field keeps its own state (committed value, focus, reveal) under its label, or
  `id_salt`, so fields with different labels or ids never share a draft; nor do two
  of one label ([RC-FIELD-6.8](FIELD.md)).
- **1.5** Typed text sits on the baseline of the placeholder it replaces, on one line and on several.
  A maximum of rows shows that many whole rows.

## RC-TEXT-FIELD-2 Editing

- **2.1** The field commits its value when Enter is pressed on a single line and when focus
  leaves the field; a text that assistive technology sets without focus commits at once. Enter in
  a multiline field inserts a line break. Moving focus between the
  text and the field's own buttons does not leave it. Enter keeps focus in the text. An Enter or
  Escape inside an input method composition is the input method's. A commit reports the value
  (`TextFieldResponse::committed`) only when it differs from the committed value, so a repeated
  Enter or the blur after an Enter commits nothing again. Without `committed(…)` the field keeps
  the committed value itself: a value the caller changes while no part of the field has focus
  (another record in the form, a late load) is the committed one from then on. With it the caller controls
  it, and the field stays dirty after a commit until the caller passes the new one.
  `TextFieldResponse::submitted` reports every such Enter on a single line, whether or not the value
  changed, for a field whose Enter starts something, such as a run.
- **2.2** Escape pressed while the field is dirty puts the committed value back, keeps focus in
  the text and consumes the key (`reverted`). With nothing to revert, Escape takes focus away as
  in any egui widget.
- **2.3** `min_length`, `max_length` and `trim` check the text, counted in characters: a
  non-empty text shorter than the minimum is `tooShort`, a longer one than the maximum `tooLong`.
  Longer text can be typed or pasted; the field reports it rather than cutting it. Then an email
  field checks that its trimmed text is one email address (the HTML standard's), a URL field that
  it is absolute as the URL standard reads one (a scheme, and for the special schemes a possible
  host and port; a space is fine after the host), as `typeMismatch`; empty text is
  not checked. Then the caller's `validate` issues, or the `error` shorthand, follow.
- **2.4** A field is dirty while its value differs from its committed value: its border takes
  the dirty color. With `show_restore_button`, a dirty field shows a restore button (`Restore
  <label>`, the arrow-path glyph) inside the end of its frame, which puts the committed value back
  and returns focus to the text. Tab from the text reaches the button without committing.
- **2.5** A press outside the field takes the focus and commits in the same pass, before the button
  is released. A click that removes the editor, or shows another record in it, finds the text
  committed to the record it was typed in. Only a press and a release that arrive in one frame are
  too fast for that, where the clicked widget is drawn before the field.

## RC-TEXT-FIELD-3 Frame and helpers

- **3.1** `start_adornment` and `end_adornment` draw the caller's content inside the frame before
  and after the text, 6 px from it; without an adornment or button the text sits 8 px inside the
  frame on both sides. A field shown invalid draws its frame border in danger; the restore and reveal buttons sit before the end
  adornment. Pressing the frame's padding focuses the text.
- **3.2** A password field draws its text as dots, never copies or cuts it, and never puts it in
  the accessibility tree; `TextFieldResponse`'s `Debug` prints `<masked>` for its committed value.
  With `allows_reveal` a ghost button (`Show <label>`, the eye glyph, eye-slash while shown)
  toggles showing the text; a pointer press keeps focus in the text. `revealed(&mut bool)` lets
  the caller control the state; a disabled field disables the button.
- **3.3** `show_count` shows the text's length after the description (`12/100` against the
  maximum length, `12` without one), counted as the length rules count it. A number in any of the
  library's own texts groups its thousands: `1,234/5,000`.
