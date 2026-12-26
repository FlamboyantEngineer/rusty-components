# Reaction bar

Reference: ui-components `specs/REACTION-BAR.md`, `labs/reference/reaction-bar.css`.

## RC-REACTION-BAR-1 Contract

- **1.1** `ReactionBar` draws a wrapping row, 4 px apart, of one round chip per reaction: the
  emoji and the count in English digits and grouping (`1,234`). A reaction's count is `count`,
  else the number of its people; one counting nobody draws no chip.
- **1.2** Each chip is named, and shows in a tooltip, by its emoji, count and first `max_names`
  names (3 by default): `👍 5, reacted by Ana Lima, Ben Ode and 3 others`.
- **1.3** A chip is a toggle, pressed (selected fill) while the reader reacted;
  pressing it reports the emoji and the opposite state. The bar holds no state.
- **1.4** Toggling bars end with an add button (face glyph, "Add reaction") that opens an
  `EmojiPicker` in a popover (`specs/EMOJI-PICKER.md`, RC-EMOJI-PICKER-3); choosing an emoji the
  reader has not reacted with reports it turned on. `recent_emoji` holds the picker's recently used
  emoji for the owner.
- **1.5** `toggles(false)` makes the bar read-only: no add button, chips focusable but refusing
  presses. A read-only bar without chips draws nothing.
- **1.6** The bar is a group named "Reactions" unless `label` names it.
- **1.7** The `Summary` presentation draws one small raised chip with the first three emoji on
  overlapping discs and the total, named by the total, every chip's name and the reader's own
  emoji (`3 reactions: … You reacted with 🎉`), with an accent border while the reader reacted.
  Pressing it opens the same picker, and choosing an emoji toggles it. A summary without reactions
  draws nothing.
- **1.8** Emoji draw in color, as ui-components' chips do in the browser: the bar installs
  `install_color_emoji` (RC-EMOJI-PICKER-5.5).
- **1.9** A chip is known by its emoji, not its place: when the chip that has focus leaves, focus
  goes to the next chip, else the previous one, else the add button.

Not ported: custom emoji images (a `:shortcode:` is drawn as its text).
