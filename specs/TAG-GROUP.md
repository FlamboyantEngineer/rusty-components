# Tag group

Reference: ui-components `specs/TAG-GROUP.md`, `labs/reference/tag-group.css`.

Not ported: identity tags with avatars, rich tag content (tags hold text), right-to-left arrows and
`disallowEmptySelection`. Tab leaves the group from the focused tag, where in ui-components it first
reaches that tag's remove button (UIC-TAG-GROUP-2.1); Delete and Backspace remove the tag.

## RC-TAG-GROUP-1 Tags

- **1.1** `TagGroup::new(label).show(ui, &tags, &mut selection)` draws `Tag`s as wrapping pills 4
  pixels apart (22 pixels high, 8 of padding and the small type; 18/6/2xs at `Sm`, 26/10/body at
  `Lg`), in the surface fill and border, or a tone's subtle tint and tint border. A long tag ends
  in an ellipsis. The group is a grid named by the label; each tag is a row named by its text.
  `empty_state` shows muted italic text while there are no tags.
- **1.2** One tag is the Tab stop: the focused one, else the last focused, else the first enabled.
  The arrow keys move to the next or previous enabled tag and wrap at the ends; Home and End reach
  the first and last. Disabled tags (`Tag::disabled`, or the group's `enabled(false)`) fade, take
  no focus and are skipped.
- **1.3** `removable(true)` ends each enabled tag with a 16 pixel round remove button (a 12 pixel
  close glyph), named "Remove" and the tag's text, which is no Tab stop. Delete or Backspace on the
  focused tag removes it, or every selected tag when it is selected; `removed` reports the keys and
  focus moves to the next enabled tag (else the previous), as when the application removes the
  focused tag. A tag with keyboard focus in a removable
  group is described by `strings::REMOVE_TAG_DESCRIPTION`.
- **1.4** With a `selection_mode`, a press (or Enter and Space) selects a tag: single replaces the
  selection, multiple toggles. A selected tag is filled with the accent tint over the canvas
  (the strong tint in dark shadcn, whose accent is a grey), a selectable
  tag the strong border on hover; `selection_changed` reports a change.
- **1.5** Keyboard focus draws the focus ring 1 pixel outside the tag.
- **1.6** With `read_only(true)` the group is as one that is not `removable`: its tags take focus and
  show which are selected, and presses and keys neither remove nor select one.
