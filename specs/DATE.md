# Date

`Date` is the calendar day that charts, calendars, timelines, tables and date fields share. It is
a day of the proleptic Gregorian calendar, never an instant, so no time zone moves it.

## RC-DATE-1 Value

- **1.1** `Date::new(year, month, day)` takes any `i32` year, a month from 1 to 12 and a day that
  month has, leap years included; anything else is `None`.
- **1.2** `Date::parse` reads `YYYY-MM-DD`, white space around it aside: exactly four, two and two
  ASCII digits. A sign, another number of digits, a time after the day or a day the month lacks is
  `None`.
- **1.3** `days` counts days since 1970-01-01, negative before it, and `from_days` reads that
  count. `weekday` runs from 0 for Sunday to 6 for Saturday.
- **1.4** `from_days`, `add_days` and `month_start` never overflow: they stop at the first and the
  last day of the years an `i32` counts.
- **1.5** Dates order by day. `month_start(n)` is the first day of the month `n` months from the
  date's own.

## RC-DATE-2 Text

- **2.1** Dates read in English: `medium` gives `Mar 5, 2026`, `month_day` `Mar 5`, `month_year`
  `Apr 2026` and `month_name` `Apr`. Other locales are not supported.

Tests: `crates/components/src/date.rs`.
