# Number field

Reference: ui-components `specs/NUMBER-FIELD.md` (`NumberField` with `valueType="decimal"`,
UIC-NUMBER-FIELD-1.3, 3.1, 9, 10 and 11; the steppers and adornments of the ordinary mode),
`specs/FIELD.md` for the field it sits in, `labs/reference/number-field.css`.

`NumberField` edits an exact decimal, `&mut Option<Decimal>`, `None` while empty, inside a
[field](FIELD.md); `NumberField::of` edits a number of any other type the same way (section 7), shown
in a unit (section 8), typed as a calculation (section 9) or taken while it is typed (section 10).
This port leaves out ui-components' sliders, ranges, radixes, scrubbing, preset steps and locales
other than English: one exact mode serves every use.

Not ported either: `largeStep` and `smallStep` (UIC-NUMBER-FIELD-3.2), the undo chord putting back
the value's text while typing (2.4), the restore button (2.3), a place for the end adornment (3.1)
and glyphs of the caller's own on the step buttons (3.6).

## RC-NUMBER-FIELD-1 Contract

- **1.1** `Decimal` keeps exact integer units divided by `10^scale`. Both `9007199254740993` and
  `0.1 + 0.2 = 0.3` stay exact. It parses up to 36 digits of plain decimal text
  (`[+-]digits[.digits]`, `.5`, `7.`) and writes its canonical text: no exponent, no leading or
  trailing zeros, no `-0`. Decimals that spell the same number are equal. `from_scaled` and
  `to_scaled` convert to and from scaled integers without rounding. `from_scaled` accepts any
  `i128` units and `u32` scale. Zero has no fraction digits and converts to zero at every scale.
- **1.2** The field keeps its draft in egui memory under its id (the label, or `id_salt`), so
  any number of fields keep their own drafts across frames.
- **1.3** The control is one frame as tall as a control of its size: the field fill and border
  of the shared control frame (dirty, invalid, warning, dashed read-only, inactive fill, focus
  ring), the input with 8 px side padding, optional start and end adornments in the number's
  type, and with `show_stepper` a decrement and an increment button inside the frame, each
  square (`height - 2px`), on the surface fill with a border toward the input, hover and press
  fills, and the minus or plus glyph at the icon size of the field's size (sm for xs and sm, md,
  lg).

## RC-NUMBER-FIELD-2 Draft and commit

- **2.1** Typing changes the input's text only. Enter reads the draft into the value and
  commits; focus leaving the input (Tab, a click elsewhere) does the same, a click already as the
  pointer is pressed, so a button drawn before the field acts on the typed value. Text
  that assistive technology sets without focus is read at once. Enter keeps focus and
  reports `entered`, a form's implicit submission. Control+Enter (Command+Enter on macOS) reads
  the draft the same way and leaves the key to what submits, such as a dialog's primary action,
  so the submit sees the typed value. A commit reports `committed` only when the
  value differs from the committed value. Text the reader did not edit is never read back as a
  change.
- **2.2** The value shows with its whole part grouped by `,` (`grouping(false)` turns it off) and
  every fraction digit, padded with zeros to `min_fraction_digits`; nothing is rounded for display
  unless 7.3 says so.
  Reading skips spaces, direction marks, `,` grouping (a last group of three digits, groups of two
  or three before it: `1,234,567`, `12,34,567`) and `,` after the number, reads `−` and the dashes
  written for it (`‒`, `–`, `﹣`, `－`) as a minus, and refuses digits grouped as no one writes them
  (`1,5`, `12,50`, a `,` after the point) or start with a `,` (`,5`). Text that spells no decimal, partial text such as `-`
  included, stays in the input and reports `decimalUnreadable` (validity `BadInput`); Enter and
  leaving leave the value as it was. Empty text is an empty value.
- **2.3** Escape puts the value's text back in place of an edited draft and keeps focus (egui
  would otherwise drop focus, which reads the draft). With no edited draft the key goes on, so the
  next Escape closes a dialog around the field.
- **2.4** A value set from outside the input replaces the text; a frame with the same value
  keeps what is being typed. Pasted text is read like typed text.
- **2.5** Arrow Up and Arrow Down, and the step buttons, step the decimal the input shows (the
  draft's, or the value while the draft spells none), write it and commit. The buttons are named
  `Increase <label>` and `Decrease <label>`, stay out of the tab order, keep focus in the input
  when pressed, and are disabled when no step is left their way.
- **2.6** Text the field writes itself while it has focus (a read draft, a step, Escape, a value
  from outside) leaves the caret at its end, so typing goes on after the last digit.
- **2.7** Assistive technology finds a spin button: the exact text, and beside it the number the
  input shows and the `min`, `max` and `step` that are set. While the field can be edited it offers
  Increment and Decrement, which step and commit as Arrow Up and Arrow Down do, and takes a number
  as if it were typed, also without focus.
- **2.8** `typed` in the response is the value the field would take if its text were read now, with
  the rules of section 3 applied, and the value itself while nothing is being typed. Text that spells
  no decimal gives an error. Reading it changes neither the text nor the value, so a caller can
  enable a button for a number that is still being typed.
- **2.9** `decimal_comma` reads the `,` of a number as the decimal sign where it is the only one and
  the number has no `.`: `1,5` is one and a half, and so `1,500` is too. The field then groups no
  digits, and writes `.` as before.

## RC-NUMBER-FIELD-3 Rules

- **3.1** `min`, `max` and `step` take a `Decimal` (or an integer). With `step`, values lie on a
  grid counted from `min`, or 0; without it there is no grid and the arrows add or subtract 1.
- **3.2** `CommitBehavior::Snap` (the default) clamps a read value into the range and, with a
  step, moves it to the nearest grid value (half a step away from the origin); a range end off
  the grid stops at the last grid value inside it. With a `scale` it settles only on values that
  fit it: grid values with more fraction digits are passed over (`0`, `0.5`, `1` for a step of
  0.25 at scale 1), and without a step the bounds move inside the range onto the scale.
  When the origin fits, the field can skip any number of intermediate steps. For example, a
  step of 3 × 10⁻³⁹ from zero at scale 0 gives the whole numbers …, −3, 0, 3, ….
- **3.3** `scale` is the fraction digits the value keeps at most; a typed or stepped value with
  more is rounded by `Rounding`: `HalfExpand` (default), `HalfEven` or `Trunc`.
  `Decimal::round` also handles scales beyond the text limit. Dropping 39 or more fraction
  digits gives zero in all three modes for any `i128` units.
  `CommitBehavior::Validate` keeps a read value as typed, rounded to the scale, and reports it.
- **3.4** A value below `min` reports `rangeUnderflow` (`Enter 10 or more.`), above `max`
  `rangeOverflow`, off the grid or with more fraction digits than the scale `stepMismatch` with
  the spacing between reachable grid values (or `0.01` for scale 2), the bound written as the
  value is. These come after the
  draft's issue and before the caller's.
- **3.5** Steps are exact and land on the values 3.2 settles on. A value off the grid steps to the next grid value that way; one at
  the last grid value inside an end stays. Arrow Up does not move a
  value at or above the maximum, nor Arrow Down one at or below the minimum: where no step is
  left nothing happens, and text that spells no decimal stays with its error. An empty field starts at `min`, or 0 within the
  bounds.
- **3.6** When no value meets the bounds, step and scale together (a minimum above the maximum, a
  grid that never meets the scale), or the field cannot compute the first offset exactly,
  the field says `strings::DECIMAL_NO_VALUES` whatever it
  holds, keeps what is typed, rounded to the scale, and steps nowhere.

## RC-NUMBER-FIELD-4 Field

- **4.1** The field draws the label (`label_layout`), required marker, description and message
  line of the shared field (`specs/FIELD.md`), names the input by the label and describes it by
  the description and message.
- **4.2** `issue` and `error` add the caller's issues (its validation, an external error such
  as a rejected value); an error makes the field invalid. In a [form](FORM.md) the field shows its
  validation when the form's mode says (RC-FORM-1.4); outside one it shows from the start.
- **4.3** The field is dirty while its value differs from its committed value. A caller that
  passes `committed_value` keeps the field dirty until it passes the new one; otherwise the
  field keeps its own, moving on each commit: a value the caller changes while the field has no
  focus (another record, a late load) is the committed one from then on.
- **4.4** `enabled(false)` dims the field and refuses typing, steps and focus but keeps the
  draft; `read_only` keeps the text selectable and copyable, refuses edits and steps and dashes
  the frame. Neither is ever dirty.
- **4.5** The input stays inside the frame at every size, so a small field in a dense row takes
  no more height than it shows.

## RC-NUMBER-FIELD-5 Increments

An addition of this port: ui-components' field steps by its grid alone.

- **5.1** `increment` is how far one press of an arrow key or a step button moves the value, apart
  from the grid of `step`. The value moves from where it is (`12.7` by 1 gives `13.7`), and the
  result settles as a typed value does. Typed values are not rounded to it. A field without one
  steps as RC-NUMBER-FIELD-3.5 says. An empty field starts as there.
- **5.2** `fine_increment` is how far a press goes while Shift is held, for the buttons and for
  Shift+Arrow Up and Down. A field without one ignores Shift, as before. The components have no
  single meaning for Shift: it makes a step coarser in the color field, the diagram canvas, the dock
  panel's edge and the chart's range, and finer at the PDF viewer's panel edge. Here it is finer, and
  only where a field asks for it.
- **5.3** With an `increment` each step button that can step has a tooltip with its name and the
  signed distances: `Increase Offset X: +1 mm, with Shift +0.1 mm`. The unit is the end adornment.
- **5.4** `stepper(Stepper::Turn)` is for an angle that grows counterclockwise. The button at the
  start has a counterclockwise arrow, is named `Turn <label> counterclockwise` and steps up. The
  one at the end has a clockwise arrow, is named `Turn <label> clockwise` and steps down.
  `Stepper::Amount`, the default, has minus at the start and plus at the end.
- **5.5** Each press is one commit, so a caller that records commits undoes one press at a time.
  Holding a button down does not repeat.

## RC-NUMBER-FIELD-6 Expressions

An addition of this port, for hosts whose numbers can be typed as a sum or with a unit.

- **6.1** `expression` reads typed text that spells no decimal. The caller works out its number, such as
  `53.8` for `2in + 3mm` in a field in millimetres. Enter or leaving the field reads it as a typed
  number: it settles by the rules, commits, and the field shows the number in place of the text.
  Text that spells a decimal is read as before, without the caller.
- **6.2** Where the caller refuses the text, its message is the field's error (validity `BadInput`),
  and the text stays with the value as it was. The error shows after Enter or after leaving the
  field, and goes with the next edit: an unfinished expression is not wrong while it is typed. Arrow Up and Down step the number that the text
  spells.
- **6.3** The end adornment is not drawn from the first edit until the field shows its number again,
  so that a unit never stands behind one that is typed.

## RC-NUMBER-FIELD-7 Numbers of any type

An addition of this port.

- **7.1** `NumberField::of` edits any `NumberValue`: `f32`, `f64`, every integer type, `Decimal`, the
  `Option` of each, and a type the application implements the trait for with two functions, to a
  decimal and from one. A float goes through its shortest decimal text, so `0.1` is `0.1` both ways.
  An integer takes the nearest whole number. A float that is no number, or a value too long for a
  decimal, shows as an empty text with `decimalUnreadable`, and is kept.
- **7.2** The field changes the value only when the reader changes the number. Focusing and leaving,
  and typing the number that shows already, keep the value to its last digit, whatever rounding or
  conversion stands between the two.
- **7.3** `max_fraction_digits` and `significant_digits` round the text, never the value; the whole
  part always shows whole. An `f64` shows 15 significant digits and an `f32` 7 unless the caller says
  otherwise, so that `0.1 + 0.2` reads as `0.3`. The rules of section 3 check the number as it shows.
- **7.4** An emptied field is `None` for an `Option`, the number given with `empty_as`, or for a type
  that always is a number refused as a missing value.
- **7.5** The numbers a type can hold bound the field: 300 typed into a `u8` becomes 255 or is
  reported, as `max(255)` would do. A signed type's minimum is not the origin of the steps, so a
  number below it is refused with `rangeUnderflow`; at it the decrement button is disabled, and
  assistive technology reads it as the minimum. `min_value` and `max_value` take bounds as values.

## RC-NUMBER-FIELD-8 Units

An addition of this port.

- **8.1** `unit` is the unit the number shows in and is typed in; `value_unit` the one the value is
  kept in, by default the reference unit of the factors. A unit has a symbol, aliases, a factor and,
  for a scale with a zero of its own, an offset. The symbol stands at the end of the field unless
  `end_adornment` does. A number typed in one unit is worked out exactly, or to at least 18
  significant digits, before the type of the value rounds it. One that has no end in the shown unit
  shows 10 significant digits, unless 7.3 says otherwise. `min`, `max`, `step`, `increment` and
  `scale` count in the shown unit, `min_value` and `max_value` in that of the value.
- **8.2** `LENGTH_UNITS` (mm, cm, m, µm, nm, in, mil, ft; reference mm) and `ANGLE_UNITS` (°, rad,
  turn; reference °) are ready to use, and each unit is a constant of `NumberUnit`, with a percentage
  for fractions. A caller makes a table of its own from its units.

## RC-NUMBER-FIELD-9 Calculations

An addition of this port. `units` turns it on, and an empty table reads calculations without units.

- **9.1** `read_number_expression` reads `+ − × · * / ÷`, brackets, signs, exponents (`1e-3`), a
  whole number with a fraction (`1 1/2`) and the constants `pi`, `π`, `tau` and `τ`, exactly where
  the result ends. The field reads text by it that spells no decimal, under the rules of section 6. A
  caller can use it without a field, for the result of an [expression field](EXPRESSION-FIELD.md).
- **9.2** A unit follows a number or a bracket: `2in + 3mm`, `(1 + 1)in`. A quotient ends before it:
  `1/2 in` is half an inch, `pi/2 rad` a right angle. A number without a unit is in the field's own.
  Amounts add up, take a number as a factor or divisor, and divide by one another to a plain number.
  Capital and small letters are alike, except between units that differ by nothing else: there the
  letters as typed choose, and letters that fit both alike (`mw` for `mW` and `MW`) are no unit. A
  number in a unit with an offset stands alone. A run of constants after a number (`2 pi`) counts
  against the depth brackets have.
- **9.3** An error has a place in the text and a message: a word that is no unit names the units there
  are.

## RC-NUMBER-FIELD-10 Live fields

An addition of this port, for a form whose button or drawing follows each key.

- **10.1** With `live` the value is the number the text spells, settled by the rules, after each key,
  while the text stays as typed. Enter and leaving write the number and commit as before. Escape puts
  back the value from before the edit, to its last digit. Another value of the caller ends the edit.
- **10.2** Text that spells no number is reported at once, an unfinished calculation too, and `typed`
  is an error. The value is then what `while_invalid` gives, such as a float that is no number, which
  the field knows as its own; without it the last number stays.
