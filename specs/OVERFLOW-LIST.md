# Overflow list

Reference: ui-components `specs/OVERFLOW-LIST.md`, `labs/reference/overflow-list.css`.

## RC-OVERFLOW-LIST-1 Fitting items

- **1.1** `OverflowList` draws each item through the caller's closure, keyed by the caller's key,
  in one row 6 px apart. While all fit it draws them all and no indicator; otherwise it draws as
  many as fit from the kept end beside the indicator, which the caller draws from the hidden
  items. Hidden items are not drawn.
- **1.2** `collapse_from` chooses the end hidden items leave from: `End` (the default) keeps the
  first items, `Start` the last ones and puts the indicator before them.
- **1.3** The row measures an item off screen the first time it sees its key, then from each
  frame's drawing, and solves again before the frame is shown when a size changes. Hidden items
  keep the size last measured. The row is as high as its tallest item, and gets lower again when
  that item does. An indicator whose width changes with the number of hidden items
  rests on the solution that fits: while the room and the items keep their sizes, it counts as wide
  as it has been.
- **1.4** `resolve_overflow_count(sizes, available, gap, indicator, from)` is the shared rule:
  all items when they fit together, else as many as fit from the kept end beside the indicator.
- **1.5** `priorities` rank items: a lower priority is hidden first, items of one priority leave
  from the collapsing end, and kept items keep their order. `min_visible` keeps that many items
  however little room there is.
- **1.8** When the item that holds the focus leaves the row, the focus goes to the next item left,
  else to the indicator, else to the item before it; when the indicator leaves with the focus, the
  first item that took its place has it.
