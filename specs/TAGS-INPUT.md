# Tags input

Reference: ui-components `specs/TAGS-INPUT.md`, `src/components/tags-input/tag-entry.ts`,
`labs/reference/tags-input.css`.

Not ported: the field's undo and context menu, form submission names, right-to-left arrows, and
locale collation (similar tags compare by the text matching fold: case and accents).

## RC-TAGS-INPUT-1 Entering tags

- **1.1** `TagsInput::new(label, &mut tags)` is a field (label, description, message, required,
  read-only, disabled, sizes, restore button) whose control frames the tags, as a tag group named
  "{label} selected values", and a text input named by the label that wraps after them (at least
  80 pixels wide). The frame is `control-height` tall per line, padded 2/4/2/6; tags are 6 pixels
  shorter than the control. A press on the frame focuses the input. Each added, removed, edited or
  restored change marks the field changed, and every change but a restore commits. Without `committed`,
  tags the caller changes while no part of the field has focus are the committed ones.
- **1.2** Enter adds the typed text as tags, and with none typed submits the form around the field; a delimiter (`delimiters`, a comma by default) typed
  or a line break adds the text before it and keeps the text after it, with the caret where it
  was in that text. Text splits at every
  delimiter and line break, is trimmed, and empty parts are skipped.
- **1.3** A tag past `max_values`, a duplicate (unless `allows_duplicates`; `DuplicateMatch`
  similar ignores case and accents only, exact compares text), or one `validate_tag` refuses, is not
  added: refused tags stay in the input ahead of the rest, joined by the first delimiter, and the
  field shows why whatever its validation mode, while the input still holds that text. Given tags
  that repeat show the duplicate message.
- **1.4** Backspace in the empty input, and Left with the caret at the start, move focus to the
  last tag; Right on the last tag returns to the input. Removing a tag focuses the input. A held
  Backspace (a repeated key) stays where it is: one held to clear the text stops at the empty
  input, and one held from the empty input stops at the last tag, so it never removes a tag.
- **1.5** A paste holding a delimiter or line break adds its parts in place of the selection, the
  caret staying before the text that followed it when refused tags leave that text; other pastes
  type. `add_on_blur` adds the typed text when focus leaves the field.
  A text that assistive technology sets without focus is added at once.

## RC-TAGS-INPUT-2 Editing tags

- **2.1** With `allows_editing`, Enter or F2 on a focused tag or a double click opens its editor in
  the tag's place: a text box 12 characters wide, bordered in the focus color (danger once refused),
  named `strings::edit_value(tag)`, focused with its text selected.
- **2.2** Enter accepts the draft, Escape restores the tag; both return focus to the tag at that
  place, or to the input once no tag is left. The draft is trimmed and checked against the other tags; an empty draft removes the tag;
  a refused one keeps the editor open with the field's message. Focus leaving accepts the draft, or
  restores the tag when it is refused. A tag that changes from outside ends its edit.
