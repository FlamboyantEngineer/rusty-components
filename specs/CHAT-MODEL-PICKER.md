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
  with a chevron, labelled by the model and, while the model takes an effort, " · " and the
  effort ("Balanced · High"), muted and in the medium weight as a whole. It is named, and hinted, "Model: Balanced, High
  effort" ("Model: Classic" without an effort) and reports a menu popup and whether it is open.
- **1.3** Disabled: `enabled(false)` disables the trigger, which stays focusable, and closes an
  open menu; a disabled composer disables it too, not focusable.
- **1.4** In a composer: `controls.model_picker` disables it with the composer and, while the row is
  compact, shows the model's glyph alone (else Sparkles), named and hinted the same.

## RC-CHAT-MODEL-PICKER-2 Menu

- **2.1** Sections: the menu opens above the trigger's start (below when there is no room), at
  least 280 px wide (200 px in the submenus style): a section headed "Model" with a row per model
  of the `Common` group, then, while the current model takes an effort, a section headed
  "Effort" with a row per effort it takes, then, while a model is in the `More` group, a "More
  models" row (RC-CHAT-MODEL-PICKER-5.1). Each section is a single choice whose current row is
  checked; a part with nothing to show is left out.

## RC-CHAT-MODEL-PICKER-3 Rows

- **3.1** Choosing an available model or an effort reports it, closes the menu and returns focus
  to the trigger; Escape or a press outside closes it.
- **3.2** Models: a row shows the model's glyph, its label followed by its `chip`s (small badges
  of their tone and glyph, RC-MENU-2.7), its description and its `shortcut` at the row's end. An
  unavailable model (`disabled(true, reason)`) shows its reason in place of its description
  (its description without one), stays reachable by keyboard, and cannot be chosen: a press changes
  nothing, reports nothing and leaves the menu open.
- **3.3** Efforts: a model takes the efforts its `efforts` ids name, in the picker's order: all of
  them when it names none, none when its list is empty, and none for any model without picker
  efforts. An effort's row shows its label, its chips and its description.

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
  when given and persisted with the `persistence` feature. Pickers with one key share the choice,
  wherever they are drawn; without a key each keeps its own. A controlled value is never stored; a
  stored one no longer listed, available or taken falls back as above.

## RC-CHAT-MODEL-PICKER-5 Layout (UIC-CHAT-23.5 to UIC-CHAT-23.8)

- **5.1** Submenus style: `menu_style(Submenus)` leaves the common models unheaded and makes the
  efforts, while the model takes one and they are rows, an "Effort" row ending in the current
  effort's label that opens a submenu of the efforts. In both styles the `More` models are a
  "More models" row, ending in the current model's label while it is one of them, that opens a
  submenu of them. Choosing in a submenu reports it and closes the whole menu. In the submenus
  style a separator stands between the parts and every check sits at the row's end
  (RC-MENU-2.8). Without `menu_style`, a picker a chat with the assistant preset places through
  `controls.model_picker` takes the submenus style; any other takes sections.
- **5.2** Order: `order` sets the order of the parts (`Models`, `Effort`, `More`); each is drawn
  once, at its first place, and the parts it leaves out follow in that default order.
- **5.3** Effort slider: `effort_display(Slider)` draws the efforts the model takes, while it takes
  one, as a slider in the menu's popup instead of rows: above the menu when `Effort` comes first in
  the order, below it otherwise, apart by a separator, as wide as the menu. A header shows "Effort"
  (muted) and the current effort's label; the 20 px rounded track has a dot per step, a fill up to
  the current one and a 24 px round thumb (`.ui-chat-model-picker__slider-*`). It is a slider named
  "Effort" whose value is the effort's label. A press or drag on the track, or the arrow keys, Home
  and End while it has focus, choose the effort at that step, report it and keep the menu open. A
  model that takes one effort shows it disabled.
- **5.4** Info text: `models_info`, `effort_info` and `more_models_info` lead their part with
  muted, wrapping info text (RC-MENU-2.9): the common models, the efforts' section or submenu,
  the More models submenu; the slider shows `effort_info` below its track.
- **5.5** Slider fills: the slider's steps are the host's efforts the model takes, as many as it
  lists, with its labels, in its order. Any effort's `slider_fill`, at any step, gives the slider's fill a distinct look while
  that effort is chosen: `Gradient`, accent to category 2 (blue to purple) from the start of the
  track, or `Sparkles`, that gradient with eight four-pointed sparkles floating up through it.
  `animated` (on by default) lets them float; with `animated(false)` or reduced motion they rest
  on the fill's middle. Every step keeps its dot, inside the fill as beyond it, except while a
  `Sparkles` fill is chosen: then the slider draws no dots, only the sparkles (UIC-CHAT-23.9).
- **5.6** Slider motion: while `animated`, a new step (a press on a step or the track, a drag or
  a key) glides the thumb and the fill to it over the theme's duration, ease-out; with
  `animated(false)` or reduced motion they move at once (UIC-CHAT-23.10).