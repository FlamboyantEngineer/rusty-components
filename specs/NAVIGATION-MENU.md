# Navigation menu

Reference: ui-components `specs/NAVIGATION-MENU.md`, `labs/reference/navigation-menu.css`.

## RC-NAVIGATION-MENU-1 Structure

- **1.1** `NavigationMenu` draws a navigation landmark named by its label, holding a wrapping
  row of top-level links and items, 4 px apart.
- **1.2** An item draws a trigger button (its label and a chevron that turns up while open, see 1.4) and,
  while open, its panel under the row: raised, bordered, rounded, shadowed, 16 px inside, at most
  560 px wide. A disabled item refuses presses and hover and its panel stays closed.
- **1.3** `NavigationLink` is a link: at the top level drawn like a trigger, in a panel as its
  label over a muted description. `current` draws it in the accent ink, underlined.
  It opens in the same tab, or in a new one with Ctrl or Cmd.
- **1.4** The chevron turns half a turn as the panel opens and back as it closes, over
  `--ref-duration-fast` (`.ui-navigation-menu__indicator`, [MOTION](MOTION.md)).
- **1.5** One panel box eases its width and height to the open panel's size over
  `--ref-duration`, so moving between items resizes it; its content is clipped to the box while
  it moves. A panel opening first takes its size at once.
- **1.6** For assistive technology a trigger says whether its panel is open, the panel is a group
  named by its trigger, and a `current` link is the current page (`aria-current="page"`).

## RC-NAVIGATION-MENU-2 Opening and closing

- **2.1** At most one panel is open. The menu keeps the open item's id, or the caller does with
  `show_with`; the response reports it and whether it changed.
- **2.2** A press, Enter or Space on a trigger opens its panel, or closes it when open. Tab moves
  into the open panel after its trigger. A pressed trigger takes focus.
- **2.3** With `open_on_hover` (the default), a mouse resting on an item for 200 ms opens it;
  while the pointer has a panel open, moving onto another item switches at once. The panel closes
  300 ms after the pointer leaves the item and its panel. A press on a trigger whose panel the
  pointer opened pins it, as does focus moving into the panel; a pinned panel ignores the pointer
  leaving. Touch never opens by hover.
- **2.4** Escape in a trigger or the panel closes it, not the overlay around the menu (RC-OVERLAY-2.1),
  and focuses its trigger. A press outside the menu, focus moving outside it and following a link
  close the open panel. A menu, list or popover opened from the panel counts as inside it while it
  is open, for the press, the pointer and the focus, also where it reaches past the panel's edge.
- **2.5** An open id naming no item leaves every panel closed.

Not ported: the column layout of narrow containers, and `openDelay` and `closeDelay` as settings (the
times are fixed, 2.3).
