# Asset picker

Reference: ui-components `specs/ASSET-PICKER.md`, `labs/reference/asset-picker.css`.

`AssetPicker` browses and searches the owner's assets (`AssetPickerItem`: id, name, thumbnail
address, alternative text, size) as a grid of thumbnails and returns the chosen one. The owner
keeps alternative text, size and placement.

egui has no asynchronous loader to hand the picker, so the owner is the loader: the picker asks
for a search from its first page (`search`) or for the next page (`load_more`) through its
response, and the owner passes the results it found (`results`), where its search stands
(`state`: ready, loading, failed) and its paging (`has_more`, `loading_more`, `more_failed`) on
later passes. A new search replaces the results; a page adds to them.

Not ported: aborting the previous search (the owner drops it on the next `search`), React
`Activity` reveal.

## RC-ASSET-PICKER-1 Choosing an asset

- **1.1** The picker is a group named by its label, holding a search box named `Search images`
  (at most 320 px wide), the results and the actions, 12 px apart. The results are a
  single-selection card grid named `Images` (columns of at least 120 px, 8 px apart, at most
  280 px tall, scrolling), one bordered item per asset named by its name: its thumbnail in a 4:3
  box (decorative; `No preview` once it fails to load) and its name truncated to one line. As it
  first shows, the picker asks at once for the empty query (browsing); typing asks for the typed
  query once typing pauses for `search_delay` (0.24 s by default). When the end of the results
  scrolls into view and another page follows, it asks for the next page once per number of
  results. While the next page loads a spinner follows the results; a next page that failed keeps
  the results and shows, below the grid, a status `Search is unavailable.` with Retry, which asks
  for the page again. With no results the grid's place says `Loading` (with a spinner and a polite
  status), `Search is unavailable.` or `No images found`, as a status.
- **1.2** Pressing a result (or Enter on it) chooses it; pressing the chosen result again keeps it,
  and choosing another replaces it. The chosen item has the selected fill. Insert is
  disabled until a result is chosen; pressing it reports the current result for the chosen key
  (`inserted`), with the details the owner passes now. Results that no longer hold the key drop
  the choice, so Insert is disabled again; while the first page loads the choice waits, and a next
  page only adds results.
- **1.3** With `cancellable` the actions, at the end of the row, start with Cancel (`cancelled`).
  The choice belongs to one `search_key`: a new key clears it at once and hides the old results
  for that pass, so Insert waits for a choice in the new source even if a key is reused.
- **1.5** Only the results in view draw their thumbnail and name; the others keep their place, role
  and name for the keyboard and assistive technology, and a thumbnail loads when its result first
  comes into view.
- **1.4** A new `search_key` (such as a folder) asks for the shown query again from its first page
  and drops a pending typed search; an unchanged key never searches again.
