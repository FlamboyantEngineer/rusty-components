# Table

Reference: ui-components `specs/TABLE.md`, `labs/reference/table.css`.

`Table` shows records a reader scans, sorts, searches, selects and acts on: columns are plain data
(`TableColumn`, each reading a `CellValue` from its row), rows are the owner's slice keyed by a
closure, and a `TableState` the owner keeps holds the sort, the search query, the page, the
selection and the widths the reader set. Every change lands in the state and is reported in
`TableResponse`. Custom cells and the trailing row actions are drawn by the closure of
`show_with`; the trailing row by `trailing`.

Ported so far: columns and rows, sorting, the search box, selection and row actions, column widths
and resizing, notices, size, the sticky header, windowed rows, pages, the column layout (hiding,
moving, pinning and groups), column filters, row reordering, nested and detail rows, cell editing,
the summary row, loading more, row groups, CSV, the edit history, pinned rows and reveal. Not ported yet: the layout persisted by key (the owner
keeps `TableState`, serializable with the `persistence` feature), time zones for date filters (days
are read as written), input method composition in the cell editor, the drag preview, the date
grouping's time zone, groups' own value order (`compareValues`), reordering inside groups,
the reveal's frame-by-frame wait for unmounted tables (an egui table draws every pass). Cell ranges, the clipboard, the selection bar, bulk edit and the
export menu are withdrawn in ui-components (the host owns them) and are not ported. Also not ported: locale collation (text orders by folded Unicode code points,
naturally for digits), right-to-left mirroring, measured custom cells (a custom cell is a row tall),
and the reuse of derivations across passes (the rows are searched and sorted each pass).

## RC-TABLE-1 Columns and rows

- **1.1** The table is a grid named by its label: a header row of column headers, then a row per
  presented row, keyed by `key`, with a cell per column. A cell shows its value's text (text, and
  numbers as JavaScript writes them, `Infinity` and `-Infinity` included; booleans, dates and
  empty values, `NaN` among them, show nothing) or, for a
  `custom` column, what `show_with`'s closure draws. A column's `display` text replaces its
  value's text wherever the cell shows, is named or searched (a formatted number, say) while the
  value still sorts, and `strong` draws chosen rows' cells in the strong weight (totals). Rows are
  read by the text of the `row_header` column (the first column when none is marked), whose cells
  are row headers.
- **1.2** Headers and cells place their content by the column's `align` (start by default); a
  custom cell's content lays out from that edge too.
- **1.3** Each header reads its label in strong weight, muted until hovered or sorted, cut with an
  ellipsis and shown whole in a tooltip while hovered. The actions column is read as `Actions`
  and draws no label.
- **1.5** `row_mark` marks rows: a `tint` tone tints the whole row (`--ref-tint-subtle`), `muted`
  mutes its text, `struck` strikes it through, and `last_cell` tints the last data cell
  (`--ref-tint`). A tint is the tone's fill (`--ref-tone-fill`: gold for a warning) made
  see-through, so the row's hover and selection show with it.
- **1.6** `wrap` (table-wide) and a column's `wrap` set how text cells wrap: one line cut with an
  ellipsis (the default), between words, or anywhere. egui breaks a wrapping cell between words,
  and inside a word only where the word fits on no line of its own, so the two wrapping modes draw
  alike. A wrapping row grows to its tallest text plus 8 points above and below, and is never
  shorter than a fixed row.
- **1.7** `trailing` draws ordinary controls in one full-width final row, after the rows or the
  notice.

## RC-TABLE-2 Sorting and searching

- **2.1** A press on a `sortable` header, or Enter on it, steps its sort from unsorted to
  ascending, descending and unsorted again, reported in `sort_changed`. The first sorted header is
  read with its sort direction.
- **2.2** Unless `sorted_by_owner`, the table orders its rows in one order: empty values first
  (no value, empty text, `NaN`), then text naturally ignoring case and accents (`Item 9` before
  `Item 10`), then numbers, booleans and dates by value; descending reverses it. Ties keep their
  given order, and each value is read once per sort (`sort_order`, `compare_cell_values`). A sort
  on a column that left the table is dropped and reported.
  Within text, spaces and marks stand before digits and digits before letters, wherever they are.
- **2.3** With `sorted_by_owner` the rows show in the order given; the headers still show the sort.
- **2.4** Each sortable header draws one glyph after its label: arrows up and down (faint) while
  unsorted, an up or down arrow in accent ink while sorted.
- **2.5** `filterable` draws a search box over the grid, named by `filter_label` (`Filter rows` by
  default), that keeps the rows whose text values, joined, hold every whitespace-separated term,
  ignoring case and accents (`filter_order`); Escape or the clear button empties it. With
  `filtered_by_owner` the box edits the query and the rows show as given.
- **2.6** With `multiple_sort`, Shift with a press or Enter keeps the other sorted columns, adding
  the column last or stepping it in place and removing it after descending (`next_sort`); a plain
  press sorts by that column alone. Each sorted header shows its place from 1 in extra-small
  accent ink beside its glyph; rows order by each column in turn.
- **2.7** The search query and the column filters' values (`TableState::filters`, by column id)
  form the table's filter. Unless `filtered_by_owner`, the table keeps the rows that pass the
  query and every column filter of a column it shows; with it, the rows show as given and the
  controls only edit the state. A change is reported in `query_changed` or `filter_changed`.
- **2.8** A column with `filter(ColumnFilter)` draws a funnel button after its header label, named
  `Filter <header>`, in accent ink while its column filters rows. It opens a dialog titled the
  same under the button with the field of the filter's type: `Text` a `Contains` text field,
  `Number` `From` and `To` number fields, `Date` a date range field, `Set` a
  [facet list](FACET-LIST.md) of its options or, without any, the column's distinct values in the
  table's order; then a Clear filter button. The list shows 10 values; more than 10 fold behind its
  "Show more" button, which reveals 100 more at a press, with the ticked values first and a search
  over all of them, and it starts folded without a search each time the dialog opens. With `now`, the clock, a date filter's calendar opens on today's month and offers
  today. Each change filters the rows at once and an emptied filter is dropped. The button is
  reached from its header with the right arrow while the header keeps Enter for sorting; closing
  the dialog returns focus to the button. A disabled table closes it, and one left open with its
  page is closed when it comes back.
- **2.9** `column_filter_matches` matches a cell: `Text` keeps cells whose text contains it,
  ignoring case and accents; `Number` keeps number cells within its bounds, either open; `Date`
  keeps date cells, or text starting with a `YYYY-MM-DD` day, on or between its days, in years 1
  to 9999; `Set` keeps cells whose value (`filter_set_text`: text, the number as shown,
  `Infinity` included, the `YYYY-MM-DD` day, `true` or `false`) is one of its values. Empty text,
  an empty set and a range with no bound filter nothing.

## RC-TABLE-3 Selection and row actions

- **3.1** `selection_mode` (none, single or multiple) and `selection_behavior` (toggle or replace)
  select rows into `TableState::selected`, reported in `selection_changed` (and every selection
  press in `selection_pressed`). Multiple selection adds a 44 point checkbox column: a row's box
  toggles it, and the header's box (checked, mixed or clear) selects every enabled row the table
  presents, on every page and under closed rows, or clears them. The header's box is unavailable, and
  Ctrl+A selects nothing, while a loading, empty or error notice stands for the rows or no row is
  enabled, so rows are never selected unseen. Space toggles the focused row; Ctrl+A selects every
  enabled row. In replace mode a press replaces the selection and Ctrl adds a row. In both modes Shift with a
  press selects a range from the row last pressed, in place of the last such range and beside the
  other selected rows (with no row pressed yet, from the first row reached): the rows
  between the two as they are drawn, group by group, without the rows of closed rows and groups.
  Shift with Up, Down, Page Up or Page Down, and Ctrl+Shift with Home or End, extend the range to
  the row focus reaches. In replace mode the selection follows focus through the keys that move
  between rows, except with Ctrl+Up and Ctrl+Down; a disabled row takes focus and leaves none
  selected. Escape clears the selection.
  `disabled_keys` rows are muted and never selected or activated; `disallow_empty_selection` keeps
  one row selected. Selected rows are tinted and read as selected.
- **3.2** With `row_actions`, a press on a row (in toggle mode, or a double press in replace
  mode) or Enter on a focused row reports its key in `row_action`.
- **3.3** `row_controls(width)` adds a trailing actions cell to each row, `width` points wide (44
  by default), drawn with `TableSlot::Actions`; its controls act without selecting or activating
  the row.
- **3.4** The grid has one tab stop, on a row at first (the first row, also when the rows load later). Up and Down move between
  rows, Page Up and Page Down by a view of rows, Home and End to the first and last row; Right
  moves into the row's cells and Left back out to the row. In cells, Left and Right move between
  cells, Home and End to the row's first and last cell, and Ctrl+Home and Ctrl+End to the first
  and last row. Typed letters move focus to the next row of the page whose row header starts with
  them, selecting nothing; a space typed while a search runs belongs to it. Up from the first row reaches the header row, where Left and Right move between
  headers and resizers. A pointer press focuses its row, and a row, cell, header or resizer focused
  by assistive technology takes focus and becomes the tab stop. The focused row or cell is drawn with
  the inset focus ring when the keyboard moved there, follows its row through sorts and pages, and
  the row now at its place takes over when it goes.
- **3.5** Assistive technology meets the headings first, in a row of their own (row 0), then the rows,
  and reads a row's checkbox as `Select <row>`, the row by its row header.

## RC-TABLE-4 Column sizing

- **4.1** Each data column sizes from its `width`: points, a percentage of the table's width, a
  share of the room the others leave (`Share(1.0)` by default), or `Content`, the widest of its
  header and text cells; within `min_width` and `max_width` (a flexible column's minimum is 75
  points unless it declares one, and a maximum is never below the minimum). Shares held at a
  bound leave the sharing and the rest share again. The selection column is 44 points.
- **4.2** A `resizable` column draws an 8 point resizer at its header's end, a 2 point border line
  20 points shorter than the header, full height in accent while hovered, dragged or focused. It is
  a slider named `Resize <header>` reading the width. A drag resizes the column live, its edge
  staying with the pointer between the column's bounds and never under 1 point; Right from
  the header reaches the resizer, Enter starts a keyboard resize, the arrows step it by 10 points,
  Enter, Space, Tab or leaving it keeps the width, and Escape returns to where it began. Widths
  stay within the column's bounds.
- **4.3** A kept width goes into `TableState::widths` and is reported once in `widths_changed`; a
  resize that changed nothing keeps nothing.

## RC-TABLE-5 Reordering

- **5.1** With `reorder(Some(trigger))`, the first data cell of each top-level row of the page
  starts with a drag handle named `Drag <row>` (20 points, 6 before the cell's content). Dragging
  a row by pointer (from anywhere on it with `DragTrigger::Row`, by finger after a long press so
  a swipe scrolls; from its handle only with `DragTrigger::Handle`) or from the keyboard (Enter on its handle, the up and down arrows, Enter
  to drop, Escape to cancel) reports one `row_move` (`TableMove { keys, target, position }`)
  while a 2 point accent line marks where the rows would land and the dragged rows fade. Escape
  abandons a pointer drag. Drops
  that would leave the order unchanged are refused: rows selected apart from each other gather at
  any spot, also beside one of them. The target is a row that stays. Dragging a selected row moves
  the selected
  movable rows. The table never reorders its rows itself. A sort the table owns suspends
  reordering: no handles, no drags, and Alt with the arrows is left alone. Nested and detail
  rows never move and nothing lands among them.
- **5.2** A row `can_move` refuses keeps its place: its handle is disabled, it does not drag, and
  Alt with the arrows leaves it. Disabled rows never move. A drop moves only the dragged rows
  still movable when it lands.
- **5.3** Alt with the up or down arrow on a focused movable row, or a cell or handle of it,
  reports a move before the previous top-level row or after the next; at either end nothing
  moves. The handle sits between its row and its cell for the left and right arrows.
- **5.4** `apply_table_move(rows, key, move)` returns a copy of the rows with the moved rows, in
  their current order, placed before or after the target.

## RC-TABLE-6 Notices

- **6.1** While failed, loading or empty, one full-width row replaces the rows (an error wins over
  loading, loading over empty) while the headers stay. It is read by its message and takes focus,
  from the row that held it too, which has it back once the rows show, and is never selected or
  activated.
- **6.2** `loading` shows a small loading empty state reading `loading_message` (`Loading` by
  default) and marks the grid busy.
- **6.3** No rows to show (none given, or none matching the search) shows a small empty state
  reading `empty_text` (`No results` by default). An explicit empty string omits the entire empty
  notice row, including its icon. Loading and error notices still take precedence.
- **6.4** `error(message, retry)` shows an inline error with the message and, with `retry`, a
  Retry link reported in `retry`. When the notice goes while the link has focus, the notice that
  follows takes it, else the row that had it before the failure, else the first one.

## RC-TABLE-7 Layout

- **7.1** `size` sets the row height: 40 points at `Md` (the default), 32 at `Sm`. The grid sits
  in a bordered canvas frame with a surface header row; cells have 8 point side padding and a
  1 point bottom border.
- **7.2** `max_height` bounds the scroll area, which scrolls both ways once the column minimums no
  longer fit. On a page that scrolls, a table takes its full height up to what shows of the page,
  wherever it starts, and scrolls past that. `sticky_header` keeps the header row in view over the rows scrolled under it.
- **7.3** Only the rows in view of the scroll area, three past each edge, and the focused row are
  drawn and in the accessibility tree; the scroll area keeps the full height, so scrolling reaches
  the last row and a moved-to row scrolls into view clear of the header.
- **7.4** `revision(u64)` is the owner's word that the rows, their keys, and what the columns' closures
  return for them, are unchanged while the number holds. The table then keeps the rows' searched, filtered
  and sorted order, and the summary row's texts, between passes and works them out again only when
  the revision, the row count, the columns, the query, the column filters, the sort or the pinned
  rows change; the widths of `Content` columns and the heights of wrapped rows are kept too, while
  the page's rows, the fonts and the columns' widths stay the same. Without a revision it works them
  out on every pass. Either way it presents the same
  rows in the same order.
- **7.5** `frameless(true)` keeps the canvas, row heights and dividers. It removes the outer stroke
  and rounded corners, giving the columns the full width. `fill_height(true)` gives the grid the
  available finite height up to `max_height`, even with empty or short content; a pagination keeps
  its place under the grid within that height. Its accessible
  bounds cover the same space. Both options default to false.
- **7.6** `stick_to_bottom(true)` starts at the last row and follows appended rows while the user
  is at the bottom. Scrolling up pauses following until the user returns to the end. By default
  the table starts at the top.

- **7.7** `page_scroll(true)` makes a table a part of the page it is on: it grows to its rows and
  scrolls up and down with the scroll area around it, sideways on its own. A sticky header and summary
  stay at the edges of what shows of the page, only the rows in view there are drawn, and a revealed or
  focused row scrolls the page. `max_height`, `fill_height` and `stick_to_bottom` have no effect.

## RC-TABLE-8 Column layout

- **8.1** With any `hideable` column, the toolbar ends with a `Columns` menu button: a checkable
  item per hideable column, in display order, read by its header. The menu stays open while items
  are checked; unchecking hides the column, checking shows it again. With every
  column hidden the table draws no rows, notice, checkbox column or actions column.
- **8.2** The layout the reader sets is `TableState::layout` (`ColumnLayout`: the column order and
  the hidden ids), reported in `layout_changed`. Columns the order does not list follow in their
  declared order; the id of a column that is away keeps its place in the order when another column
  moves, up to 200 of them, so the column comes back where it was. A column that is no longer drawn loses its open filter
  dialog, and the resize or drag of it ends without a change.
- **8.4** A `reorderable` column's header drags: while dragging, an accent line marks where it
  would land and the header follows the pointer; dropping it before or after another column of
  the same pinned group moves it there. A drop outside its group or where it already is changes
  nothing, and Escape abandons the drag.
- **8.5** Alt+Left and Alt+Right on a focused reorderable header move its column one drawn column
  along within its pinned group, and focus stays on the moved header.
- **8.6** `pin(ColumnPin::Start)` columns are drawn first and `ColumnPin::End` columns last; while
  the table scrolls sideways they stay at the view's edges, drawn over the columns scrolled under
  them. The selection column pins to the start, and the row actions column to the end, when any
  column pins to that edge.
- **8.7** `column_groups` heads runs of neighbouring drawn columns with a group header row above
  the column headers; a run breaks where the group or the pinned edge changes. Group headers are
  column headers spanning their run.
- **8.8** `ordered_columns`, `arrange_columns`, `move_column` and `step_column` compute the same
  layouts for owners that keep their own controls.

## RC-TABLE-9 Nested and detail rows

- **9.1** With `child_rows`, each row's nested rows are drawn under it while it is expanded; the
  grid reads as a tree grid, rows carry their level from 1 and, when they expand, whether they
  are expanded. The tree column (`tree_column`, else the first drawn data column) indents each
  row's cell by `--ref-indent` per level and holds a 20 point expand button with a chevron,
  named `Expand <row>` or `Collapse <row>`, for rows with nested rows or detail, and a spacer for
  the others. The right and left arrows on a focused row expand and collapse it; the left arrow
  on a row with nothing to collapse moves to the row it is nested under. The expanded keys are
  `TableState::expanded`, reported in `expanded_changed`; the expand button neither selects nor
  acts on its row.
- **9.2** `row_details` makes the rows it accepts expandable, drawing a full-width detail row
  under each while it is expanded, before its nested rows, on the surface with 12 by 16 points
  of padding, filled by `TableSlot::Detail` in `show_with` and as tall as its content. Its
  content stays in view while the grid scrolls sideways. It takes focus but is never selected or
  activated.
- **9.3** The table sorts nested rows among their siblings and keeps a row while it, or any row
  nested under it, passes the search and the column filters, keeping only its nested rows that
  do. Pages count top-level rows. Building, filtering and laying out nested rows keep their own
  stacks, never the call stack.

## RC-TABLE-10 Pagination

- **10.1** `page_size` shows the presented rows a page at a time, after searching and sorting,
  under a pagination at the end of the table named `<label> pagination`; the page is
  `TableState::page`, reported in `page_changed` when the reader moves. A page beyond the last
  shows the last and stays in the state, so it is back once its rows are.
- **10.2** With `row_count`, `rows` is the current page of that many rows: the table counts pages
  from it and does not slice the rows.
- **10.3** A sort or a search through the table's controls returns to the first page.

## RC-TABLE-11 Editing

- **11.1** A cell of an `editable` column in an enabled row opens its editor on F2 or Enter while
  the cell has focus, or on a double click on the cell outside its controls, which leaves the
  row as selected as it was. One cell is edited
  at a time; while the editor holds focus the grid's arrow keys are the editor's.
- **11.2** The default editor is an input filling the cell less 4 points each side
  (`.ui-table__cell[data-editing] { padding: 0 4px }`), named by the column's header, holding the
  cell's text (`true` or `false` for a yes or no, the ISO day for a date, nothing for an empty
  cell) and focused. Until the reader types, it follows the cell's latest value. Enter commits,
  leaving it commits, Escape cancels. A commit reads the text with the column's `parse`, else
  `read_cell_text`: a number when the cell held a number and the text is plain decimal text
  (sign, digits and a fraction) no larger than the largest safe integer, else the text. Text
  still at its start, or a value the cell already holds, closes as a cancel does and reports
  nothing. The column's `validate` may refuse the value: on Enter the editor stays open, marked
  invalid, with the message under it on the danger fill (`.ui-table__editor-message`); on leaving
  it closes without an edit. An accepted value is reported in `TableResponse::cells_changed` as a
  `CellChange`; the table never changes its rows. After Enter or Escape focus returns to the cell.
- **11.3** A `custom_editor` column draws its editor through `TableSlot::Editor` in `show_with`,
  given a `CellEditor` with the cell's value, the column's label, whether it opened this pass, and
  `commit` and `cancel`. `commit` checks the value with `validate`: a message keeps editing open
  and is returned; otherwise the edit ends as the default editor's commit does. An Escape the
  editor's own control did not consume cancels. Focus returns to the cell when the edit ends,
  unless it moved outside the editor.
- **11.4** A disabled row never edits: F2, Enter and a double click open nothing on its cells. A
  row that becomes disabled while one of its cells is edited closes the editor without an edit.
- **11.5** An editor whose row leaves the drawn rows, or whose column hides or stops being
  editable, closes the same way; focus it held goes back to the grid, and the row or column coming
  back does not reopen it.

## RC-TABLE-12 Summary and loading more

- **12.1** When a drawn column has a `footer`, a summary row follows the rows (after the loader
  and the trailing row): a cell per column on the surface under a 1 point border, in the strong
  weight, aligned as its column, holding the footer's text from every top-level row the table
  presents across pages, and empty under the other columns. Pinned cells keep the surface. The
  row is named `Summary`, is the grid's last row, takes focus (Down from the last row, Up back)
  but is never selected or activated, and a notice hides it. A table with a sticky header keeps
  it at the view's bottom.
- **12.2** With `load_more`, `TableResponse::load_more` asks for more rows when the end of the
  rows scrolls into view while nothing loads (no loading notice, no error, no `loading_more`):
  once while the end stays in view, and again after the rows changed. While `loading_more`, a
  loader row after the rows shows the loading `EmptyState` reading the loading message
  (`.ui-table__loader > * { padding: 4px 8px }`); with no rows it stands alone in place of the
  empty notice.

## RC-TABLE-13 Row groups

- **13.1** `group_by` draws the current page's rows, once filtered and sorted, under group header
  rows: one per value of its first `GroupBy`, holding the groups of the next, and so on. A
  `GroupBy::column` groups by a column's values (hidden or not; an unknown id is skipped), a
  `GroupBy::computed` by its own value. Rows keep their order inside a group. Values group by kind
  as well as value, so `1`, `"1"`, `true` and `"true"` make four groups; all empty values make one
  group. Groups order as the sort orders values (text first, then numbers, yes or no and days), the
  same kinds' equal values by kind, descending while the table sorts their column descending, the
  empty group last. Each group's key is the path of grouping ids and values under
  `ui-table-group:`, `%`, `/`, `=` and `:` escaped, numbers, yes or no and days marked `:number`,
  `:boolean` and `:date`, a nested group's path starting with its group's key; a key equal to a row
  key or another group's takes the first free `:<n>` suffix. The grid reads as a tree grid; group
  rows and rows carry their level, nested rows under their row.
- **13.2** A group header row is 36 points tall (32 small) on the surface: under the first data
  column, indented by its level, the expand button, the strong heading `<grouping>: <value>`
  (`Empty` for empty values, a day in the medium style, numbers as cells show them) and the row
  count in a round pill on the hover fill. It is named by its heading and the count's words
  (`Color: Red 2 items`), takes focus, and is never selected, dragged or activated. Grouping
  suspends row reordering.
- **13.3** A later column's `aggregate` fills its cell in each group row in the strong weight:
  `Count` counts the values that are not empty, `Sum`, `Min` and `Max` take the finite numbers and
  show nothing without any, `Custom` gives the text from the group's rows.
- **13.4** Groups are expanded until collapsed: the expand button, or Left and Right on a focused
  group row, collapses and expands it; Left on an expanded nested group row moves to the group it
  is in once it is collapsed. The collapsed keys are `TableState::collapsed_groups`, reported in
  `groups_changed`, keeping the keys of groups not drawn now. Groups work in windowed tables.

## RC-TABLE-16 CSV

- **16.1** `format_csv(rows, options)` joins cells with `CsvOptions::delimiter` (`,` by default)
  and rows with Windows line breaks, as RFC 4180 does, with no final line break and no byte order
  mark; a quote or a line break as the delimiter is an `InvalidDelimiter` error. A cell holding the
  delimiter, a quote or a line break is wrapped in quotes with its quotes doubled. Unless
  `escape_formulas` is off, text a spreadsheet would read as a formula (starting with `=`, `+`, `-`,
  `@`, a tab or a carriage return) is prefixed with an apostrophe, except plain decimal text such
  as `-12.5`. `CSV_BYTE_ORDER_MARK` is the UTF-8 byte order mark a file may start with.
- **16.2** `format_table_csv(rows, columns, options)` writes the rows in order under a header row of
  the columns' headers. Each cell is the column's `export_text`, else its value as plain text:
  numbers as JavaScript's `String` writes the usual ones (`180`, `-0.25`, `NaN`, `Infinity`), yes
  or no as `true` or `false`, days in ISO 8601, nothing as empty text. Drawn content is never read;
  the rows and columns are only read.

## RC-TABLE-17 Edit history

- **17.1** `edit_history(&mut EditHistory)` records each pass's committed `cells_changed` (each
  `CellChange` carries the cell's value `before` and its new `value`) as one entry; unchanged commits
  record nothing. `EditHistory::undo` and `redo` ask the table to step: it reports the latest
  entry's `before` values, or the undone entry's new values, in `cells_changed` for the owner to
  apply, and moves the entry to the other side; the table never changes its rows itself. A step
  asked before the table shows applies in the same pass, else in the next. `can_undo` and
  `can_redo` say whether an entry waits, for the owner's toolbar. Recording an entry forgets the
  undone ones.
- **17.2** On a focused row, cell or header, Control or Command with Z undoes, and with Shift+Z, or
  Control or Command with Y, redoes. Keys inside the cell editor or the search box keep their own
  history.
- **17.3** An entry finds its cells by row key and column id among the table's rows, nested ones
  included, whatever their order, page or filter, and applies only the cells whose row is still
  there and enabled, whose column is still editable, and that still hold the value the entry left
  (`value` to undo, `before` to redo), so a change made elsewhere since is never overwritten. While
  the owner has yet to put a value the table reported into its rows, as when it saves first, the
  cell counts as holding the last value reported, until the rows hold it or another value arrives:
  undo asked before an edit lands reverts that edit, several undos in a row revert several entries,
  and a further edit's `before` is that value. The
  applied part moves to the other side; an entry none of whose cells apply is dropped and the step
  moves on to the next one. `EditHistory::with_limit` (100 by default) keeps the latest entries,
  the oldest going first; `clear` forgets every entry, such as when the owner replaces its rows.
  `can_undo` counts entries, not whether they still apply.
- **17.4** An owner that will not put a reported change into its rows says so with
  `EditHistory::refuse(&changes)`, in the same pass or once its server answered. The change leaves
  the history, whether it was an edit, an undo or a redo; the cell no longer counts as holding it,
  and an edit made on top of it undoes to the value before it, so undo and redo never report a
  refused value.

## RC-TABLE-18 Pinned rows

- **18.1** `pinned_rows(top, bottom)` (lists of row keys) draws the top-level rows it names, in
  each list's order, as the first and last rows of the body, once each: a row named at both edges
  stays at the top, and a key naming no top-level row, a nested row included, is skipped. A pinned
  row keeps its key, so focus and selection follow it like any row's.
- **18.2** Pinned rows stand outside the search box, column filters, the sort, pages and groups:
  they show on every page without counting towards `page_size` or the page count, and sit outside
  every group. A pinned row draws without its nested rows and detail row. The table is empty, and
  shows its empty notice, only when no row is pinned or presented. Select all and the summary
  include pinned rows; the edit history finds them by key.
- **18.3** A pinned row selects, edits and reports its row action like any row. Reordering never
  moves one: its drag handle is disabled, Alt and the arrows leave it in place, and no drop lands
  beside it.
- **18.4** Pinned rows always draw, after the rows that scroll beneath them, on an opaque surface:
  each at its place, kept inside the view past the sticky header (top) or the sticky summary
  (bottom) and the rows pinned between it and its edge. An egui table windows its rows itself, so
  unlike a virtualized table in ui-components it pins in a bounded table too.

## RC-TABLE-19 Revealing rows by key

- **19.1** `reveal(key, column, focus)` scrolls the row with that key into view, clear of the
  header, a sticky summary and the pinned rows, leaving focus where it is; with `focus` it also focuses it. With a column id it reveals or
  focuses that data column's cell instead; a hidden column falls back to the row. The answer is
  `TableResponse::reveal`: `Ok(())` once the row is on the page, drawn or not yet drawn (the scroll
  brings it in), and pinned rows reveal from every page.
- **19.2** A row the table does not show answers `Err(TableRevealMiss)`: `Missing` when no row or
  nested row has the key, `Filtered` when the search box or a column filter hides it, `Paged` when
  it is on another page, and `Collapsed` when a collapsed row or row group holds it. Revealing
  never expands, filters, pages or asks for more rows; the owner does and reveals again.

## RC-TABLE-20 Context menu

- **20.1** `menu` gives the table one [context menu](MENU.md) (RC-MENU-6.4). A secondary click anywhere
  on the grid opens it at the pointer: on a cell, the header, a notice, the summary or the space
  below the rows of a table that fills its height. Its rows are drawn for the row it was opened
  on, or for none outside the rows, whatever the pointer does then; opening it selects nothing.
- **20.2** Shift+F10 and the Menu key open it below the row or cell that has the focus, which gets the
  focus back. It closes when its row leaves the table. Its rows are as small as the table's.
