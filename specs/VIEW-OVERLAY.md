# View overlay

No component of ui-components does this: it lays controls over a view that is drawn on, such as a
canvas, a 3D view, a map or a picture. An overlay is framed as the floating toolbar is
(`labs/reference/floating-toolbar.css`).

## RC-VIEW-OVERLAY-1 Placement

- **1.1** `ViewOverlay::new(ui, id_salt, rect)` holds the overlays of the view drawn at `rect`.
  `.at(anchor, id_salt)` is one of them, at one of nine anchors (`egui::Align2`: the corners, the
  sides and the center), 10 points inside the view's edges unless `inset` says otherwise.
  `.show(ui, …)` draws it over the view and takes no room in `ui`. It is a raised panel with a
  border, `--ref-radius`, the shadow and 2 by 4 points of padding; `framed(false)` leaves the
  panel out. It is as wide as its content, up to the view or `max_width`.
- **1.2** The pointer does not reach the view through an overlay, whether the overlay is shown
  before or after the view is drawn; beside it the view has every press.
- **1.3** An overlay lies right above the layer its view is drawn on: a window over the view stays
  over the overlay, also after a press on it, and the overlays of a view in a window or a dialog
  move with that one. What shows of an overlay is cut off where its view is, such as in a page
  that scrolls. It is disabled and hidden with its `ui`, but keeps the focus in a frame that is laid
  out twice.
- **1.4** `label` names an overlay for assistive technology, as a group. `.controls(ui, …)` draws
  its content as a row 2 points apart that wraps in a narrow view: a toolbar named by the label,
  one Tab stop whose arrows walk its controls (RC-FOCUS-1.6).

## RC-VIEW-OVERLAY-2 Keeping clear

- **2.1** An overlay keeps 6 points from those of the same view shown before it in the same pass.
  One in their way moves away from the edge it stands at, up from the bottom, else down, past
  them. So a note in a corner stands beside the controls in the middle of its edge, and over them
  where it has no room there; the order of the calls is the order of precedence.
- **2.2** A pass that egui lays out again starts over: an overlay never makes room for itself.
- **2.3** `reserve(ui, rect)` keeps later overlays clear of what the view draws itself, such as a
  compass, given on the screen.
- **2.4** Several views show their overlays at once, each apart from the others: a view is told by
  its `id_salt` and its `ui`. A `ViewOverlay` made again with the same ones in a pass still knows
  what was placed.
- **2.5** Where the view has no room left, an overlay lies over others but stays inside the view.

## RC-VIEW-OVERLAY-3 The room left

- **3.1** `free_rect(ui, anchor, width)` is the room at `anchor` for something `width` wide:
  from the first free line there, up to what was placed above and below in that column.
- **3.2** `free_width(ui, anchor)` is the width left for the content of a framed overlay beside
  what was placed on the first line at `anchor`; 0 where there is none.

## RC-VIEW-OVERLAY-4 Controls

- **4.1** The strip of tools along the top edge of a view is a `ToolbarRow` with `edge(true)`
  (RC-LAYOUT-2.8), shown before the view, which takes the room left under it.
- **4.2** `Button::tool(glyph, label)` is a small ghost icon button for a strip of tools or an
  overlay; `selected` makes it a toggle. `about(text)` follows the label with `text` in the tooltip,
  as `Label: text`, while the label alone names it.
- **4.3** A message with actions over a view, such as the offer of an update, is a `Banner` in an
  overlay with `framed(false)` and a `max_width`.
