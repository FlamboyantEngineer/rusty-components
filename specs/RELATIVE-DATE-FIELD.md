# Relative date field

Reference: ui-components `specs/RELATIVE-DATE-FIELD.md`, `labs/reference/relative-date-field.css`.

`RelativeDateField` sets a date, a floating date and time or a range of dates from presets that
read relative to now (Today, In 3 days, Last 7 days), optionally from a calendar beside them. It
builds on the field base ([FIELD.md](FIELD.md)) and draws its calendar with the date time field's
calendar parts ([DATE-TIME-FIELD.md](DATE-TIME-FIELD.md)). Its clock is the caller's `now`
(seconds since 1970 on the local wall clock).

Not ported: time zones and values with offsets, a live clock (the caller passes `now` every pass),
restore, undo and the field menu, form values, a narrow-viewport stacked popover and locales other
than English.

## RC-RELATIVE-DATE-FIELD-1 Field

- **1.1** The control is a trigger (a combo box named by the label, its value the words it shows)
  ending in a chevron, then the value as an absolute date in the muted small type (`Mar 6, 2026`,
  `Mar 5, 2026, 7:10 AM`, or a range's two dates joined by ` – `).
- **1.2** The trigger reads the value relative to `now` with the relative time's words
  ([RELATIVE-TIME.md](RELATIVE-TIME.md)): a date and time within an hour in minutes, within a day
  in hours, a value within `fallback_after_days` (7 by default) in days (`Today`, `Tomorrow`,
  `3 days ago`), farther as its date; a range joins its ends' words with ` – `. The response
  reports `relation`: past, present or future (a range is past once it ends before today, future
  while it starts after). Without a value, or with one the mode cannot read, the trigger shows
  the placeholder ("Select an option") and no date follows it. Without `now` the trigger shows the
  same absolute date and time as the preview and every preset is disabled.
- **1.3** Pressing the trigger, which focuses it, or Arrow Down, Arrow Up, Enter or Space on it, opens the presets
  as a list box; Arrow Down and Arrow Up move through the enabled presets, the highlighted one
  being the trigger's active descendant, Enter or Space picks,
  Escape and a press outside close. The default presets are today, tomorrow, yesterday, next week
  and last week. A preset `RelativePreset::new(amount, unit)` counts days, weeks, months or years
  from now (negative for the past) and is labelled in English relative words (`Next week`,
  `In 3 days`, `2 months ago`); one whose day lies outside the years 1 to 9999 is disabled. Picking commits the date it stands for, a `YYYY-MM-DD` date or,
  for a date and time, that day at the clock's time to the minute (`YYYY-MM-DDTHH:mm`), and
  closes the list; picking the value the field holds reports no change. A value the mode cannot
  read, including a date in year zero, is invalid ("Enter a valid date.", bad input).
- **1.4** A read-only field keeps its trigger focusable but never opens; a disabled field
  disables its trigger. Both keep the date after it. A required field is empty with no value.

## RC-RELATIVE-DATE-FIELD-2 Calendar, labels, ranges and bounds

- **2.1** `show_calendar` puts a calendar beside the open presets, opening on the value's first
  day, else on today. Picking a day commits it (a date and time keeps the clock's time) and
  closes; a range's calendar picks its two ends.
- **2.2** `.label(text)` lists a preset under that text. `RelativePreset::computed(label, value)`
  commits what `value(now)` returns, such as the end of the month. Computed presets follow the
  same calendar limits as offsets for every day they include.
- **2.3** A range's preset covers exactly its count of units, today included: a negative amount
  ends today (`Last 7 days` is today and the six days before it), a positive one starts today, and
  zero is today alone. It is labelled `Last 7 days` or `Next 2 weeks` (`Today` for zero in any
  unit). Only the included days must fit in years 1 to 9999. The default presets are today, the
  last 7 days, the last 30 days and the next 7 days.
- **2.4** `min_value` and `max_value` (a date, or a date and time read by its day) disable the
  presets whose value, either end of a range, falls outside them; the calendar refuses the days
  outside. If a new bound excludes the first day picked while a range is open, the next pick
  starts a new range. A value outside the bounds is invalid ("Choose a value on or after
  Mar 2, 2026.", range underflow, or "… on or before …", range overflow). A range whose end
  precedes its start is a range underflow naming its start. A pick resolves its preset when it is
  made and commits nothing the bounds refuse.
