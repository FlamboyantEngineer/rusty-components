# Relation Matrix

Reference: ui-components `specs/RELATION-MATRIX.md`, `labs/reference/relation-matrix.css`.

`RelationMatrix` shows how two sets of items relate: the row items down the start, the column
items across the top, and a mark in each cell whose row and column items are related, drawn by
the relation's kind. Each header counts its relations, so rows and columns without any stand out.
The reader moves between cells with the keyboard; the matrix reports cell actions, relation
changes from the cell menu and header actions as plain data, and the owner applies them
(`toggle_relation`, `set_relation`). Only the cells in view draw, on both axes.

Not ported: right-to-left mirroring, menu icons (`menuIcons`; the cell menu shows the kind by its
check alone), menu names, the `virtualized` switch (the matrix always windows), and a measured
row height (rows are `row_height` tall).

## RC-RELATION-MATRIX-1 Layout

- **1.1** The matrix is a grid named by its label, in a bordered canvas frame at most 384 points
  tall that scrolls both ways, wherever on a page that scrolls it starts. A header row (144 points tall, or 52 with truncated labels) starts
  with a 256 point corner header reading `rows_label` (`Items` by default) and holds a column
  header per column; each body row starts with a 256 point row header, then a cell per column
  (`column_width`, 32 by default, by `row_height`, 32 by default; a size that is not finite and above 0
  changes neither). The header row stays pinned to
  the top and the corner and row headers to the start while the body scrolls under them; headers
  are surfaces with 1 px borders.
- **1.2** Each header shows its relation count as digits (extra-small, muted) and is read with the
  count as text (`No relations`, `1 relation`, `3 relations`). A row or column without relations
  is drawn in danger color and strong weight; an uncovered column header also gets a 3 px danger
  bar along its bottom. Relations are indexed by cell: the first relation of a cell counts, and
  relations whose row or column is not on the matrix are left out.
- **1.3** A related cell holds a 20 point round mark filled with its kind's tone (neutral by
  default) and its glyph (a check by default), and is read by its kind's label, or `Related` for a
  relation without a known kind. A body cell is named by its row and column labels.
- **1.4** Rotated column labels (the default) read upwards, cut at 112 points; truncated labels
  are cut to the column's width. A cut label shows whole in a tooltip while its header is hovered
  or focused.

## RC-RELATION-MATRIX-2 Interaction

- **2.1** The grid has one tab stop, on its focused cell (the first body cell at first,
  also when the items load later; a press on a cell focuses it). The plain
  arrows move it one cell through the body cells, the row headers and the header row; Page Up and
  Page Down by the rows the view shows; Home and End to the row header or the last cell of its
  row, and with Command (Control) to the corner header or the last cell of the last row. Arrows
  with other modifiers do nothing. The moved-to cell takes focus and scrolls into view clear of
  the pinned headers. A cell pressed becomes the focused cell. While focus is in the grid, the
  focused cell's row header and column header are drawn selected, a crosshair.
- **2.2** With `cell_actions`, a press on a body cell, or Enter or Space while it has focus,
  reports `cell_action` with its row and column ids and the relation it holds, and hovered cells
  are drawn hovered. The matrix never changes its relations itself; `toggle_relation` returns the
  relations with that cell's relation removed, or added with a kind when it had none.
- **2.3** The focused cell belongs to its items: when rows or columns reorder, it and its focus
  follow them. When its row or column item goes away, the cell now at its place takes the tab
  stop (the last one when the axis got shorter, the header when it is empty), and takes focus when
  the cell that went held it.
- **2.4** With `relation_menu`, a secondary click on a body cell (which focuses it), or Shift+F10
  or the Menu key on the focused cell, opens a menu of one check item per kind (checked for the
  cell's kind; without kinds one `Related` item), a separator and `Remove relation` (unavailable
  on an empty cell). Choosing a kind reports `relation_change` with the relation the cell should
  hold; choosing the checked kind again, or Remove relation, reports `None`. `set_relation`
  applies it.
- **2.5** With `axis_menu`, row and column headers open a menu of the chosen groups: `Move up` and
  `Move down` (`Move left` and `Move right` on columns, unavailable past either end),
  `Insert above` and `Insert below` (`Insert left` and `Insert right`), and `Remove <label>`,
  reported in `axis_action` with the axis, the item's id and the operation. The owner applies it
  and drops a removed item's relations.

## RC-RELATION-MATRIX-3 Large matrices

- **3.1** Only the rows and columns in view, two more on each side, and the focused cell's row and
  column draw; the scroll area keeps the size of the whole matrix. Cells keep their row and column
  indices in the whole matrix in the accessibility tree.

## RC-RELATION-MATRIX-4 Accessibility

- **4.1** The matrix is a grid with row and column counts; the corner and column headers are
  column headers, the row headers row headers and the body cells cells, each with its row and
  column index, and counts and marks are read as text.
