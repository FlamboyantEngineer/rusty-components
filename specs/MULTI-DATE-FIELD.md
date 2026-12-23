# Multi date field

Reference: ui-components `specs/MULTI-DATE-FIELD.md`, `labs/reference/multi-date-field.css`.

`MultiDateField` edits a set of independent calendar dates, such as the days someone is away. Its
value is a list of `YYYY-MM-DD` texts. A set is not a range: no day between two chosen dates
belongs to it. It builds on the field base ([FIELD.md](FIELD.md)) and draws its calendar with the
date time field's calendar parts ([DATE-TIME-FIELD.md](DATE-TIME-FIELD.md)).

Not ported: several visible months, calendar paging, month and year selects, week starts and week
numbers, `getDateState` tones, restore, undo and the field menu, form values and locales other
than English.

## RC-MULTI-DATE-FIELD-1 Field

- **1.1** The control is an inline calendar in a field frame (8 px padding), named by the label,
  then the chosen dates as a removable tag group named `<label> selected values`, each tag the
  date in the medium style (`Mar 9, 2026`). `hide_tags` leaves the tags out. The calendar opens
  on the earliest chosen date, else on today by `now`, moved into the bounds; that day is the
  calendar's tab stop.
- **1.2** The value is a list of `YYYY-MM-DD` dates. Every set the field writes holds each date
  once, earliest first; a value passed with repeats or in another order shows as that set and is
  kept unchanged until the reader changes it. A text that is no date is left out of the calendar
  and the tags, makes the field invalid ("Enter a valid date.", bad input) and is dropped by the
  next change.
- **1.3** Pressing a day, or Enter or Space on the focused day, adds it when it is not chosen and
  removes it when it is; each change reports `changed`. Chosen days are announced as selected;
  the arrow keys and Page Up and Page Down move between days and months, within the bounds and
  over unavailable days, which take focus but refuse the pick. A tag's remove button,
  or Delete or Backspace on a focused tag, removes its date; once no tag is left, focus returns
  to the calendar's focused day. A read-only field shows the set and changes nothing (no remove
  buttons); a disabled field disables its days and tags.
- **1.4** `min_value` and `max_value` (a date, or a date and time read by its day) bound the
  dates: the calendar refuses days outside them (and outside the years 1 to 9999) and a set holding one is invalid ("Choose a value
  on or after 3/2/2026.", range underflow, or "… on or before …", range overflow). `unavailable` refuses
  days in the calendar and makes a set holding one invalid ("Choose an available date."). While
  the set holds `max_values` dates every other day is unavailable, so a press can only remove; a
  set holding more is invalid ("Choose up to 3 dates."). Both are custom errors.
- **1.5** A required field is empty with no date. A caller's `error` adds its message;
  `validation_mode` sets when validation shows, as in every field.
