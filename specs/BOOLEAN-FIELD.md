# Boolean field

Reference: ui-components `specs/BOOLEAN-FIELD.md`, `labs/reference/boolean-field.css`.

Not ported: forms (`name`), undo and redo chords, the field menu, the previous-value display of
the dropdown and toggle button (UIC-BOOLEAN-FIELD-3.4).

## RC-BOOLEAN-FIELD-1 Contract

- **1.1** `BooleanField::new(label, &mut value)` is a [field](FIELD.md) for an `Option<bool>`,
  `None` being unset. `required` asks a two-state control (a checkbox, switch or toggle button
  without `allows_unset`) for consent: only `true` fills it. It asks the other variants for an
  answer: they are invalid while unset, and `false` is a value.
- **1.2** `variant` chooses the control: `Checkbox` (the default; mixed while unset), `Switch`
  (drawn as the [Switch](CHOICE.md), with its size scale and the ring inside its track while
  pressed; its thumb centered while unset), `Segmented` (a false and a true segment), `Dropdown` (a select of the true and false values, the unset label as its
  placeholder) or `ToggleButton` (pressed while true). Every variant takes the field's `size`.
- **1.3** `true_label`, `false_label` and `unset_label` ("True", "False", "Unset") name the
  values: the segments, the options, the toggle button's caption. A switch draws a caption only
  while unset, showing the unset label, which also describes it.
- **1.4** The checkbox and the switch are named by the field label; the toggle button by its
  caption then the label; the segments form a radio group and the dropdown a combobox named by
  the field label. Each reports required, invalid and
  read-only.
  Pressing the label flips the checkbox or the switch as pressing it does, unless it is locked.
- **1.5** While the field shows an error, every variant borders its control in danger. An unset
  toggle button has a dashed edge over the hover fill.

## RC-BOOLEAN-FIELD-2 Interaction

- **2.1** A press (or Space) on the checkbox, switch or toggle button flips the value and
  commits it (`PickResponse::committed`); an unset value becomes true.
  Enter on the checkbox or the switch submits the form around it instead (RC-FORM-1.9). Picking a segment or an
  option sets and commits its value.
- **2.2** With `allows_unset`, presses cycle unset, true, false and unset again; the segments
  and the dropdown list the unset value first. Without it, a press never unsets the value.
- **2.3** Read-only and disabled fields refuse every press and pick; a read-only
  checkbox, switch, dropdown or toggle button stays focusable with a dashed edge, without the hover
  border or the pointing hand, and a read-only dropdown does not open. Given `committed`, the field is dirty while the value
  differs and `show_restore_button` shows a button that puts it back (`restored`). A dirty field
  has the dirty border, except the segments; a warning gives the dropdown and the toggle button the
  warning border, and an error comes before both.

## RC-BOOLEAN-FIELD-3 Toggle button

- **3.3** The toggle button keeps the width of its widest name, so it never resizes as the value
  changes.
