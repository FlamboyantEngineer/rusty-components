# Character Grid

`CharacterGrid` follows ui-components' Character Grid: it chooses a character, such as a symbol to
insert into text, from categories the caller supplies: a search field, one grid whose sections are
the categories with the recently chosen characters first, and a preview naming the character
under the pointer or focus. It can sit in a popover (`framed(false)`). Emoji belong in the Emoji
Picker.

## RC-CHARACTER-GRID-1 Grid and choice

- **1.1** The grid is a `Group` named by `label`, else "Special characters", holding a search
  field named "Search characters", then a `Grid` named like the group, then the preview. Each
  category is a section headed by its `label` (a `RowHeader`, sm, strong, muted, 24 px tall),
  holding one cell per character (a `Row` named by `name`, 34 px tall, 2 px apart, the character
  centred at the xl size). Cells are told apart by their section and place, whatever the
  categories' ids hold, and a choice reports the original entry.
- **1.2** A click on a cell, or Enter on the focused cell, reports that `GridCharacter` once in
  `chosen` and records it as recently chosen (2.2).
- **1.3** The grid is one Tab stop. The arrow keys move between cells by their positions across
  sections (Up and Down to the same column of the next row, or its last cell when the row is
  shorter); Home and End move to the first and last cell; typed letters move to the next name
  that starts with them (not while Command or Alt is held), forgetting them after a second. The arrows never leave the grid.
- **1.4** The preview, under a 1 px border-top 6 px above it, shows the character last hovered
  or focused, or else the first shown (the one Enter in the search chooses): the character at the
  2xl size in a 32 px column, then its name (sm, truncated) over its code points in Unicode
  notation (`U+00A9`, spaces between the code points of a sequence; mono, xs, muted). Changing
  the search returns it to the first shown, and with nothing shown it is not drawn. It is painted
  only, since the focused cell already reads its name. The grid scrolls past a heading and six
  rows.
- **1.5** `font_family` and `color` draw the cells and the preview character in the caller's
  family (which carries the weight) and color, so a picker shows symbols as they will look at the
  caret. `columns` lays each section out that many to a row; 8 by default, in a 300 px wide grid
  with 8 px padding, a 1 px border, the `--ref-radius` corners and the raised ground.
- **1.6** Hovering a cell shows a tooltip reading the character and its code: `Alt+0` and the
  decimal code point for one code point up to U+00FF (`© Alt+0169`), else its code points
  (`€ U+20AC`). The cell keeps its name.
- **1.7** A grid of more than 100 rows of characters draws, and hands to assistive technology, only
  the cells within its own height of the view, and the cell Tab reaches; the headings stay. Its
  scroll bar spans every row, and keys, typed letters and the search still reach every character.

## RC-CHARACTER-GRID-2 Search and recent characters

- **2.1** Text in the search narrows every section to its matches and leaves out sections
  without one. A character matches when its name holds every word of the text, ignoring case and
  accents, when the text is the character itself, or when the text is its code point (`U+00B0`,
  `u+b0`); a query of separators or combining marks only matches its literal character. A search
  shows at most the first 60 matches in category order. With no match the grid gives way to a
  `Status` reading "No results". Enter in the search chooses the first character shown, and Down
  moves focus to it.
- **2.2** While nothing is searched, the characters chosen last lead the grid in a section headed
  "Recently used": most recent first, without duplicates, at most 16. With `recent` the owner
  holds the list and the grid replaces it after each choice; otherwise the grid keeps its own,
  across runs with `persist(true)` and the `persistence` feature. A listed character no category
  offers any longer, or one listed again further down, is left out and takes no place.
- **2.3** `auto_focus(true)` focuses the search field when the grid first shows.

## Not ported

Caller `className`, `id`, `aria-labelledby` and data attributes; IME composition handling (egui
delivers committed text only); scroll snapping to whole rows; the provider storage adapter
(egui's persisted memory stands in).
