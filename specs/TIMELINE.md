# Timeline

Reference: ui-components `specs/TIMELINE.md`, `labs/reference/timeline.css`.

`Timeline` is a Gantt-style view of rows over time: each row holds bars (a first and a last day,
with optional progress) and milestones (one day), dependencies join items with connectors, and a
marker shows today. The time scale zooms between days, weeks, months and quarters; rows can be
grouped and collapsed; items move and resize by pointer and keyboard, and the owner applies each
change (`TimelineResponse::change`). Days are `Date`s, so no time zone moves them; egui has no
clock that knows the reader's zone, so the owner passes `today`.

Not ported: row property columns (duration, dependencies), assignees and their table column, item
links and menus, chunked drawing of long timelines (egui draws only what the viewport shows),
right-to-left axes, and the set of expanded groups held by the caller (the timeline keeps which
groups are collapsed).

## RC-TIMELINE-1 Chart

- **1.1** The timeline is a bordered group named by its label: a corner and a two-row time scale
  (48 px) along the top, a 176 px row list along the start, and the body of rows (`row_height`, 36
  by default), at most `max_height` (384) tall. The body scrolls both ways; the scale and the row
  list stay pinned and follow it.
- **1.2** The chart shows `range` (both days included) when it is readable (it does not end before
  it starts), else the items' first
  to last day (today without items), widened to whole units of the scale and one more unit on each
  side. An axis taken from the items spans at most 2,000 units of the scale (days, weeks, months or
  quarters): when the items start further apart, as with a placeholder date such as `0002-01-01` or
  `9998-12-31`, it starts at the stretch of that length in which the most items start (the latest
  of equals) and ends with their last day or the stretch. A readable `range` is drawn as given.
  Items wholly outside the days shown are left out (the table lists them); bars crossing an end are
  cut.
  The chart supports the days from 0002-01-01 to 9998-12-31, a year inside each end of the
  four-digit years: a range that reaches outside them is not readable, an item that does is left
  out of the chart (the table lists it), and no drag or key moves an item past them.
- **1.3** `scale` sets the pixels per day: `Day` 32, `Week` 16 (the default), `Month` 4, `Quarter`
  1.5. Weeks start on `first_day_of_week` (Sunday by default). The header's upper row holds months
  (over days and weeks) or years (over months and quarters), in the strong weight; the lower row
  holds the day of the month, the week's first day (`Mar 2`), the short month or `Q2`, muted. Each
  cell starts at its unit's first day (or the range's) and is as wide as its days in the range. The
  body draws a gridline at each lower unit, in the border color where an upper unit also starts and
  a tinted border otherwise. Header cells and gridlines are built for the days in view only.
- **1.4** `rows` lists the rows top to bottom; a row with children is a group, walked with a stack,
  not recursion. Each row label is indented 16 px a level, holds an expand toggle named by the row
  (an empty box on rows that are not groups) and its name, strong on groups. Every group starts
  expanded; collapsing it hides its descendant rows and their items and connectors.
- **1.5** A bar runs from the start of its first day to the end of its last (a missing end or one
  before the start makes one day), 22 px tall in the middle of its row, filled with its tone mixed
  subtly into the canvas, bordered with the tone's border tint, its label cut at its end. A finite
  `progress`, clamped to 0 to 1, fills that share in the tone's strong tint.
- **1.6** A milestone is a diamond in the middle of its day, its label beside it; it has no
  progress.
- **1.7** Each dependency between two drawn items is a 1.5 px connector in the strong border color,
  behind the items, from the end of `from` (a milestone's centre) at the middle of its row, out 8 px
  and along to the start of `to`, ending in an arrow head; when `to` starts less than 16 px after,
  the path steps back along the top of the target's row. A dependency is in conflict when the
  following item starts before the day the earlier one ends: its connector is dashed in the
  danger color and the following item has a danger border.
- **1.8** `today`, when it falls in the range, is a 2 px danger line in the middle of that day
  across the body.

## RC-TIMELINE-2 Editing and selection

- **2.1** With `editable`, a primary drag on a movable item, once it has travelled 3 px, moves it by
  whole days (the travel over the pixels per day, rounded with a half up, as `Math.round`: 1.5
  days left moves 1); a drag on a bar's 6 px end handles moves
  that end, never past the other. With an explicit range a drag stops where the item would keep no
  day in it. The item shows its new days as it goes, with a shadow, and the release reports one
  change with the item as it was, when the days changed. A drag is given up when the item's days or
  kind, the scale or the explicit range change under it, the item leaves the chart editing
  stops or the chart is disabled, and Escape abandons it; the next one takes a new press. The release of a drag is not a press.
- **2.2** Left and Right Arrow on a focused movable item move it one unit of the scale (a day, a
  week, a month or a quarter; months keep their day or the month's last), keeping a bar's length;
  Shift with them moves a bar's last day, never before its first. Shift with arrows does nothing on
  a milestone, and with an explicit range a key that would leave no day of the item in it does
  nothing. Alt, Control and Command leave the arrows alone.
- **2.3** Without `editable`, and for a `read_only` item, nothing moves or resizes and no handles
  draw. `can_change(item, kind)` decides moves and (on bars) resizes.
- **2.4** A press on an item gives it focus, so its keys work at once. An item that leaves the
  chart hands its focus to the nearest one left (RC-FOCUS-1.5). With a `selection` mode,
  pressing an item (a click, Enter or Space) toggles it: `Single`
  replaces the selection or empties it, `Multiple` adds or removes the item. A selected item
  deepens its own tone (a bar to `tint_strong` with its done part to `tint_solid`, so progress
  still reads, a milestone to `tint_solid`); the label takes the text color or, on a deep done part
  where that contrasts more, the canvas color; one in conflict keeps
  its danger border.

## RC-TIMELINE-3 Table view

- **3.1** `view(TimelineView::Table)` shows a `Table` named like the timeline in place of the chart,
  with one row per item whose row the timeline has, in row order (groups and their rows alike) and
  then by first day, and the columns Item (the row header), Row, Start, End (empty for milestones)
  and Progress (a bar's progress as RC-TIMELINE-1.5 reads it, as a whole percentage, empty without
  one), headed `Item`, `Row`, `Start`, `End` and `Progress`; days read in the medium style
  (`Mar 2, 2026`). Item, Row, Start and End sort. The table shares the timeline's selection mode
  and selection, kept to current items; the table's own sort lives in egui memory under the
  timeline's id.
- **3.2** The table view builds none of the chart's range, visible rows, axis, placements and
  connectors.

## RC-TIMELINE-4 Accessibility

- **4.1** The timeline is a group named by its label.
- **4.2** Each item is a button named by its label (a toggle while selection is on), described by
  its days (`Mar 2, 2026 to Mar 6, 2026`, or `Milestone on …`), its progress (`50% complete`), its
  predecessors (`Depends on …`), the conflict, and the keys when it moves, joined with `. `.
- **4.3** The scale, gridlines, connectors and today marker are drawn only, so assistive technology
  reads the items alone.
