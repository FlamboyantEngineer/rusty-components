# Spinner and progress bar

## RC-PROGRESS-1 Spinner

- **1.1** The ring of ui-components' spinner (r 13, stroke 4 in a 32 box) drawn as an arc that
  grows from nothing to 70% of the ring and back while its start runs round, over two turns on
  `--ref-ease-spin` per `--ref-duration-spin`. Still, and under reduced motion, it is a quarter arc from the top.

## RC-PROGRESS-2 Progress bar

- **2.1** A rounded border-colored track (4, 6 or 8 px) filled to the value with the accent, or
  success once complete, or the tone's fill; an optional label and, unless turned off, the
  percentage above it (`showValueLabel` defaults to on for a linear bar).
- **2.2** An indeterminate bar slides a 40% fill across the track every `--ref-duration-loop`.
- **2.3** A new value eases the fill's width over `--ref-duration` ([MOTION](MOTION.md)).
