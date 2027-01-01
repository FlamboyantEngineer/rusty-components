# Chart

Reference: ui-components `specs/CHART.md`, `specs/SCALES.md`, `labs/reference/chart.css`.

`BarChart`, `LineChart`, `DonutChart`, `ScatterChart`, `CalendarHeatmap`, `EventChart` and
`LinkedLineChart` draw complete charts in a shared frame; `Sparkline` draws a word-sized line. Strings are English, as ui-components'
`en` locale writes them. Every chart takes an id salt that keys its state (hidden series, the
view, the keyboard's value) and returns a `ChartResponse`.

## RC-CHART-1 Frame

- **1.1** A chart draws a header with its title (`--ref-font-size`, strong) and the view toggle at
  the end, both centred in a row as tall as the taller (a line of body text, or the toggle); then
  its summary when shown; then, in the chart view, its legend and its drawing, 8 px apart. Text
  lines are `line-height: 1.5` tall (RC-THEME-3.2). An empty title draws none.
- **1.2** The summary describes the chart's figure (its accessibility description). It is hidden
  unless `show_summary(true)`, which draws it in muted `--ref-font-size-md` text. `summary(text)`
  replaces the generated one.
- **1.3** The view toggle is a toggle button named `Show as table` with the table glyph, 2×8
  padding around a line of small text, a 1 px `--ref-border` border and `--ref-radius`; pressed
  it is `--ref-selected`, hovered `--ref-hover`. Pressing it switches between the drawing and a
  table of the values: a `ProseTable` in body text named by the chart's title, as wide as the
  frame, each row headed by its first cell, its outer borders inside the table so the frame
  never clips them (RC-PROSE-TABLE). `default_table_view(true)` starts in the table. The
  response reports `table_view` and `view_changed`.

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
- **2.4** A line chart's legend draws each swatch as an 18×2 px line, dashed for a neutral series
  (a hidden one solid). Hovering or focusing the item of a shown series, or showing a hidden one
  again, highlights it: the line chart draws that series' line and points over the others, in
  its own color and keeping the keyboard's order.

## RC-CHART-3 Axes

- **3.1** Axes are a 1 px `--ref-border-strong` line with ticks 4 px outward and labels 8 px
  outward in muted `--ref-font-size-xs`: centred under a bottom axis (hanging from 8 px below
  it), end-aligned beside a left one (centred on the tick's em box). They are not in the
  accessibility tree.
- **3.2** The value axis draws `--ref-border` grid lines from the axis across the plot at every
  tick, dashed 2 3 (both axes of a scatter chart), under the axis line.
- **3.3** Value axes run over a nice domain (steps of 1, 2 or 5 times a power of ten) that holds
  zero and every drawn value, about one tick per 40 px up or 80 px across, labelled with the
  step's decimals however many (past 100, with 15 significant digits and a power of ten), so values
  far below one still spread over the plot. `min_value` and `max_value` fix an end; the other stays nice. A bound
  that is not a finite number fixes nothing, here and in every chart that takes bounds.
- **3.4** An axis draws at most about 500 ticks. One whose ends lie so close together, for the size
  of its values, that a step would not change them draws a single tick at its low end, written as
  any number is (4.2). The steps of a date axis in years grow with its length: 1, 2, 5, 10,
  20, 25, 50 and so on by tens.

## RC-CHART-4 Drawn values

- **4.1** Series take `--ref-category-0` to `-7` by their position among all series (which does
  not change when others hide), the ninth and later cycling those eight, their tone's color when they have one, `--ref-border-strong` for
  the neutral tone.
- **4.2** Each drawn value is an image named `<series>, <place>: <value>` (`Apples, Q1: 42`);
  values are written with thousands separators and at most three decimals, a half rounding away
  from zero by the digits a reader sees (`1.0005` is `1.001`), as in every widget that writes
  numbers or percentages. A value below one keeps three figures (`0.0015`), and every value as many
  decimals as three figures of the distance from the chart's lowest value to its highest, hidden
  series included, need (`1.0001` beside `1.0002`), up to 15 digits in all; so do the summary, the
  tooltips and the table. The x values follow the same rule along their own axis.
- **4.3** The values are one tab stop, on the first value or the last one focused. Left and right
  move along a series (up and down for horizontal bars), up and down move to the previous and next
  shown series' value nearest along the shared axis (the first of equals), Home and End to the
  series' ends. A value that takes focus scrolls into view. Focus stays with a value while it is
  drawn, whatever comes or goes before it: a line's by its x, a bar's by its category, an
  observation's by its label or coordinates, an event's by its id. Keys with modifiers do nothing.
  Clicking a value focuses it without a ring; keyboard focus draws a 3 px `--ref-focus` stroke.
- **4.4** Hovering or focusing a value makes it active (`ChartResponse::active`) and opens a
  tooltip 8 px above it (below without room), drawn as the label tooltip (RC-TOOLTIP) with an
  8×4 px arrow from its edge pointing at the value's centre: its place
  (not for a donut) in regular 85 % text, then an 8 px swatch, the series in medium and, 6 px
  after it, the value in strong, on lines 1.4 tall. Escape closes it until another value is
  active, and goes no further: a dialog around the chart stays open.
- **4.5** Without a `summary`, a bar, line or scatter chart reads `<n> series, <m> values, from
  <low> to <high>`, then `. Marked: ` and its references; a chart with no drawn value shows `No
  data` (muted, centred, 24 px padding) under its legend, so a hidden series can be shown again,
  which is also its summary. The table view stays the table.
- **4.6** Bar and line charts are 240 px tall (`height`) and as wide as the space, in whole pixels;
  the plot leaves the widest left label plus 12 px, 24 below, 8 above and 16 (bar) or 24 (line,
  scatter) to the right. Left labels are measured in the chart's body font and rounded up, as
  ui-components measures them in the frame's font, so the room is wider than the small labels. A
  height, diameter or size that is not a finite number of at least zero, as an endless container's
  available height, leaves the chart's own.

- **4.7** `active` names the value by its series' id and its `index` in the list the host gave: a
  bar's category, a point's place among its series' points, an event's among the chart's events,
  zero for a donut's segment. The index is the host's also when the chart draws the list in
  another order or leaves unreadable values out. A heatmap's is the day's offset from the first
  day drawn.
- **4.8** `ChartResponse::clicked` names, as `active` does, the value the reader chose this frame: the
  one the primary button clicked (pressed and lifted in one place), or the focused one when Enter or
  Space goes down alone, a held key counting once. In a line chart a click anywhere on the plot counts
  for the value drawn nearest to it, since a point is small to aim at; it moves no focus. In the other
  charts a click beside the values reports nothing. The legend, the view toggle, the table and a
  drag never count.

## RC-CHART-5 Bar chart

- **5.1** A band per category (padding 0.2), a bar per finite value of each shown series, filled
  in its color with a 1 px canvas stroke, 80 % while active. `Grouped` (the default) splits the
  band between the shown series with a tenth of it between bars; `Stacked` piles a category's
  values, positive up from zero and negative down. Finite values whose stack would pass the
  largest number still keep their proportions: the chart sums them divided by a power of two and
  labels the value axis in scientific notation with three significant digits, leaving out a tick
  past the largest number.
- **5.2** `Vertical` bars rise from a bottom category axis against a left value axis;
  `Horizontal` bars grow from a left category axis against a bottom one. Bars past a fixed end
  are cut at the plot's edge.
- **5.3** The table has the categories (headed by `category_label`, `Category` by default) and a
  column per series, hidden ones included, blank for values that are not finite.

- **5.4** `distribution` shows how values are spread: ranges of equal width from the lowest to the
  highest value, each a category named from the value at its middle, and one series that counts the
  values in each, the highest value in the last. Values that are not finite are left out; values that
  are all the same make one bar, and no values an empty chart.

## RC-CHART-6 Line chart

- **6.1** Points are `(x, y)` with x a number or a `Date`; the first point decides which axis.
  Dates make a calendar axis: ticks at the smallest of day, week (from Sunday), month, quarter or
  year whose boundaries inside number one to about one per 80 px (at most 8), else every n years
  or every k-th tick; labels `Mar 5`, `Apr 2026`, `2026`. Names and tables write dates as `Mar 5,
  2026`.
- **6.2** Each shown series draws a 2 px line through its points in x order and a 3 px point on
  each finite value (canvas fill, 2 px series stroke centred on its edge, filled while active); the neutral tone is
  dashed 4 4. `LineVariant::Area` also fills under each line at 15 %, toward zero or the edge
  nearest it.
- **6.3** A y that is not finite is missing: it breaks the line, takes no name, focus or place in
  the summary, unless `connects_missing(true)` draws across it.
- **6.4** The table has a row per distinct x of any series in x order (x values a rounding step
  apart, such as `0.3` and `0.1 + 0.2`, are two rows), each series' first value
  there or a blank.
- **6.5** A run longer than twice the plot's width in pixels keeps only each pixel column's first,
  lowest, highest and last value; `downsample(bool)` forces it on or off.
- **6.6** `points(false)` leaves out the resting points of 6.2, for a series too dense to read them.
  The hovered or focused value still shows its point (and ring), and so does a value alone between
  missing ones; names, focus and tooltips do not change.

## RC-CHART-7 Donut chart

- **7.1** Each shown segment with a finite, positive value is a slice clockwise from the top
  around a hole of 60 % of the radius, with a 1 px canvas stroke, 80 % while active, and the
  total in the middle (`<total> total`, `--ref-font-size-md`, strong). The drawing is 160 px
  (`diameter`). Slices are named `<label>: <value>, <share>` and their tooltip reads `<value>
  (<share>)`; the summary reads `Total <total>, largest <label> at <share>`, the first of equally largest. Shares have at
  most one decimal (`12.5%`). Segments whose sum passes every number keep their proportions.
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
  stroke centred on the edge, full while active) on two linear axes over nice extents (one value widens a tenth
  either side, or 1 for zero), or `x_range` and `y_range`. An observation with a coordinate that
  is not finite draws nothing.
- **10.2** Observations are named `<series>, <label>: <x name> <x>, <y name> <y>` (no label part
  without one); `x_label` and `y_label` name the axes (`x`, `y`). The keys move within a series
  in x then y order. The table lists every observation under `Point`, `Series` and the axis
  names; the summary describes the shown y values.

## RC-CHART-11 Calendar heatmap

- **11.1** `CalendarHeatmap` draws every day from `start` to `end` (by default the first and last
  given) as a square, a week per column from `first_day_of_week` (Sunday by default) and a weekday
  per row, 2 px apart. Squares are 14 px (`cell_size`) and shrink to fit the width, down to 8; days
  that still do not fit scroll sideways under the scale. Month names label each month's first column
  (when the next is at least 3 columns away) and weekday names every other row, 4 px from the edge,
  in muted `--ref-font-size-sm`; the days start after the widest weekday name (measured as the axes
  measure, RC-CHART-4.6) plus 12 px and 18 px below the top. `start` and `end`
  together draw any span; one longer than twenty years (7,305 days) draws, and gives assistive
  technology, only the weeks in view, the current day's and the first and last. A bound the host
  leaves out never stretches the drawing over more than twenty years, so a stray placeholder day
  cannot fill it: with one bound it takes the furthest given day within twenty years of it, with
  none the twenty years that hold the most given days, the latest of equals.
- **11.2** A value's level runs from 0 (at or below `min_value`, zero or the lowest value) to
  `levels` (4, at most 100) (at or above `max_value`, the highest value), each level an equal step;
  its square is `--ref-category-0` mixed into the canvas at level / levels. A day given without a
  finite value is missing (dashed 2 2); a day not given is absent (faded to the disabled opacity).
  Squares have square corners and a 1 px `--ref-border` stroke on their edge, the text color while
  active and a 2 px focus stroke. A list named `Scale`, above the days as a legend, names each level
  (`0 or less`, `0 to 5`, `15 or more`), then `Not recorded` and `No data` when such days draw, each
  item a 14 px swatch (a 1 px border inside, `--ref-radius-xs`) and its label in
  `--ref-font-size-sm`, on lines 18 px tall, 4×12 apart and wrapping; `show_scale(false)` hides it.
- **11.3** Days are named `<date>: <value>` (`Not recorded`, `No data`). One tab stop; up and down
  move a day, left and right a week, Home and End to the first and last of that weekday. The
  summary reads `<n> days, <m> values, from <low> to <high>`; the table lists every given day
  from `start` to `end`, drawn or not, under `Date` and `Value`.

## RC-CHART-12 Sparkline

- **12.1** `Sparkline` draws `values` in an 80×24 box (`size`) as a 1.5 px `--ref-accent` line
  through each run of finite values, with `SparklineVariant::Area` filling 15 % toward zero (or
  the edge nearest it). A finite value with no finite neighbour is a 1.5 px dot; a value that is
  not finite leaves a gap.
- **12.2** Values are spaced evenly inside a 3 px inset, from `min_value` (the lowest) at the
  bottom to `max_value` (the highest) at the top; equal values sit on the middle line, a single
  value at the centre. A `min_value` above the `max_value` (or above every value, without one)
  draws upside down, values past the pair held at its edges, and an area fills toward the edge
  nearest zero.
- **12.3** `markers` draws 2 px points with a 1 px canvas stroke: `Min` at the first lowest value
  in the danger color, `Max` at the first highest in success, `Last` at the last finite value in
  the accent.

## RC-CHART-13 Sparkline accessibility

- **13.1** The sparkline is an image named by its `label`, taking no tab stop.
- **13.2** It is described by `Low <low>, high <high>, last <last>`, or `No data`, its values
  written as 4.2 says.

## RC-CHART-14 Numeric viewport

- **14.1** `EventChart` and `LinkedLineChart` show a visible x range over the data's extent (a
  single place widened by a twentieth of itself either side, 1 for zero; halved and doubled on a
  logarithmic axis),
  spaced linearly or, with `x_scale(AxisScale::Log)`, logarithmically (only positive values
  draw; a view inside one decade, holding fewer than two of the log ticks, takes linear ticks). `default_visible_range` sets the first view; `visible_range` lets the host hold it, and
  `ViewResponse` reports the range and whether the reader changed it (a live view that follows its
  stream, 18.2, does not count). `format_x` writes ticks,
  names and tables, which without it are readings as in 15.2; `x_label` names the axis under the
  plot.
- **14.2** The plot is a focusable pane named `<label> plot`. Dragging a zoomed plot pans it,
  Shift+drag zooms to an interval (shaded while it is chosen, and ending at the plot's edge when the
  pointer leaves it, and given up by Escape), Ctrl+wheel or a pinch zooms around the pointer, over a
  cursor, a point or an event as well; one made during a drag is kept, and the drag goes on from the
  zoomed view, along a value axis too. Focused, Left and Right pan a fifth of the view, + (or =) and
  − zoom at its centre by 0.8 and 1.25, Home resets; with Ctrl, Command or Alt held the keys are
  left to the page. Every move works in the displayed scale and stays inside the extent; the plot's
  menu has Reset view. A finger that moves down the plot, an axis or a cursor scrolls the page.
  Zooming in stops at a millionth of the extent, or sooner where the values are too large for its
  ticks to differ; zoomed out to the whole extent, the view shows the whole extent as data is added.

## RC-CHART-15 Linked line chart

- **15.1** Channels (`LinkedChannel`) of `(x, y)` samples, with optional `(lower, upper)` limits,
  share the x axis, its margin, ticks and viewport. Each has its own linear or logarithmic y axis
  (`y_range`, `y_scale`, `unit`, `format_y`; without a `format_y` its ticks take their step's
  decimals, as 3.3), and may draw a dashed reference trace, an
  acceptance band on its own x grid, a dotted baseline, a threshold and fixed labelled points. A
  missing y breaks the line, a missing or reversed limit the envelope. Each pixel column keeps
  its first, lowest, highest and last sample. Stacked plots are 160 tall, each under its name
  and, when it draws more than its trace, toggles for each layer; `channel_height` changes it.
  The table view lists every sample, reference sample and limit.
- **15.2** Cursors (`ChartCursor`) are sliders named `Cursor <name>` whose value reads the
  coordinate and every channel's reading, `≈` marking one interpolated along the plotted
  segment, and which tell their place in the view as a percentage and move as assistive
  technology asks (RC-FOCUS-2.1); a reading across a gap or outside the samples is `No data`. A line
  or a y range that is no number is left out. Without a format of its own
  a reading has up to twelve digits (`1.0001`), and a power of ten below a millionth and from 1e15
  (`2.5E-7`). Without cursors the chart
  has A and B at the ends of the capture, which they follow as it grows until the reader moves, adds
  or deletes one. Drag a cursor, or focus it and press the
  arrows (a hundredth of the view, Shift a tenth) or Home and End (the view's edges); it snaps
  to a sample in view within 8 px. Dragged past the plot's edge, it waits at the edge and follows
  the pointer back. A cursor's name stands at the top of its line, lower where a point's label is
  in the way. Delete removes it unless it is permanent; so does its menu. Markers
  are dotted lines that move the same way. `cursors` and `markers` let the host hold them;
  `LinkedResponse` reports them.
- **15.3** The readings table lists each cursor, marker, fixed x reference (noted `Fixed`) and
  point, a column per channel with its unit, a footer of B − A and peak-to-peak over the visible
  range, and |Δx| in its caption. Columns size from their headings; the outer borders lie inside
  the table, so its scrolling frame never clips them. A row's name is a button
  that selects the row: a cursor or marker draws in the focus color, B − A selects A and B,
  peak-to-peak rings each channel's lowest and highest sample in view. Clicking a point selects
  its row too.
- **15.4** The plot's menu inserts a cursor with the first free alphabetic id (A to Z, then AA),
  places A, B, a marker or a new marker here (a cursor on a sample within 8 px), at the nearest
  sample or at a channel's first minimum, maximum, rising or falling threshold crossing
  (interpolated) or sample outside its band, places A and B at a channel's minimum and maximum,
  zooms between the cursors and resets the view. Placements read the full-resolution samples in
  view; unavailable ones are disabled.
- **15.5** `LinkedLayout::Overlay` draws every channel in one plot, 320 tall, each in its series
  color with its own y axis titled by its unit, the first innermost with the grid, and a legend
  of layer toggles beside the plot; hovering a channel's toggles draws it above the others. Where
  that legend would leave the plot less than half of the width, it stands above the plot, in lines.
- **15.6** With `allows_y_zoom`, Ctrl+wheel over an axis's strip left of the plot zooms that axis
  around the pointer, out no further than its full range and in no further than a millionth of it.
  With `allows_y_pan`, Ctrl+drag there
  moves it; a linear axis's zero snaps within 8 px to the plot's middle or another axis's zero,
  with a dashed guide (Alt drags freely). The strip's menu centres zero, aligns it with another
  axis and resets the axis; the plot's menu resets every axis. `y_ranges` lets the host hold them.
- **15.7** The host decides whether the readings table shows: `show_readings(false)` leaves it
  out, cursors still read every channel. The reader has no toggle for it.
- **15.8** Chart memory that follows a channel (its y range, its y drag, the overlay channel
  drawn in front, a bus's radix, a fitted row range) is keyed by channel id, so channels added
  or removed between frames leave every other channel's state where it was.
- **15.9** Every amplitude y axis's menu, in every layout, has Set range…: a small dialog with
  Minimum and Maximum side by side, prefilled with the visible range to at least four significant
  digits and enough decimals to tell the bounds of a narrow range apart, as far as the fields'
  36 digits hold (one left alone applies unrounded), focus on Minimum with its text selected.
  Enter commits a field and keeps the dialog; Control+Enter (Command+Enter) commits the field and applies, as Apply does. Apply is disabled,
  with the reason, while a bound is missing, the minimum is not below the maximum or a
  logarithmic minimum is not above zero. The range is kept as the axis's y range (15.6).
- **15.10** Channels that name the same `axis` share one y axis, so equal values stand at the same
  height: its full range holds what each of them has, and a zoom, a move or a typed range is the
  range of all. The overlay draws it once, in the text color, where the first of them has its axis.
  The name is the key of its range in `y_ranges`. They need one unit and one `y_scale`.

## RC-CHART-17 State channels and rows

- **17.1** `LinkedChannel::states` takes a list of named states (`ChannelState`: a label, an
  optional tone, `floating` for high impedance) and `(x, state)` samples, each state held until
  the next sample; an index past the list is a gap. Any list works: 0/1, 0/1/Hi-Z, OFF/ON, a
  mode's names.
- **17.2** `StateStyle::Steps` (the default) draws a level per solid state, bottom to top in list
  order, floating states dashed halfway up, edges within one pixel column merged. As its own plot
  the axis ticks name the levels in view. `StateStyle::Segments` draws one band of bus-style
  segments, pointed at each change, floating runs as a dashed middle line. Each state draws in its
  tone's color, else the channel's.
- **17.3** State names are written in their runs where they fit (steps above the level,
  segments centred in the visible part, shortened to the first letter where the whole name does
  not fit); `state_names(false)` leaves them to the readings, where a trace's levels say enough.
  Readings and cursor values write the state's name; B − A and
  peak-to-peak are empty for state channels.
- **17.4** A state channel's last state holds to the newest sample of all channels.
- **17.5** `LinkedLayout::Rows` draws every channel as a compact row (`row_height`, 32 by
  default, 16 at least) of one plot: names in a left column that only grows, a separator
  between rows, one x axis below and the cursor names once above the first row. Rows take
  amplitude and state channels alike; the host adds and removes them between frames.
- **17.6** An amplitude row shows its channel's `y_range` when it fixes one. Otherwise it fits its
  visible samples, padded by a tenth of the span they take on its axis (of their decades on a
  logarithmic one, which only its positive values count for). It draws a small y axis with its first
  and last nice tick, whose labels stay in the row (one taller than the row starts at its top); with
  `allows_y_zoom` and `allows_y_pan` that axis zooms and moves as 15.6 describes.
- **17.7** `LinkedChannel::bus(bits)` decodes a bus: each `(x, BusValue)` sample is a value, one of
  the named marks (a start, an acknowledgement, a stop) or idle. Values draw as segments written in
  hexadecimal (default, `0x` padded to the width), decimal or binary (`0b`, grouped by four), masked
  to the width, and only where the whole value fits; a segment under 2 px wide is a vertical line,
  one for each pixel column however many fall in it; `radix` sets the host's choice and the row's
  axis menu lets the reader change it.
- **17.8** `sampled_on(clock, edge, delay)` marks where a channel is read: a point at each rising,
  falling or both edges of the channel keyed `clock` (where it crosses the middle of its fitted
  range, at the sample for a state channel, whose levels count however it draws, interpolated for an
  amplitude, or at the first sample exactly on the middle), `delay` later on the
  x axis. The chart knows no protocol: a bus mode is an edge and a delay, chosen per channel.
  Points draw on the level the channel holds, none on a floating state or a gap, none while
  they would be closer than 4 px. `sample_mark` sets their shape (`SampleShape`: circle by
  default, square, diamond, triangle, cross, tick) and color (a tone or a host color; by default
  the sampled state's color).

## RC-CHART-18 Live streams

- **18.1** `ChannelStream` holds a channel that grows: `push`, `push_state` and `extend` append
  from any thread, `keep_last` and `keep_span` drop the oldest samples (a push to a full stream
  costs the same however many it keeps), `repaint_on_push`
  wakes the chart, `channel()` hands a snapshot to the chart. Each channel streams at its own
  rate. The fitted y range follows the samples kept: it grows as samples arrive past it and fits
  anew once the samples that reached its edges drop or the stream is cleared.
- **18.2** With `live(span)`, the view follows the newest sample of all channels with the last
  `span` and a pressed Live toggle. A stream younger than `span` fills the window from the left
  before the window scrolls. Panning or zooming away pauses following: the view stays, and slides
  with the oldest sample kept once the stream drops those under it; moving the view
  back to the newest sample or pressing Live follows again, at the zoom the reader chose. While a
  drag holds the view, the view waits for its end.

## RC-CHART-16 Event chart

- **16.1** Events (`ChartEvent`) are points or inclusive intervals; invalid ones (not finite, or
  ending before they start) are left out and the rest sorted by start. They draw on an 80 tall
  track, as dots of radius 5 or bars 10 tall, named `<label>, <start>` or `<label>, <start> –
  <end>`, writing the exact number after a formatted value that differs from it. They share one
  tab stop with Left, Right, Home and End, and show their details on hover or focus. The summary
  counts the events; the table lists Point, Start and End.

## RC-CHART-19 Numeric color legend

- **19.1** `ColorLegend` draws sampled colors at caller positions, bottom to top or
  left to right. Stops and labeled ticks ignore nonfinite positions, clamp to 0–1,
  sort and keep the first at a repeated position. Colors extend to both ends. The
  host can supply lines across the bar and named swatches, including patterns.
- **19.2** The title and optional unit name a read-only image. Its description and
  hover readout list all tick and swatch names. The legend fits the available box,
  truncates long labels and fits the end ticks before any interior ticks. Where the box
  that the host asks for is too low for the title, a ramp of two lines and every swatch, the
  legend is as tall as they need. Only the space that is available limits it.
- **19.3** Fewer than two distinct finite stops or no usable tick labels shows
  “No data”. Invalid size arguments keep the default for that dimension.

## Not ported yet

Linked charts: differential cursor pairs, host measurement rows and highlights, editing positions
and names in the readings table, shared y axes in the overlay (`yAxis`), host plot actions and
keyboard opening of the plot menu (Shift+F10). Charts generally: custom tooltips; date-times
(dates are whole days); locales other than English; right-to-left mirroring; in-plot legend
placements.
