# Drag handle

Reference: ui-components `specs/DRAG-HANDLE.md`, `labs/reference/drag-handle.css`.

## RC-DRAG-HANDLE-1 Drag handle

- **1.1** `DragHandle` is a 20 px button drawing the grip glyph in the muted color, named after
  its row (`Drag <row>`), hover-filled, with a grab cursor. A pointer drag starts from it, and
  `DragHandle::keyboard_drag_requested` reports Enter on the focused handle.
- **1.2** It stays out of the tab sequence unless `tab_stop(true)`.
- **1.3** `enabled(false)` disables it, dimmed, for a row that cannot move.
- **1.4** Where a whole item drags (a table row or column header, a list row, a board card, a
  tab), the mouse drags it from anywhere on it. A finger scrolls instead, and picks the item up
  after a long press, or at once from its handle. A tab with a menu opens the menu on a long press.
