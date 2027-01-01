# Split view and resize handle

Reference: ui-components `specs/SPLIT-VIEW.md`, `labs/reference/split-view.css`.

Not ported: sizes kept for each orientation (UIC-SPLIT-VIEW-2.8), a pane named as the fixed one
(`fixedPane`; `Pane::pixel` keeps a pane's size), `fill`, `clip` and `grow`, names of the caller's own
for the separators (`separatorLabel`), sizes the caller holds or sets (`sizes`, `resize`; it can
collapse and expand a pane), and separate reports of a collapse, an expansion (`onCollapse`,
`onExpand`: `SplitResponse::changed_end` covers both) and a cancelled drag.

## RC-SPLIT-1 Resize handle

- **1.1** `ResizeHandle` is a separator (accessible role `Splitter`, named by its label, its
  value reported) between panes side by side (a vertical bar) or stacked (a horizontal one). It
  draws the surface between a border line along each long edge and a grip in the middle, in
  `--ref-border-strong`, turning `--ref-accent` while hovered, focused or dragged. Its thickness
  and grip follow its size: `xs` 6 px with a 2 by 24 grip, `sm` 8 with 2 by 32, `md` (the
  default) 10 with 2 by 40, `lg` 14 with 4 by 56. Keyboard focus draws the inset ring.
- **1.2** While focused, the arrow keys along its axis move it by 5 % of `extent` (100 by
  default), Shift+arrows by 1 %, and Home and End jump to the bounds. Steps clamp to the bounds.
  The keys with Alt, Control or Command do nothing. Moving toward the end (right or down) grows
  the value unless `reversed`.
- **1.3** A drag changes the value by its travel times `units_per_pixel` (1 by default), from the
  value when the drag started, clamped to the bounds; the response reports `changed()` while the
  value changes and `drag_stopped()` at the end. While the pointer is outside the window the
  value stays as it was there, for a split's separators too.

## RC-SPLIT-2 Resizable split

- **2.1** `SplitView` lays out two or more panes, each identified by its id, with a resize handle
  between each pair, inside a 1 px border, and calls the caller once per pane with that pane's
  `Ui`, clipped to the pane. `bordered(false)` leaves the border out, for a split inside a panel
  that has its own: the panes then reach the edges.
- **2.2** A percent pane's size is a percentage of the space the pixel panes and separators leave;
  the percent panes share 100, and the last one takes what the others leave. A separator between
  percent panes moves both: its bounds are the pane before's own (10 to 90 by default) and the
  pane after's as their complement within the pair; conflicting bounds collapse to the upper one.
- **2.3** The split keeps its sizes by pane id: a pane shown again keeps its size, a new pane
  takes its default (its `default_size`, else an equal share of what the defaults leave), and
  the percent panes are brought back to 100. `SplitResponse` reports the sizes each frame,
  `changed` when a drag or key step changed them and `changed_end` when a drag ended or a key
  step, collapse or opening finished: the moment a host saves them. With the `persistence`
  feature and `persist(true)` the split keeps them in egui's persisted memory.
- **2.4** A collapsible pane collapses to its `collapsed_size` (0 by default) when a drag takes it
  below half way between that size and its minimum, and on Enter on a separator beside it; Enter
  again, or `SplitView::expand`, opens it at its size before, taking the difference from the next
  open percent pane, else the previous one. The last open percent pane does not collapse, since
  no other could take its share. `SplitView::collapse` collapses it; commands given
  before the split shows again all apply, in order. The separator's
  range, which assistive technology is told, goes down to the collapsed size of the pane it sizes
  (and up to where the other pane of a percent pair collapses), so Home and End collapse a pane
  they shut and open the one they widen.
- **2.5** A pixel pane keeps its size in pixels (its default, else its minimum) as the split
  resizes. A separator beside it changes it in pixels, between its minimum (0 by default) and its
  maximum, at most the space the percent panes hold; when the pixel pane is after the separator,
  moving toward the end shrinks it. Its key steps are a share of the split's length.
- **2.6** When the panes change while a separator is dragged (one is added, removed or moved), the
  drag ends there: the panes return to their sizes before it, fitted to the new panes, and the
  rest of the gesture changes nothing.
- **2.7** The kept sizes are fitted to the panes each frame: an open pane goes within its bounds,
  and the last percent pane takes what the others leave of 100. When that is outside its own
  bounds, the nearest open percent panes before it give or take the difference, and its smallest
  size wins over theirs. Pixel panes that take more than the split has are drawn smaller, the
  last first and to its minimum before less, so every separator stays in reach; they keep their
  sizes for when there is room again.
- **2.8** Kept state is checked as it is read, as a saved file may be damaged: a size that is not
  finite or below 0 takes the pane's default, and missing entries are filled in.

## RC-SPLIT-3 Fixed split

- **3.1** `fixed_split` lays two tracks side by side or stacked at a fixed ratio, each with its
  own border and clipping and no separator: `equal` halves; `main-sidebar` a flexible main track
  and a 120 to 200 px sidebar (48 to 64 stacked); `main-rail` a flexible main track and a 96 px
  rail (48 stacked). The `content-main` and `main-content` ratios are not ported.
