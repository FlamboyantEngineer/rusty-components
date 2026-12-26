# Button

Reference: ui-components `specs/BUTTON.md`, `labs/reference/button.css`.

## RC-BUTTON-1 Button

- **1.1** A button reports clicks and is named by its label (role button).
- **1.2** Variants: secondary (default), primary, accent, outline, tertiary, destructive, ghost,
  chip and link, drawn as the reference partial draws them, hover and press included.
- **1.3** Sizes xs, sm, md and lg take the control heights, padding 6, 8, 10 and 12 px, type
  xs, sm, md and base, icons 12, 14, 16 and 20 px. A chip is
  fully rounded, pads 8 px at every size and keeps its type at sm or smaller; a link has no
  frame or padding and is as tall as its text.
- **1.4** An icon-only button is square, named by its label, and shows the label as a tooltip.
  It is ghost by default (secondary for a labelled button), as ui-components' icon variant.
- **1.5** A pending button draws a spinner over its content, which keeps its place so the button
  never resizes, stays focusable, is dimmed as a disabled one and ignores clicks. The spinner has
  the ink of the variant. Assistive technology is told that the button is busy and unavailable.
- **1.6** A disabled button is dimmed to the disabled opacity and ignores clicks.
- **1.7** Selected fills the variants without a fill of their own (secondary, destructive,
  chip) with the selected color; every variant keeps its border. In the shadcn flavor
  (`labs/shadcn/button.css`) a selected secondary button is the surface mixed with 10% of the text,
  ghost, tertiary and outline ones take the surface (the last two with the input border), a chip the
  selected color, and filled ones a deeper tone of their fill.
- **1.8** `focusable_when_disabled` keeps a disabled button in the Tab order so its tooltip can
  explain why it is unavailable; it still ignores clicks.
- **1.9** `tooltip` shows its own text on hover and focus, in place of an icon-only button's
  label.
- **1.10** Fill and border ease between their resting, hovered and pressed colors over
  `--ref-duration-fast` (`.ui-button { transition: background-color, border-color }`); the
  label color changes at once ([MOTION](MOTION.md)).
- **1.11** A button whose glyph shows an open state (a dropdown's caret, a card's chevron) turns
  that glyph half a turn while open, over `--ref-duration-fast`.
- **1.12** The shadcn flavor draws the buttons of `labs/shadcn/button.css`: secondary, primary,
  accent, destructive and ghost buttons without an edge, secondary on the surface, a destructive one
  as a 10% tint of danger (20% in dark) with danger text, primary at 80% of its fill while hovered;
  tertiary and outline alike, bordered on the canvas (in dark, 30% of the input color) in the text
  color; ghost buttons fill with the surface while hovered. Icons are 12, 14, 16 and 16 px (16 in a
  small icon-only button), the padding 8 px at xs and 10 above, 2 px less beside an icon (4 at sm),
  the gap 4 px at xs, sm and in a toggle, and corners at xs and sm 0.8 of the radius. A link is
  medium weight in a box of its size's height and padding, except among the words of a message. A
  press moves the button 1 px down, unless it opens a menu.
- **1.13** `disclosure` is for a button that opens and closes what is under it. A chevron at its start
  points at the label and turns a quarter turn down while open, over `--ref-duration-fast`.
  Assistive technology is told whether it is expanded.

## RC-BUTTON-2 Toggle button

- **2.1** A toggle button flips its bound value on click and draws selected while on; it reports
  its state to assistive technology.

## RC-BUTTON-3 Button group

- **3.1** A group lays buttons 8 px apart, or attached edge to edge with only the outer corners
  rounded. An icon-only ghost button in an attached strip is edged like the buttons beside it.

Not ported: `shortcut`, a chord told to assistive technology and drawn in the tooltip
(UIC-BUTTON-1.7), `pendingDelay`, which holds the spinner back for a quick action (21.7), and of
button groups the name and role (22.1), the `compact` density (22.2), vertical and justified groups
(22.3) and the separator and text parts (22.5).
