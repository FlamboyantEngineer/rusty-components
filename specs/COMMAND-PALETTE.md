# Command palette

Reference: ui-components `specs/COMMAND-PALETTE.md`, `labs/reference/command-palette.css`.

Not ported: the exit animation (the palette fades in at `--ref-duration-fast` and leaves at once),
the scrim blur (egui cannot blur), commands as children, `path`/`defaultPath` and controlled typed
text (each opening starts on the first page with an empty field; `query` reports the text),
claiming a chord among several mounted palettes (the first palette drawn takes the press),
matching a chord by the key's US-layout place, forcing virtualization on or off, caller attributes and hook classes.

## RC-COMMAND-PALETTE-1 Dialog

- **1.1** `CommandPalette::new(id, &entries).show(ctx, &mut open)` draws, while `open`, a modal
  layer with the scrim and a raised panel (`--ref-radius-lg`, border, shadow), 12% of the window
  from the top, `min(560, width - 32)` wide and at most `min(480, 76% of the height)` tall, which
  scrolls its commands under the search field. A press outside the panel closes it, and so does
  Escape once the field is empty; `closed` reports why.
- **1.2** While open, the page beneath takes no press and no focus.
- **1.3** While closed, its `shortcut` (`Ctrl+K` by default, Command+K on macOS) pressed anywhere
  opens it and is consumed, unless another modal layer is up; pressed while open, it closes it.
  `.shortcut(None)` registers none.
- **1.4** Opening moves focus to the search field; closing, by a command, Escape, a press outside
  or the chord, returns focus to the widget that held it when it opened.
- **1.5** `size` `Sm`, `Md` (the default) or `Lg` sets the panel width (480, 560, 640), the field's
  height (38, 44, 50) and type, and the rows' density.

## RC-COMMAND-PALETTE-2 Search and commands

- **2.1** The commands are `CommandEntry` values: `Command`s (`new(id, label)`, `glyph`,
  `description`, `shortcut` (RC-SHORTCUT-1.2), `tone`, `enabled`, `keywords`, `keep_open`, `page`), sections with a
  heading and separators, drawn as menu rows. Running an enabled command, by Enter or a press,
  reports its id in `action` once and closes the palette, unless `keep_open`.
- **2.2** `.filter(&|text, typed| …)` keeps a command when it accepts its label or a keyword;
  `.no_filter()` keeps every command, for results the caller filtered.
- **2.3** Focus stays in the field while the first enabled matching command is highlighted as the
  reader types (the field's active descendant, the row selected) and scrolled into view; Arrow Down and Arrow Up move the
  highlight over enabled commands, wrapping; Enter runs it; the pointer moving over a row
  highlights it. Escape clears the text, then, on an empty field, closes the palette.
- **2.4** Each label marks the typed words with the text match marks.
- **2.5** While no command matches, the list shows `empty_text`, "No results" by default.
- **2.6** `.loading(true)` ends the list with a spinner and "Loading", alone while no command
  matches; `query` reports the typed text for a caller that loads results for it.
- **2.7** `rank_commands(&entries, query, filter)` keeps, while the trimmed text is not blank, the
  commands whose label or a keyword matches it, ignoring case and accents, best first: the whole
  label, its start, the start of a word of it, anywhere in it, then the same four for each
  keyword. Text that matches no command as one phrase is split at spaces: a command matching every
  word, in any order, also matches, after every phrase match, by its best word. Ties keep their
  order; commands sort only among the commands beside them, sections keep their order and drop
  out without a match, and separators drop out. A `-`, `_` or `/` typed alone is looked for as it
  is, though elsewhere they match like spaces. Disabled commands match like the others.
- **2.8** A command with a `page` opens it instead of running: no `action`, the field empties and
  keeps focus, and above it Back (a ghost icon button) and the page title (the command's label)
  show. Back, or Escape or Backspace on the empty field of an inner page, returns to the page
  before and restores the text typed there.

- **2.9** On a page of more than 100 commands, counted before the typed text narrows them, only the
  rows in view, the highlighted one and the one with the focus are laid out and reach assistive
  technology; the arrows, typing and the scrollbar reach every command as without it, and the
  highlighted row stays in the tree as the field's active descendant. The commands are ranked again
  only when the typed text, the page or a command changes; a caller's `filter` is asked each frame,
  since what it answers may depend on more.

## RC-COMMAND-PALETTE-3 Accessibility

- **3.1** The dialog is named by `label`, "Command palette" by default; the field is a search
  input named by `placeholder`, "Search commands" by default, whose leading glyph is decorative;
  each command is a menu item named by its label.
