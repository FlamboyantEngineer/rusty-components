# Board

Reference: ui-components `specs/BOARD.md`, `labs/reference/board.css`.

`Board` lays cards out in columns, optionally split into lanes. Columns count their cards against
a limit, columns and lanes collapse, cells add cards, and cards and columns move by pointer drag
and drop and by keyboard. The board reports each press (`BoardResponse::action`), card move
(`moved`), column move (`column_moved`) and add (`add_card`); the owner applies them, for
instance with `apply_board_move` and `apply_column_move`. Items are any type: the board reads
them only through its accessors (`key`, `column_of`, `lane_of`, `text`) and the card closure.

Not ported: virtualized cells (egui lays out every card; a host bounds the board's height), the
keyboard drag started with Enter on a handle (Alt with the arrows moves instead), typeahead,
persisted collapse state, controlled collapse state, text controls in cards keeping the move
chords, and right-to-left mirroring.

## RC-BOARD-1 Layout

- **1.1** The board is a group named by its label: a row of column headers, then a row of cells,
  one per column, `column_width` (264 px by default, also for a width that is not finite and above 0) wide and 8 px apart, in a horizontal scroll area when they need more room
  than the container has. Each cell is a grid named by its column's title, holding a row per card
  of the cell in the items' order, named by the card's `text` (its key by default), its content
  drawn by the card closure (given the item and whether its column is collapsed). Cards are raised
  surfaces with a 1 px border (strong while hovered), 8 px padding, 10 px apart; a cell is at least
  96 px tall and the cells of a row share the tallest's height. Enter, Space or a press on a card
  reports its key.
- **1.2** Each column header shows its card count across lanes in a pill, or `3/5` against its
  `limit`, read as `3 cards`, `3 cards, limit 5` or `6 cards, over the limit of 5`. A header over
  its limit has a warning border, a warning wash and a warning count.
- **1.3** With `lanes`, each lane is a group named by its title: a header (at most 400 px wide, a
  bottom border) with a collapse toggle, its icon, its title and, at the end, its count across
  columns, then
  its cells, each grid named `{column}, {lane}`. `lane_of` places each card; cards whose lane or
  column is not on the board are left out.
- **1.4** Each column and lane header holds an expand toggle named `Collapse {title}` or `Expand
  {title}`; columns in `default_collapsed_columns` and lanes in `default_collapsed_lanes` start
  collapsed. A collapsed column is 44 px wide: its header shows only its toggle (drawn with the
  column's icon when it has one, its tooltip and accessible description the title and count), and
  its cells keep their cards, drawn narrow with the handle above the content, still focusable,
  pressed and moved, without an add button or empty state. A collapsed lane hides its cells. The
  toggle keeps the focus as its column collapses and opens. `collapsed_changed` reports a change.
- **1.5** An open cell without cards shows a small empty state reading `empty_text`, `No cards` by
  default; it still takes dropped cards.
- **1.6** With `add_card`, every open cell ends with a ghost `Add card` button that reports the
  cell's column and lane.
- **1.9** `column_actions` draws controls at the end of each open column header, after the title
  and count.
- **1.10** A column or lane `icon` is drawn muted between the toggle and the title.

## RC-BOARD-2 Card moves

- **2.1** Cards sort into cells by their column (and lane), keeping their order in the items.
- **2.2** With `reorder`, each card starts with a drag handle named `Drag {text}`, and a pointer
  drag of the card (or only of its handle with `drag_from_handle`) that travels 4 px moves it: the
  card fades, and the spot it would land on in the cell under the pointer shows as a 2 px accent
  line beside a card, or an accent outline on an empty cell. The release reports one move: the
  card lands in that cell's column and lane, before or after the target card, or with no target in
  an empty cell. A drop that leaves the card where it is reports nothing; Escape abandons the drag.
  A drop is no press.
- **2.3** With `reorder`, Alt+Up and Alt+Down on a card move it past its neighbour in the cell, and
  Alt+Left and Alt+Right to the same place in the neighbouring column of its lane (its end when that
  cell holds fewer cards). At either end the chord moves nothing. Focus stays on the moved card.
- **2.4** `apply_board_move(items, move, key, place)` returns the items after a move: the moved
  item, given its new cell by `place`, lands before or after its target, or at the end without one;
  an unknown card leaves the items as they were. `apply_column_move(columns, move)` returns the
  columns after a column move.

## RC-BOARD-3 Column moves

- **3.1** With `column_moves`, each open column header starts with a drag handle named `Move column
  {title}`; dragging it onto another header moves the column into that header's slot, reported as
  `after` the target when it comes from the start side and `before` otherwise. The dragged header
  fades and the target shows a 3 px accent bar on the side the column lands.
- **3.2** Alt+Left and Alt+Right on a column's handle move the column one place, keeping focus on
  its handle, or on the toggle of a collapsed column; at either end they do nothing.

## RC-BOARD-4 Accessibility

- **4.1** The board is a group, each lane a group named by its title, and each cell a grid named by
  its column's title (and its lane's). Counts are read as text. Each cell is one tab stop, the card
  last focused there (its first card at first): Up and Down move between its cards, Home and End to
  its first and last; a card pressed, or focused by assistive
  technology, takes focus and becomes the tab stop, and a card dropped by pointer takes focus where
  it lands. When the focused card leaves the board, the card that took its place in the cell takes
  focus, else the cell's last.
