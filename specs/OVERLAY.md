# Overlays

The shared behaviour of popovers, hover cards, dialogs, drawers and tours. ui-components'
`FOCUS-SCOPE.md` and the overlay sections of `POPOVER.md` and `DIALOG.md` are the reference.

## RC-OVERLAY-1 Placement

- **1.1** A floating panel sits on its preferred side of its anchor, aligned to its centre, start
  or end, `offset` px away. When it does not fit there and flipping is on, it takes the opposite
  side; it is then shifted to stay 12 px inside the screen. Its size comes from the previous pass,
  and it is invisible on the first pass that does not know it yet. Its corner falls on a whole
  pixel, so at a fractional scale it keeps its place and size from one pass to the next.
- **1.2** An arrow is a 45° square of the panel's fill and border on the edge facing the anchor,
  pointing at the anchor's centre and kept clear of the panel's rounded corners.
- **1.3** An opening overlay (a floating panel from its first visible pass, a dialog and its
  scrim, the command palette) fades in over `--ref-duration-fast`, easing out (`ref-fade`,
  `ref-fade-in`, [MOTION](MOTION.md)).
- **1.4** A floating panel's layer covers the panel, so the pointer finds it above the page: the
  mouse wheel over a list inside it scrolls that list, not the page beneath.
- **1.5** The list, calendar or picker a field opens and a dropdown menu's or select's menu close
  once the keyboard moves to a widget that is neither the trigger nor in them, as Tab past their
  last stop does; that widget keeps the focus. A menu closes this way only for Tab. They, a
  combobox's list and a non-modal popover also close once their trigger has scrolled wholly out of
  sight; a field whose popup held the keyboard then takes it back on its trigger. Focus that was
  elsewhere when the popup opened, as after a press on the trigger, does not close it.

## RC-OVERLAY-2 Escape

- **2.1** Open overlays form a stack in the order they opened. Escape closes only the newest, and
  only when no egui menu or select is open inside it and no widget drawn before took the key.

## RC-OVERLAY-3 Focus

- **3.1** Opening an overlay moves focus into it: to its first focus stop, to the overlay itself
  or nowhere, as the overlay's initial focus says. An overlay opened by the pointer shows no focus
  ring on the stop it focused.
- **3.2** A modal overlay traps focus: Tab and Shift+Tab cycle through its focus stops, and the
  layers beneath it take no presses.
- **3.3** Closing returns focus to the widget that opened it, when focus was inside the overlay or
  nowhere; focus the reader moved elsewhere stays there.

Differences from ui-components: egui has no DOM order, so the stops of an overlay follow the order
in which it draws them, and the overlay's own node, which takes focus on open, is a Tab stop too.
egui may run a pass again with the same input; focus returned on close is asked for again in the
following pass so a replayed Escape cannot drop it.
