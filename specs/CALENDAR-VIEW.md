# Calendar View

Reference: ui-components `specs/CALENDAR-VIEW.md`, `labs/reference/calendar-view.css`.

`CalendarView` shows events in a month, week or day grid or as an agenda. Events are plain data:
all-day events cover whole days (`CalendarWhen::AllDay`, both days included) and timed events run
from a day and time to another (`CalendarWhen::Timed`, the end excluded). A toolbar moves by the
view's period, back to today and between the views; the grid of days is one tab stop, moved by the
day keys. Events are pressed (`CalendarViewResponse::action`), opened in a menu (`menu_action`)
and moved or resized by pointer and keyboard (`change`); the owner applies each change. The owner
keeps the view and the focused day in a `CalendarViewState` the calendar updates (`date_changed`,
`view_changed`).

Times are wall-clock times in the owner's zone: egui has no clock that knows the reader's zone, so
the owner passes `today` and gives events in its own zone. Not ported: time zones and clock
changes (repeated and skipped hours, offsets in times), locales other than English and their
calendars, right-to-left mirroring, long touch, and the `+n more` list's drags.

## RC-CALENDAR-VIEW-1 Views and navigation

- **1.1** The month view (`CalendarViewKind::Month`, the default) is a bordered grid named by the
  period on show: a row of column headers, each named by its weekday in full and showing its short
  name, from `first_day_of_week` (Sunday by default), then one row per week showing part of the
  focused day's month. Each day cell shows its day of the month (in an accent circle on today) and
  its events; days of the neighbouring months are muted on the surface color. A week is at least
  104 px tall and grows with its rows of events.
- **1.2** The week view (`Week`) has a 52 px gutter, then a column per day of the focused day's
  week: a header showing the short weekday and the day of the month, named by the day in full; an
  all-day area of bars (at least 24 px) beside the gutter's `All day`; and a time grid of 24 hours
  of 40 px each, the gutter showing each hour (`9 AM`) at its line.
- **1.3** A toolbar precedes the grid: `Today` (moves the focused day to `today`; disabled without
  one), previous and next
  icon buttons named `Previous month`/`Next month` (or week, or day) that move the focused day by
  the view's period (a month keeps its day, or the month's last), the period on show (`March
  2026`, `Mar 1 – 7, 2026`, or the day in full), a polite live region, and the choice of view, a
  segmented choice named `View` of the `views` allowed (every view by default; repeats are ignored
  and an empty list allows every view), hidden when one view is allowed. A view that is not
  allowed draws the month view when it is allowed, else the first allowed one, without changing
  the owner's state. Changing the view keeps the focused day.
- **1.4** `today` is marked in the month cell, the week column header and the agenda heading (accent
  ink); its cell's name ends with `, Today`.
- **1.6** The focused day stays between 0002-01-01 and 9998-12-31.
- **1.7** The day view (`Day`) is the week view for the focused day alone.
- **1.8** The agenda (`Agenda`) is a bordered group named by the period on show, the focused day's
  week or, with `agenda_range(AgendaRange::Month)`, its month, listing each day that holds an
  event under a heading (the day in full, accent ink on today), then the day's note, then its events
  in rows: all-day first, then by start, end and title. Each row shows, before its wrapped title in
  a column of at most 176 px, its time range, its days for an event over several days, or `All
  day`. `agenda_empty_days(true)` lists every day; a period without events shows `No events`. Every
  agenda event is in the Tab sequence; agenda events are pressed and opened in menus, never dragged
  or stepped.

## RC-CALENDAR-VIEW-2 Events

- **2.1** An event has an `id`, a `title`, `when`, a `tone` (neutral by default) and may be
  `read_only`. An end before the start is read as the start; `CalendarEvent::at` gives a timed
  event an hour.
- **2.2** Each event is a button named `{title}, {when}`: its day (`March 2`), its days (`March 2 –
  4`, `March 30 – April 2`), or its times (`9:00 – 10:30 AM`, `11:00 AM – 1:00 PM`, `Mar 2, 9:00 AM –
  Mar 3, 10:00 AM`). It shows its title after its start time in the month view, its time range on
  the time grid, and no time on a week's bars or for all-day events. A press, Enter or Space reports
  its `id` (`action`), and a press gives the event focus. An
  event that changes keeps its button and focus; a focused event that leaves the view (removed, or
  hidden behind a crowded day's button) hands focus to the focused day's cell, and in the agenda to
  the event nearest after it, else the last. Events are tinted with their tone (neutral: the strong border) with a 3 px
  stripe of it at the start; a bar that continues from an earlier week has no stripe and square
  start corners, one that continues after square end corners.
- **2.3** All-day events and timed events lasting at least a day are bars across the days they
  cover in each week, packed into lanes: each takes the first lane free across its days, bars
  first, then by start day, longer first, then by start, then by title (case ignored). In the month
  view a week's lanes hold all its events; in the week view they hold the bars.
- **2.4** A month cell shows at most `max_events` rows (3 by default). When a day of the week
  covers more, the week shows one lane fewer, and each day with hidden events ends with a ghost
  `+n more` button that opens a popover titled by the day in full listing all of the day's events.
- **2.5** On the time grid, timed events shorter than a day are placed in each day they touch,
  clipped to it, at least `min_event_minutes` (30) tall short of the day's end. Overlapping events,
  by what is drawn, share the day's width side by side, packed in the order drawn (by top, the
  taller first, then by start).

## RC-CALENDAR-VIEW-3 Days

- **3.1** `day_note` draws a short muted line in every day cell (and agenda day) before its events,
  given the day, whether it is today or outside the month, and the events covering it; `None` or an
  empty text draws nothing.

## RC-CALENDAR-VIEW-4 Accessibility

- **4.1** The grid is named by the period on show; column headers are named by the weekday or day in
  full and day cells by their day in full (`Monday, March 2, 2026`). The gutter and day numbers are
  drawn only.
- **4.2** The grid is one tab stop, the focused day's cell. Arrow Left and Right move a day, Up and
  Down a week, Home and End to the week's first and last day, and Page Up and Page Down a month,
  a week or a day as the view's period; moving to another period shows it, and focus follows to the
  new day's cell. A click on a day makes it the focused day and
  gives its cell focus. A press on an event outside it makes the event's day there (its first in the
  week) the focused day, unless that is a day of a neighbouring month. Only the focused day's events, edges
  and `+n more` button are in the Tab sequence; the day keys also move from a focused event that
  does not step (RC-CALENDAR-VIEW-6.3).

## RC-CALENDAR-VIEW-5 Event menus

- **5.1** A secondary click on an event opens its menu at the pointer, and Shift+F10 or the Context
  Menu key on a focused event below it. The menu is named `{title} actions` and lists `menu`, `[Edit]` by default: `CalendarMenuEntry::Edit` shows `Edit`
  only while the event may be edited (`CalendarChangeKind::Edit`); other entries show as given. A
  chosen entry reports its key and the event (`menu_action`, `edit` for Edit). With no entry left
  there is no menu.
- **5.2** The calendar opens no editor: the owner edits on `action` or the Edit entry and applies
  saved values to its events.

## RC-CALENDAR-VIEW-6 Moving and resizing

- **6.1** The reader may change an event while the calendar is `editable`, the event is not
  `read_only`, and `can_change(event, kind)`, when given, allows the change (`Move`, or `Resize`
  for either end). `drag_mode` chooses what dragging does: `Move` (the default) drags the event
  itself and its end edge changes its end; `Resize` drags its start edge and its end edge, never
  the event. Edges are invisible 6 px targets (at most a quarter of the event) over the event's
  ends, named `Change start of {title}` and `Change end of {title}`, drawn on a bar's first and
  last segment and a block's first and last day.
- **6.2** A primary press becomes a drag once it travels 4 px; the drag then follows the day under
  the pointer and, on the time grid, its minute, in steps of 15 minutes from where it began. A move
  shifts the whole event by those days and minutes; an edge drag shifts that end only, never past
  the other (an all-day event keeps a day, a timed one 15 minutes). The event is drawn faded while
  dragged, and a preview with a dashed accent outline shows where it would land, over the first
  lane or over its day's whole width, so no event moves while the pointer is held. Releasing
  reports one change when the event changed (dragged back to where it began, an event of any length
  is unchanged); the focused day stays, and the release is not a press. Escape, or the event changing under the drag, abandons it.
- **6.3** On a focused movable event or a focused edge, plain Arrow Left and Right shift the event
  or that end a day, and Up and Down 15 minutes on the time grid or a week on a bar, reporting a
  change each. Once the owner applies it, the focused day becomes the event's new start day (its last
  day for an end step); a step it does not apply leaves the focused day and focus.
  Focus stays on the same event or edge wherever it is drawn again.
