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
- **1.5** A table row, a list row, or a board card or column held within 24 points of the edge of
  what scrolls, or past it, scrolls it that way, faster the nearer it is: rows up and down, a
  board sideways. A list or table row, or a card or column held at the top or bottom of a scroll area around it
  scrolls that area up or down the same way. It stops at the end of the content.

ui-components' rule for text controls and column edges inside draggable rows (UIC-DRAG-HANDLE-2.3)
has no counterpart: egui gives a press to the control under it, so dragging in a text box or on a
column's edge never moves the row.
