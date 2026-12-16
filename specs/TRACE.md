# Trace

Reference: ui-components `specs/TRACE.md`, `labs/reference/trace.css`.

## RC-TRACE-1 Lines

- **1.1** `Trace` lays steps out in a column 6 px apart. A `TraceLine` draws an optional icon (a
  glyph, the spinner or an animated glyph), its title cut with an ellipsis and a description after it, 6 px apart,
  in muted text, read as its title and description. A running line's title reads in the text
  color, a pending line's icon is faded and a failed line reads in the danger tone.

## RC-TRACE-2 Collapsible steps

- **2.1** `collapsible` adds a step whose line is a button with a chevron (right while collapsed,
  down while expanded), muted until hovered; pressing it shows or hides its details under a rule
  along their start edge, in muted text. The trace keeps the state, or the caller does with
  `collapsible_with`.
