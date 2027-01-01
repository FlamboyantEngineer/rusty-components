# Steps, description list, relative time

Not ported: the description list formatting numbers, dates and ranges itself
(UIC-DESCRIPTION-LIST-1.5); a caller passes the text of each value.

## RC-STEPS-1 Statuses

- **1.1** Steps are a `List` named by `name` (default "Steps") of `ListItem`s, in order,
  horizontal (columns joined by connectors) or `vertical`. `compact` draws the markers and
  connectors alone: a horizontal list shows the current step's label (or "Completed") under them,
  a vertical one the current step's text beside its marker.
- **1.2** Steps before `current` are complete, after it upcoming; a step's own `status`
  wins, except on the current step, where only `Error` does and reads as both. `complete` leaves
  no step current and marks every step without a status of its own complete.
- **1.3** Markers are 20 px: a check on the accent for complete, the number ringed in the accent
  for current, a ringed number for upcoming, a danger ring and glyph for errors, a dashed ring for
  skipped. Connectors after complete steps take the accent.
- **1.4** The current step is marked `aria-current="step"`.

## RC-STEPS-2 Going back

- **2.1** With `pressable`, settled steps other than the current one are buttons; pressing one
  returns its index in `StepsResponse::action`. Disabled steps and `enabled(false)` refuse. A
  pressed step that becomes the current one hands its focus to the nearest step that is a button.
- **2.2** Several lists in one place are apart: each step of each has its own focus and node.

## RC-STEPS-3 Names

- **3.2** A step is named by its label, its status words ("Completed", "Has errors", "Skipped"),
  "Optional" when optional, and its description.
- **3.3** Only a pressable step can be disabled for assistive technology; the current step and the
  steps to come are list items, not disabled controls.

## RC-DESCRIPTION-LIST-1 Rows

- **1.1** A `List` named by `name` of `ListItem`s, each named by its label, value and secondary
  line; an empty value keeps its row.
- **1.2** Side by side (the default) labels share a max-content track beside the values, at most
  half the column, in which a longer label wraps; `stacked` puts values under labels.
- **1.3** `columns` 1 to 4 split the rows; below 704 px one column. `RowSpan` lets a row take
  several columns or the full width.
- **1.4** `DescriptionRow::truncate(true)` keeps a long value, such as an address, on one line
  cut with an ellipsis to the row's width, and shows the whole value in a tooltip while the
  pointer rests on the row; the row's name keeps the whole value. A value that fits shows no
  tooltip. Off by default. In ui-components a row's value is a `Label` with `truncate`
  (UIC-LABEL-1.3), which shows the same truncation tooltip.
- **1.5** `quiet(true)` draws the labels muted in the regular weight, for a list beside other content,
  such as in the details of a property row.
- **1.6** `selectable(true)` lets the reader select the values with the pointer and copy them; the rows
  are still no tab stops.

## RC-RELATIVE-TIME-1 Words

- **1.1** Values are ISO dates and date-times, with an offset (`±HH`, `±HHMM`, `±HH:MM`) or `Z`,
  or without one on the reader's clock (`utc_offset_minutes`), read against `now` (Unix
  seconds). Each clock part has two digits, seconds with an optional fraction, and
  a bracketed zone name needs its offset beside it. The clock is `utc_offset_minutes`, one offset
  for every value, so a time from the other half of the year reads an hour off where summer time
  is kept; `time_zone` (`describe_relative_time_in`, with the `conversation` or `data-views`
  feature) gives each instant its own offset.
- **1.2** "Now" within a minute, minutes within an hour, rounded hours within a day, "Today",
  "Yesterday" and "Tomorrow" for dates, days within `fallback_after_days` (default 7), and past
  that the absolute date ("Oct 2, 2026, 4:45 PM").
- **1.3** `describe_relative_time` returns the words, the absolute text, the relation and when
  the words next change, so hosts can repaint then; `RelativeTime` asks for that frame itself,
  within a minute at most, as a sleep or a corrected clock moves the moment, and for an absolute
  date still ahead too. A coming moment's count falls once less than its edge is
  left: two minutes to one at 120 seconds, days to hours at 23.5 hours.
- **1.4** An unreadable value shows `placeholder` ("Not set").
- **1.5** `capitalize` (true by default) upper-cases the first letter of relative words and the
  placeholder, as at the start of a label; `false` gives relative words their mid-sentence form
  ("yesterday", "in 2 hours"). An absolute date is never re-cased.

## RC-RELATIVE-TIME-3 Naming

- **3.1** The words are the label; the absolute date is the description and the hover tooltip.
- **3.2** `show_tooltip(false)` drops the tooltip, where a surrounding control already shows the
  time; the words still stay current.
- **3.3** Words with a tooltip show that there is more to read: a dotted line in the muted color
  under them and the help cursor over them. They are a tab stop with the focus ring, and the
  tooltip shows while the keyboard is there. A placeholder is muted.
