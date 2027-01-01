# Chat Approval Picker

No ui-components original: its look and behaviour follow the [chat model picker](CHAT-MODEL-PICKER.md)
and the [menu](MENU.md), whose tokens and lengths it takes unchanged.

`ChatApprovalPicker` is a compact composer control showing how much an assistant may do without
asking, and a menu to change it. The levels are the host's own (`ChatApprovalLevel`): any number,
each with its id, label, description and glyph. The level is controlled: the host passes the one in
force, and a choice comes out in the response (`changed`). Among a message composer's controls,
`controls.approval_picker(ui, picker)` places it; a [chat](CHAT.md) places it from its `approval`,
and a [chat controller](CHAT-CONTROLLER.md) keeps the level and applies it.

## RC-CHAT-APPROVAL-PICKER-1 Trigger

- **1.1** Without levels nothing draws.
- **1.2** Trigger: a small ghost button with the glyph of the level in force when it has one, its
  label and a chevron. It is named "Approval: Ask first", hinted with the level's description (its
  name without one), and reports a menu popup and whether it is open. `label` replaces "Approval".
- **1.3** Disabled: `enabled(false)` disables the trigger, which stays focusable, and closes an open
  menu; a disabled composer disables it too, not focusable.
- **1.4** In a composer: `controls.approval_picker` disables it with the composer. While the row is
  compact it drops its chevron and keeps the level's label, unlike the other controls, so that the
  reader sees what the assistant may do. Only where the label would run into the controls at the
  row's end does a level with a glyph show that alone, with its name and hint.

## RC-CHAT-APPROVAL-PICKER-2 Menu

- **2.1** The menu is headed by the label ("Approval") and has a row per level in the host's order:
  its glyph, label and description, with a check at the end of the one in force.
- **2.2** Choosing another level reports it and closes the menu; choosing the one in force closes the
  menu and reports nothing; Escape or a press outside closes it.
- **2.3** An unavailable level (`disabled(true, reason)`) shows its reason in place of its description
  (its description without one), stays reachable by keyboard and cannot be chosen.

## RC-CHAT-APPROVAL-PICKER-3 State

- **3.1** The level in force: the given one while listed, also when it is unavailable; else the first
  available level; else the first.
