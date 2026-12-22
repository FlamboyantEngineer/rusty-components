# Search pane

Reference: ui-components `specs/SEARCH-PANE.md`, `labs/reference/search-pane.css`.

Not ported: controlled and uncontrolled pairs (the caller holds the query, the current key and
the replacement; the pane keeps the replace toggle unless given `replace_expanded`), and the
narrow-pane container query beyond the find box taking its own line. Result offsets are byte
offsets into the source, on character boundaries.

## RC-SEARCH-PANE-1 Layout and keys

- **1.1** `SearchPane::new(&mut query, &results, &mut current).show(ui)` draws a column 8 pixels
  apart in the small type: a header with the replace toggle and a find bar (RC-FIND-BAR) fitted to
  the pane, a message, Show earlier, the result list and Show more. The pane is a search landmark
  named "Search"; the bar inside is no landmark of its own.
- **1.2** In the pane the find box grows from 128 pixels with no largest width and shrinks to 96;
  in a pane 300 pixels wide or less it takes a line of its own. The replace group takes the line
  below the find row, its box filling what the buttons leave.
- **1.3** With focus anywhere in the pane, Ctrl+F (Cmd+F) focuses the query and selects it, and
  Ctrl+H (Cmd+H) shows the replace controls and focuses the replacement unless the pane cannot
  replace. Escape closes a closable pane (`close`); otherwise Escape in the query keeps its text
  and focus, so the results stay. `focus_query` and `focus_replacement` do the same for a
  caller's keys elsewhere.

## RC-SEARCH-PANE-2 States and stepping

- **2.1** `SearchPaneState::resolve(status, query, count)`: an error or unavailable status wins;
  a blank query is `Empty`; an idle or pending status shows as such; a ready search shows
  `Results` or `NoResults`. `Empty` reads "Type to search.", `NoResults` "No results", `Error`
  the `message` or "The search failed." (in the danger color, an alert) and `Unavailable` the
  `message` or "Search is unavailable.", muted with 4 by 8 pixels of padding. The bar counts
  results while the list shows (results, or a pending search's previous results) and reads "No
  results" for none.
- **2.2** Next and Previous match (and Enter, Shift+Enter) step through every result with
  wrapping; from no current result they land on the first or the last. A step or chosen row sets
  `current` and reports `current_changed`, also when the current result is chosen again, so the
  caller reveals it.

## RC-SEARCH-PANE-3 Results

- **3.1** The list is a list box named "Search results" whose options are the results, named by
  label, description, the not-replaceable mark and the snippet, the current one selected. A row
  has 6 by 8 pixels of padding, 2 pixels between rows, the selected fill when current, else the
  pressed or hover fill, and the inset focus ring under keyboard focus. Its first line holds the
  label (medium, cut with an ellipsis), the muted description and, at the end, "Can’t be
  replaced" in an extra-small bordered pill when the pane replaces and the result cannot be
  replaced; the second the snippet. `build_search_snippet` keeps whole words within 40
  characters before and 80 after the match, writes white space runs as one space, cuts a word too
  long between graphemes and flags omitted text. The match draws on the highlight; a narrow row
  gives up the leading context from its start first (keeping 1.5 em of it), then the context
  after from its end, both between letters, keeps the near words up to 60 % and shows muted ellipses where text is
  left out.
- **3.2** One row is the Tab stop: the focused one, else the current one, else the page's first.
  Up and Down move focus, Home and End reach the page's ends; a press, Enter or Space makes the
  row current. The current row scrolls into view when it changes; the list scrolls past
  `max_height` (the space left by default).
- **3.3** At most `max_mounted` rows (200) are drawn, in pages that start on a multiple of it;
  the page follows the current result. "Show N earlier results" and "Show N more results" (ghost,
  small) turn the page until the current result changes, and the new page's first row takes
  focus.

## RC-SEARCH-PANE-4 Replace

- **4.1** `replace(ReplaceMode::Hidable, &mut text)` puts the replace controls behind a small
  toggle before the bar (a chevron right, down while shown, "Toggle replace", expanded state);
  `ReplaceMode::Shown` always shows them. `replace` reports the replacement and the current key;
  Replace is disabled unless the search is ready, there is a current result and it is
  replaceable, and Replace all unless the search is ready and some result is replaceable.
- **4.2** After Replace, when the caller removes the replaced result, the result now in its place
  (the last one past the end) becomes current and is reported, so replacing one match after
  another needs only Replace. The note holds only for its query and while there are results.
