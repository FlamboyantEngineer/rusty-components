# List row

Reference: ui-components `specs/LIST-ROW.md`, `labs/reference/list-row.css`.

`List` and `ListRow` draw a list of rows, each with one primary control holding its text and
optional controls before and after it. `ListRowContent` draws a row's text alone. `ListView`, with
`ListViewItem` and `ListViewSection`, draws the same rows as a grid of rows the reader selects,
acts on, reorders, searches by typing or scrolls through at length.

## RC-LIST-ROW-1 List

- **1.1** `List` is a list named by `label`; each row's primary control is a link (`url`), a
  button (`action`) or a focusable read-only row.
- **1.2** Exactly one enabled row is a tab stop: the first row until focus enters the list, then
  the enabled row that last held focus, including focus on one of its other controls. A press
  or a focus request on another row moves the stop there. When the stop's row is disabled or
  removed, the stop moves to a neighbouring enabled row; a list with no enabled row has none, and
  rests.
- **1.3** Arrow Down and Arrow Up on a primary control move focus to the next or previous enabled
  row, and Home and End to the first or last, without wrapping or activating anything. Keys with
  a modifier, and keys in the other controls, keep their ordinary behaviour.
- **1.4** Arrow Up on the first row reports `navigated_past_start`. `List::focus_first` focuses
  the first enabled row when the list draws next.
- **1.5** When the row holding focus is removed, focus moves to the nearest remaining enabled
  row, the next one at equal distance. Focus that left the list, or a window that lost focus,
  cancels the recovery.
- **1.6** `loading` marks the list busy, with a progress cursor over it. `divided` draws a 1 px
  rule between adjacent rows.
- **1.8** `separator` draws a decorative 1 px rule with 4 px above and below; rows beside it draw
  no divider.

## RC-LIST-ROW-2 Row

- **2.1** A row with `url` is a link, opened in the same tab (a new tab with Ctrl or Cmd, or a
  middle click, reported as `aux_pressed`); a row with `action` is a button; both report the row
  key as `pressed`. A row with neither offers no command.
- **2.2** Trailing controls draw after the primary control, never inside it, 4 px apart and
  8 px from the row's end; the primary control takes the remaining width. `ListRowContent::show`
  draws the text with no control.
- **2.4** A row draws its title (strong) and its meta line (sm, muted) below it, each on one
  line, cut with an ellipsis. A `glyph` sized to the text draws beside both lines and takes
  precedence over `leading` media, which is decorative. A row is named by its title and meta
  (`Title, meta`); `spoken_meta` replaces the meta in the name, as a count drawn as digits is
  read as words.
- **2.5** `current` fills the row with the selected color and reports it current.
- **2.6** A disabled row draws muted, opens no link, ignores presses and leaves the tab
  sequence and arrow navigation.
- **2.7** Tone `Danger` draws the meta line in the danger color.
- **2.10** `variant` `Outline` borders the row and `Muted` fills it with the muted tint, both
  with rounded corners; `size` `Md` (40 px rows, 4 × 8 px padding), `Sm` (32 px, 2 × 8 px, sm
  text) or `Xs` (24 px, 0 × 6 px, xs text).
- **2.11** `header` draws a muted line before the primary control and `footer` one after the
  trailing controls, across the row. Assistive technology reads each as a text of its own.
- **2.12** `leading_variant` `Icon` frames a glyph in a bordered 32 px square; `Image` crops a
  picture to a square of 40, 32 or 24 px by row size.
- **2.13** Leading controls (ui-components `leadingControls`) draw before the primary control,
  never inside it, mirroring the trailing ones: 4 px apart, 8 px from the row's start and 8 px from
  the primary control. They come before the primary control in reading and tab order, as a switch
  in front of a name does. A row's `variant` frame or fill goes under both sets of controls.
- **2.14** `dimmed` draws the title in the disabled text color while the row and its controls work as
  before: for what is in the list but out of sight, such as the other parts while one is shown
  alone.

- **2.15** `columns` draws short texts (sm, muted) at the end of the primary control, 8 px apart, each
  in a column of the width it is given, at its start or with `align_end` at its end, so that they line
  up from row to row; an ellipsis cuts one that is too long, and an empty one keeps its room. They are
  part of the control: a press on one presses the row, and they follow the title and the meta line in
  its name.

## RC-LIST-ROW-3 List view

- **3.1** `ListView` draws rows (`ListViewItem`, keyed) and sections from `entries`, each row a
  focusable row named by its title and meta, with `trailing` controls after its text. The list is
  one tab stop: Arrow Down and Arrow Up move between enabled rows, Page Up and Page Down by a view
  of rows, Home and End to the ends, and
  Enter or a press acts: it follows the row's `url` (in a new tab with Ctrl or Cmd, where that does not
  select) or, with `actions(true)`, reports `action`.
  `focused` reports the row holding focus; `focus_row` moves focus to a row when the list draws.
  When the tab stop's row leaves the list, the nearest row left (after it first, then before) takes
  its place, and focus when the row had it.
  A row's key and text may be borrowed (`Cow`), so an owner can build its entries each frame
  without copying their text.
- **3.2** Typing printable characters moves focus to the next row whose text value (its title
  unless `text_value` is set) starts with the typed text, case and accents ignored; characters
  within a second of each other join one search. A space typed while a search runs belongs to it
  and presses nothing; a character that matches no row ends the search.
- **3.3** `selection_mode` `Single` or `Multiple` selects rows into the caller's set, reporting
  `selection_changed`; selected rows fill with the selected color and report themselves
  selected (`aria-selected`, not a pressed toggle). With `Single` at most one row shows as
  selected: of a set that holds more, as one kept from `Multiple` does, its first key, and the next
  pick is the whole selection. With `Toggle` (the default) each row draws a checkbox named `Select <title>` before
  its text, a press or Space toggles the row, and with `actions(true)` a press acts while the
  checkbox selects. With `Replace` a press selects only that row, Ctrl adds or removes a row,
  the arrow keys and typing move the selection with
  focus (with Ctrl the arrows move focus alone), and a double press or Enter acts. Enter on a row with no
  action and no `url` selects as a press does. With `Multiple` and either behavior, Shift with a
  press or the keys that move between rows selects the range from the row last selected, in place
  of the last such range and beside the other selected rows; deselecting a row leaves the range's
  start. A range asked for before any row was selected starts
  at the first row it reached. Ctrl+A or Cmd+A on a row adds
  every enabled row, drawn or not. Escape on a row clears the selection, unless
  `disallow_empty_selection`, before it closes a dialog around the list. `selection_changed`
  reports only a selection that differs. `disabled_keys` rows cannot be focused, selected,
  acted on or moved; `disallow_empty_selection` keeps one row selected.
- **3.4** `ListViewSection` draws its title as an uppercase muted header row before its rows;
  the arrow keys and typeahead pass over headers. `sticky_headers` keeps the header of the section
  scrolled past at the top of the list.
- **3.5** With `reorder`, each row draws a `DragHandle` first. A pointer drag from the row
  (`DragTrigger::Row`) or only its handle (`DragTrigger::Handle`) moves the row, or the selection
  when the row is selected, drawn at the dragging opacity, and a 2 px accent line inset 8 px marks
  where it would land. The drag lasts while the button is down, whether or not the row is still
  drawn, and drops at the spot under the pointer; rows that leave the list leave the drag; Escape abandons it. Arrow Right on a row focuses its handle and Arrow Left returns; Enter on the
  handle starts a keyboard drag at the first spot that moves the rows, the arrow keys move the
  spot, Enter drops, and Escape or the handle losing focus cancels. A drop reports one `ListMove`
  (keys, target, before or after a row that stays); spots that would leave the order unchanged are
  refused, and rows disabled by the drop are left
  out. A row held at the edge of the views around the list scrolls them (RC-DRAG-HANDLE-1.5). The
  list never reorders itself.
- **3.6** `virtualized(Some(true))` draws only the rows in view at `row_height` (48 px by
  default; a height not above 0 means 48, one below 4 means 4), headers included. Where its
  container offers no bounded height and `max_height` is unset, such a list takes at most the
  visible height and scrolls inside. On a page that scrolls, every list takes its full height up to
  what shows of the page, wherever it starts, and in a row that grows with its content at most what
  shows at once. Unset, the list virtualizes itself
  past 100 rows unless headers stick, and `Some(false)` draws every row. A focus move to a row
  out of view scrolls it in, and the focused row stays drawn while the list scrolls it out of
  view, so the keys still move on from it. With `loads_more`, `load_more` is reported when the end of the rows,
  or an empty list, is in view while nothing loads: once for each number of rows, and again after
  the end left the view; `loading` draws a small loading empty state after the rows,
  alone while there are none. `empty_state` is drawn, muted and italic, for an empty list.

## RC-LIST-ROW-4 Row controls

- **4.1** Drag handles, then checkboxes, precede the row text, vertically centred, 8 px apart.

## Differences

- Rows take their content as data (`ListRow`, `ListViewItem`) and trailing controls as a
  closure; header and footer lines are text.
- Without React keys, a removed row's focus recovery reads the previous frame's order.
- Virtualized rows have one fixed height; a list that virtualizes itself does not measure rows.
