# Chat Model Picker

Reference: ui-components `specs/CHAT.md` (Chat Model Picker, UIC-CHAT-22 to UIC-CHAT-24),
`labs/reference/chat.css`.

`ChatModelPicker` is a compact composer control showing the model the reader's messages go to and,
when that model takes one, its reasoning effort, with a menu to choose them. The host lists the
models (`ChatModelOption`) and efforts (`ChatEffortOption`) and reads the choice: controlled
(`model`, `effort`) or held by the picker, optionally across restarts (`persist_key`); changes come
out in the response (`model_changed`, `effort_changed`). Among a message composer's controls,
`controls.model_picker(ui, picker)` places it.

Not ported: type-to-select in the menu, Arrow Up on the trigger opening at the last item, hook
classes and caller attributes.

## RC-CHAT-MODEL-PICKER-1 Trigger

- **1.1** Without models nothing draws.
- **1.2** Trigger: a small ghost button starting with the model's glyph when it has one and ending
  with a chevron, labelled by the model (medium weight) and, while the model takes an effort, a
  muted " · " and the effort ("Balanced · High"). It is named, and hinted, "Model: Balanced, High
  effort" ("Model: Classic" without an effort) and reports a menu popup and whether it is open.
- **1.3** Disabled: `enabled(false)` disables the trigger, which stays focusable, and closes an
  open menu; a disabled composer disables it too, not focusable.
- **1.4** In a composer: `controls.model_picker` disables it with the composer and, while the row is
  compact, shows the model's glyph alone (else Sparkles), named and hinted the same.

## RC-CHAT-MODEL-PICKER-2 Menu

- **2.1** Sections: the menu opens above the trigger's start (below when there is no room), at
  least 280 px wide: a section headed "Model" with a row per model, then, while the current model
  takes an effort, a section headed "Effort" with a row per effort it takes. Each section is a
  single choice whose current row is checked.

## RC-CHAT-MODEL-PICKER-3 Rows

- **3.1** Choosing an available model or an effort reports it, closes the menu and returns focus
  to the trigger; Escape or a press outside closes it.
- **3.2** Models: a row shows the model's glyph, its label, a small info badge with `badge`, and
  its description. An unavailable model (`disabled`) shows its reason in place of its description
  (its description without one), stays reachable by keyboard, and cannot be chosen: a press changes
  nothing, reports nothing and leaves the menu open.
- **3.3** Efforts: a model takes the efforts its `efforts` ids name, in the picker's order: all of
  them when it names none, none when its list is empty, and none for any model without picker
  efforts. An effort's row shows its label and description.

## RC-CHAT-MODEL-PICKER-4 State

- **4.1** Model: the controlled model while listed; else the first available model among the held
  choice and `default_model`; else the first available model; else the first. Choosing another
  model reports `model_changed`.
- **4.2** Effort: the first of the controlled effort, the held one, `default_effort` and the
  model's default effort that the model takes, else its first. Choosing another reports
  `effort_changed`. Choosing a model that does not take the current effort moves it to the model's
  default effort, else its first, and reports the move; a model that takes it keeps it unreported.
  With a controlled model the choice is only requested: the fallback effort moves, and is
  reported, once the host passes the new model back; keeping the old model leaves the effort, and
  another choice, a controlled effort change or another `persist_key` drops the request.
- **4.3** Held choice: the uncontrolled model and effort live in egui's memory, under `persist_key`
  when given and persisted with the `persistence` feature. A controlled value is never stored; a
  stored one no longer listed, available or taken falls back as above.
