# Select field

Reference: ui-components `specs/SELECT-FIELD.md`, `labs/reference/select-field.css`.

`SelectField` is a field whose control, a trigger, opens a list of options to choose one value
or several. It shares the field around a control (label, description, validation and dirty
state, `specs/FIELD.md`) and the picker list, rows and chips with the combobox
(`specs/COMBOBOX.md`).

Not ported: remote search through a source (`loadItems`, paging, search status, remembered
options), custom option content, list virtualization (the list scrolls within 320 px), the
previous-value line and restore button, bulk membership (indeterminate options), native
presentation, the composed parts, form values and popup attributes; in the tree, lazy branches
(`hasChildItems`, `onLoadChildren`) and virtualization.

## RC-SELECT-FIELD-1 Field

- **1.1** The trigger is a combobox named by the field's label, with the shown text as its value;
  the field puts the label, description and message around it (`label_layout`, `size`, `width`).
- **1.2** `SelectField::single` writes one id or none, `SelectField::multiple` a list of ids
  (duplicates are dropped). Every pick, chip removal and clear commits at once and reports
  `changed`. With `committed`, the frame shows the dirty mark while the value differs from it;
  without, the first value is the committed one, and so is a value the caller changes while the
  field has no focus (another record, a late load) from then on.
- **1.3** `required` reports an empty value as invalid ("A value is required."), `error` adds a
  caller's message, both shown as `validation_mode` allows. Read only draws the dashed inactive
  frame, disabled the inactive fill; neither opens the list. Focus moving from the trigger into
  the open list's search box does not leave the field.

## RC-SELECT-FIELD-2 Trigger

- **2.1** The trigger shows the chosen option's icon and label, a multiple select's count
  ("2 selected"), or the placeholder (default "Select an option", else `empty_label`) in the
  muted color. A value no option names shows its id in italics. A text wider than its room ends in an
  ellipsis before the chevron, and shows whole in a tooltip while the list is closed.
- **2.2** Without `full_width`, the trigger is as wide as its longest option, placeholder or count
  plus its padding, the icon room, the chevron and the border, within the room available.
- **2.3** With `full_width`, the trigger takes the field's whole width, less the clear button's room
  while that shows, so that selects under each other end in line whatever they list.

## RC-SELECT-FIELD-3 List

- **3.1** Pressing the trigger, or ArrowDown or ArrowUp on it, opens the list under the trigger,
  at least as wide as it, highlighting the chosen option or else the first. Arrow keys move the
  highlight past disabled and blocked options; Enter (and Space without a search box) picks it.
  Home and End go to the first and last option, Page Up and Page Down move by a list's height,
  with the search box focused too.
  While the list is open the trigger, or its search box, names the highlighted option as its
  active descendant.
  Pressing the trigger focuses it, and while it has focus the arrow keys, sideways too, never move
  focus to a neighbour.
- **3.2** Options show their icon, label and description; disabled options are muted and cannot
  be picked. Every option is a list option reporting whether it is chosen; a list
  of more than 100 rows holds those near the view (3.7).
- **3.3** Picking in a single select sets the value, closes the list and returns focus to the
  trigger. `empty_label` adds a first option that clears the value.
- **3.4** Picking in a multiple select toggles the option, draws a checkbox on each row and keeps
  the list open. A press on a row leaves the keyboard with the trigger or the search box, so the
  arrows and Enter go on from that row.
- **3.5** `filterable` leads the list with a search box ("Filter {label}") that filters options by
  label, ignoring case and accents. It is on by default past ten options and takes focus each
  time the list opens. A key that opened the list appears only once. With no match the list
  says "No results".
- **3.6** Escape, a press outside the trigger and the list, the keyboard moving on or the trigger
  scrolling out of sight (RC-OVERLAY-1.7) closes the list without changing the value; Escape
  returns focus to the trigger. A printable key on the closed trigger opens the
  filterable list with that text and highlights the first match, or picks the next option starting with it; letters typed within
  a second add up, case and accents aside.
- **3.7** A list of more than 100 rows (options and headings) draws, and hands to assistive
  technology, only the rows within a list's height of the view and the highlighted one; each
  option says its place among all of them. The scroll bar spans every row, each counted at its
  usual height until it has been drawn. The arrows, Home, End, the page keys, typed letters and
  the search box still reach every option, and the highlighted one stays in view while the rows
  around it are measured. A list of 100 rows or fewer draws them all.

## RC-SELECT-FIELD-4 Chips

- **4.1** A multiple select names its values as chips, after the select by default.
- **4.2** A chip's remove button ("Remove {label}") takes its value out and keeps focus on the
  trigger.
- **4.4** `chip_placement(ChipPlacement::Inside)` draws the chips inside the frame, before the
  trigger's chevron.

## RC-SELECT-FIELD-7 Groups

- **7.1** Sections list their options under a muted header; filtering drops empty sections.

## RC-SELECT-FIELD-8 Clearing and limits

- **8.1** `clearable` ends the frame with a round clear button ("Clear {label}") while an
  editable, optional select has a value; it empties the value and focuses the trigger.
- **8.2** `max_values` caps a multiple select: once reached, the unchosen options are disabled
  until a value is removed.

## RC-SELECT-FIELD-9 Tree: trigger and list

- **9.1** `tree(nodes)` chooses among the tree's `TreeNode`s (`specs/TREE.md`: id, label, icon,
  disabled and children are read) instead of options; the field, trigger, clear button and
  validation stay as above.
- **9.2** The list is a tree named by the label, led by the search box, and at least as wide as its
  deepest row. Rows indent 20 px a level and lead with a 20 px expand button (a spacer on leaves);
  each is a tree item reporting its level, whether it is chosen and, for branches, whether it is
  expanded. Every opening starts with the search empty and the ancestors of the chosen nodes
  expanded.
- **9.3** In a single choice, pressing a leaf, or Enter on it, makes it the value, closes the list
  and focuses the trigger.
- **9.4** `value_display(ValueDisplay::Path)` reads a chosen node as its ancestors' labels and its
  own joined by `/` (`Europe/Norway/Oslo`), in the trigger and the chips; the default reads its
  label.
- **9.5** A chosen id no node names reads as the id itself, in italics.
- **9.6** Pressing a branch row, or Enter on it, or its expand button, expands or collapses it and
  chooses nothing. Right expands the highlighted branch or steps to its first child; Left
  collapses it or steps to its parent (while the search box is empty). With
  `selectable_branches`, a press on an expanded branch chooses it.

## RC-SELECT-FIELD-10 Tree: search and multiple choice

- **10.1** Text in the search box shows the nodes whose label holds every word, with their
  ancestors and descendants, all expanded.
- **10.2** A multiple tree choice draws a checkbox on every row and keeps the list open. With
  `selection_propagation` (the default), choosing a node chooses its descendants, a branch is
  chosen exactly when all its children are and partly chosen branches show a dash; the value holds
  leaves only unless `selectable_branches`. Without propagation each row is chosen on its own. A
  branch's checkbox chooses; a press elsewhere on a branch row expands it. The trigger counts the
  chips.
- **10.3** With propagation the chips name each chosen node whose parent is not chosen; removing a
  chip removes that node with its descendants and ancestors.

## RC-SELECT-FIELD-11 Values of any type

An addition of this port, for a caller whose choices are values rather than ids.

- **11.1** `ValueSelect` is a select field over any type that can be compared and cloned. An option is
  a value with a label (`ValueOption`, or a pair of the two), and optionally a description, an icon, a
  color, a section it stands under and whether it is disabled. The option equal to the value is the
  chosen one; where none is, the trigger shows the placeholder, and a `multiple` value keeps a chip
  named "Unlisted value" that removes it. `response.changed()` tells a pick.
- **11.2** `single` always holds a value, `optional` one or none (`clearable`, `empty_label`),
  `multiple` several in the order picked. The search box, the keys, the long lists, the chips and the
  field around it are those of the select field. `dirty` marks the field, whose committed value the
  caller compares itself.
- **11.3** `options_with` takes a closure that builds the options and one that gives the option of a
  chosen value. The first is called only while the list is open, and in a pass whose press, key or
  request of assistive technology can open it; hovering or focusing the field calls it never. A
  chosen value that the built options lack keeps the name the second gives. The trigger is then as
  wide as the chosen option, or with `full_width` as the field.
