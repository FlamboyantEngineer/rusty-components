# Measured List

`MeasuredList` is a long column of items the host draws, each as tall as it turns out: comment
threads, cards, search results with their text. ui-components has no such widget: a browser skips
what is out of view itself (`content-visibility: auto` with `contain-intrinsic-size: auto`) and
holds the reader's place (`overflow-anchor`); egui does neither. [`ListView`](LIST-ROW.md) stays the
list of selectable one-line rows, and [`MessageScroller`](MESSAGE-SCROLLER.md) the log that follows
its end.

## RC-MEASURED-LIST-1 Items

- **1.1** The list stands in the scroll area around it, beside other content, and draws items top
  down `gap` (8 px) apart, each by the host's closure with the item's index, in a column as wide as
  the list. It adds no scroll bar, frame or padding. Each `MeasuredItem` has a stable key, unique in
  the list, by which the ids of what it draws, its height and the reader's place go, whatever comes
  or goes before it.
- **1.2** Only the items within a view's height of the view are drawn. The others leave the room
  they took when last drawn, and one never drawn `estimated_height`, or that of the average item as
  known when the list's start was last in view.
  A height counts for the width it was measured at: at another width it is a guess until the item
  is drawn again.
- **1.3** An item marked `kept(true)`, such as the selected one or one with a draft open, is drawn
  wherever it stands, and so are the one that holds the focus and the items beside it, so typing
  goes on out of view and Tab reaches the next item.
- **1.4** `MeasuredItem::header(key)` is the header of the items after it, drawn by the same closure.
- **1.5** The list is a list node, named by `label`, whose list items tell their place among all
  items, those not drawn included; headers are not counted.

## RC-MEASURED-LIST-2 Reading position

- **2.1** The reader's place: with the list's start above the view, a change of the heights before
  it (an item measured at last, one that grew, shrank, came or went) leaves the item the reader
  looks at where it is. That is the item they just pressed, so opening one that closes another
  above it keeps it under the pointer; else the one in focus; else the first that starts in view.
  The view moves along in the same frame. While a finger drags the content, nothing is moved
  against it.
- **2.2** `scroll_to(key, align)`, asked for in one frame, brings an item into view at `align`, or
  with `None` as little as it takes, whether or not it was ever drawn: the list scrolls again while
  the items around it are measured, until it stands still. A key not in the list asks nothing.
