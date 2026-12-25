# Pivot Table

Reference: ui-components `specs/PIVOT-TABLE.md`, `labs/reference/pivot-table.css`.

`PivotTable` summarizes records in a grid: rows grouped by one or more row fields in expandable
groups, columns by column fields, and cells aggregating value fields (sum, count, minimum,
maximum, average or a caller function), with row and column totals and sortable columns. It draws
a [Table](TABLE.md) with nested rows, column groups and a summary row. The pure `pivot` function
computes the result and is exported for owners. Records are any type: `read(record, field)` reads
a record's value in a field as a `CellValue`.

Not ported: locale collation (text keys order naturally by folded code points, as the table's text
does), `Intl.NumberFormat` options (a field's `format` writes its numbers; without one they read
with grouped thousands and at most three decimals), the stable-identity rule of 2.7 (an egui table
rebuilds its columns each pass at no cost to its state, which is keyed by column id), and the
controlled/uncontrolled split (the owner keeps `PivotTableState`), and of the table's settings
(UIC-PIVOT-TABLE-2.8) `virtualized`, `rowHeight` and the error message with its retry.

## RC-PIVOT-TABLE-1 Pivot

- **1.1** `pivot(records, read, layout)` groups the records by the layout's row fields into nested
  row groups (`PivotRow`), outermost first, each with its `key` (its path as JSON), its `field`,
  its `value`, its `path` of keys and the groups of the next row field as `children`; and lists the
  columns (`PivotColumn`) as every combination of the column fields' keys the records hold, each
  with its `key` (its path as JSON) and `path`, or one column with an empty path without column
  fields. A value's key (`PivotKey::of`) is a finite number, text or a yes or no as it is, empty
  for no value or empty text, and text for anything else (a day as `2026-03-02`, `NaN`,
  `Infinity`). At each level of both axes keys order numbers by value, then text naturally
  ignoring case, then no before yes, then empty. Groups are built with an explicit stack.
- **1.2** Each value (`PivotValue`) aggregates its `field` by its `aggregate`: `Count` counts the
  non-empty values, `Sum`, `Min`, `Max` and `Average` read the finite numbers and give `None`
  without one, and `Custom` receives every value of the field (empty ones included) and returns a
  number or `None`. An average stays finite when the sum of finite inputs overflows. Aggregates list
  one number or `None` per value, in layout order.
- **1.3** A row group holds its aggregates per column key in `cells` (no entry for a column it has
  no record in) and over all its records in `total`; the result holds the aggregates of every
  record per column key in `totals` and over all records in `grand_total`. Every total aggregates
  the records it covers, never the aggregates of its parts.
- **1.4** `PivotTable::revision(u64)` is the owner's word that the records, and what `read` returns
  for them, are unchanged while the number holds. The table then keeps its pivot between passes
  and pivots again only when the revision, the record count or the layout changes; without a
  revision, or while a value uses a `Custom` aggregation, it pivots on every pass. Either way it shows the same groups and aggregates,
  written by the number format of the moment in the cells and in the totals.

## RC-PIVOT-TABLE-2 Table

- **2.1** `PivotTable` pivots its records by the state's layout and draws a `Table` named by its
  label. The first column is the row header column, headed by the row fields' labels joined with
  ` / `, or `Rows` without row fields; then one column per pivot column and value, aligned to the
  end; then, with column fields, one row total column per value.
- **2.2** A key reads as its field's `format_key`, else as text (numbers as the table writes them),
  and an empty key as `(empty)`; a pivot column's label joins its keys with ` / `. A value's label
  is its `label`, else `{aggregate} of {field}` with the aggregation's name (`Sum`, `Count`,
  `Minimum`, `Maximum`, `Average`) and the field's label (`Sum of Boxes`), else, for a function,
  the field's label. A field the layout names but `fields` lacks reads as its id. With several
  values, each pivot column's value columns are headed by the values' labels under a column group
  headed by the column's label, and the row totals by the values' labels under a group headed
  `Total`; with one value and column fields, each column is headed by its label under one group
  headed by the value's label, and the row total by `Total`; without column fields, the value
  columns are headed by the values' labels.
- **2.3** Row header cells read the group's key; value cells read their aggregate by the field's
  `format` (never for counts), else as a number with grouped thousands and at most three decimals,
  and nothing for `None` or a column the group has no record in. Totals (the row total columns, the
  total row and the summary row) draw in the strong weight.
- **2.4** With row fields, the summary row reads `Total` in the row header column and holds each
  column's total and the grand totals. Without row fields, the table holds one row reading `Total`
  with the column totals and the grand totals, and no summary row.
- **2.5** With several row fields, each group of an outer field is a nested table row holding its
  inner groups (RC-TABLE-9.1), collapsed at first, expanded from its expand button or the arrow
  keys. The expanded groups' keys are `PivotTableState::expanded`; a change reports
  `expanded_changed`. With one row field the groups are plain rows.
- **2.6** Every column sorts on a header press (ascending, descending, then unsorted) at every
  level of the groups: the row header column in key order, a value column by its aggregates (an
  empty aggregate first, as the table orders empty values). Unsorted, groups keep key order. A
  value column keeps its id, and so its sort and width, while its column key and value exist: a
  value is known by its `id`, else by its field, aggregation and label with its place among values
  that share those. The sort lives in `PivotTableState::sort` in pivot terms: `Rows`, or
  `Value { value, column }` naming the value by its `id` (else its field, a second value of the same field as
  `<field>#2` and so on) and the column key path
  (`None` sorts the one value column without column fields, and the row total with them). A
  header press sets it and reports `sort_changed`. A sort whose column was drawn and has left is
  dropped and reported once; one whose column has not been drawn yet stays, draws as unsorted and
  sorts once its column appears; nothing is dropped while `loading`.
- **2.7** `size`, `sticky_header`, `max_height` (rows past it scroll, only those in view drawn),
  `loading` and `empty_text` pass to the table unchanged.

## RC-PIVOT-TABLE-3 Field chooser

- **3.1** With `field_chooser`, a field chooser draws above the table, 12 px over it, and every
  change it makes sets `PivotTableState::layout` and reports `layout_changed`. `fields` lists the
  fields the table offers with their labels; a layout field missing from it reads as its id.
- **3.2** The chooser is a [Board](BOARD.md) named `Pivot fields` with 200 px columns titled
  `Fields`, `Rows`, `Columns` and `Values`: the offered fields the layout does not use, the row
  fields and the column fields in layout order, and one card per value in order. A card reads its
  field's label (strong in the values) and is named by it, a value's card by the value's header
  (`Sum of Boxes`); a zone without cards reads `No fields`. Each card has a unique key: its field's
  id, or for a field's later cards its zone, field and place, never another card's key, so moving a
  repeated field never moves a different card.
- **3.3** A card moves within and between zones by drag and drop or Alt+Arrow keys (RC-BOARD-2),
  landing beside the card it is dropped on. A field landing in the values becomes a value
  aggregating by the field's `aggregate` (`Count` by default); a value landing in the rows or
  columns becomes that field unless the zone holds it already; a card landing in the fields zone
  leaves the layout.
- **3.4** A value's card holds a small [Select Field](SELECT-FIELD.md) named `Aggregation of
  {field}` offering `Sum`, `Count`, `Minimum`, `Maximum` and `Average`; choosing one sets the
  value's aggregation. A value aggregating by a function has no picker.

## RC-PIVOT-TABLE-4 Accessibility

- **4.1** The table keeps the Table's grid semantics: a grid (a tree grid with nested groups) named
  by the label, column headers including the column groups', the row header column naming each
  row, and nested groups carrying their level and expanded state.
