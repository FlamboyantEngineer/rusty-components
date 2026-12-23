# Signature pad

Reference: ui-components `specs/SIGNATURE-PAD.md`, `labs/reference/signature-pad.css`.

`SignaturePad` is a field whose value is a signature (`SignatureValue`): strokes drawn with the
pointer (`Drawn`), a typed name (`Typed`) or an image (`Image`), `None` while empty. Strokes are
SVG path data in a 600 by 200 signature space (`SIGNATURE_SPACE`), so a stored drawing does not
depend on the size it was drawn at; `format_signature_svg` and `format_signature_data_url` turn a
drawing into an SVG document.

egui has no system file chooser and no image clipboard: the pad reports `upload_requested` and
`paste_requested`, and the owner reads the image and hands it back with `offer_image` (or
`no_image_pasted`). Showing the image needs an egui image loader for its type; without one the
area names the image's type and size.

Not ported: form values, undo and the field menu, pen pressure, keyboard drawing.

## RC-SIGNATURE-PAD-1 Drawing

- **1.1** The drawing area is 3:1, 300 px wide at most, in the control frame; it is an image named
  by the field's label whose value counts the strokes (`Drawing area, 2 strokes`).
- **1.2** A primary press in the area starts a stroke; moving adds points at least 1.5 units apart,
  joined by quadratic curves through their midpoints; the release ends it, adds it to the drawing
  and commits. Every position the pointer reported since the last frame counts, in order, from the
  place of the press to the place of the release, so a stroke keeps its shape when frames are slow. A press without movement draws a dot. Strokes are 2.5 px wide in the text color.
- **1.3** Coordinates are rounded to one decimal in the signature space. A stored drawing keeps
  its own space, stretched over the whole area whatever its shape, so new strokes appear under the
  pen; one whose width or height is not a finite number above 0 is taken in the 600 by 200 space.
- **1.4** A read-only or disabled pad draws its strokes but takes none; becoming locked during a
  stroke abandons it. A read-only typed name takes focus, so it can be read and copied.
- **1.5** `format_signature_svg` writes a drawing as a standalone SVG document in the signature
  space: unfilled `currentColor` strokes 3 units wide with round caps and joins, one path a
  stroke. `format_signature_data_url` gives the same document as a percent-encoded
  `data:image/svg+xml,` URL.

- **1.6** A stroke never lands on another drawing than the one it was begun on: a value replaced or
  emptied from outside while the stroke is under way drops it, without a change or a commit.

## RC-SIGNATURE-PAD-2 Undo and clear

- **2.1** Undo stroke drops the last stroke (`without_last_stroke`); undoing the only stroke
  empties the value.
- **2.2** Clear empties the value.
- **2.3** Both are icon buttons with tooltips, disabled while there is nothing to act on but still
  focusable in an editable pad, so the press that empties the drawing keeps focus.

## RC-SIGNATURE-PAD-3 Modes

- **3.1** `modes` offers Draw, Type and Image (all by default, an empty list counts as Draw) as an
  icon-only segmented choice named `Signature method`, shown only when more than one is offered.
  A value shows its own mode; switching mode drops a value of the old mode.
- **3.2** Type mode is a single-line input named by the label, its text in the italic script type
  at the extra-large size, with the placeholder `Type your name`. Typing changes the value (blank
  text empties it); Enter or leaving commits.

## RC-SIGNATURE-PAD-4 Image

- **4.1** Image mode shows the image fitted inside the 3:1 area, or `No image yet. Upload or paste
  one.`, then Upload image, Paste image and Clear.
- **4.2** An offered image must be PNG, JPEG, WebP or GIF, told by its content whatever type it is
  offered as (the type only says why unreadable content is refused), at most
  `max_image_size` bytes (2 MB by default) and readable; its size comes from its header and it is
  held as a base64 data URL.
- **4.3** A refused image, or an empty clipboard, is explained in a status line below the actions
  until the next image or Clear.

## RC-SIGNATURE-PAD-5 Field

- **5.1** The pad has the field's label, description, validation and opt-in restore button, which
  brings back `committed`. A required pad is invalid while empty; `validate` checks the value.
