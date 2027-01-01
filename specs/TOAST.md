# Toast

## RC-TOAST-1 Queue

- **1.1** A `ToastQueue` holds toasts the host adds whenever its logic decides; `add` puts a toast
  first and returns its key. Clones share the queue.
- **1.2** A toast closes itself after its timeout (the queue's `default_timeout`, 5000 ms unless
  set; none for a pending toast or with a timeout of 0). Its lifetime starts on the first pass that
  shows it, however long the window rested before; a waiting toast's starts when its turn comes.
  Timers pause while the region is hovered or holds focus.
- **1.3** Adding a toast with the id of one still open replaces it: the old toast plays its exit
  without a closed report, and the new one comes first.
- **1.4** `close` closes one toast: it plays its exit over the fast duration and is then reported
  by `take_closed`. `clear` takes all of them out at once, without an exit or a report.
- **1.5** `update` changes a toast's content where it is; a new timeout counts from
  the next pass that shows it.
- **1.6** A new toast fades in from 12 px below over `--ref-duration`, easing out
  (`ref-toast-enter`); a closing toast fades out over its exit ([MOTION](MOTION.md)).
- **1.7** A queue keeps at most 20 toasts that would pass by themselves (with a timeout, without an
  action, not pending): one more takes the oldest out at once and reports it by `take_closed`. A
  toast is as old as its last message: an update brings a new one, so a long task's outcome is
  the newest, in its place.

## RC-TOAST-2 Region

- **2.1** A `ToastRegion` shows the newest toasts (5 by default) above every layer, 16 px from
  the bottom end of the screen, min(400 px, screen − 32 px) wide. It is a landmark named by its
  label.
- **2.2** Each toast is an atomic live region: a polite status for info and success, an
  assertive alert for warning and danger, busy while pending. A toast in the pile behind the
  newest is one too, with its whole text and without its buttons.
- **2.3** Piled, the newest toast shows whole and up to two older ones peek out behind it, each
  10 px higher and 5 % narrower. Hovering or focusing the region spreads them, newest at the
  bottom, 8 px apart.
- **2.4** `end_inset` keeps the region that much further from the end edge, beside a panel there
  whose controls have to stay free, such as a composer's buttons. With less than 400 px left it gets
  narrower, down to 240 px; with less than that it reaches over the panel, from 16 px off the start edge.

## RC-TOAST-3 Toast

- **3.1** A toast is a card tinted by its tone: the tone's glyph (a spinner while pending, or the
  caller's glyph), the title and the description, an optional tertiary action and a ghost
  dismiss button. It pads 10 px 10 px 10 px 12 px with 8 px gaps, everything centred on the
  text.
- **3.2** Pressing the action reports the toast in the response's `actions` and closes it;
  Dismiss reports it in `dismissed`.

## RC-TOAST-4 Swipe

- **4.1** A toast in a region follows the pointer dragged toward the end.
- **4.2** Released 50 px or more toward the end, it is dismissed; otherwise it springs back,
  as it does on Escape during the swipe.

Differences from ui-components: no promise toasts; the host updates a pending toast itself.
Not ported: F6 moving focus to the region, the direction and distance of a swipe as settings, and
another place for the region than the bottom end.
