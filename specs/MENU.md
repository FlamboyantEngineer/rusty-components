# Menus and select

Reference: ui-components `specs/MENU.md`, `DROPDOWN-MENU.md`, `CONTEXT-MENU.md`, `MENUBAR.md`,
`SELECT-FIELD.md` (only the dropdown; field chrome is out of scope), `labs/reference/menu.css`.

## RC-MENU-1 Frame

- **1.1** Menus draw in a raised frame with the border, `--ref-radius`, the token shadow and 4 px
  padding; rows sit 1 px apart and stretch to the menu's width.
- **1.2** A menu opens below its trigger, or above it when only that side has the room. One taller
  than the room on either side takes the side with more and scrolls (`.ui-menu-popover
  { overflow: auto }`), keeping 8 px clear of the window's edge, so every row can be reached. Its
  place and height do not change while it is open.

## RC-MENU-2 Rows

- **2.1** A row is as tall as a control of the menu's size, with 8 px side padding (6 at sm, 10
  at lg), highlighted with `--ref-hover` while hovered or focused and `--ref-pressed` while
  pressed.
- **2.2** A row may lead with a glyph or a check (16 px, accent ink), carry a muted description
  under its label, end in a muted shortcut or trailing text or a trailing badge
  (`MenuItem::trailing_badge`), and be inset to line up with glyph rows. Danger rows draw in the danger color; disabled rows are dimmed and ignore clicks.
- **2.3** Section headers are muted, strong, extra-small; separators are a border line with 4 px
  above and below.
- **2.4** A checkable row with a glyph keeps both: the check in the lead column, then the glyph,
  then the label.
- **2.5** `badge` draws a small info [Badge](TEXT.md) 6 px after the label (`<Badge size="sm"
  tone="info">`).
- **2.6** `focusable_when_disabled` keeps a disabled row reachable by keyboard so its description
  can be read; it still refuses presses. A row's description is its accessible description.
- **2.7** `chip` draws any [Badge](TEXT.md), small, after the label, chips 6 px apart in the order
  given, with their tone and glyph (chips in labels, as ui-components' Chat Model Picker draws
  "Recommended" or a usage warning); `badge` is an info chip.
- **2.8** `check_at_end` draws a checkable row's check at the row's end, before a submenu chevron,
  instead of in the lead column, so a menu that mixes checkable and plain rows starts every label
  at the same place.
- **2.9** `Menu::description` draws info text at the head of a section, after its header or alone
  (`MenuSection` `description`, UIC-MENU-3.1): muted, extra-small, wrapping at a reading width
  (at most 240 px) instead of widening the menu, and read as a label.

## RC-MENU-3 Dropdown menu

- **3.1** A trigger button (with a chevron when labelled) toggles the menu under it; the trigger
  draws selected while the menu is open.
- **3.2** Choosing a row, by a click, Enter or Space, reports it once and closes the menu with every
  menu it opened from. A click outside and Escape close it too. A press on a disabled row, a
  heading or a separator chooses nothing and leaves the menu open.
- **3.3** A submenu row ends in a chevron and opens its menu beside it while hovered.
  Long submenus scroll within the larger span above or below the row, so they can open on
  either side without hiding the parent when there is room beside it. A disabled submenu row opens
  nothing.
- **3.4** `close_on_select(false)` keeps the menu open as rows are chosen (`shouldCloseOnSelect`),
  for options turned on and off one after another, in its submenus too; a click outside and
  Escape still close it.
- **3.5** The trigger's chevron turns half a turn while the menu is open, over
  `--ref-duration-fast` (`.ui-dropdown-menu__caret`, [MOTION](MOTION.md)).

## RC-MENU-4 Context menu

- **4.1** A secondary click on the widget opens the menu at the pointer.

## RC-MENU-5 Menubar

- **5.1** Menu titles are small ghost buttons in a row; while one menu is open, hovering another
  title opens that menu instead.

## RC-SELECT-1 Select

- **1.1** A secondary-styled button shows the current option's label (muted placeholder when none
  matches) and a chevron; it keeps the widest option's width so picking never resizes it. Role
  combo box, valued with the current label.
- **1.2** Its list opens under it, at least as wide as the button, with a check on the current
  option; choosing one sets the bound value and reports a change.
