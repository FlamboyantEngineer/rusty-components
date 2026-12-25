# Drawer

## RC-DRAWER-1 Panel

- **1.1** A drawer is a raised panel that slides in from a viewport edge over a page it blocks,
  under the scrim: a header (title and optional close button), a scrolling body and an optional
  footer. It slides in and out over the normal duration.
- **1.2** It rests against the end edge by default, or the start, left, right, top or bottom
  edge; start is the left edge and end the right one, as egui lays text out left to right.
- **1.3** Beside a side edge it is 320, 400 (the default) or 560 px wide, at most 48 px short of
  the screen; against the top or bottom it is 30, 50 or 80 percent of the screen high, with the
  two corners away from that edge rounded.
- **1.4** Its inner side has a border; the header pads 16 px 16 px 8 px, the body 8 px 16 px
  16 px, the footer 12 px 16 px under a border.

## RC-DRAWER-2 Dismissal

- **2.1** Escape, a press on the scrim and the close button close it, reporting why; focus
  returns to the opener. It traps focus while open (RC-OVERLAY-3.2).
- **2.2** `escape_dismiss_disabled` and `outside_dismiss_disabled` refuse one way each.
- **2.3** Dragging the panel toward its edge follows the pointer; released past a third of its
  size it leaves, reported as an outside press, otherwise it springs back.
  Escape gives the swipe up: the panel springs back and stays open.
- **2.4** `dismiss_disabled` refuses Escape, outside presses and swiping, and disables the close
  button; the content can still close it.
- **2.5** An Escape the drawer refuses leaves keyboard focus where it was.

## RC-DRAWER-4 Naming

- **4.1** The title is a level 2 heading that names the drawer; headings in its content start at
  level 3.
- **4.2** The footer follows the body and may close the drawer through its `Close`.

Differences from ui-components: no snap points and no nested drawer stack; egui has no reading
direction, so start and end do not swap in right-to-left text.
