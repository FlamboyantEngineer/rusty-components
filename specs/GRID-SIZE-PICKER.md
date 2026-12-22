# Grid size picker

Reference: ui-components `specs/GRID-SIZE-PICKER.md`, `labs/reference/grid-size-picker.css`.

Not ported: right-to-left mirroring of Left and Right.

## RC-GRID-SIZE-PICKER-1 Contract

- **1.1** `GridSizePicker::new()` draws a grid (role `Grid`, named "Table size" unless `label`
  says otherwise) of 18 pixel cells 3 apart, each named by its size ("3 rows by 4 columns"), and
  a muted readout of the previewed size ("3 × 4") under it.
- **1.2** The grid shows one row and column past the preview (and the focused cell), at least
  `min` (5 by 5) and at most `max` (10 by 10); bounds are 1 to 100. Cells up to the preview are
  drawn in the accent tint with an accent border.
- **1.3** Hovering a cell previews its size; a press chooses it (`selected`). `enabled(false)`
  dims the grid and ignores presses and keys; `auto_focus` focuses the first cell when
  the picker comes to show. A picker shown again after it was away starts at 1 by 1.

## RC-GRID-SIZE-PICKER-2 Keyboard

- **2.1** One cell is a Tab stop. The arrow keys move focus and the preview from the focused cell,
  within the bounds; Home and End reach the row's ends and, with Ctrl or Cmd, the grid's corners.
  Enter or Space chooses the focused cell. Bounds that shrink clamp the preview and the focused
  cell.
