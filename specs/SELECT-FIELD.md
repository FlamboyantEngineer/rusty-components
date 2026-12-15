# Select field

Reference: ui-components `specs/SELECT-FIELD.md`, `labs/reference/select-field.css`.

`SelectField` is a field whose control, a trigger, opens a list of options to choose one value
or several. It shares the field around a control (label, description, validation and dirty
state, `specs/FIELD.md`) and the picker list, rows and chips with the combobox
(`specs/COMBOBOX.md`).

Not ported: remote search through a source (`loadItems`, paging, search status, remembered
options), custom option content, list virtualization (the list scrolls within 320 px), the
previous-value line and restore button, bulk membership (indeterminate options), native
presentation, the composed parts, form values and popup attributes. The tree select
(`SelectTreeField`, ui-components sections 9 and 10) follows in its own change.

## RC-SELECT-FIELD-1 Field

- **1.1** The trigger is a combobox named by the field's label, with the shown text as its value;
  the field puts the label, description and message around it (`label_layout`, `size`, `width`).
- **1.2** `SelectField::single` writes one id or none, `SelectField::multiple` a list of ids
  (duplicates are dropped). Every pick, chip removal and clear commits at once and reports
  `changed`. With `committed`, the frame shows the dirty mark while the value differs from it;
  without, the value at the first pass is the committed one.
- **1.3** `required` reports an empty value as invalid ("A value is required."), `error` adds a
  caller's message, both shown as `validation_mode` allows. Read only draws the dashed inactive
  frame, disabled the inactive fill; neither opens the list.

## RC-SELECT-FIELD-2 Trigger

- **2.1** The trigger shows the chosen option's icon and label, a multiple select's count
  ("2 selected"), or the placeholder (default "Select an option", else `empty_label`) in the
  muted color. A value no option names shows its id in italics.
- **2.2** Without `width`, the trigger is as wide as its longest option, placeholder or count
  plus its padding, the icon room, the chevron and the border, within the room available.

## RC-SELECT-FIELD-3 List

- **3.1** Pressing the trigger, or ArrowDown or ArrowUp on it, opens the list under the trigger,
  at least as wide as it, highlighting the chosen option or else the first. Arrow keys move the
  highlight past disabled and blocked options; Enter (and Space without a search box) picks it.
- **3.2** Options show their icon, label and description; disabled options are muted and cannot
  be picked. Every option is a list option reporting whether it is chosen.
- **3.3** Picking in a single select sets the value, closes the list and returns focus to the
  trigger. `empty_label` adds a first option that clears the value.
- **3.4** Picking in a multiple select toggles the option, draws a checkbox on each row and keeps
  the list open.
- **3.5** `filterable` leads the list with a search box ("Filter {label}") that filters options by
  label, ignoring case and accents; it is on by default past ten options. With no match the list
  says "No results".
- **3.6** Escape, or a press outside the trigger and the list, closes the list without changing
  the value; Escape returns focus to the trigger. A printable key on the closed trigger opens the
  filterable list with that text, or picks the next option starting with it.

## RC-SELECT-FIELD-4 Chips

- **4.1** A multiple select names its values as chips, after the select by default.
- **4.2** A chip's remove button ("Remove {label}") takes its value out and keeps focus on the
  trigger.
- **4.4** `chip_placement(ChipPlacement::Inside)` draws the chips inside the frame, before the
  trigger's chevron.

## RC-SELECT-FIELD-7 Groups

- **7.1** Sections list their options under a muted header; filtering drops empty sections.

## RC-SELECT-FIELD-8 Clearing and limits

- **8.1** `clearable` ends the frame with a round clear button ("Clear {label}") while an
  editable, optional select has a value; it empties the value and focuses the trigger.
- **8.2** `max_values` caps a multiple select: once reached, the unchosen options are disabled
  until a value is removed.
