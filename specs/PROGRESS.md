# Spinner and progress bar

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
