# Prose table, segmented bar, pagination, load more

## RC-PROSE-TABLE-1 Contract

- **1.1** `ProseTable` is a `Table` of `Row`s: one row of `ColumnHeader` headings, then a row of
  `Cell`s per body row, each named by its text. The table takes no focus or keys.
- **1.2** A row with fewer cells than headings is padded with empty cells.
- **1.3** The table is named by its caption, or else by `name`, which draws nothing (as
  `aria-label` does).
- **1.4** Columns share the width as an automatic table layout does: each gets its unwrapped
  width and the rest of the width in proportion; when the width is short, cells wrap down to
  their longest word. Cells are padded 4 by 8 px under 1 px borders shared between neighbours,
  their text on `line-height: 1.5` lines (RC-THEME-3.2); headings take the surface fill and the
  strong weight.
- **1.5** The outer borders lie inside the table's width and height, so a frame that clips at
  the table's edge (a Markdown table's scroll area) shows all four.
- **1.6** The column widths and row heights are worked out once and kept while the cells, the
  fonts and the width stay the same. A table of more than 1,000 cells draws, and hands to
  assistive technology, only the rows and columns in view, the cell that holds focus and the
  nearest cells with links before and after it and the view, so Tab goes on from link to link. In
  a table of fewer cells every link is there.

## RC-PROSE-TABLE-2 Parts

- **2.1** `caption` draws muted over the table, 4 px above it, and names it.
- **2.2** `footer` rows follow the body in the strong weight under a 2 px top border.
- **2.3** A column marked `row_header` makes its body and footer cells `RowHeader`s, drawn strong
  without the heading fill.
- **2.4** A column's `align` (start, center, end) aligns its heading and every cell.
- **2.5** `sticky_header` keeps the heading row at the top of the enclosing scroll area while
  the table passes under it; the sticky table drops its top margin.
- **2.6** `ProseRow::current` marks the row `aria-current`.

## RC-SEGMENTED-BAR-1 Segmented bar

- **1.2** Each segment takes its share of the whole: `total` when larger than the sum, else the
  sum. Values that are not finite and positive count as 0; a segment with no share draws nothing
  but keeps its legend entry; an empty whole draws an empty track. A sum past the float range
  keeps the finite amounts' proportions. Segments after the first draw a separator inside their
  start, at most a third of their width.
- **1.3** Segments fill with their tone (`--ref-tone-fill`), neutral with the strong border. A
  track's segment, a ring's arc and the legend's swatch of one segment have the same color.
- **1.4** The legend lists a swatch, the label, the count as 1.2 counts it (strong) and the share as a percentage
  with at most one decimal (muted). `show_legend` draws it; otherwise only assistive technology
  reads it.
- **1.5** The total reads "N total" and describes the group; `show_total(false)` hides it; `format` formats counts and
  the total.
- **1.6** `BarSize` `Sm` to `Xxxl` draws 4 to 24 px tracks and 16 to 96 px rings; `Xl` and up
  draw the label, total and legend larger, `Xxxl`'s label larger still.

## RC-SEGMENTED-BAR-2 Accessibility

- **2.1** The bar is a `Group` named by its label, holding a `List` with a `ListItem` per segment
  named "label count share"; the drawing is decorative.
- **2.2** It takes no focus and handles no input.

## RC-SEGMENTED-BAR-3 Shapes

- **3.1** `Donut` and `Pie` draw the shares as arcs from twelve o'clock clockwise (a 32-unit
  ring of radius 13 and stroke 4, or radius 8 and stroke 16, scaled to the size), with the label,
  total and legend after the ring.

## RC-SEGMENTED-BAR-4 Entry sweep

- **4.1** `animated` fills the segments once, the first time the bar is drawn on screen, as one
  sweep over half the loop duration eased with `cubic-bezier(0.65, 0, 0.35, 1)`; each segment
  fills the part of the sweep between its start and end. Labels, totals and the list hold their
  final values throughout.

## RC-PAGINATION-1 Pages

- **1.1** `Pagination` is a `Navigation` named by `label` ("Pagination"), holding "Previous page"
  and "Next page" icon buttons around a ghost button per listed page, showing the number and
  named "Page n".
- **1.2** The page is clamped to 1 to `page_count`, and `page_count` below 1 counts as 1. The
  current page is drawn with the selection fill and marked
  `aria-current="page"`.
- **1.3** Pressing a page, previous or next sets the page and marks the response changed;
  pressing the current page does nothing. Previous is disabled on the first page and next on the
  last, and both stay focusable. Each button keeps its own id (a page's is its number), so focus stays on the
  pressed page when the listed pages change.
- **1.4** Up to seven pages are all listed; past that the first and last pages, the current page
  with one on each side, and a muted gap (no node) where pages are skipped; a gap that would
  stand for one page shows it instead, so seven entries show.
- **1.5** `enabled(false)` disables every button.
- **1.6** In a column narrower than its buttons the pagination wraps, its lines 2 px apart
  (`.ui-pagination__list { flex-wrap: wrap }`).

## RC-LOAD-MORE-1 Load more

- **1.1** `LoadMore` is a secondary small button whose press sets `LoadMoreResponse::load`.
- **1.2** Its text is the label ("Load more"), then "(N remaining)" when `remaining` is given,
  zero included.
- **1.3** `item_label` adds the collection's name to the accessible name.
- **1.4** `pending` keeps the button and its text, shows the spinner and refuses presses.
- **1.5** `enabled(false)` disables it.
- **1.7** With `auto_load`, the control also loads when it comes into reach, and again after an
  idle frame when the previous page moved it while it stays in reach; a page that moved nothing
  stops the run until the control leaves reach or is pressed.
- **1.8** `scroll_offset` widens reach by that many heights of the visible area below it.
