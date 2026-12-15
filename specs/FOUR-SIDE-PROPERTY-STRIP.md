# Four-side property strip

Reference: ui-components `specs/FOUR-SIDE-PROPERTY-STRIP.md`,
`labs/reference/four-side-property-strip.css`.

## RC-FOUR-SIDE-1 Sides

- **1.1** `FourSidePropertyStrip::new(label, &mut values)` is a property row (RC-PROPERTY-PANEL-4)
  holding a text box per side, in order top, bottom, left and right; the side names are the
  row's keywords. Each cell shows the side's first letter (muted, extra small, the name as its
  tooltip), 4 pixels before a box as tall as a small control that grows with its value from 40
  to 96 pixels (padding 6), named "<label> <side>". Sides are 8 pixels apart; `unit` follows
  the boxes, level with them. `row` sets the row's other options. In a panel narrower than 360
  pixels the gaps are 2 pixels and boxes start at 32 pixels with padding 3.
- **1.2** `sides(FourSides::Logical)` edits block start and end, then inline start and end,
  named Top, Bottom, Start and End. `value_align` sets where the values sit in their boxes.

## RC-FOUR-SIDE-2 Links

- **2.1** `link(FourSideLink::All)` offers one toggle ("Link all sides"); `Pairs` one per
  opposite pair ("Link top and bottom", "Link left and right" or "Link start and end"), the
  pairs 12 pixels apart (8 when narrow). Each toggle sits in the middle of a bracket under the
  boxes it links (2 pixels down, as tall as a small control) whose rules tick up to those
  boxes: dashed in the muted color at 60% while unlinked, solid in the accent ink while linked.
  The toggle is a bare link glyph in the same colors with the hover fill, a selected button.
  The links are the caller's (`linked(&mut [bool; 2])`, the two pairs) or the strip's own;
  `linked_changed` reports a press.
- **2.2** An edit of a linked side sets every side linked to it; `changed` reports an edit.
- **2.3** Linked boxes draw a dashed border.

## RC-FOUR-SIDE-3 Errors

- **3.1** `errors` gives a message per wrong side: those boxes take the danger border and are
  invalid to assistive technology, and each distinct message shows once, in order, on a line of
  its own across the strip in the small danger type, inside a polite live region.
