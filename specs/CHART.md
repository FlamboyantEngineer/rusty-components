# Chart

Reference: ui-components `specs/CHART.md`, `specs/SCALES.md`, `labs/reference/chart.css`.

`BarChart`, `LineChart`, `DonutChart`, `ScatterChart` and `CalendarHeatmap` draw complete charts
in a shared frame; `Sparkline` draws a word-sized line. Strings are English, as ui-components'
`en` locale writes them. Every chart takes an id salt that keys its state (hidden series, the
view, the keyboard's value) and returns a `ChartResponse`.

## RC-CHART-1 Frame

- **1.1** A chart draws a header with its title (`--ref-font-size`, strong) and the view toggle at
  the end; then its summary when shown; then, in the chart view, its legend and its drawing, 8 px
  apart. An empty title draws none.
- **1.2** The summary describes the chart's figure (its accessibility description). It is hidden
  unless `show_summary(true)`, which draws it in muted `--ref-font-size-md` text. `summary(text)`
  replaces the generated one.
- **1.3** The view toggle is a toggle button named `Show as table` with the table glyph, 2×8
  padding, a 1 px border and `--ref-radius`; pressed it is `--ref-selected` with an
  `--ref-accent-ink` border. Pressing it switches between the drawing and a table of the values
  (role `Table`, named by the chart's title): a header row on the surface in strong text, each
  row headed (strong) by its first cell, 4×8 cell padding and 1 px borders, scrolling sideways
  when wider than the frame. `default_table_view(true)` starts in the table. The response
  reports `table_view` and `view_changed`.

## RC-CHART-2 Legend

- **2.1** The legend is a toolbar named `Legend` with a toggle button per series (pressed while
  the series shows), an 8 px swatch with `--ref-radius-xs` in the series' color and its label in
  `--ref-font-size-sm`, 2×4 padding and `--ref-radius-sm`, 4×12 apart and wrapping. A hidden
  series shows an outlined swatch and a struck-through, muted label. Bar, line and scatter charts
  draw it when they have more than one series or one is hidden, a donut always;
  `show_legend(bool)` overrides that. `default_hidden(ids)` hides series at first; the response
  reports `hidden` and `hidden_changed`.
- **2.2** Pressing the only shown series leaves it shown.
- **2.3** The legend is one tab stop; the arrow keys move focus between its items, Home and End
  to the first and last.

## RC-CHART-3 Axes

- **3.1** Axes are a 1 px `--ref-border-strong` line with ticks 4 px outward and labels 8 px
  outward in muted `--ref-font-size-xs`: centred under a bottom axis, end-aligned beside a left
  one. They are not in the accessibility tree.
- **3.2** The value axis draws `--ref-border` grid lines, dashed 2 3, across the plot (both axes
  of a scatter chart), leaving out the one on the other axis's line.
- **3.3** Value axes run over a nice domain (steps of 1, 2 or 5 times a power of ten) that holds
  zero and every drawn value, about one tick per 40 px up or 80 px across, labelled with the
  step's decimals. `min_value` and `max_value` fix an end; the other stays nice.

## RC-CHART-4 Drawn values

- **4.1** Series take `--ref-category-0` to `-7` by their position among all series (which does
  not change when others hide), their tone's color when they have one, `--ref-border-strong` for
  the neutral tone.
- **4.2** Each drawn value is an image named `<series>, <place>: <value>` (`Apples, Q1: 42`);
  values are written with thousands separators and at most three decimals.
- **4.3** The values are one tab stop, on the first value or the last one focused. Left and right
  move along a series (up and down for horizontal bars), up and down move to the previous and
  next shown series' value nearest along the shared axis (the first of equals), Home and End to
  the series' ends. Keys with modifiers do nothing. Clicking a value focuses it without a ring;
  keyboard focus draws a 3 px `--ref-focus` stroke.
- **4.4** Hovering or focusing a value makes it active (`ChartResponse::active`) and opens a
  tooltip beside it: its place (not for a donut) in 85 % text, then a swatch, the series and the
  value in strong, drawn as the label tooltip. Escape closes it until another value is active.
- **4.5** Without a `summary`, a bar, line or scatter chart reads `<n> series, <m> values, from
  <low> to <high>`, then `. Marked: ` and its references; a chart with no drawn value shows `No
  data` (muted, centred, 24 px padding), which is also its summary.
- **4.6** Bar and line charts are 240 px tall (`height`) and as wide as the space; the plot leaves
  the widest left label plus 12 px, 24 below, 8 above and 16 (bar) or 24 (line, scatter) to the
  right.

## RC-CHART-5 Bar chart

- **5.1** A band per category (padding 0.2), a bar per finite value of each shown series, filled
  in its color with a 1 px canvas stroke, 80 % while active. `Grouped` (the default) splits the
  band between the shown series with a tenth of it between bars; `Stacked` piles a category's
  values, positive up from zero and negative down.
- **5.2** `Vertical` bars rise from a bottom category axis against a left value axis;
  `Horizontal` bars grow from a left category axis against a bottom one. Bars past a fixed end
  are cut at the plot's edge.
- **5.3** The table has the categories (headed by `category_label`, `Category` by default) and a
  column per series, hidden ones included, blank for values that are not finite.

## RC-CHART-6 Line chart

- **6.1** Points are `(x, y)` with x a number or a `Date`; the first point decides which axis.
  Dates make a calendar axis: ticks at the smallest of day, week (from Sunday), month, quarter or
  year whose boundaries inside number one to about one per 80 px (at most 8), else every n years
  or every k-th tick; labels `Mar 5`, `Apr 2026`, `2026`. Names and tables write dates as `Mar 5,
  2026`.
- **6.2** Each shown series draws a 2 px line through its points in x order and a 3 px point on
  each finite value (canvas fill, 2 px series stroke, filled while active); the neutral tone is
  dashed 4 4. `LineVariant::Area` also fills under each line at 15 %, toward zero or the edge
  nearest it.
- **6.3** A y that is not finite is missing: it breaks the line, takes no name, focus or place in
  the summary, unless `connects_missing(true)` draws across it.
- **6.4** The table has a row per distinct x of any series in x order, each series' first value
  there or a blank.
- **6.5** A run longer than twice the plot's width in pixels keeps only each pixel column's first,
  lowest, highest and last value; `downsample(bool)` forces it on or off.

## RC-CHART-7 Donut chart

- **7.1** Each shown segment with a finite, positive value is a slice clockwise from the top
  around a hole of 60 % of the radius, with a 1 px canvas stroke, 80 % while active, and the
  total in the middle (`<total> total`, `--ref-font-size-md`, strong). The drawing is 160 px
  (`diameter`). Slices are named `<label>: <value>, <share>` and their tooltip reads `<value>
  (<share>)`; the summary reads `Total <total>, largest <label> at <share>`.
- **7.2** The table lists every segment under `Category`, `Value` and `Share`.

## RC-CHART-8 Accessibility

- **8.1** The chart is a figure named by its title and described by its summary.
- **8.2** Axes, lines, areas, references and the donut's total add nothing to the accessibility
  tree.

## RC-CHART-9 References

- **9.1** `Reference::line(id, label, value)` draws a 1.5 px line dashed 6 4, and
  `Reference::band(id, label, from, to)` a 12 % band, across the plot in the text color or its
  tone's, with its label in `--ref-font-size-xs` medium at the end of a horizontal one or the
  top of a vertical one. Bar and line charts take `reference` along the value axis; a line chart
  also takes `x_reference` along its x axis (numbers or dates). A line beyond the axis or a value
  the axis cannot read draws nothing; a band is cut to the plot. References never stretch the
  axis.
- **9.2** References take no focus or pointer; the summary lists them (`Target: 40`, `Normal: 10
  to 20`).

## RC-CHART-10 Scatter chart

- **10.1** `ScatterChart` draws each shown series' observations as 4 px points (60 % fill, 1 px
  stroke, full while active) on two linear axes over nice extents (one value widens a tenth
  either side, or 1 for zero), or `x_range` and `y_range`. An observation with a coordinate that
  is not finite draws nothing.
- **10.2** Observations are named `<series>, <label>: <x name> <x>, <y name> <y>` (no label part
  without one); `x_label` and `y_label` name the axes (`x`, `y`). The keys move within a series
  in x then y order. The table lists every observation under `Point`, `Series` and the axis
  names; the summary describes the shown y values.

## RC-CHART-11 Calendar heatmap

- **11.1** `CalendarHeatmap` draws every day from `start` to `end` (by default the first and last
  given) as a square, a week per column from `first_day_of_week` (Sunday by default) and a
  weekday per row, 2 px apart. Squares are 14 px (`cell_size`) and shrink to fit the width, down
  to 8. Month names label each month's first column (when the next is at least 3 columns away)
  and weekday names every other row, in muted `--ref-font-size-sm`.
- **11.2** A value's level runs from 0 (at or below `min_value`, zero or the lowest value) to
  `levels` (4) (at or above `max_value`, the highest value), each level an equal step; its square
  is `--ref-category-0` mixed into the canvas at level / levels. A day given without a finite
  value is missing (dashed 2 2); a day not given is absent (faded to the disabled opacity).
  Squares have a 1 px border, the text color while active and a 2 px focus stroke. A list named
  `Scale` names each level (`0 or less`, `0 to 5`, `15 or more`), then `Not recorded` and `No
  data` when such days draw; `show_scale(false)` hides it.
- **11.3** Days are named `<date>: <value>` (`Not recorded`, `No data`). One tab stop; up and down
  move a day, left and right a week, Home and End to the first and last of that weekday. The
  summary reads `<n> days, <m> values, from <low> to <high>`; the table lists every given day
  under `Date` and `Value`.

## RC-CHART-12 Sparkline

- **12.1** `Sparkline` draws `values` in an 80×24 box (`size`) as a 1.5 px `--ref-accent` line
  through each run of finite values, with `SparklineVariant::Area` filling 15 % toward zero (or
  the edge nearest it). A finite value with no finite neighbour is a 1.5 px dot; a value that is
  not finite leaves a gap.
- **12.2** Values are spaced evenly inside a 3 px inset, from `min_value` (the lowest) at the
  bottom to `max_value` (the highest) at the top; equal values sit on the middle line, a single
  value at the centre.
- **12.3** `markers` draws 2 px points with a 1 px canvas stroke: `Min` at the first lowest value
  in the danger color, `Max` at the first highest in success, `Last` at the last finite value in
  the accent.

## RC-CHART-13 Sparkline accessibility

- **13.1** The sparkline is an image named by its `label`, taking no tab stop.
- **13.2** It is described by `Low <low>, high <high>, last <last>`, or `No data`.

## Not ported yet

The numeric viewport, the linked line chart and the event chart; value formatters and custom
tooltips; date-times (dates are whole days); locales other than English; right-to-left mirroring;
in-plot legend placements.
