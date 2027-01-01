# Layout primitives

Reference: ui-components `specs/LAYOUT.md`, `TOOLBAR-ROW.md`, `labs/reference/layout.css`,
`labs/reference/toolbar-row.css`. `View`, `Page`, `FlexRow`, `InlineField`, `AspectRatio` and the
transparent wrappers are not ported: an egui `Ui` already gives what they add to the DOM.

## RC-LAYOUT-1 Stacks, clusters and grids

- **1.1** `Space` is the closed spacing scale `none`, `3xs`, `2xs`, `xs`, `sm`, `md`, `lg`, `xl`,
  `2xl`, `3xl`: 0, 1, 2, 4, 6, 8, 10, 12, 16 and 24 px. Layouts take it for their gap (`space`)
  and their padding (`gutter`).
- **1.2** `Stack` lays its children in a column `space` apart (`2xl` by default), stretched to the
  column's width unless aligned to the centre or the end.
- **1.3** `Cluster` lays its children in a row `space` apart (`md` by default), wrapping onto new
  rows unless `wrap(false)`. On one row, children centre on the tallest of them and the row is as
  tall as it (`align-items: center`): the row takes the height it reached the frame before, so it
  grows with a taller child but keeps its height when children get shorter. Wrapped rows centre
  on the control height.
- **1.4** `Grid` lays cells in equal columns `space` apart (`2xl` by default), row by row:
  `Columns::Count(n)` makes `n` columns; `Columns::Fit(min)` as many columns at least `min` wide
  as fit, down to one. A cell may span several columns; a span past the row's end starts a new
  row, and a row is as tall as its tallest cell. Cells keep their order.
- **1.5** A grid cell, a disclosure's body and other containers leave their content's height open.
  A widget that fills its space (a split, a resize handle, split tabs, a dock panel, a navigation
  rail) takes the window's height there, so what follows it stays on the page; give it a height of
  its own (`ui.allocate_ui`) for another. A widget's width is always finite: an overflow list
  measures its items in a room wider than any window.
- **1.6** A size, gap, bound or offset that is no number, or a negative length, counts as not
  given: the widget keeps its default, since hosts work sizes out and read saved ones back.

## RC-LAYOUT-2 Rows of controls

- **2.1** `ToolbarRow` lines up controls in a row centred on the control height, `space` apart
  (`md` by default): leading groups from the start, a trailing group against the end in reading
  order, and 1 px vertical separators at least 16 px tall between groups. `surface(true)` draws
  it on `--ref-surface` with a border, `--ref-radius` and 4 px by 8 px padding. The trailing
  group's width is measured as it draws, so a group that changes width settles on the next
  frame.
- **2.2** `StatusBar` is the same row along the bottom of a view: always on the surface, spaced
  `xs`, in `--ref-muted` small text.
- **2.3** A `ToolbarRow`'s leading controls that do not fit before the trailing group wrap onto
  more rows, `space` apart both ways, as ui-components' default `overflow="wrap"` does; the
  trailing group stays at the end of the first row. A `StatusBar` keeps one row.
- **2.4** `overflow(ToolbarOverflow::Scroll)` keeps the leading controls on one row that
  scrolls sideways before the trailing group, its scrollbar hidden. While an edge hides controls
  a small ghost paging button, out of the tab order and named `Scroll backward` or `Scroll
  forward`, sits over that edge on the canvas and pages the row by 80% of its width;
  `show_scroll_buttons(false)` leaves them out (`showScrollButtons`, on by default).
- **2.5** `overflow(ToolbarOverflow::Menu)` keeps the tools given to `BarUi::items` that fit
  before the trailing group, higher `priority` first, in their order, and lists the others in a
  "more" menu at their end: a small ghost icon button named `N more items` whose entries carry
  each tool's glyph, enabled state and check. Choosing one returns its id. In the other modes
  `items` draws every tool. `ToolbarOverflow::None` keeps one row and leaves overflow to the
  caller.
- **2.6** A `ToolbarRow` is a `Toolbar` for assistive technology, named by `label`; a `StatusBar`
  has no role. The row is one Tab stop whose arrows walk its controls (RC-FOCUS-1.6), stopping at
  its ends (UIC-TOOLBAR-ROW-1.1); a `StatusBar`'s controls are each a stop.
- **2.7** The measures a row keeps belong to its place and its salt: `push_id` tells two rows
  with one salt apart. `SplitView`, `DockPanel`, `SplitTabs`, `FloatingToolbar`, `MediaViewer` and
  `ChatMessageActions` take their ids from the salt alone, whatever they stand in, so their
  salt is unique in the whole application, and two shown at once with one salt are one.
- **2.8** `ToolbarRow::edge(true)` draws the row as a strip along the top edge of the view under it:
  `--ref-surface` from side to side with 4 px by 8 px padding and a line below, and the view starts
  right under it. `size(Size::Sm)` makes a row as high as small controls; `Md` is the default.

## RC-LAYOUT-3 Direction

- **3.1** Every widget may stand in a layout that runs from the right or from the bottom, such as
  `Layout::right_to_left` at the end of a toolbar, a dialog's header actions or a drawer's footer:
  it takes the place next to the widget before it, aligned across as the layout asks, keeps its own
  parts in reading order, and leaves the rest of the room to the next one. Its place follows the
  size it took the frame before; the first frame is laid out twice.

## RC-LAYOUT-4 First frame

- **4.1** A widget that appears shows at its measured size and place from its first frame: a banner's
  and a section's actions, list and tree rows' trailing controls, cards, a board's cells, a table's
  details and pagination, an empty state, a wizard's buttons and a dialog. The frame that measures
  it is laid out twice; a size that changes later takes effect in the next frame.

## RC-LAYOUT-5 A zoomed canvas

- **5.1** In a layer that is scaled or moved, such as an `egui::Scene`, the pointer's place counts in
  the layer: a separator, a tab, a row, a card or a block that is dragged stays under the pointer
  and lands where it is dropped, and the content scrolls and swipes by the pointer's own travel.
