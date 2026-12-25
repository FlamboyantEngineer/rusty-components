# Choice group

Reference: ui-components `specs/CHOICE-GROUP.md`, `labs/reference/choice-group.css`.

Not ported: forms (`name`), undo and redo chords, the field menu and `render` (a caller element
in place of a choice's root).

## RC-CHOICE-GROUP-1 Contract

- **1.1** `ChoiceGroup::new(label, &mut value)` (also `RadioGroup`) is a [field](FIELD.md)
  around a radio group named by the label, picking an `Option<K>`: `None` while none is picked.
  Picking a radio sets its value and commits it (`PickResponse::committed`).
- **1.2** `Choice::new(value, label)` is one radio: a drawn ring before its label, which may be
  rich text. Pressing the ring or the label picks it. `disabled` disables that choice alone.
- **1.3** `Choice::description` draws muted text under the label, indented to it, which
  describes the radio.
- **1.4** `orientation` lays the choices out in a column (the default) or a wrapping row;
  `size` sizes the rings, the rows and the type.
- **1.5** A ring thickens from 1 px to 30% of its size, rounded down to a pixel, as its choice is
  picked and thins back as it is unpicked, over `--ref-duration-fast` (`transition: border-width`,
  [MOTION](MOTION.md)).
- **1.6** A choice's label wraps within the group, making its row taller.

## RC-CHOICE-GROUP-2 Accessibility and keyboard

- **2.1** The group (role `RadioGroup`) is named and described by the field and reports
  required, invalid and read-only; each radio is named by its label.
- **2.2** Tab enters the group as one stop, on the focused, else the selected, else the first
  enabled radio, and leaves it with the next Tab. The arrow keys move focus to the next or
  previous enabled radio, wrapping, and pick it.
- **2.3** A disabled choice is skipped by the arrows; a disabled group disables every radio. A
  read-only group keeps its radios focusable and its selection shown, edges every ring in dashes,
  the picked one too (RC-CHOICE-1.3), and refuses every pick: the arrows only move focus.
- **2.4** Space picks the focused radio or toggles the focused checkbox (RC-CHOICE-GROUP-4). Enter
  leaves the value, and submits the form around the group (RC-FORM-1.9).

## RC-CHOICE-GROUP-3 Field behaviour

- **3.1** A required group with no listed choice picked is invalid. Given `committed`, the group
  is dirty while the value differs (an outline around the box) and `show_restore_button` puts the
  committed value back.
- **3.3** Only listed choices count: a stored key no choice lists stays in the value but is shown
  as nothing and does not fill a required group.

## RC-CHOICE-GROUP-4 Multiple selection

- **4.1** `MultiChoiceGroup::new(label, &mut values)` is a field around a group of checkboxes,
  one per choice, each a Tab stop, ticking values into a `Vec<K>`. Toggling a box commits the
  new list; a disabled choice cannot be toggled. A read-only group draws its boxes with a
  dashed edge, whether ticked or not.
- **4.3** A required group with no listed choice ticked is invalid.
- **4.4** `select_all(label)` draws a parent checkbox first, outside the value, over a divider:
  ticked while every enabled choice is, mixed while only some are. Pressing it ticks every
  enabled choice, or clears them all when all are ticked, keeping disabled and unlisted values as
  they are, in order. It is disabled when no choice is enabled.
