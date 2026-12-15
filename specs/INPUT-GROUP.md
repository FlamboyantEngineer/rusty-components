# Input group

Reference: ui-components `specs/INPUT-GROUP.md`, `labs/reference/input-group.css`.

Not ported: the prompt submission hook (UIC-INPUT-GROUP-2), which belongs to the message
composer.

## RC-INPUT-GROUP-1 Composition

- **1.1** `InputGroup::input(&mut value)` and `InputGroup::textarea(&mut value)` frame a
  frameless input or textarea with addons in one field frame, named by `label`. `addon(align, …)`
  draws caller content at `InlineStart` (the default), `InlineEnd`, `BlockStart` (a full-width
  row above) or `BlockEnd` (below); addons on one edge keep the order they were added in, which
  is their reading and Tab order. `InputGroupText` is muted static text at 0.875 of the type.
  The frame shows the focus color and thin ring while the control has focus, the danger border
  while `invalid`, and the inactive fill while disabled.
- **1.2** Pressing plain addon content or the frame focuses the control; a button in an addon
  keeps its own press. `InputGroupButton::new` and `InputGroupButton::icon` are ghost buttons of
  size `xs`; `.size(Size::Sm)` makes them `sm`.
