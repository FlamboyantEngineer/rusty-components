# Marker, label, meta line, skeleton

## RC-MARKER-1 Marker

- **1.1** A muted small line (at least 16 px tall) reading its text, named by it, with an optional
  16 px glyph 8 px before it. `Separator` draws one-pixel border rules on both sides of content
  centred in at most 80% of the width; `Border` draws a rule 8 px beneath it. It adds no role of
  its own beyond its text. A text longer than its room wraps, centred in a separator.

## RC-LABEL-1 Label

- **1.1** A decorative glyph followed by a text, with no role, tab stop or name of its own: the
  text names it. Without a glyph it draws the text alone; with an empty text, the glyph alone.
- **1.2** `size` sets the glyph and the gap: `Sm` 12/4, `Md` (the default) 16/8, `Lg` 20/12.
- **1.3** `truncate` keeps the text on one line and cuts it with an ellipsis to the width; `grow`
  takes the row's free width.
- **1.4** `hide_label` draws only the glyph; the text still names it.
- **1.6** A cut label shows its full text in a tooltip on hover; a label that fits shows none.
- **1.7** `style` says what the text is for and sets the color, size and weight the label does not:
  `Body` (the default) the text color in the body size, `Muted` the muted color in the small size,
  `Strong` the body strong, `Code` the text color in the small size of the monospace font,
  `Overline` the muted color in the extra small size, strong and in capitals, which titles a run of
  content; assistive technology reads its text as it was given.
- **1.8** `spinner(true)` turns a spinner in the glyph's place, of the same size, gap and baseline,
  while the work the text names runs. The label is then a status, read politely and busy; under
  reduced motion the spinner stands still (RC-MOTION-1.3).
- **1.9** `wrap(true)` lets the text take several lines within the width, a glyph or a spinner staying
  on the first; without it a label is one line. In a wrapping row a text without either goes on from
  line to line of the row. The lines align as the layout around places its widgets.
- **1.10** `selectable(true)` lets the reader select and copy the text with the pointer; the label is
  still no tab stop.
- **1.11** `heading(level)` makes the text a heading of that level to assistive technology, whatever its
  style; a label with a spinner stays a status.
- **1.12** `tone` colors the text and its glyph in the color of the tone; `Neutral` (the default) leaves
  the style's color, and `color` wins over both.

## RC-META-LINE-1 Meta line

- **1.1** Entries are joined by exactly one separator each; blank texts and labels with neither a
  glyph nor text are skipped, zero is kept, and a line with no entries draws nothing.
- **1.2** The separator is a space, a muted `·` and a space, drawn and not a node of its own.
- **1.4** `format_meta_line` joins texts the same way.
- **1.6** `name` names the line and makes it a group; an unnamed line has no role.
- **1.7** A label entry is drawn as a [`Label`](#rc-label-1-label), small and muted by default.

## RC-SKELETON-1 Placeholder block

- **1.1** A placeholder in the border color with the small radius, hidden from assistive
  technology.
- **1.2** `Rectangle` (the default) spans the width, 48 px tall; `Text` is 0.8 em tall with
  0.35 em above and below; `Circle` is 40 px across. `size` replaces the shape's size.
- **1.3** It pulses to 45% opacity and back over `--ref-duration-loop` unless
  `animated(false)` (the reduced-motion drawing).

## RC-SKELETON-2 Loading content

- **2.1** `Skeleton::show` lays out its content in place; while loading the content is invisible
  and takes no input, and the placeholder covers its box.
- **2.2** When loading ends the content shows and works, keeping its egui state.

## RC-SKELETON-3 Text placeholder

- **3.1** `SkeletonText` draws `lines` (3 by default, at least 1) text placeholders across the
  width; the last of several is 60% wide.
- **3.2** The lines stack in a row and in a grid cell too, no wider than the room there.

## RC-SKELETON-4 Accessibility

- **4.1** While loading, the content's region is busy and hidden from assistive technology (egui
  leaves invisible widgets out of the tree); placeholders are always hidden.
