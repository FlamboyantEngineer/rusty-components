# Spinner, progress bar and seek bar

## RC-PROGRESS-1 Spinner

- **1.1** The ring of ui-components' spinner (r 13, stroke 4 in a 32 box) drawn as an arc that grows
  from nothing to 70% of the ring and back while its start runs round, over two turns on
  `--ref-ease-spin` per `--ref-duration-spin`. Still, and under reduced motion, it is a quarter arc
  from the top.
- **1.2** It takes `--ref-spinner-size` and the text color unless `size` and `color` say otherwise,
  and is a progress indicator named "Loading".

## RC-PROGRESS-2 Progress bar

- **2.1** A rounded border-colored track (4, 6 or 8 px) filled to the value with the accent, or
  success once complete, or the tone's fill; an optional label and, unless turned off, the
  percentage above it (`showValueLabel` defaults to on for a linear bar), which reads 100% only once
  the work is complete: 299 of 300 reads 99%. An indeterminate bar never
  shows a percentage. The value runs from 0 to 1 and is held to that range, 0 for one that is no finite number; the bar takes the
  available width, at least 80 px, unless `width` sets it.
- **2.2** An indeterminate bar slides a 40% fill across the track every `--ref-duration-loop`.
- **2.3** A new value eases the fill's width over `--ref-duration` ([MOTION](MOTION.md)).
- **2.5** A label longer than the room the percentage leaves, less 8 px, wraps there and makes the
  bar taller.
- **2.4** It is a progress indicator named by its label, whose value is the percentage, from 0 to
  100, and whose text is the one drawn; an
  indeterminate bar reports no value.

## RC-PROGRESS-3 Seek bar

ui-components has no counterpart: a progress bar the reader moves, as the timeline of a player.

- **3.1** `ProgressBar::seek(&mut position, range)` binds the bar to a place in a range of numbers and
  `ProgressBar::steps(&mut step, count)` to one of `count` steps, from 0. A click puts the position
  under the pointer and a drag follows it from the press on, held to the ends; among steps it is the
  nearest one. The bound value is written only when the reader moves it, and the response then says
  `changed()`. A position outside the bounds shows at the nearest end and one that is no number at
  the start, neither written back. A range whose end is no finite number, or that ends before it
  starts, has one place; finite ends as far apart as `-f64::MAX..=f64::MAX` are a range like any
  other.
- **3.2** With focus, Right and Up go one step on and Left and Down one back, Page Up and Page Down ten
  (among steps a tenth of them, at least one), Home and End to the ends. A step of a range is a
  hundredth of it unless `key_step` sets it. The bar takes these keys from what surrounds it, and
  leaves them alone with a modifier held. A press focuses the bar; keyboard focus draws the ring.
- **3.3** It is a slider named by its label with the position, the ends and the step as numbers, and as
  text what `format_position` writes: without it the percentage of a range and `3 of 10` of steps
  (`0 of 0` for a bar of no steps).
  Assistive technology moves it too (RC-FOCUS-2.1).
- **3.4** It draws the track of its size with a thumb (10, 14, 16 or 20 px, the zoom control's), as tall
  as a control of that size, so the whole height takes the pointer. The fill ends at the thumb,
  without easing, and stays the accent at the end. The thumb keeps inside the bar, which is as
  narrow as `width` asks, down to its thumb, so it never lies on its neighbours.
- **3.5** The label shows above the bar unless `show_label(false)`, which still names it, and the
  position's text only with `show_value(true)`. `ui.add(bar).tooltip(…)` explains it on hover and
  keyboard focus.
- **3.6** A bar with one place, or in a disabled scope, draws dimmed, takes no press or focus and is
  a disabled slider.
