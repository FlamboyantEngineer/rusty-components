# Tree

`Tree` follows ui-components' Tree: a hierarchy of rows that expands and collapses, selects (with
checkboxes and propagation), moves by keys, filters by text, loads children on demand, renames in
place, groups top-level rows in sections and reveals rows by id. Nodes are plain `TreeNode` data;
the owner keeps expansion and selection in a `TreeState`, so it can persist or change them.

## RC-TREE-1 Rows

- **1.1** A `Tree` node named by `label`, with a `TreeItem` per shown row named by its text value
  (the label by default), publishing its level and, for a row with children, whether it is
  expanded.
- **1.2** Every row has the same anatomy: indent of (level − 1) × `indent`, the 20 px expand button
  (or a spacer), the checkbox with `checkbox_selection`, the state marks when the current or
  selected rows are marked by a glyph, the icon, the label (truncated), the new mark, muted small
  metadata and the owner's trailing controls, 4 px apart, 6 px from the end. Rows are 23, 29 or
  35 px tall at `Sm`, `Md` and `Lg` (a line of text or the expand button, and 1, 4 or 7 px of
  padding), or higher, all alike, where the trailing controls need it, with the radius; hover
  takes the hover fill, a press the pressed fill. The label has priority over metadata. Metadata truncates to the remaining space
  and disappears if even an ellipsis would overlap the trailing controls; it is part of the row's
  accessible description either way.
- **1.3** The expand button draws a chevron to the end (down when expanded) or, with
  `ExpandGlyph::PlusMinus`, plus and minus, in the muted color.
- **1.4** `.label_painter(&mut paint)` hands each row's rect, level, indent and expansion to the
  caller (`renderLabel`), who draws the label under the expand button in place of the icon,
  label, new mark and meta; `.indent(f32)` replaces the `indent` token, unless it is negative or not finite. The response's `focused`
  names the row that has focus.

## RC-TREE-2 Expansion

- **2.1** The expand button, named "Expand <label>" or "Collapse <label>", Right and Left, and a
  press on a branch of a tree with no selection, no actions and no link toggle expansion, kept in
  `TreeState::expanded`; `expanded_changed` reports it.
- **2.2** `has_children` makes a row without loaded children expandable; while `pending` holds
  an expanded row, and as the tree asks for its children (RC-TREE-2.4), a loading row ("Loading")
  shows below it, indented 24 px past the row; a branch that loaded no children shows nothing.
- **2.4** An expanded row with no children loaded, not pending and not failed, asks once for its
  children: `load` reports `(id, Initial)`. A `load_error` shows an Inline Error in the loading row
  whose Retry reports `(id, Retry)`. Requests are forgotten once their branch leaves.

## RC-TREE-3 Interaction

- **3.1** The tree is one tab stop: the row focused last, else the current row, else the first
  enabled row. Down and Up move between the shown rows that are not disabled, Page Up and
  Page Down by a view of rows, Home and End to the first and last, Right expands a branch and on an expanded one moves to its first child, Left
  collapses and otherwise moves to the parent, and typed letters run typeahead over the text values
  (RC-LIST-ROW-3.2). A row that assistive
  technology focuses becomes the tab stop, and so does one whose expand button is pressed. When the
  tab stop's row goes, its closest shown ancestor takes its place when its branch closed, else the
  nearest row left (after it first, then before), with focus when the row had it.
- **3.2** `selection_mode` and `selection_behavior` select rows into `TreeState::selected`:
  toggle presses toggle, replace presses replace (Ctrl adds or removes); Space toggles, and Enter
  selects as a press does without `actions` or a link. In a replacing tree the arrows, Page Up,
  Page Down, Home, End and typeahead select the row they reach, except with Ctrl, which moves focus
  alone. In multiple selection, with either behavior, Shift with a press or the keys that move
  between rows (not typeahead) selects the shown rows from the row selected last to it, in place of
  the last such range and beside the other selected rows; deselecting a row leaves the range's
  start. Escape clears the selection, before it closes a dialog around the tree.
  `selection_changed` reports only a selection that differs. Selected rows report
  `selected`. Disabled rows cannot be selected, activated or expanded by the reader (a disabled
  branch in `expanded`, or opened by a filter, shows its children), and are drawn disabled, or
  greyed out in a `picker` tree.
- **3.3** With `actions`, a press (toggle behaviour), a double click or Enter (replace behaviour)
  reports the row in `action`; with toggled selection the press only acts, and Space or the checkbox
  selects. The owner's trailing controls act on their own.
- **3.4** A `link` row reports `action` on a press or Enter.
- **3.5** `current` marks its row `aria-current` (`page` on a link row, `true` otherwise).
- **3.7** `marks` draws the current row with an accent tint (the default), a strong or
  underlined label, or an accent dot or caret, and selected rows with the selected fill (the
  default) or a muted dot or caret; dots and carets sit in a slot every row reserves. A `new` row
  is described as "New" and draws a 6 px success dot after its label.
- **3.9** A secondary click opens the row menu at the pointer. Shift+F10 or the Menu key opens
  it below the focused row. `item_menu` takes key and label pairs. `item_menu_entries` also takes
  glyphs, disabled commands, groups and submenus. Opening a menu preserves selection and skips
  disabled rows and empty menus. The first enabled command receives focus. Choosing a command
  reports `(row, entry)` in `menu_action`. Choosing or pressing Escape returns focus to the row
  without activating it.
- **3.10** By default, while the tree has a branch, every enabled row's menu
  ends with Expand all and Collapse all (`strings::EXPAND_ALL`, `strings::COLLAPSE_ALL`), after a
  separator when the owner gives the row entries, or alone without them. Expand all expands
  every branch whose children are loaded, at every depth, and never asks for children: a branch
  that only `has_children` stays closed. Collapse all collapses every branch. An entry that would
  change nothing is disabled. Both change `TreeState::expanded` (the filter's own expansion while
  a filter shows its matches) and report `expanded_changed`, never `menu_action`; their keys
  `ui-tree-expand-all` and `ui-tree-collapse-all` are reserved. `expansion_menu(false)` leaves
  the menu to the owner's entries.
- **3.11** A `dimmed` row draws its icon and label in the disabled text color and works as before: for
  a node that is there but out of sight.

## RC-TREE-4 States and options

- **4.1** `loading` marks the tree busy while it shows items; an empty loading tree shows a
  loading empty state.
- **4.2** An empty tree shows `empty_text` in a small empty state, and nothing without it.
- **4.3** `size` (`Sm` default, `Md`, `Lg`) and `picker`.
- **4.5** Past 100 items (or with `virtualized(Some(true))`), only the rows in view, the tab stop
  and a row being focused are drawn. `max_height`, else the height its box has, bounds the tree,
  which then scrolls; on a page that scrolls, what shows of the page does. In a row that grows with
  its content, such as a sidebar beside a page, the tree takes its full height, at most what shows
  at once.

## RC-TREE-5 Checkbox selection

- **5.1** `checkbox_selection` draws a checkbox named "Select <label>" in each row of a selecting
  tree.
- **5.2** With `selection_propagation` in multiple selection, selecting or deselecting a row does
  the same to its loaded enabled descendants, and each branch is then selected exactly when all
  its enabled children are. Enabled descendants of a selected branch that are not selected, as when
  they load later, become selected, reported by `selection_changed`. A row not selected while a descendant is shows a mixed checkbox.

## RC-TREE-6 Filtering

- **6.1** While `filter` is not blank, only rows whose text holds every term (case and accents
  aside), their ancestors and their descendants show. The ancestors of matches open, also of matches that
  arrive later, each once, so a row the reader closes stays closed; expanding
  and collapsing then changes the filter's own expansion, which a new query starts again, and the
  reader's expansion returns once the filter clears. The rows are matched again only when the
  filter, a row's text or the hierarchy changes.
- **6.2** Ctrl+A (Cmd+A) in multiple selection adds every loaded row that is not disabled, open or
  not; under a filter only the rows it shows. With propagation each branch then follows its
  children (RC-TREE-5.2), so one with hidden children that stay unselected shows mixed.

## RC-TREE-7 Renaming

- **7.1** With `renamable`, F2 on an enabled row replaces its label with a field named "Rename"
  holding the text selected, bordered in the accent. Enter, or focus leaving, reports `renamed` with the
  trimmed name when it is not blank and differs; Escape abandons. Enter and Escape return focus to
  the row. A row that goes, or is disabled, while it is renamed abandons it, and the nearest row
  left takes the focus the field held. A field the reader has not typed in follows the name the
  owner gives the row meanwhile, and leaving it renames nothing.

## RC-TREE-8 Sections

- **8.1** Top-level nodes with a `section` group under muted extra-small strong headings (row
  headers that take no focus), in the order of each section's first item; nodes without one come
  first. Levels are unchanged and keys run across sections.

## RC-TREE-9 Revealing rows

- **9.1** `reveal(id, focus)` scrolls the row into view and, with `focus`, focuses it; `reveal`
  answers `Ok(())`.
- **9.2** A row not shown answers `Missing` (no loaded node), `Filtered` or `Collapsed`; revealing
  never expands rows or loads children.

## Not ported

Reordering (`TREE-REORDER.md`), wrapping labels, refresh on expand and reload commands, owner key
hooks, async rename feedback, `canRename` and server rendering. A tree that draws all its rows asks
for a branch's children as the branch opens, not once its loading row comes into view
(UIC-TREE-2.4).
