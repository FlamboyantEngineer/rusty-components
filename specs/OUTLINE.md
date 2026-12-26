# Outline

`Outline` follows ui-components' Outline: a document's headings as a navigation landmark of
nested links that marks the heading being read, follows a heading, collapses sections and carries
outline numbers. `format_outline_number` follows Outline Number.

## RC-OUTLINE-1 Structure

- **1.1** A `Navigation` node named by `label` ("Outline" by default) holding a `Link` per shown
  heading, named by its label (after its number when numbered) and publishing its depth as its
  level.
- **1.2** Each heading nests under the nearest heading before it with a lower level, so a skipped
  level nests one step deeper; a heading with no lower heading before it is a top entry. Nested
  entries are indented 14 px.
- **1.3** `numbered(options)` starts each link with the entry's number from
  `format_outline_number`, in the muted color, 6 px before the label.
- **1.4** `loading` marks the outline busy; an outline without headings shows a small loading empty
  state while loading, else `empty_text`, and nothing without it.
- **1.5** The entries stack in a row and in a grid cell too, no wider than the room there.

## RC-OUTLINE-2 Current heading

- **2.1** The current heading's link is `aria-current="location"`, drawn with the selected fill;
  a collapsed entry holding it keeps the hover fill. The
  current heading is `current` (controlled) or held by the outline from `default_current`. Scroll
  tracking and followed entries make a heading current and report it in `current_change` with
  `Scroll` or `Follow`. The first heading tracking finds is a baseline: reported to nobody, and
  shown only when nothing gave a start.
- **2.2** `tracked(id)` passes the heading scroll tracking finds this frame (from `scroll_spy` over
  the headings' tops); a change makes it current. After a followed entry, tracking is held until
  the reader's next wheel turn, touch, press or key, but for the keys pressed in the outline itself.

## RC-OUTLINE-3 Navigation

- **3.1** A press or Enter on a link reports its heading in `followed` and makes it current; the
  host scrolls the heading into view (`ScrollRegion::scroll_to`).

## RC-OUTLINE-4 Collapse

- **4.1** When any entry has children, each row starts with an extra-small Expand Toggle named
  "Sections in <label>" (an empty placeholder for leaves, so labels align); a section's link
  reports whether it is expanded. Focus on an entry a collapse hides moves to its closest shown
  ancestor.
- **4.2** Every section starts expanded, unless `collapse_below_level` collapses those at that
  level or deeper. A toggle is forgotten once its heading leaves. `expanded_change` reports the
  ids of every expanded entry after a toggle.

## RC-OUTLINE-5 Keyboard

- **5.1** The outline is one tab stop: the entry focused last, else the current heading's entry or
  its closest shown ancestor, else the first. Down and Up move between shown entries, Home and End
  to the first and last; Right expands a collapsed section and on an expanded one moves to its
  first entry; Left collapses an expanded section and otherwise moves to its parent; a typed
  letter moves to the next entry whose label starts with it, accents and case aside, and letters
  typed within half a second search for the whole text. Enter follows.

## RC-OUTLINE-NUMBER-1 Outline numbers

- **1.1** `format_outline_number(path, options)` writes one number per level from the zero-based
  positions, counted from `start` and joined with `separator`: `[0, 1, 2]` gives `1.2.3`; an empty
  path gives an empty text.
- **1.2** `styles` sets each level's style from the top, the last repeating: decimal, lower and
  upper alpha (a to z, then aa), lower and upper roman (up to 3999). A number its style cannot
  write is written in decimal.
- **1.3** `start` (1 by default, 0 for a zero-based outline) and `separator` (`.`).

## Not ported

Controlled expanded keys and `defaultExpandedKeys`, right-to-left key swapping, per-entry redraw
(egui redraws every frame), focus moving to the nearest entry when the focused heading is removed
(UIC-OUTLINE-4.1), and the mark on an entry that holds the current heading (`data-current-within`).
