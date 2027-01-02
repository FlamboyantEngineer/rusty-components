# Overlays

The shared behaviour of popovers, hover cards, dialogs, drawers and tours. ui-components'
`FOCUS-SCOPE.md` and the overlay sections of `POPOVER.md` and `DIALOG.md` are the reference.

## RC-OVERLAY-1 Placement

- **1.1** A floating panel sits on its preferred side of its anchor, aligned to its centre, start
  or end, `offset` px away. When it does not fit there and flipping is on, it takes the opposite
  side if it fits there or that side has more room; it is then shifted to stay 12 px inside the
  screen, while its anchor shows. In a zoomed layer (an `egui::Scene`) it is placed against its
  anchor where that shows on the screen, itself at 100 %. Its size comes from the previous pass,
  and it is invisible on the first pass that does not know it yet. Its corner falls on a whole
  pixel, so at a fractional scale it keeps its place and size from one pass to the next.
- **1.2** An arrow is a 45° square of the panel's fill and border on the edge facing the anchor,
  pointing at the anchor's centre and kept clear of the panel's rounded corners.
- **1.3** An opening overlay (a floating panel from its first visible pass, a dialog and its
  scrim, the command palette) fades in over `--ref-duration-fast`, easing out (`ref-fade`,
  `ref-fade-in`, [MOTION](MOTION.md)).
- **1.4** The layer of a floating panel, or of a non-modal dialog, covers the panel, so the pointer finds it above the page: the
  mouse wheel over a list inside it scrolls that list, not the page beneath.
- **1.5** A floating panel is no taller than the room on the side it takes (React Aria's
  `maxHeight`): a list inside it shortens and scrolls, other content scrolls as a whole and follows
  keyboard focus. It opens at its top, and a widget focused as it opened keeps the keyboard when
  the panel starts to scroll. With less than about three rows of room on either side it covers its
  anchor rather than leave the screen.
- **1.6** A panel above its anchor, or centred on it, whose content grows or shrinks is drawn at its
  new place in the same frame: its foot stays at the anchor.
- **1.7** The list, calendar or picker a field opens and a dropdown menu's or select's menu close
  once the keyboard moves to a widget that is neither the trigger nor in them, as Tab past their
  last stop does; that widget keeps the focus. A menu closes this way only for Tab. They, a
  combobox's list and a non-modal popover also close once their trigger has scrolled wholly out of
  sight; a field whose popup held the keyboard then takes it back on its trigger. Focus that was
  elsewhere when the popup opened, as after a press on the trigger, does not close it.

## RC-OVERLAY-2 Escape

- **2.1** Open overlays form a stack in the order they opened. Escape closes only the newest, and
  only when no egui popup is open inside it and no widget drawn before took the key. The list,
  calendar or panel of a picker is one of them, and a menu takes the Escape that closes it, so one
  press closes the picker or menu and leaves the dialog, drawer or popover around it open. So do
  a drag, a keyboard move, a column resize and a cell edit: they take the Escape that ends them. A
  panel that stays beside the reader's work (a floating toolbar) is none.

## RC-OVERLAY-3 Focus

- **3.1** Opening an overlay moves focus into it: to its first focus stop, to the overlay itself
  or nowhere, as the overlay's initial focus says. An overlay opened by the pointer shows no focus
  ring on the stop it focused.
- **3.2** A modal overlay traps focus: Tab and Shift+Tab cycle through its focus stops, and the
  layers beneath it take no presses. The newest modal overlay lies over every older one, also when a
  press brought the older one to the top as it opened; so does a list, calendar or panel opened in
  one. The overlay itself, which takes focus as it opens, is no stop
  once focus has gone on to a control.
- **3.3** Closing, by the reader or by the host, returns focus to the widget that opened it (the one
  the pointer clicked, or the one that had focus), when focus was inside the overlay or nowhere;
  focus the reader moved elsewhere stays there. Closing a dialog opened from a dialog returns focus
  into the one beneath. An opener that cannot take it, because what the reader did disabled or
  removed it, hands it to the next control after it in its layer, else to the nearest before it.
  The page stays where it is (RC-FOCUS-1.3).
- **3.4** For assistive technology the overlay is one node with its role and name that holds
  everything in it, marked modal when it blocks the page; the page beneath a modal overlay is then
  hidden, but for the messages of live regions.
- **3.5** An overlay the host stops drawing, instead of telling it to close, is closed: focus returns
  as above, and showing it again is a new opening.
- **3.6** The list, calendar, picker or panel a field, a table's column filter, a filter bar or
  a navigation menu keeps open goes with it:
  one that is not drawn any more (its page changed) is closed when it comes back, and a field reports
  it closed. An item a caller holds open (`NavigationMenu::show_with`) stays the caller's.
- **3.7** What a field opens beside its options is one dialog, named by the field, that holds its
  controls: a date's calendar, a period's page, a color's picker and a cascader's panels. The emoji
  picker is one, too, in place or in its trigger's popover.

Differences from ui-components: egui has no DOM order, so the stops of an overlay follow the order
in which it draws them.
egui may run a pass again with the same input; focus returned on close is asked for again in the
following passes while nothing has it, so a replayed Escape cannot drop it. A press in egui gives
most widgets no focus, so the clicked widget counts as the opener.
