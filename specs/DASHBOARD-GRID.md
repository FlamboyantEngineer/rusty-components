# Dashboard Grid

Reference: ui-components `specs/DASHBOARD-GRID.md`, `labs/reference/dashboard-grid.css`.

`DashboardGrid` lays tiles out on a grid of whole columns and rows, each placed by plain
`DashboardItem { id, x, y, w, h }` data. The owner keeps the layout and passes it by `&mut`; a
move, resize or removal writes the whole new layout back and reports
`DashboardGridResponse::changed`. In edit mode each tile shows a move handle and a resize handle
that work by pointer drag and by the arrow keys; a tile moved or grown onto others pushes them
down. A narrow grid reflows its tiles onto fewer columns. The layout rules are public functions:
`normalize_dashboard_layout`, `place_dashboard_tiles`, `place_dashboard_item`,
`reflow_dashboard_layout` and `fit_columns`.

Not ported: `persistKey` (the layout is plain data an owner stores; with the `persistence`
feature `DashboardItem` is serde-ready), right-to-left mirroring, pointer cancellation (egui has no
`pointercancel`), second-pointer gestures, and `onItemsChange` as a separate callback (`removed` reports the tile instead, and the
tile menu's Remove is always offered while editable).

## RC-DASHBOARD-GRID-1 Grid

- **1.1** The grid is a group named by its label, `columns` equal columns (12 by default) 12 px
  apart and as many rows of `row_height` points (80 by default, also for a height that is not
  finite and above 0), 12 px apart, as the lowest tile
  reaches; without tiles it takes no height, or two rows while it is edited with a `space_menu`, so
  the menu can open. Each tile is a group named by its `DashboardTile` label (its id by default),
  placed on
  the columns and rows of its item, drawn as a surface with the token radius, its content drawn by
  the content closure inside a child UI clipped to the tile. Tiles come in reading order (by row,
  then column).
- **1.2** With `items`, the layout only places the tiles `items` names: a placed tile it does not
  name is left out, and a named tile without a place takes its `fallback` place (else the whole
  width, two rows high) below the last row of the settled placed tiles. The grid shows the layout
  normalised: each tile at least one cell and kept inside the columns, starting no lower than row
  10,000 and spanning at most 10,000 rows, the first of repeated ids
  kept, and overlapping tiles settled in reading order, each moving down just below a tile settled
  before it.

## RC-DASHBOARD-GRID-2 Editing

- **2.1** With `editing`, each tile has a dashed 1 px `border-strong` outline 2 px outside it, a
  move button (the grip glyph, 32 by 20 px, at the middle of the top edge) before its content in
  focus order and a resize button (the diagonal arrows glyph, 24 by 24 px, 4 px in from the bottom
  end corner) after it, laid over the content as ghost buttons in the muted color (text while
  hovered) with a focus ring. Leaving edit mode or reflowing drops an unfinished pointer move or
  resize and reports no change.
- **2.2** Dragging the move handle moves its tile by whole cells, to the cell nearest the pointer's
  travel (a column step being the grid's width plus a gap divided by the columns, a row step the
  row height plus a gap), previewing where every tile would go while the drag lasts (the tile
  raised with a shadow at 0.92 opacity) and committing on release; Escape abandons it, as it does
  a resize. Each plain arrow key on a
  focused move handle moves the tile one cell. Arrows with any modifier change nothing; a move that
  leaves every tile where it was reports no change and announces nothing.
- **2.3** The resize handle changes its tile's span from its bottom end corner in the same way
  (Right and Down grow it, Left and Up shrink it), never below the tile's `min_columns` and
  `min_rows` (1 by default) nor past the last column. A tile stored smaller than that keeps its
  span until it is grown.
- **2.4** A tile moved or resized stays where it is put, kept inside the columns, and every tile it
  then overlaps moves down just below it, pushing the tiles below in turn.
- **2.5** After a change, the grid's announcer reads `Visitors moved to column 2, row 1` or
  `Visitors resized to 6 columns by 3 rows`.
- **2.6** A keyboard move or resize keeps focus on its handle.
- **2.7** A pointer gesture belongs to the layout its tile had when it started: when the owner
  changes the layout meanwhile, the preview follows the current layout, and when the gesture's own
  tile was removed or its cells changed the gesture is cancelled for the rest of that press.
- **2.8** A tile lifts (its shadow and 92% opacity) as a move or resize starts and settles
  as it ends, over `--ref-duration` ([MOTION](MOTION.md)).

## RC-DASHBOARD-GRID-3 Responsive columns

- **3.1** With `min_column_width`, a grid whose width holds fewer than `columns` columns of that
  width (with the gaps between them) shows as many as fit, at least one, and reports `reflowed`:
  each tile's column and span scale in proportion (at least one column) and the tiles settle in
  reading order, which is also their focus order. A reflowed grid is read only: no handles, no
  changes.

## RC-DASHBOARD-GRID-5 Context menus

- **5.1** With `tile_menu`, a secondary click on a tile or Shift+F10 (or the Menu key) with focus
  inside it opens its menu, named `Visitors actions`: the built-in `Move`, `Resize` and `Remove` (`Move Visitors`), shown
  only while editable, with icons from `tile_menu_icons`, and the owner's entries, in the given
  order. Move and Resize focus the tile's handle; Remove commits the layout without the tile,
  reports it in `removed` and announces `Visitors removed`. Every chosen entry is reported in
  `tile_action` with the tile's layout item. Controls inside a tile keep their own menus.
- **5.2** With `space_menu`, a secondary click on the grid outside every tile opens those entries in
  a menu named `Empty space actions`,
  and the chosen one is reported in `space_action` with the cell the menu opened on (`x` and `y`
  from 0, the column kept inside the shown columns).
