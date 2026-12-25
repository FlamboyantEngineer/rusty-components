# Rating field

Reference: ui-components `specs/RATING-FIELD.md`, `labs/reference/rating-field.css`.

Not ported: forms (`name`), undo and redo chords, the field menu, right-to-left mirroring.

## RC-RATING-FIELD-1 Rating field

- **1.1** `RatingField::new(label, &mut value)` is a [field](FIELD.md) around a radio group
  named by the label, one glyph per position, rating an `Option<f64>`: `None` while there is
  none. Picking a radio sets and commits its rating.
- **1.2** `max_value` (5 by default, rounded into 1 to `RATING_MAX`, 10) sets the highest rating
  and the number of glyphs. `step` is `Whole` (one radio per glyph) or `Half` (two: its half and
  the whole glyph). Each glyph fills by its share of the shown value.
- **1.3** The field holds the pick, not the given number: `rating_pick` rounds a value to the
  step and bounds it to the maximum; zero, a value below one step and a non-finite number pick
  none. Validation and dirty state see the pick. The caller's number stays as it is, a stored
  average of 4.3 included, until the reader picks; a restore puts the committed number back.
- **1.5** `icon` sets the glyph (a star by default), `empty_icon` a different glyph for the
  empty layer. The empty glyph is outlined in the muted color where the fill is not; the filled
  one is drawn in the warning fill, clipped to its share from the start, so a rating reads by
  shape as well as color.

## RC-RATING-FIELD-2 Interaction and accessibility

- **2.1** Hovering a radio with the pointer previews its rating on the glyphs; leaving shows the
  picked rating again. A read-only or disabled field previews nothing.
- **2.2** Each radio is named `n out of max` (`3 out of 5`, `2.5 out of 5`). Tab enters the
  group as one stop, on the focused, else the picked, else the lowest rating; the arrow keys
  step to the next or previous rating and pick it. Where there is none that way they pick the
  focused rating, so Left and Down pick the lowest of an unrated field.
- **2.3** A disabled field disables every radio; a read-only one keeps them focusable and refuses
  every pick.
- **2.4** Space picks the focused radio. Enter leaves the rating, and submits the form around the
  field (RC-FORM-1.9).

## RC-RATING-FIELD-3 Field behaviour

- **3.1** A required field with no rating is invalid. Given `committed`, the field is dirty
  while the rating differs and `show_restore_button` puts it back.

## RC-RATING-FIELD-4 Rating

- **4.1** `Rating::new(value)` shows a score as one image (role `Image`) named by `n out of max`,
  or "No rating" for `None` or a non-finite number; `value_label` replaces the spoken score. It
  takes no Tab stop.
- **4.2** The score is bounded to 0 and `max_value`, and each glyph fills by its share, so 4.3
  fills four glyphs and 30% of the fifth.
- **4.3** `size` is `sm` (16 px glyphs), `md` (20, the default) or `lg` (24); `icon` and
  `empty_icon` set the glyphs as on the field.
