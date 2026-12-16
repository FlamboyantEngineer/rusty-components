# Layout primitives

Reference: ui-components `specs/LAYOUT.md`, `TOOLBAR-ROW.md`, `labs/reference/layout.css`,
`labs/reference/toolbar-row.css`. `View`, `Page`, `FlexRow`, `InlineField`, `AspectRatio` and the
transparent wrappers are not ported: an egui `Ui` already gives what they add to the DOM.

## RC-LAYOUT-1 Stacks, clusters and grids

- **1.1** `Space` is the closed spacing scale `none`, `3xs`, `2xs`, `xs`, `sm`, `md`, `lg`, `xl`,
  `2xl`, `3xl`: 0, 1, 2, 4, 6, 8, 10, 12, 16 and 24 px. Layouts take it for their gap (`space`)
  and their padding (`gutter`).
- **1.2** `Stack` lays its children in a column `space` apart (`2xl` by default), stretched to the
  column's width unless aligned to the centre or the end.
- **1.3** `Cluster` lays its children in a row `space` apart (`md` by default), centred on the
  control height, wrapping onto new rows unless `wrap(false)`.
- **1.4** `Grid` lays cells in equal columns `space` apart (`2xl` by default), row by row:
  `Columns::Count(n)` makes `n` columns; `Columns::Fit(min)` as many columns at least `min` wide
  as fit, down to one. A cell may span several columns; a span past the row's end starts a new
  row, and a row is as tall as its tallest cell. Cells keep their order.

## RC-LAYOUT-2 Rows of controls

- **2.1** `ToolbarRow` lines up controls in a row centred on the control height, `space` apart
  (`md` by default): leading groups from the start, a trailing group against the end in reading
  order, and 1 px vertical separators at least 16 px tall between groups. `surface(true)` draws
  it on `--ref-surface` with a border, `--ref-radius` and 4 px by 8 px padding. The trailing
  group's width is measured as it draws, so a group that changes width settles on the next
  frame.
- **2.2** `StatusBar` is the same row along the bottom of a view: always on the surface, spaced
  `xs`, in `--ref-muted` small text.
- **2.3** A `ToolbarRow`'s leading controls that do not fit before the trailing group wrap onto
  more rows, `space` apart both ways, as ui-components' default `overflow="wrap"` does; the
  trailing group stays at the end of the first row. A `StatusBar` keeps one row.
