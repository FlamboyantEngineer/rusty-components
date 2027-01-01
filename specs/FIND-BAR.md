# Find bar

Reference: ui-components `specs/FIND-BAR.md`, `labs/reference/find-bar.css`.

Not ported: a separate find-box input ref (the response gives `query_id` and `replacement_id`
instead), and tabular figures in the count (egui's fonts have no font features).

## RC-FIND-BAR-1 Find and step

- **1.1** `FindBar::new(&mut query).show(ui)` draws a wrapping row 4 pixels apart in the small
  type: a small search field named by `label` ("Find" by default), the navigation part (count,
  Previous match, Next match), the options menu, the replace group and Close. The find box grows
  from 140 to at most 260 pixels and shrinks to 100; a line that runs out of room wraps, and the
  space left before Close goes before it (`margin-inline-start: auto`). Alone, the bar is a
  search landmark named by its label.
- **1.2** The count is a polite status, muted, at least 7 digits wide with 4 pixels after it
  while it reads: "Searching…" in italics while `pending`, nothing while `matches(None, _)`, "No
  results" for none, "2 of 5" with a current match, else "5 matches". With nothing to read it
  takes no room.
- **1.3** Previous match (arrow up) and Next match (arrow down) are small icon buttons, 4 pixels
  apart, disabled while there is no match. Enter in
  the find box reports `next` and Shift+Enter `previous` while there are matches, again on each
  repeat of a held key; neither while an input method composes. Enter with Alt, Ctrl or Cmd is
  left to the surface around the bar, such as a dialog's primary action.

## RC-FIND-BAR-2 Options

- **2.1** `options(&options, &mut selected)` adds a small icon button with a chevron, "Find
  options", opening a menu with one check row per option; choosing one turns it on or off in
  `selected`, keeps the menu open (`close_on_select(false)`, RC-MENU-3.4) and reports
  `options_changed`. The caller owns the selection, so it outlasts the menu.

## RC-FIND-BAR-3 Replace

- **3.1** `replacement(&mut text)` adds the replace group, 260 pixels wide by base, which keeps
  its box and buttons together on a line: a pill-shaped box (small control height, 8 pixels of
  side padding, field fill and border, the focus border and thin ring while focused) named
  "Replace with", growing from 140 to 260 pixels and shrinking to 100, then ghost small Replace
  and Replace all buttons (`replace_actions` picks which).
- **3.2** Replace and Enter in the replacement report `replace` with the text; Replace all
  reports `replace_all`. Both are disabled without matches; `replace_disabled` and
  `replace_all_disabled` disable them even with matches, and Enter then replaces nothing. A held
  Enter replaces on each repeat; Enter with Alt, Ctrl or Cmd and the Enter that ends a composition
  replace nothing.

## RC-FIND-BAR-4 Close and focus

- **4.1** `closable(true)` adds a small Close icon button (a cross). It, and Escape anywhere in
  the bar, report `close` before the find box would empty itself; an open menu's Escape is the
  menu's own. Returning focus is the caller's. Without Close, Escape in the find box empties it
  (RC-SEARCH-FIELD-1.4).
- **4.2** A step or replace button that disables itself as it is pressed hands focus to the find
  box.
- **4.3** `focus_query(true)` focuses the find box and selects its text that frame, and
  `focus_replacement(true)` the replacement, as a caller's Ctrl+F and Ctrl+H do.
