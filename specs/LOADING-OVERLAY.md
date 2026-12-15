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
- **2.2** The cover fades in and out over the fast duration.
- **2.3** A fullscreen overlay covers the whole window above every modal.

## RC-LOADING-3 Region

- **3.1** A `LoadingRegion` blocks its content while loading: the content is disabled and the
  overlay covers it. It reports whether it is blocking.
- **3.2** With a delay, loading shorter than the delay never shows the overlay.
