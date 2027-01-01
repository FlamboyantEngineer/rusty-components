# Date time field

Reference: ui-components `specs/DATE-TIME-FIELD.md`, `labs/reference/date-time-field.css`.

`DateTimeField` edits a calendar date, a time of day, a floating date and time, or a range of
dates. Each part of the value is a segment the reader types into or steps; the date modes also
open a calendar with presets and quick actions. Values are ISO 8601 texts: `YYYY-MM-DD` dates,
`HH:mm` times (`HH:mm:ss` at the second granularity), `YYYY-MM-DDTHH:mm` dates and times and
`DateRange { start, end }` of dates. Segments read as English writes them (`3/5/2026, 9:05 PM`).

Not ported: zoned values, time zones and texts with offsets, the date-time range mode, the time
columns of the date-and-time popover, several visible months, week numbers and week starts,
month and year selects, the previous value line, restore and undo, `getDateState` tones, the
`endpoints` range availability, form values and locales other than English.

## RC-DATE-TIME-FIELD-1 Field

- **1.1** The control is a frame of segments, each a spin button named by its part and the label
  (`Month, Due`; a range adds `Start date` or `End date`) and described by the field's
  description and message. A segment tells its text ("Empty" without one), its number and the least
  and most it takes, and assistive technology steps it and sets its number. The date modes end the
  frame with a calendar button named `Calendar, <label>`, which says that it opens a dialog and
  whether that is open; a range puts a dash between its start and end.
- **1.2** The value is `None` or an ISO text of the mode, written in its canonical form (a year
  always four digits, parts finer than the granularity as zero). A text the mode cannot read
  (`2026-02-30`, `25:00`) shows empty segments, is never rewritten until the reader sets a value,
  and is invalid ("Enter a valid date.").
- **1.3** Every complete change sets the value and reports `changed`. A change typed into the
  segments commits when the reader presses Enter or focus leaves the field (its calendar counts
  as the field); a calendar pick, a preset, a quick action and a time stepped by the wheel, the
  later and earlier buttons (4.6) or assistive technology commit at once, and so does a date
  assistive technology changes while the field has no focus. Nothing commits
  while the value is refused (1.4) or typed in part (5.3). A value the caller changes while the
  field has no focus (another record, a late load) is the committed one from then on.
- **1.4** `min_value` and `max_value` are read by their meaning: a day bounds a date and time from
  its start or to its end, a date and time bounds a date by its day. The calendar refuses days
  outside them, and always those outside the years 1 to 9999, which no value can hold; a typed value outside them stays, invalid ("Choose a value on or after 3/10/2026."
  or "… on or before …"). A minimum finer than the granularity is named by the first value the
  field accepts (`09:30` in whole hours reads `10 AM`), or as written when the day has none left.
  A range whose end precedes its start is invalid the same way. Each of the field's own issues
  names its validity state: `RangeUnderflow` for a value before the minimum or a range that ends
  before it starts, `RangeOverflow` for one after the maximum, `CustomError` for an unavailable day
  and `BadInput` for a value it cannot read or a date left unfinished.
- **1.5** Required, `error` and `validation_mode` apply as in every field. A read-only field shows
  its segments, which take focus and tell assistive technology they are read-only, not disabled,
  and never opens the calendar, whose button then takes no focus; a disabled one also mutes them.

## RC-DATE-TIME-FIELD-2 Calendar

- **2.1** The calendar button opens a popover under the frame: previous and next buttons around the
  month heading (`March 2026`), weekday headers and 28 px day cells, each a button named by its full
  date (`Tuesday, March 17, 2026`). Days of other months are muted and faded, a day `unavailable`
  refuses is faded and hatched, one outside the bounds or that a range being chosen cannot reach is
  muted, today is strong and underlined, the chosen day is filled, a range's inner days take the
  selected fill. The arrow keys move the focused day (by a day or a week), Page Up and Page Down by
  a month, Enter or a press picks, and Escape or a press outside closes it. Focus starts on the
  chosen day, else today, moved into the bounds; the keys stop at the bounds, and Previous and Next
  are disabled (still focusable) where no day within them is left. An unavailable day within the
  bounds takes focus, so the keys walk past it, and refuses the pick. Picking a day closes it; in
  the date and time mode the day keeps the time typed, else midnight.
- **2.2** The popover ends with quick actions: Today for a date and Now for a date and time (both
  only with `now`, the clock, and disabled while the field would refuse the value they would
  write, cut to the granularity), and Clear
  unless the field is required (disabled without a value). Each sets its value, commits and
  closes.

## RC-DATE-TIME-FIELD-3 Availability and presets

- **3.1** `unavailable(date)` refuses dates: the calendar does not pick them and a value on one is
  invalid ("Choose an available date."); a range is refused when either end or any day between
  them is (of a range longer than 200 years, the ends and the first 200 years are asked for).
- **3.2** `presets` are offered before the calendar as ghost buttons; one sets its value, commits
  and closes. A preset whose value, cut to the granularity, the field would refuse is disabled.

## RC-DATE-TIME-FIELD-4 Time and ranges

- **4.1** `granularity` (`Hour`, `Minute`, the default, or `Second`) sets the smallest time
  segment; `hour_cycle` shows hours 1 to 12 with AM or PM (the default) or 00 to 23.
- **4.3** A range picks its first day, then its last (either order); while the second is chosen
  the days from the first to the focused one are marked as the range will be, pointing at a day
  focuses it, and the days past an unavailable day from the first are disabled. Nothing else
  limits its length.
- **4.6** The wheel over a time segment steps it, one step a notch. A time field ends with later
  and earlier buttons (out of the tab order) that step the time segment focused last, else the
  hour. Each step commits at once, each notch of the wheel too (1.3).

## RC-DATE-TIME-FIELD-5 Segments

- **5.1** Digits typed into a segment, of any script, fill it; it moves on once no further digit fits (`2` fills a
  month, `15` a day, four digits a year; a day counts to its month's last, so `3` fills February's),
  whatever number of keys one frame brings. Digits that set nothing (`00` in a 12-hour hour) leave
  focus where it is. A segment that
  takes focus starts afresh: earlier digits do not join new ones. `a` or `p` sets the day period.
- **5.2** The arrow keys step the focused segment, wrapping (the day within its month; the year
  stops at 1 and 9999); an empty segment starts from the clock's part. Left and Right move
  between segments; Backspace removes the last digit, and on an empty segment moves to the one
  before it.
- **5.3** While some segments of a value are empty, the value stays the last one set and the field
  reports "Finish entering the date."; an empty day period is not one of them, and reads as AM, as
  its placeholder shows. A day past its month's end takes the month's last day,
  which the day segment shows once the reader presses Enter or leaves the field.
- **5.4** The focused segment of a field that can be edited asks for the on-screen keyboard. Text
  its input method commits counts as typed, and a deletion before the caret as Backspace.
