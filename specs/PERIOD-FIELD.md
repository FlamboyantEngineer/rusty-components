# Period field

Reference: ui-components `specs/PERIOD-FIELD.md`, `labs/reference/period-field.css`.

`PeriodField` chooses a calendar month or a year, for a value that is a period rather than a day:
a billing month, a fiscal year. Its value is `YYYY-MM` (months, `PeriodField::month`) or `YYYY`
(years, `PeriodField::year`), years 1 to 9999, so it carries no day, time or zone. It builds on
the field base ([FIELD.md](FIELD.md)).

Not ported: restore, undo and the field menu, form values, right-to-left mirroring, an owner's
open state, changing the granularity while open and locales other than English.

## RC-PERIOD-FIELD-1 Field

- **1.1** The control is a button 12 em wide named by the label, its value the period's full name
  (`March 2026`, `2026`) or the placeholder ("Select an option"). A value the field cannot read
  shows as itself and is invalid ("Enter a valid date.", bad input). With `clearable`, Delete or
  Backspace on the trigger clears the value. A required field is empty without a period.
- **1.2** Pressing the trigger, or Arrow Down on it, opens a popover below it: Previous and Next
  page buttons around the page's heading, and the page's twelve periods as a list box of three
  64 px columns. A month page is a year's January to December, headed by the year; a year page is
  twelve years from a multiple of twelve, headed by its first and last years, and only years 1 to
  9999 are offered. Each period shows its short name (`Mar`) and is named by its full one. The page
  opens on the chosen period's, else the current period's by `now`, else a bound's; focus starts
  on the chosen period (even one beyond the bounds, from where the arrow keys lead back to them),
  else the first enabled. The arrow keys move across (one) and down (three)
  the grid and across pages and stay where a step would leave the bounds, Home and End reach the
  page's first and last periods within them, and Enter, Space or a press picks
  the period, commits it, closes and returns focus to the trigger; picking the period the field
  holds reports no change. Escape or a press outside closes without a change. A read-only field
  opens the grid but picks nothing; a disabled field never opens.
- **1.3** `min_value` and `max_value` bound the periods, each in the value's form or as a longer
  date (`2026-06-30`, or a date and time) naming its month or year; a year field reads a month
  (`2026-06`) the same way. Periods beyond them are
  disabled, and Previous or Next is disabled (still focusable) on the first or last page within
  them. A value beyond them is invalid ("Choose a value on or after April 2026.", range underflow,
  or "… on or before …", range overflow). Without a value the grid opens on the current period
  moved into the bounds.
