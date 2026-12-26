# Transfer List

`TransferList` follows ui-components' Transfer List: an ordered subset of items chosen between two
lists side by side, the available items and the chosen ones. Each side filters, counts and selects
several rows; buttons between the sides move the selection or every shown item across, a double
press or Enter moves a row, and the chosen side can be reordered. Each side is a
[List View](LIST-ROW.md#rc-list-row-3-list-view). The owner keeps the chosen ids in a
`Vec<String>`; filters and selections live in egui memory.

## RC-TRANSFER-LIST-1 Sides

- **1.1** A `Group` named by `label` holds the available side, the move buttons and the chosen
  side: two sides of equal width around the button column, 8 px apart, 640 px wide at most. Each
  side has a header with its title (`available_label`, "Available"; `chosen_label`, "Chosen") in
  the strong md font and its count, sm and muted, on the title's baseline; a sm search field named
  and placeholdered "Filter <title>"; and a list view named by the title, framed by the border
  with the radius on the canvas fill, 220 px tall. Each row, at least 32 px tall unless
  `row_height` says otherwise, shows an item's `label`, its `description` as meta text and its
  `glyph`.
- **1.2** The value is the chosen ids. The available side lists the items not chosen, in the
  order of the items; the chosen side lists the chosen items in the value's order. An id matching
  no item shows nowhere; an id the value repeats shows once, at its first place, and the next
  change writes the value without the repeat.
- **1.3** Each count reads `N items` (`1 item`), or with a selection `N items, M selected`, as a
  label beside its list.
- **1.4** A side's filter shows only the rows whose label holds every word of it, ignoring case and
  accents ([Text Match](TEXT-MATCH.md) terms). A side with no rows reads "No results" while it
  filters, else "No items".
- **1.5** `virtualized` and `row_height` pass to both list views: unset, a side of more than 100
  shown rows draws only the rows in view; a `row_height` alone also virtualizes. Counts,
  filtering, selection, Ctrl+A and the moves work on every shown row, drawn or not.

## RC-TRANSFER-LIST-2 Moving

- **2.1** Each side selects several rows in the replace behaviour: a press selects one row, Shift
  extends, Ctrl toggles, and the arrow keys move the selection; Ctrl+A or Cmd+A selects every
  shown movable row. A side's selection only holds rows it shows and can move.
- **2.2** The button column holds, for each side, a secondary sm icon button "Move selected to
  <other title>" (chevron toward the other side, disabled without a selection) and "Move all to
  <other title>" (double chevron, disabled without a shown movable row), each with its name as a
  tooltip; 12 px part the available side's pair from the chosen side's, and the column is centred
  beside the sides. Items moved to the chosen side follow the chosen ones in the items' order;
  items moved back leave the value. The moved items become the selection of the side they land
  on. A disabled button stays focusable while the list is enabled.
- **2.3** A double press on a row, or Enter on the focused row, moves it across; when the row is
  selected, the whole selection moves with it. Focus stays in the row's list, on the row that took
  its place, else the one before, and on the side's filter once the list is empty.
- **2.4** With `reordering(true)`, the chosen side's rows reorder by drag and drop (by pointer, or
  from each row's drag handle by keyboard), dropped rows landing together in their order, and
  ghost sm "Move up" and "Move down" buttons under the chosen side's header move each selected
  chosen row one place, passing over the next unselected shown row; rows the filter hides keep
  their places. They are disabled while they would move nothing.
- **2.5** `disabled_keys` rows show disabled and are never selected or moved. With
  `enabled(false)` every row, filter and button is disabled.
- **2.6** Each move across reports `transferred` (count and the side left) and is announced
  politely, "N items moved to <title>" (`1 item moved to …`), through `announcer` or the list's
  own; a move that takes nothing announces nothing, and reordering is not a move across. `changed`
  reports every change of the value.
- **2.7** With `read_only(true)` both sides can be read: the rows take focus and scroll and the
  filters work, but no row is selected, every move and reorder button is disabled, and Enter, a
  double press and a drag move nothing.

## Not ported

Caller `className`, `id` and data attributes (egui has no DOM hooks), right-to-left glyph
mirroring, and React's per-side memoization (egui redraws every frame).
