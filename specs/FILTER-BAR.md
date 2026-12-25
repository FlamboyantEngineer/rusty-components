# Filter bar

Reference: ui-components `specs/FILTER-BAR.md`, `labs/reference/filter-bar.css`.

Not ported: the search inside the add menu past ten fields, person pictures, `Date` objects as
record values (a host passes text: a day, or a date and time with an offset), locale number and
date formats (numbers read as written, days in the medium English style), caller attributes and
hook classes. Number fields report their value on commit (Enter or leaving the field), not on each
key.

## RC-FILTER-BAR-1 Fields and conditions

- **1.1** A `FilterField` (`new(id, label, kind)`, `operators`, `options`) is of kind text, number,
  date, choice, person or boolean and offers its `operators`, or every operator of its kind in
  ui-components' order. `FilterOperator::words` reads them ("does not contain", "is at least").
- **1.2** A `FilterCondition` (`field`, `operator`, `value`) holds a `FilterValue` of the shape its
  operator takes: text, a `Decimal`, `NumberBounds`, a `YYYY-MM-DD` day, a `DateRange`, a list of
  option values, a boolean or `Null`. `FilterCondition::new(field)` takes the first operator and
  its empty value (a boolean starts true); `with_operator` keeps the value when the new operator
  takes the same shape and empties it otherwise. `is_complete` holds when the field offers the
  operator and the value has every part it needs: a real day, a range of days in order, a range of
  numbers with at least one end and `min <= max`. A value of another shape leaves it incomplete,
  and the editors show that shape's empty value until the first edit replaces it.
- **1.3** `FilterBar::new(id, &fields, &mut conditions)` edits the caller's list in place and
  reports `changed`; conditions on fields not in `fields` are kept.

## RC-FILTER-BAR-2 Chips and editor

- **2.1** Each condition on a known field draws a pill chip whose button reads the field (strong),
  the operator (muted) and the value (`filter_condition_text`): a one-sided range reads as its
  comparison, a range of days once for what its ends share (`Mar 2 – 9, 2024`), numbers with their
  thousands grouped, lists by their option labels joined with "or", booleans as True or False, and an
  incomplete condition only its field and operator, with a dashed border. A condition on an
  unknown field draws "<id> is no longer available" with its remove button only.
- **2.2** Pressing a chip's button opens a popover titled by the field (the chip's border turns
  accent) holding the operator select, when the field offers more than one, and the value
  control: a text field, a number field, two number fields ("From", "To") in equal columns, a date
  field, a date range field, a multiple select with chips inside for choices, a multiple people
  picker searching the options' names (every word, in any order, ignoring case and accents) for
  people, segmented True and False, and nothing for
  empty and not empty. Each edit writes the condition at once. With `now`, the clock, the date
  fields' calendars open on today's month and offer today (RC-DATE-TIME-FIELD-2.2).
- **2.3** "Add filter" (a ghost menu button in the accent ink) lists the fields in order; choosing one appends a new
  condition on it and opens its editor.
- **2.4** Each chip's remove button ("Remove filter <text>") removes its condition, and "Clear all"
  (shown while there is a condition) removes every one; both move focus to the add button.
- **2.5** `show_with_search(ui, |ui| …)` draws the caller's search first, 160 to 220 pixels wide,
  centred on the row of chips and buttons.
- **2.6** With `read_only(true)` the filters can be read, not changed: the chips draw no remove
  button, dim as disabled buttons, stay in the tab order and open no editor, and "Add filter" and
  "Clear all" are disabled. An open editor closes and stays closed when the bar can be edited again.

## RC-FILTER-BAR-3 Matching

- **3.1** `matches_filter_condition(&value, &condition, &field)` tests a `FilterRecordValue`: text
  without case or accents (decomposed, marks dropped, upper- then lower-cased, `ß` as `ss` and a
  final sigma as a sigma); numbers, and text that is a plainly written finite number (`300`, `-4.5`, `2.5e2`, not `1,000` or `Infinity`), by
  comparison or an inclusive range; days on, before, after or within a range, a date and time with
  an offset falling on its instant's day in the time zone and other text on the real day it
  starts with, after any space; option values by membership, booleans by equality, and empty as `Null`, empty text
  or an empty list. A list passes when one entry passes; a negated operator fails when one entry
  matches. An incomplete condition passes every record.
- **3.2** `FilterMatcher::new(&conditions, &fields)` compiles each condition on a known field once;
  `.time_zone(name)` reads instants in that IANA zone (the system's by default), and
  `.matches(|field_id| value)` passes a record that passes every condition.

## RC-FILTER-BAR-4 Accessibility

- **4.1** The bar is a group named by `label`, else "Filters"; each chip's button is named by its
  text, announces the dialog it opens and whether it is open, and the editor is a dialog named by
  the field.
