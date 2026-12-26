# Loading overlay

## RC-LOADING-1 Card

- **1.1** A `LoadingCard` says what is loading ("Loading" by default) beside a spinner, with an
  optional description and a muted hint truncated to one line. It is a raised card at most 400 px
  wide, padded 16 px with 8 px gaps.
- **1.2** Measured progress from 0 to 1 fills a progress bar and shows the whole percentage (or a
  caller's progress label) in the header; without it the bar is indeterminate.
- **1.3** A step shows "`current` of `total`" in the footer, only when `current` is between 1 and
  `total`.
- **1.4** The card is a polite status whose label and description are the announcement.

## RC-LOADING-2 Overlay

- **2.1** `loading_overlay` covers a rectangle with the canvas at the solid tint and, as the card
  presentation, centres the card on it; the scrim presentation shows the cover alone. Presses
  on the cover go nowhere.
- **2.2** The cover fades in and out over the normal duration (`--ref-duration`, as
  `.ui-loading-overlay { transition: opacity var(--ref-duration) }`).
- **2.3** A fullscreen overlay covers the whole window above every modal.
- **2.4** What the overlay covers shows blurred beneath the scrim, a Gaussian blur of the scrim
  blur token's deviation (`--ref-scrim-blur`) that grows and fades with the cover. egui paints
  shapes, not pixels, so each covered shape is drawn as faint copies spread about its place, 64 of
  them up to 50 covered shapes, then as many as share out 3,200 among the shapes, and at least 16;
  shapes reaching past the covered area (a panel fill behind it) stay sharp, and the copies stay
  inside it. A fullscreen overlay blurs every layer beneath it, including what is painted after
  it is shown; the card stays sharp.
- **2.5** For assistive technology the cover is its card's status, read politely, and no dialog, a
  fullscreen one as well (UIC-LOADING-OVERLAY-2.3), over a page or a dialog. A scrim says nothing.

## RC-LOADING-3 Region

- **3.1** A `LoadingRegion` blocks its content while loading: the content is disabled and the
  overlay covers it. It reports whether it is blocking.
- **3.2** With a delay, loading shorter than the delay never shows the overlay.
- **3.3** The overlay is at least wide enough for the card, as far as the column has room, however
  narrow the content is. A region with nothing in it yet takes the card's height while it loads.
- **3.4** The widget that had focus when the region blocked it gets it back when the region is done,
  unless focus went elsewhere meanwhile.
