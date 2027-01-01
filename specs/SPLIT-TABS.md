# Split tabs

Reference: ui-components `specs/SPLIT-TABS.md`, `labs/reference/split-tabs.css`.

`SplitTabs` shows tabs in views side by side or stacked, so two or more tabs can be read at once.
Each view is a [Tabs](CHOICE.md) row over the panel of its selected tab; views are divided by the
splitters of a [SplitView](SPLIT.md). The layout is plain data the caller keeps and can store.

## RC-SPLIT-TABS-1 Layout (UIC-SPLIT-TABS-1)

- **1.1** A layout is a tree of `SplitTabsNode`s: a view (`SplitTabsGroup { id, tabs, selected }`)
  or a split (`SplitTabsSplit { id, orientation, children, sizes }`) of two or more nodes side by
  side (`Horizontal`) or stacked (`Vertical`), each child's share in percent (equal by default).
  Ids are unique and a tab belongs to one view. A view shows its `selected` tab when it holds it,
  else its first. A split draws as a resizable `SplitView` with a percent pane per child; the new
  shares apply when a splitter drag ends or a key moves it, and the splitter keeps its focus. A
  child keeps at least 10%, or half an equal share with more than five of them.
  Shares the caller changes show at once. With the `persistence` feature the layout serializes.
- **1.2** `move_tab` moves a tab beside a tab (`SplitTabsDrop::Tab`), to the end of a view
  (`Group`) or into a new view on one side of a view (`Split`), and selects it where it lands;
  `can_move` tells whether a move changes anything, and a move that changes nothing (an unknown
  key or landing, a tab dropped where it is, a view's only tab split off its own view, a tab moved
  to its own view) leaves the layout as it was and returns `false`. Splitting gives the new view
  and the old one half of the old view's share each, in a new split of the asked orientation.
- **1.3** With a `label`, a lone view's tab list is named by it; with several views each list is
  named `<label>, view <n> of <count>` in reading order (`viewOfViews`).
- **1.4** `remove_tabs`, `select`, `resize`, `groups` (views in reading order) and `group_of`
  change and read the layout as the surface does. A view that loses its selected tab selects the
  tab after it, else the one before. A view left without tabs closes and its share goes to the
  child before it (after it, for the first child); a split left with one child is replaced by it,
  and a split inside a split of the same orientation folds into it, scaling its shares. The root
  view stays when its last tab leaves.

## RC-SPLIT-TABS-2 Moving tabs (UIC-SPLIT-TABS-2)

- **2.1** Every tab drags as a reorderable tab (RC-TABS-2.1). Dropped on another view's row, a
  tab lands beside the tab under the pointer, on that tab's half under the pointer; along its own
  row it reorders as in Tabs. While a tab drags, a chip of its label follows the pointer,
  also in a zoomed scene, at its scale. Escape abandons the drag.
- **2.2** Over a view's body a dragged tab lands in one of five zones: within a quarter of the
  width or height from an edge, the nearest edge (left, right, top, bottom), elsewhere the center.
  The center moves the tab to the end of the view; an edge splits the view, the tab in a new view
  on that side. While a drop would move the tab, an accent tint with an accent edge covers the
  half of the body the new view would take, or the whole body for the center. A zone whose move
  changes nothing takes no drop and shows nothing.
- **2.3** Every tab's menu (RC-TABS-3.3) adds, after a rule, Split right and Split down (a new
  view after the tab's own, beside or below it) and, with several views, Move to previous view
  and Move to next view (the end of the neighbouring view in reading order). An entry whose move
  changes nothing is disabled. A tab that lands in another view takes focus there.
- **2.4** With `.closable(true)` tabs close by their close mark, Delete and the Close, Close
  others and Close all entries; the surface removes them from the layout, closing the views they
  empty, and reports them in `SplitTabsResponse::removed`. A view without tabs draws no tab list
  and shows `empty` text, centred, muted, small; its body still takes dragged tabs.
  When closing tabs empties a view and focus goes with it, focus moves to the selected tab of the
  view before it (after it, for the first view), or to the body of the empty view that stays, which
  is no Tab stop. A layout from the host that closes the view holding focus moves it the same way,
  or, when another view took its tabs, to that view's selected tab. Focus elsewhere stays there.
- **2.5** Selecting a tab sets its view's `selected`. `.size` sets every view's tab size. The
  response is `changed()` when the layout changed and reports the applied move in `moved`.
- **2.6** Each tab's panel has widget state of its own: a scroll position, a caret or a draft in
  one tab's panel never shows in another's, and is there again when its tab is selected again, in
  whichever place its tab then has. A tab that moves to another view starts afresh there.
- **2.7** `.status(|key| ..)` gives a tab a [status dot](TEXT.md), drawn as RC-TABS-1.13 says, in
  whichever view it is. With `.closable(true)` a middle click closes a tab (RC-TABS-3.6).
