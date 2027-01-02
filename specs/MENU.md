# Menus and select

Reference: ui-components `specs/MENU.md`, `DROPDOWN-MENU.md`, `CONTEXT-MENU.md`, `MENUBAR.md`,
`SELECT-FIELD.md` (only the dropdown; field chrome is out of scope), `labs/reference/menu.css`.

## RC-MENU-1 Frame

- **1.1** Menus draw in a raised frame with the border, `--ref-radius`, the token shadow and 4 px
  padding; rows sit 1 px apart and stretch to the menu's width.
- **1.2** A menu opens below its trigger, or above it when only that side has the room. One taller
  than the room on either side takes the side with more and scrolls (`.ui-menu-popover { overflow:
  auto }`), keeping 8 px clear of the window's edge, so every row can be reached. While it scrolls,
  a thin bar at its edge shows so, also away from the pointer. Its place and height do not change
  while it is open.
- **1.3** A menu lies over the layer of its trigger from the start, also when the press that opens it
  brings that layer, such as a dialog's, to the top in the same frame.

## RC-MENU-2 Rows

- **2.1** A row is as tall as a control of the menu's size, with 8 px side padding (6 at sm, 10
  at lg), highlighted with `--ref-hover` while hovered or focused and `--ref-pressed` while
  pressed.
- **2.2** A row may lead with a glyph or a check (16 px, accent ink), carry a muted description
  under its label, end in a muted shortcut (RC-SHORTCUT-1.2) or trailing text or a trailing badge
  (`MenuItem::trailing_badge`), and be inset to line up with glyph rows. Danger rows draw in the danger color; disabled rows are dimmed and ignore clicks.
- **2.3** Section headers are muted, strong, extra-small; separators are a border line with 4 px
  above and below.
- **2.4** A checkable row with a glyph keeps both: the check in the lead column, then the glyph,
  then the label.
- **2.5** `badge` draws a small info [Badge](TEXT.md) 6 px after the label (`<Badge size="sm"
  tone="info">`).
- **2.6** `focusable_when_disabled` keeps a disabled row reachable by keyboard so its description
  can be read; it still refuses presses. A row's description and trailing text are its accessible
  description, and its shortcut its accessible keyboard shortcut.
- **2.7** `chip` draws any [Badge](TEXT.md), small, after the label, chips 6 px apart in the order
  given, with their tone and glyph (chips in labels, as ui-components' Chat Model Picker draws
  "Recommended" or a usage warning); `badge` is an info chip.
- **2.8** `check_at_end` draws a checkable row's check at the row's end, before a submenu chevron,
  instead of in the lead column, so a menu that mixes checkable and plain rows starts every label
  at the same place.
- **2.9** `Menu::description` draws info text at the head of a section, after its header or alone
  (`MenuSection` `description`, UIC-MENU-3.1): muted, extra-small, wrapping at a reading width
  (at most 240 px) instead of widening the menu, and read as a label.
- **2.10** One row is highlighted at a time: the one under the pointer or, once focus is in the
  menu, the focused one, which the moving pointer takes along. The arrows go on from it.
- **2.11** The labels of a menu start at one edge: once a row has a glyph or a check before its
  label, or is `inset`, every row keeps that room. A submenu keeps its own.

## RC-MENU-3 Dropdown menu

- **3.1** A trigger button (with a chevron when labelled) toggles the menu under it; the trigger
  draws selected while the menu is open.
- **3.2** Choosing a row, by a click, Enter or Space, reports it once and closes the menu with every
  menu it opened from. A click outside, Escape, Tab past its rows and the trigger scrolling out of
  sight (RC-OVERLAY-1.7) close it too. A press on a disabled row, a heading or a separator chooses
  nothing and leaves the menu open.
- **3.3** A submenu row ends in a chevron and opens its menu beside it while hovered.
  Long submenus scroll within the larger span above or below the row, so they can open on
  either side without hiding the parent when there is room beside it. A disabled submenu row opens
  nothing.
- **3.4** `close_on_select(false)` keeps the menu open as rows are chosen (`shouldCloseOnSelect`),
  for options turned on and off one after another, in its submenus too; a click outside and
  Escape still close it.
- **3.5** The trigger's chevron turns half a turn while the menu is open, over
  `--ref-duration-fast` (`.ui-dropdown-menu__caret`, [MOTION](MOTION.md)).
- **3.6** In an open menu or submenu Arrow Down and Arrow Up move focus over the enabled rows,
  wrapping, Home and End to the first and last, and typed text to the next row whose label starts
  with it. A space typed while a search runs belongs to it and picks nothing. The row a key moves to
  scrolls into view.
- **3.7** Enter, Space and Arrow Down on the trigger open the menu with focus on its first row,
  Arrow Up on its last. Opened by the pointer, a menu takes no focus until a key or typing moves it.
- **3.8** A menu that closes gives focus back to its trigger, however it was opened, unless the
  choice moved focus elsewhere.
- **3.9** A menu closes when its trigger is disabled, by itself or by the region around it, and stays
  closed after.
- **3.10** For assistive technology the trigger is a button that opens a menu, expanded while that is
  open, not a pressed toggle.

## RC-MENU-4 Context menu

- **4.1** A secondary click on the widget opens the menu at the pointer. One longer than the window is
  tall scrolls. Assistive technology reads it as `Context menu`, or by its widget's name for it: a
  tree row's `Row actions`.
- **4.2** While the widget has focus, Shift+F10 and the Context Menu key open the menu below it, with
  focus on the first row.
- **4.3** Its rows, keys, focus and closing are those of a dropdown menu (RC-MENU-3.6, 3.8, 3.9). A
  widget that cannot take focus gives it back to what had it.

## RC-MENU-5 Menubar

- **5.1** Menu titles are small ghost buttons in a row, the menu items of a menu bar for assistive
  technology; while one menu is open, hovering another
  title opens that menu instead.
- **5.2** Arrow Right and Arrow Left in an open menu open the next and previous title's menu, wrapping,
  with focus on its first row; on a submenu row Arrow Right opens the submenu.
- **5.3** Titles are menu triggers as RC-MENU-3.7 to 3.10 say.
- **5.4** The bar is one Tab stop (RC-FOCUS-1.6): with no menu open, Left and Right move along the
  titles, wrapping, and Home and End to the first and last.

## RC-MENU-6 Context menu of a surface

`ContextMenu` is the one menu of a surface that holds many things, such as a canvas: what it is about
is not the widget that opens it. `context_menu` (RC-MENU-4) stays the short way for a widget that is
itself the target. It draws and closes as that one does (RC-MENU-4.3) and is known by an id the caller
gives.

- **6.1** A secondary click on the surface, or a long press, opens it at the pointer. The caller is
  asked once, as it opens, what lies there (`ContextMenuRequest::position`, in the coordinates of the
  surface) and answers with a target of any type, or `None`, which opens nothing. Another secondary
  click asks again and opens it there.
- **6.2** Shift+F10 and the Menu key, while the surface has the focus, open it with the focus on its
  first row, below `anchor`, a place the caller gives, such as the selected thing; without one, in the
  middle of the surface. The request says that the keys asked, as the target is then what is selected
  and not what lies at a point.
- **6.3** The menu keeps its target and its place until it closes, whatever the pointer, the selection
  or the surface do meanwhile. `target` gives what it is open for, so the surface can mark it;
  `close` closes it when that is gone.
- **6.4** With `with_parts` it is also the menu of the widgets on the surface: a secondary click on any
  of them opens it, and the keys do while any of them has the focus, below that one unless there is an
  `anchor`. Such a part has no context menu of its own.
- **6.5** `request`, `open` and `show_open` are the three steps of `show`, for a caller whose target and
  rows need the same state; `open` with `ContextMenuRequest::below` opens it from elsewhere, such as a
  button.

## RC-SELECT-1 Select

- **1.1** A secondary-styled button shows the current option's label (muted placeholder when none
  matches) and a chevron; it keeps the widest option's width so picking never resizes it. Role
  combo box, valued with the current label.
- **1.2** Its list opens under it, at least as wide as the button, with a check on the current
  option; choosing one sets the bound value and reports a change. Assistive technology reads it as a
  list box named like the select, whose options say which is selected.
- **1.3** The list opens with focus on the current option, scrolled into view; without one, a key
  opens it on the first. Its keys are a menu's (RC-MENU-3.6).
- **1.4** Closing gives focus back to the button (RC-MENU-3.8); a disabled one closes its list
  (RC-MENU-3.9).
- **1.5** `label` names it for assistive technology, which reads the current option as its value; by
  default the option is the name too. It says whether its list is open.
- **1.6** In a button narrower than its option, the option is cut with an ellipsis before the chevron
  and shows whole in a tooltip while the list is closed.
