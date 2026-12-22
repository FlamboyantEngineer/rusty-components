# Bubble, message

## RC-BUBBLE-1 Bubble

- **1.1** A surface around caller content, as wide as the content up to the narrower of the row
  and 64 characters, with 8/14 px padding (no inline padding for `Ghost`), a one-pixel border and
  the extra-large radius, on the start side or, with `align(End)`, the end side. Variants:
  `Default` (the canvas), `Secondary` (the text mixed into the canvas at `--ref-tint-subtle`),
  `Muted` (the surface), `Tinted` (the accent mixed in), `Outline` (a border, no fill), `Ghost`
  (neither) and `Destructive` (a danger wash and border, danger text). It adds no role.
- **1.2** `bubble_group` stacks bubbles 4 px apart. `show_with_reactions` draws the reactions in a
  raised, bordered pill at least 20 px tall that overlaps the bottom (or top) edge by 14 px, 12 px
  in from the end (or start), and keeps 12 px of room on that edge so the pill covers no text.

An end bubble and an end pill are placed by the width they had last frame, so a bubble whose
content changes width settles on the next frame. A new one is measured first (`request_discard`),
so it is never shown out of its place.

## RC-MESSAGE-1 Message

- **1.1** An article named by the caller holding the content; busy while `streaming`. `align(End)`
  mirrors it for the reader's own messages.
- **1.2** `message_group` stacks messages 8 px apart. `avatar` draws the author's initials in a
  28 px round surface slot beside the content, at its bottom edge, 8 px away, on the start side
  (the end side for an end message); without one the content takes the width. `header` draws a
  muted small medium line before the body; `footer` lays out metadata or actions after it,
  4 px apart, at the end edge for an end message.
