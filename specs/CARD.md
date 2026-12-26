# Card

Reference: ui-components `specs/CARD.md`, `labs/reference/card.css`.

`Card` is a framed container for a self-contained group of content: optional media, a header
(leading content, a title block, the expand control and More, then actions), a body and an
optional footer. With `url` or `action` the whole card is a press target. `CardGrid` arranges
cards as a navigable, selectable collection.

## RC-CARD-1 Structure

- **1.1** A card draws its media, header (when it has a title, leading content, actions, a toggle
  or a grid checkbox), body and footer in that order, in a 1 px bordered frame with the large
  radius on the raised surface. The header and footer are set apart by 1 px rules.
- **1.2** The header's title block holds the title (lg, strong; a heading at `heading_level`, else
  one below the enclosing section's), the description (md, muted) and the metadata (sm, muted),
  4 px apart. Actions take a line of their own below the header row, 8 px apart. The body's
  headings take the level below the title's. The title's lines are 1.4 times its type and start at
  the top; beside leading content, a grid checkbox or the toggle the first centres on their 28 px.
  A footer is as tall as what it holds: one line of small type and 8 px around it.
- **1.3** A card with a title is a region named by it; a loading card is busy.

## RC-CARD-2 Options

- **2.1** `variant` `Panel` draws on the muted surface.
- **2.2** `density` `Comfortable`, `Compact` or `Tight` give the card one interior padding (10,
  8, or 4 × 6 px) and gaps (8, 8, 4 px) in place of the parts' insets and rules.
- **2.3** `selected` fills the card with the accent tint over the canvas; its border stays.
- **2.4** `interactive` (or an action) strengthens the border under the pointer; `flush` squares
  the corners; `fill` lets the body own its interior with no inset.
- **2.6** `size` `Sm` uses 8 × 12 px insets (6 × 12 px for the footer) and the md title.

## RC-CARD-3 Whole-card action

- **3.1** With `url` the title is a link, opened in the same tab, or in a new one with Ctrl
  or Cmd; with `action` it is a button. Either reports `activated`, underlines the title while
  the card is hovered and shows a pointer.
- **3.2** A press anywhere on the card that no inner control takes runs the action; text in an
  action card is not selectable, so a press on it reaches the card.

## RC-CARD-4 Media and loading

- **4.1** `media` draws first, edge to edge across the card's interior padding.
- **4.2** `loading` replaces the body with three placeholder lines and marks the card busy; the
  media, header and footer stay.

## RC-CARD-5 Card grid

- **5.1** `CardGrid` lays cards in as many equal columns of at least `min_item_width` (200 by
  default) as fit, `gap` (16) apart; each item is a row named by its text value, one tab stop.
  Arrow Left and Right move to the previous and next card, Up and Down by a row of columns (staying
  where no card is above or below),
  Home and End to the first and last, skipping disabled cards; typing moves to the next card
  whose text value starts with the typed text (RC-LIST-ROW-3.2). A card that leaves while it has
  focus hands it to the nearest one left (RC-FOCUS-1.5).
- **5.3** With `selection_mode`, items report their selection (`aria-selected`); the grid hands each item a
  checkbox named `Select <title>` that its card draws first in the header row
  (`Card::grid_selection`); the checkbox and Space toggle the item.
- **5.4** With `actions(true)`, Enter or a press opens the card (`action`) while no card is
  selected, and selects once some are.
- **5.5** Past 100 cards, or with `virtualized(Some(true))`, the grid draws only the rows of cards
  near the view, the row of the tab stop and the row that holds the focus (UIC-CARD-5.2);
  `Some(false)` draws every one. Tab then meets the controls of those cards alone, and assistive
  technology those cards, each with its place among all. A row never drawn counts as high as the
  first ones drawn were on average, so the page's height settles as rows are first drawn. A focus
  move to a card out of view scrolls it in, at any size.

## RC-CARD-6 Header regions and collapse

- **6.1** `leading` content (6 px gaps, 28 px tall) draws before the title block. `summary`
  draws after the header, muted, only while a collapsible card is collapsed.
- **6.2** `collapsible` draws a ghost toggle named "Details" and the title, reporting its
  expanded state, that hides and shows the media, body and footer. `expanded` controls the state
  (the card follows its owner and reports requests in `expand_requested`); otherwise the card holds
  it, from `default_expanded` (true).
- **6.3** The header row holds the grid checkbox, the leading content, the title block (taking
  the room left), the toggle and More; actions follow on their own line.
- **6.5** The toggle's chevron turns half a turn while expanded, over `--ref-duration-fast`
  (`.ui-card__toggle svg`, [MOTION](MOTION.md)).

## RC-CARD-7 Adaptive presentation

- **7.1** `presentation_steps` set compact and minimal breakpoints (a width, a height or both);
  the card measures its last size and takes `Minimal` below a minimal one, `Compact` below a
  compact one, else `Full`: the smaller of what its width and its height call for. Without
  breakpoints it is always `Full`. Growing past a breakpoint takes 8 points more than shrinking
  below it, each side on its own, and the height counts with More closed, so the presentation never
  changes the size it is chosen by.
- **7.2** `Compact` keeps the leading content, the title, the summary and the toggle on one
  header line (the title cut to one line) and moves the description, metadata and actions behind
  More. `Minimal` also moves the summary and the toggle, and shows the `abbreviation` in place of
  the title when given. More, named "Show more" and the title, shows a plus while closed and a
  minus while open, reports its expanded state, and draws the moved regions below the header row,
  actions after a dashed rule. A change of presentation closes More.

## Differences

- Parts are closures (`media`, `leading`, `actions`, `summary`, `footer`) and the body closure of
  `show`; a custom header and slotted parts are not ported.
- Moved and collapsed regions are not drawn rather than kept hidden, so egui widget state in them
  lives in memory as usual.
- The card grid has no waterfall layout, nor a request for more cards at its end (`onLoadMore`), a
  loading row or an empty state (UIC-CARD-5.2).
