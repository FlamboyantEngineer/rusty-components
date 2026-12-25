# Action row

Reference: ui-components `specs/ACTION-ROW.md`, `labs/reference/action-row.css`.

## RC-ACTION-ROW-1 Actions

- **1.1** Each `RowAction` has an `id` and a `label`, an optional glyph and the press, menu and
  state options. The row reports the pressed action by id.
- **1.2** An action with a glyph is a ghost icon button named by its label; without one it shows
  its label. `selected` makes it a toggle that reports its state.
- **1.3** The row draws the actions in the caller's order.
- **1.4** Each action shows its `tooltip`, or its label, on hover and keyboard focus.
- **1.5** A disabled action is dimmed and refuses presses; with its own tooltip it stays
  focusable. `pending` shows the busy indicator and refuses presses.
- **1.6** An action with `items` opens a menu of them, of the row's size (`sm` for `xs`); choosing
  an item reports the action's id and the item's id. A disabled or pending action does not open
  its menu.
- **1.7** When the focused action leaves the buttons, focus moves to the next button still there,
  else the more button, else the previous one.

## RC-ACTION-ROW-2 Row

- **2.1** Lead content draws before the actions, muted, in the room they leave, 8 px from them;
  `lead_scroll` scrolls it sideways when wider than its room.
- **2.2** `size` sizes every button; buttons are 2 px apart (4 px at lg).
- **2.4** `toolbar(label)` makes the actions one toolbar (RC-FOCUS-1.6): one tab stop, Left and
  Right moving focus between the actions and the more button. Home and End move nothing.
- **2.5** With `ActionOverflow::Menu` the row draws only the actions that fit (the lead keeps at
  most half the row), a higher `priority` staying longest and actions of one priority leaving from
  the end. The hidden ones are listed in a more menu named `N more items`, toggles as check rows
  and menu actions as submenus.

Not ported: promises (an action is pending while the caller says so), Arrow Down opening a
menu, focus on unmount, a name of its own for the pending indicator (`pendingLabel`,
UIC-ACTION-ROW-1.5).
