# Floating toolbar

Reference: ui-components `specs/FLOATING-TOOLBAR.md`, `labs/reference/floating-toolbar.css`.

Not ported: `targetKey` (egui places the toolbar again every frame), a trigger element (the caller
gives the target box itself), `rowRef` (focus a control in the row by its id), caller attributes
and hook classes.

## RC-FLOATING-TOOLBAR-1 Contract

- **1.1** `FloatingToolbar::new(id, label)` with `.open(true)` draws a raised panel with a border,
  `--ref-radius` and the shadow (`padding: 2px 4px`) on a foreground layer of its own against
  `.target(Some(rect))`, at `.placement(…)` (`top start` by default, 6 points away), flipped when
  it does not fit and kept inside the window. It is placed again every frame, so it follows the
  target as it scrolls or moves. While the target is outside `.clip(rect)` (the clip of the `ui`
  it is shown from by default, such as the scroller holding the target) or the window, the
  toolbar is not drawn, unless focus is in it, which keeps it; `.target(None)` keeps the last
  box and answer. Opening and moving it leave focus where it is, and it blocks nothing.
- **1.2** The panel holds a row of the caller's controls 2 points apart, a toolbar named by
  `label`; it is one Tab stop, and the arrow keys move focus among them
  (RC-FOCUS-1.6). `has_focus`,
  `focus_entered` and `focus_left` report focus on its controls. An Escape pressed while focus was
  in the toolbar, with no menu open and no input method composing, is taken and reported as
  `close`, for the caller to hide the toolbar and return focus; the toolbar does not draw that
  frame. A toolbar closed with focus inside forgets it, so at its next opening it follows its
  target again.
