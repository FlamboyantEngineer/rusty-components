# Tour

## RC-TOUR-1 Steps

- **1.1** A step has a title, its content, a target (a widget by id, a rectangle or nothing) and
  a preferred placement.
- **1.2** Each step is a small dialog, 300 px wide and padded 12 px, against its target with an
  arrow; a step without a target is centred on the screen. The title is a level 2 heading beside
  the position ("2 of 4").
- **1.3** A spotlight dims the screen except the target, ringed 4 px in the accent ink; without
  a target the whole screen dims.
- **1.4** Moving to a step with another target glides the spotlight there over `--ref-duration`
  ([MOTION](MOTION.md)).
- **1.5** A step whose target is out of sight (scrolled out of its area, or beyond the window)
  shows like one without a target: centred, without an arrow, so its buttons can be reached. It
  moves to the target once that shows.

## RC-TOUR-2 Navigation

- **2.1** The footer has Skip at the start (on every step but the last) and Back (from the second
  step) and Next at the end; the last step's Next reads Finish.
- **2.2** Next and Back move the step; Finish and Skip close the tour and report it.
- **2.3** Escape skips the tour.
- **2.4** Finishing or skipping sets `open` false, as the owner may; the step of a tour that closes
  returns to 0.
- **2.5** Each step takes focus when it shows (RC-OVERLAY-3.1), and closing returns it to the
  opener.

## RC-TOUR-3 Options

- **3.1** With a persist key, finishing or skipping is remembered in egui's memory (persisted
  with the `persistence` feature); `Tour::completed` reads it and `Tour::reset_completed` forgets
  it.
- **3.2** A non-modal tour leaves the page usable, so the reader can try the target; a modal tour
  traps focus and blocks the page.

Differences from ui-components: no prepare callback, no target timeout and no scrolling the
target into view.
