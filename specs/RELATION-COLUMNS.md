# Relation Columns

`RelationColumns` follows ui-components' Relation Columns: it walks the relations of an item one
step at a time, Miller-column style. The item sits in the middle column, the items upstream of it
in the column before and the items downstream of it in the column after; choosing an item in a
side column opens the column of its own related items further along that side. Each column is a
[List View](LIST-ROW.md#rc-list-row-3-list-view); a [Breadcrumb](BREADCRUMB.md) shows the chosen
chain. Items are `RelationItem` data (a key and a text) and a `related` closure lists an item's
related items in a direction; the owner keeps the `RelationPath`.

## RC-RELATION-COLUMNS-1 Walking relations

- **1.1** A `Group` named by `label` holds the trail and a row of columns that scrolls sideways,
  8 px apart. Each column is 272 px wide, bordered with the radius on the canvas fill (the middle
  column's border in the accent), a `Group` named by its title with a header (6 × 10 px padding,
  the surface fill, a bottom rule) holding its title, sm strong and truncated, and its count, sm
  and muted, then a list view named by the title, 256 px tall at most, one row per item titled by
  its text, which typeahead matches. The middle column, titled "Item", holds the item; the first
  column before it lists the item's upstream items, titled "Upstream of <text>", and the first
  after it the downstream ones, "Downstream of <text>". A side column without items draws a small
  empty state reading "No upstream items" or "No downstream items", 12 px in.
- **1.2** The columns follow the path of chosen keys on each side, nearest first: each key among
  the related items of its column opens the next column of that side, listing the chosen item's
  related items, titled with its text; a key that is not among them ends its side there. Each
  header counts its items, read as "N items", and each item of a side column draws the count of
  items further along its side as its meta line, read as "N upstream" or "N downstream".
- **1.3** A side column takes one chosen item (single selection, replacing on press, following
  focus from the arrow keys): choosing one writes the path where that side keeps the choices
  before the column, then the new one, dropping those beyond, and reports `path_changed`. The
  middle column chooses nothing.
- **1.4** The trail, named "Relation path <label>", lists the chosen chain in reading order: the
  chosen upstream items from the furthest, the item, then the chosen downstream items.
  Activating a crumb keeps the choices up to that item on its side and drops those beyond it;
  activating the item's crumb clears both sides.
- **1.5** Enter on an item of a side column, or a double press, reports it as `action`, so the
  owner can start the walk from it.

## RC-RELATION-COLUMNS-2 Keyboard

- **2.1** Arrow Up and Arrow Down move between a column's items, choosing them in a side column.
  Arrow Left and Right move focus to the column before or after, onto its chosen item or else its
  first; at the first and last columns focus stays. When the column holding focus closes or has no
  items left, as after a shorter path or a walk from another item, focus moves to the deepest column
  with items on the same side, onto its chosen item or else its first, else to the middle column;
  focus that had left the columns stays where it is. A crumb pressed by keyboard hands its focus to
  the middle column.

## RC-RELATION-COLUMNS-3 Accessibility

- **3.1** Each column is a group and a grid named by its title, one tab stop; counts are read as
  text, not as bare numbers.
- **3.2** A side column draws only the rows near the view, whatever its length, each as high as a
  title line and a meta line with the row's padding (at least 40 px), and asks `related` for the
  counts of those rows alone; assistive technology meets those rows, as in a long list view
  (RC-LIST-ROW-3.6).

## Not ported

The uncontrolled path (the owner keeps it and clears it for a new item), `renderItem`, caller
`className`, `id` and data attributes, right-to-left mirroring of the arrow keys, and locale
digits for the counts.
