# Legend

No component of ui-components does this alone: marks and spacing are those of the chart legend
(`labs/reference/chart.css`), whose entries are toggles of series. A continuous color ramp is a
`ColorLegend` (CHART.md).

## RC-LEGEND-1 Contract

- **1.1** `Legend::new(items)` is a `List`, named by `name`, of `ListItem`s, each named by its
  text and its value. An item has a mark, its text in the small type and an optional value: strong,
  or muted with `muted_value(true)` for words in place of one. The mark is a glyph in the text color
  or its own (`glyph`, `colored_glyph`), a dot, a square or a line of a color, or none. The color is
  never the only sign: the text says what it stands for.
- **1.2** In rows, the default, the marks stand centered in one column, the texts start on one line
  and the values end on one. A long text wraps in the room the widest value leaves, its mark level
  with its first line, so the rows stay inside the width they are given. Rows are as wide as they
  need, or with `full_width(true)` as wide as the room.
- **1.3** `layout(LegendLayout::Line)` puts the items side by side, 12 points apart.
  `LineWithin(width)` does so where that takes at most `width`, closing the gaps to as little as
  6 points first, else it takes rows: with
  `ViewOverlay::free_width` a note over a view stays beside the controls on its edge as long as
  it can.
- **1.4** The legend's response is that of the whole list: `interact(Sense::click())` on it takes a
  press or a context menu anywhere over it.
