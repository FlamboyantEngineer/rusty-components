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
  chip) with the selected color; every variant keeps its border. In the shadcn flavor, whose
  selected color is see-through, secondary, tertiary, outline and ghost buttons fill with the
  surface mixed with 10% of the text and draw no border, as `labs/shadcn/button.css` has it;
  destructive and chip buttons take that fill and keep their border.
- **1.8** `focusable_when_disabled` keeps a disabled button in the Tab order so its tooltip can
  explain why it is unavailable; it still ignores clicks.
- **1.9** `tooltip` shows its own text on hover and focus, in place of an icon-only button's
  label.
- **1.10** Fill and border ease between their resting, hovered and pressed colors over
  `--ref-duration-fast` (`.ui-button { transition: background-color, border-color }`); the
  label color changes at once ([MOTION](MOTION.md)).
- **1.11** A button whose glyph shows an open state (a dropdown's caret, a card's chevron) turns
  that glyph half a turn while open, over `--ref-duration-fast`.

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
