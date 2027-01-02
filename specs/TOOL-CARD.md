# Tool card

No component of ui-components does this: a card over a view (VIEW-OVERLAY.md) that stays open while
a tool is in use. Its rows are those of a property panel (`labs/reference/property-panel.css`).

## RC-TOOL-CARD-1 Contract

- **1.1** `ToolCard::new(id_salt, title).show(ui, &view, …)` draws a raised card over a
  `ViewOverlay`, at the top right unless `anchor` says otherwise, 240 points wide unless `width`
  does, and narrower in a narrow view. It is a group named by its title. Cards at one anchor stand
  one under the other, in the order of the calls (RC-VIEW-OVERLAY-2.1).
- **1.2** The title is strong, on one line cut with an ellipsis, over a line that `divider(false)`
  leaves out. A close button at its end is named `Close <title>` and reports `closed`; the caller
  stops showing the card. `closable(false)` leaves it out. The card takes no focus as it opens, and
  leaves Escape to the tool.
- **1.3** The card is as high as its content, at most as high as the room left at its anchor
  (RC-VIEW-OVERLAY-3.1), but keeps 96 points for the content in a view of any height. Past that the
  content scrolls under the title, its bar in the padding beside it, never over it.
- **1.4** A `PropertyRow` in the content puts its control beside its label, in a label column as
  wide as the card's longest label, up to 40% of the width. Anything else takes the full width;
  parts are 6 points apart.
