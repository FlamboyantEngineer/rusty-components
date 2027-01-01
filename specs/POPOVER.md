# Popover

## RC-POPOVER-1 Panel

- **1.1** A popover is a dialog floating against its trigger: an optional header with the title
  and a close button, then the content. It is at most 320 px wide; the header pads 10 px 12 px 0,
  the body 8 px 12 px 12 px (12 px all round without a header).
- **1.2** It toggles with its trigger (state kept by the popover) or shows while the caller's
  `open` is true against any anchor rectangle (`show_open`).
- **1.3** It sits on the bottom of its trigger by default, 8 px away (7 px with an arrow), placed
  and flipped as RC-OVERLAY-1.1 says. `offset` sets that distance, `cross_offset` shifts the panel
  along the side, and `should_flip(false)` keeps it on its side.
- **1.4** `show_arrow` draws an arrow pointing at the trigger (RC-OVERLAY-1.2).
- **1.5** The response reports whether it opened or closed this pass, and why it closed.
- **1.6** `match_trigger_width` makes the panel as wide as its trigger.
- **1.7** `flush` lays the content against the panel's border without the body's padding, for
  content that lays out its own margins, such as the emoji picker.
- **1.8** The state the popover keeps goes with its trigger: one whose trigger is not drawn any more
  (its page changed) is closed when the trigger comes back.
- **1.9** For assistive technology the trigger opens a dialog, and is expanded while it is open.

## RC-POPOVER-2 Dismissal

- **2.1** Escape (unless disabled), a press outside, the close button and the content's `Close`
  close it; focus returns to the trigger (RC-OVERLAY-3.3). An Escape it refuses leaves keyboard
  focus where it was.
- **2.2** A modal popover (the default) traps focus and blocks presses beneath it; the press that
  closes it outside goes no further.
- **2.3** A non-modal popover leaves the page usable: no trap, presses outside go through, and it
  closes when focus, once it has moved in, leaves both it and its trigger, or the trigger scrolls
  out of sight. In the browser a press on the page takes focus; here a press outside closes it
  whatever it lands on. A list or menu opened inside it is no outside.
- **2.4** Opening moves focus to the panel itself, or with `initial_focus(InitialFocus::First)` to
  its first focusable element, such as a picker's search field.
- **2.5** It closes when its trigger is disabled, by itself or by the region around it (a
  `LoadingRegion` that starts to block).
- **2.6** A press outside that closes a list or a menu opened over it, such as the context menu of a
  row in it, closes that alone, and focus stays in the popover whatever the press landed on; the next
  press outside closes the popover.

## RC-POPOVER-3 Naming

- **3.1** The title is a level 2 heading and the dialog's name; without one, `label` names it.
  Headings in the content start at level 3.
- **3.2** The close button is an icon button named "Close".

Not ported: a header composed of the caller's own parts (UIC-POPOVER-3.5) and `containerPadding`.
