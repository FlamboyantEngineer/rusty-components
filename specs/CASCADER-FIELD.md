# Cascader field

Reference: ui-components `specs/CASCADER-FIELD.md`, `labs/reference/cascader-field.css`.

`CascaderField` chooses one leaf of a hierarchy through adjacent panels, one per level. Its value
is the path of option ids from the top level down to the chosen leaf (`Option<Vec<String>>`). It
builds on the field base ([FIELD.md](FIELD.md)). Options are plain data (`CascaderOption`: id,
label, optional description, icon, disabled, children, `has_children` and `load_failed`); an
option with children, or with `has_children`, is a branch, every other option a leaf, and only a
leaf is chosen.

Not ported: numeric ids (ids are strings), shortcuts on options, restore, undo and the field
menu, form values, an owner's open state, reloading loaded branches on each opening, aborting
loads, right-to-left mirroring and locales other than English.

## RC-CASCADER-FIELD-1 Field

- **1.1** The control is a button at least 12 rem wide named by the label, whose value is the
  chosen path's labels joined by ` / ` (the leaf in the strong weight, a long path ending in an
  ellipsis), or the placeholder ("Select an option"). A path id whose option is not known shows
  as itself. A disabled trigger is disabled; a read-only one stays focusable but opens nothing.
- **1.2** Ids are compared within their level, so two levels can reuse an id. A disabled option
  is marked disabled, skipped by the arrow keys and never chosen or opened. A stored path still
  displays its labels but stops before a disabled option when opened, without loading it. If
  the focused option or an ancestor becomes disabled while open, focus moves to the closest
  enabled parent or the first enabled top-level option. Each option shows its icon, label and
  description. A branch also shows a forward glyph and is described as "Opens more options",
  outside its name.
- **1.3** Delete or Backspace on the focused trigger clears an optional value; a required field
  ignores them.

## RC-CASCADER-FIELD-2 Panels

- **2.1** Pressing the trigger (or Enter or Space) opens a popover below its start edge holding a
  dialog named by the label: one panel per level of the active path (12 rem wide, scrolling past
  18 rem, a border between panels), each a listbox named by the label (top level) or by the
  option that opened it. Opening starts the active path at the chosen value and focuses its leaf,
  else the first enabled top-level option. Up and Down, Home and End move within a level;
  typing moves to the next option whose label starts with the typed text (RC-LIST-ROW-3.2); Right opens the
  focused branch and moves into its level, on its first enabled option; Left returns to the
  option that opened the level. Escape or a press outside closes and Escape returns focus to the
  trigger. Locking the field closes the popover.
- **2.2** Enter, Space or a press on a branch makes it its level's active option (selected) and
  opens its level, closing deeper levels. On a leaf it sets the value to the path down to it,
  closes the popover and returns focus to the trigger; choosing the chosen leaf again reports a
  change and closes.
- **2.3** In a level of more than 100 options only the options in view, about three past each edge,
  and the focused one are drawn and in the accessibility tree; the panel keeps its full height, and
  the keys and typing reach every option.

## RC-CASCADER-FIELD-3 Loading children

- **3.1** A branch with `has_children` and no children asks for them through
  `load_requested` (its path of ids) the first time it shows in an opening, by a press, Right or
  as the chosen path opens; focus waits on it and moves into its level once the caller fills in
  `children`. The wait ends when the reader moves or presses another option, so a branch that is
  loading or failed never holds them. While it waits its panel shows a "Loading" status; with
  `load_failed` it shows "Could not load these options" and a Retry button, reached with Tab,
  which asks again, puts focus back on the branch and waits. A level with no options
  shows "No results".
