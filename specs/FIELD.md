# Field

Reference: ui-components `specs/FIELD.md`, `labs/reference/field.css`, `labs/shadcn/field.css`.
`Field` lays out a label, a control, a description and a message line; [Text Field](TEXT-FIELD.md)
builds on it, and a host can hold its own control in it.

Not ported: decorations, the field menu (Clear, Reset, Set to default), undo history beyond the text
box's own, previous values, external form errors, asynchronous validators (a caller shows a running
check with `pending`), the `responsive` label layout, the message tooltip, `Fieldset` (a legend that
names a group of fields and disables them together, UIC-FIELD-10.1, 10.2), the `pattern` rule for
text (7.2; a caller checks it with `TextField::validate`) and a caller's own way of counting a
text's length (7.4).

## RC-FIELD-1 Layout

- **1.1** The label names the control: the field sets the label, description and message on the
  control's accessibility node (`FieldReport::control_id`), so the control is reached by its
  label.
- **1.2** Label layouts: `LabelControl` (the default) puts the label above the control, 4 px
  apart (shadcn 8); `LabelColonControl` puts it and a colon before the control, taking at most
  half the field, with the description and message under the control; `ControlLabel` puts it
  after the control; `ControlOnly` draws none, and the label still names the control.
- **1.3** A required field draws an asterisk after the label in the danger color and marks the
  control required.
- **1.4** The description shows under the control in muted small type (xs for xs and sm fields;
  shadcn md for md and lg) and describes the control. A control's note, such as a character
  count, follows it.
- **1.5** Density: `Default` keeps one line under the control for the message, so a message
  coming never moves the field or its neighbours; `Compact` takes the line only while a message
  shows. The text, number, select, combobox, date and time and people fields
  pass their `density` to their field.
- **1.6** A field is 280 px wide by default, never wider than its space; `width` sets it.
- **1.8** The label, description and message lines are `line-height: 1.5` of their type
  (RC-THEME-3.2): a medium label takes a 20 px line, the kept message line 18 px.
- **1.7** `help` shows inline under the control, before the description, in the same type, and
  describes the control too. `help_button(true)` (`showHelpButton`, off by default, as in
  ui-components) instead draws a help button one size below the field's after the control,
  6 px apart and centred on its first line, named `Help for <label>`; its tooltip shows the
  help, which also describes the button. Every field control takes `help` and `help_button`.
- **1.9** In a row or a grid cell a field starts at the top of the row, so fields side by side stay
  level, and in a row that wraps a field without room goes to the next line.
- **1.10** Pressing the label focuses the control, unless the field is disabled. A control of a
  host's own finds the press in `FieldContext::label_pressed`.
- **1.11** A field, and every other widget that edits a value of the caller's, marks its `response`
  changed in the frames its own `changed` tells of, as egui's widgets do.
- **1.12** `size` sets the height of a control's frame (20, 24, 28 or 32 px), and a row of small
  controls or avatars is no taller than they are.
- **1.13** A disabled field leaves its label, description and message at full strength, and so its
  text control (RC-FIELD-2.1). A color field's swatch keeps its color. What dims by itself
  while disabled (a check box, a switch, a button, a code editor's source) still does. In a
  disabled `Ui` a field looks the same: it takes egui's fade off itself, and a control of a host's
  own in it draws its disabled look from `Theme`.

## RC-FIELD-2 Control frame

- **2.1** `paint_control_frame` and `control_frame_shapes` draw a text control's frame: the
  field fill and border at the base radius; the border in the dirty color while dirty (never while
  read-only or disabled, which offer no restore either), danger while invalid, warning while warning, and the focus color while focused; a 1 px focus outline
  outside the border while focused (shadcn: the focus halo, and while invalid without
  the focus a 3 px danger ring; an invalid control with the focus keeps its danger border under the
  focus halo, where ui-components' shadcn look keeps the danger ring and shows no focus); a dashed border, which follows the corners as every dashed frame does, and the
  inactive fill while read-only or disabled. A disabled control keeps its border at full strength
  and draws its text and icons muted; the shadcn look of the text field, input, textarea, input
  group, select and combobox fades the control as a whole to the disabled opacity instead, as its
  stylesheets do.

## RC-FIELD-3 Validation

- **3.1** `Validation::decide` decides a field's status in ui-components' order: a required field
  left empty (nothing, blank text or an empty list) is invalid with `valueRequired`; then the first error; then pending with
  `validating`; then the first warning; otherwise valid. Issues list errors before warnings.
- **3.2** An `Issue` has a severity (error or warning), a message and the validity state it
  matches (`ValueMissing`, `TooShort`, `TooLong`, `PatternMismatch`, `TypeMismatch`, `BadInput`,
  `RangeUnderflow`, `RangeOverflow`, `StepMismatch`, `CustomError`).
- **3.3** `ValidationMode`: `Immediate` shows validation from the start (the default outside a
  form), `Change` once the value changes through the field or focus leaves it, `Blur` once focus
  leaves it, `Submit` once its [form](FORM.md) is submitted or checked. Until then the field is valid
  with no message. A field without a mode of its own takes its form's (RC-FORM-1.4).
- **3.4** The message shows under the control in the danger color while invalid, the warning
  color while warning, muted italic while pending; it describes the control, which is marked
  invalid while the field is.
- **3.5** A key that edits nothing (Backspace in an empty text, Delete at its end, a paste of the text
  it replaces) is no change: it reports none and shows no validation.

## RC-FIELD-6 Typing

- **6.1** Keys act in the order they were pressed, however many one frame brings: a field that
  reads Enter or the arrow keys against its text (the number, select and combobox fields, the
  command palette, the code editor and the expression field) reads them after the letters typed
  before them, and before those typed after.
- **6.2** While an input method composes in a field, Enter, Escape, Tab and the arrow keys are the
  input method's. A composition left unfinished ends when focus leaves the field, and holds no
  key of any other field.
- **6.3** The caret stays inside the text, whatever its script: deleting or passing a word from the
  end of right-to-left text, or of text that begins with a combining mark, is safe.
- **6.4** A press outside a field whose text commits when focus leaves it (the text, masked,
  number, expression, code, inline text and date time fields, the rich text editor, the inline
  edit and a table's cell editor) ends the edit at once, before the release that clicks: choosing
  another record commits the draft to the record it was typed in. A form that shows one record
  after another gives each of its fields `id_salt` with the record's id, as a `key` does in React:
  a record changed any other way, such as by a keyboard shortcut, then leaves no draft behind
  either.
- **6.5** Undo stays within the text the field shows: a text the application replaces takes the
  steps of the text before it away. With `id_salt` by record, each record keeps steps of its own;
  a code editor, a code field and a rich text editor keep them while shown and for about a second
  after (RC-CODE-EDITOR-1.13, RC-RICH-TEXT-EDITOR-3.8).
- **6.6** A text, number, masked or inline text field, a text area and an inline edit keep state
  for a field out of view only while it holds something of the reader's: a draft not read into
  the value, a message that showed, a revealed password, an open editor. Anything else goes some
  passes after the field was last drawn, so rows under ever new ids leave nothing behind but the
  caret egui keeps for every text edit.
- **6.7** No field commits in the frame it becomes disabled or read-only, though its focus or its
  popup goes then, as in ui-components: an application that locks its form while it saves gets no
  second save. The value keeps the edit, which `changed` reported. A field whose caller gives
  `committed` is dirty against it once open again, and commits when focus next leaves it.
- **6.8** Fields that share a label under one parent, such as a billing and a shipping "Name", are
  independent, as in ui-components: each has its own focus, draft and value. The first takes its id
  from the label; a repeat adds its number, so its draft follows its place when an earlier one of
  that label leaves. The same holds for every widget that takes its id from its label or from a
  default name. Two given the same `id_salt` still are one.
