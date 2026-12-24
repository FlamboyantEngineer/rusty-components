# Diagram Canvas

Reference: ui-components `specs/DIAGRAM-CANVAS.md`, `labs/reference/diagram-canvas.css`.

`DiagramCanvas` draws nodes joined by edges on a pannable, zoomable surface. The owner keeps the
nodes (`DiagramNode`: id, position, optional size, label, description, ports) and edges
(`DiagramEdge`: id, source, target, optional ports and label) and passes them by `&mut`: a move
or removal writes them back and says so in the response (`nodes_changed`, `edges_changed`); a
connection (`connected`) or a palette add (`node_add`) is reported for the owner to apply. Edge
routes come from `route_diagram_edge`, a pure function that also gives the SVG path data
ui-components would draw. Nodes are named, focusable groups; the reader selects them, moves
between connected nodes from the keyboard and, in edit mode, moves, connects, adds and removes
them by pointer or keyboard; an outline view lists the same diagram as text.

Everything is drawn in screen space at the zoom (scale = zoom / 100): text is laid out at its
displayed size, so it stays sharp at any zoom, as the reference keeps its nodes native text. The
node content closure gets that scale in `DiagramNodeState`. Not ported: `useCanvasViewport` (3.6,
the host-rendered canvas), the wheel handing over to scrollable content inside a node, ancestor
transforms, numeric keys (ids are strings), right-to-left layout, touch and pen pointers, the
reveal of a focused node through shadow roots, and the asynchronous palette drop text (a drop
adds at once).

## RC-DIAGRAM-CANVAS-1 Structure

- **1.1** The canvas is a group named by its label holding a toolbar (the zoom control and fit
  button in the canvas view, then a view switch named "View"), the palette when given, then the
  viewport (360 points high by default, `height`; one that is not finite keeps the default) or the outline, and an announcer. The viewport
  is a `--ref-canvas` box with the `radius` token, dotted every 20 points with `--ref-border`
  (`radial-gradient(var(--ref-border) 1px, transparent 1px)`). Only
  the dots in view are drawn. A diagram without nodes shows "No nodes" in its middle.
- **1.2** Each node draws, in the order of the nodes, at its position with its size (160 by 48
  points by default), as a `--ref-raised` box with a `--ref-border-strong` outline, its content
  from `node_content(ui, node, state)` or else its label truncated to one line. A stored position
  that is not finite counts as 0, and a size that is not finite and above 0 as the default.
- **1.3** `bare_nodes(true)` leaves the node boxes to `node_content`, which gets the node's
  screen box and the visible viewport in `DiagramNodeState` (to draw marks beside the box);
  `default_view` chooses the view shown at first while the canvas holds it.
- **1.4** Each port is a mark centred on its node's side at its `position` along it (0.5 by
  default, and where the stored one is not finite). In edit mode it is a button named "<node label>, <port label>".

## RC-DIAGRAM-CANVAS-2 Edges

- **2.1** `route_diagram_edge(source, target, routing, offset)` returns an edge's route (lines
  and cubic curves), its closed arrowhead (tip at the target end, 8 by 8) and the middle of the
  path for its label, the same numbers ui-components' `routeDiagramEdge` returns: `Straight`
  joins the box boundaries on the line between the centres; `Orthogonal` leaves each end along
  its side in horizontal and vertical runs, turning in the middle or once at a corner and going
  around ends that cannot face each other over a lane 20 points out without crossing a box;
  `Bezier` (the default) curves out of each side. An end may be a bare point (a zero-size box),
  as a connection preview is. `svg_path` and `svg_arrow` give the SVG path data. Edges draw
  under the nodes with `--ref-border-strong` (selected: `--ref-accent`, wider), their labels on
  a `--ref-canvas` chip; edges whose ends match no node are not drawn. A box that is not finite counts as an
  empty one at the origin, and a port `position` that is not finite as the middle.
- **2.2** An end with a port starts at the port's point and leaves along its side; one without
  uses the middle of the side facing the other end (or, straight, the boundary point).
- **2.3** Edges between the same two nodes are spread 24 points apart, each to the right of its
  own travel (`spread_parallel_edges`), with their ends, middles, lanes or labels moved as the
  reference moves them; an edge from a node to itself loops over its top, each further loop 24
  points higher and 12 wider.

## RC-DIAGRAM-CANVAS-3 Pan and zoom

- **3.1** The view (`DiagramViewport { x, y, zoom }`: the pan in points and the zoom in
  percent) is `viewport` (owned) or held from `default_viewport`; `viewport_changed` reports a
  change. A view that comes in with a pan that is not finite is taken at 0, with a zoom that is not
  finite at 100%, and with a zoom beyond its limits (3.2) at the nearest one; the owner gets the
  view used. Dragging the background pans; so does the wheel without a modifier.
- **3.2** The wheel with Ctrl or Command zooms around the pointer; the zoom control (with a reset
  to 100% given `zoom_reset`) and `+` and `-` on a focused node step its levels around the
  middle of the view. The zoom stays between 25% and 400%.
- **3.3** The fit button (an icon button named "Fit to view", disabled without nodes) centres
  every node with 24 points around them, zoomed as far as fits but never above 100%, in whole
  percents rounded down (the reference shows the fraction; the zoom control shows the value
  unrounded). Without a view the canvas fits once it knows its size.
- **3.4** A node that gains focus, or that the keyboard or a finished drag moves, pans the view the
  least that brings it 16 points inside.
- **3.5** Unless `minimap(false)`, the viewport shows a minimap in its bottom right corner
  on a `--ref-surface` ground drawing every node (selected ones in `--ref-accent`) and the part in view; pressing or dragging
  on it centres the view there.

## RC-DIAGRAM-CANVAS-4 Selection and moving

- **4.1** The selection of nodes and edges is `selection` (owned) or held by the canvas, in
  `selection_mode` (`Multiple` by default, `Single` or `None`); `selection_changed` reports a
  change. A press on a node or an edge selects it alone, with Shift or Ctrl/Command adds or
  removes it; Space on a focused node does the same; a press on the background clears it. The
  canvas acts on the effective selection: nothing in `None`, the first item in `Single`, and
  only ids that exist; the held selection is not rewritten. Selected nodes are filled with the
  accent tint over the canvas and are described "Selected.".
- **4.2** In `Multiple`, a Shift drag on the background draws a marquee (`--ref-accent` outline
  over a `--ref-selected` fill) and selects the nodes it touches on release; Escape gives it up.
- **4.3** With `editing(true)`, dragging a node moves it (with the selection when it is
  selected), snapping to multiples of `grid_size` (10 by default, also for one that is not finite;
  0 turns snapping off): the
  dragged node snaps and the others move by the same amount, so they keep their distances. The
  moved nodes preview their place while dragged and are written on release, which announces
  "<label> moved" or "<n> nodes moved"; a drag that ends where it began moves nothing. Escape, leaving
  edit mode, the outline, or the dragged node leaving the nodes gives the move up.
- **4.4** In edit mode an arrow key on a focused node moves it (with the selection holding it)
  one grid step, five with Shift, snapped as in 4.3, and announces the move.
- **4.5** In edit mode Delete or Backspace on a focused node removes it, or the whole selection
  when it is selected (edges included), with every edge touching a removed node, announces
  "<n> items removed", and focuses the next node left, else the previous one. After a press on
  the background or an edge, Delete removes the selection the same way.

## RC-DIAGRAM-CANVAS-5 Connecting and adding

- **5.1** In edit mode dragging from a port draws a preview edge to the pointer; releasing over
  a port or a node reports `connected` (`DiagramConnection { source, source_port, target,
  target_port }`) and announces "Connected <source> to <target>"; releasing elsewhere, or back on
  the port it started from, or Escape gives it up and announces "Connection cancelled".
- **5.2** Pressing a port starts a connection and announces it; Enter on a focused node, or
  pressing another port, ends it there; pressing the same port again, Escape (from a node or port
  that held focus, which egui takes away before the pass), or a press on the background gives it
  up and announces "Connection cancelled". Leaving edit mode or the canvas view, or the source
  node or port going away, gives it up at once.
- **5.3** `palette(items)` shows a group named "Palette" of buttons (`DiagramPaletteItem`: kind,
  label, optional glyph), disabled outside edit mode. Pressing one reports `node_add` with the
  middle of the view; dragging it, its label under the pointer, onto the viewport (which shows a
  `--ref-accent` drop outline)
  reports the drop point, both in diagram points snapped to the grid. Escape gives the drag up.

## RC-DIAGRAM-CANVAS-6 Accessibility

- **6.1** Each node is a focusable group named by its label with the role description "node",
  described by its description, "Selected." while selected, and "Leads to …." and "Comes from …."
  listing the connected nodes' labels in edge order (each with the edge's label in parentheses),
  leaving out edges to missing nodes (`node_links`).
- **6.2** Moves, removals and connections are announced through the canvas's announcer (or the
  one given with `announcer`).
- **6.3** An arrow key on a focused node outside edit mode, or Alt with an arrow in edit mode,
  focuses the connected node closest that way within 45 degrees (`find_connected_node`).
- **6.4** The view (`DiagramView::Canvas` or `Outline`) is `view` (owned) or held;
  `view_changed` reports a change. The outline is a bordered list named "Outline" of an entry per
  node (focusable, selectable by press or Space, `--ref-selected` while selected) showing its
  label, its description, then "Leads to" and "Comes from" link buttons that focus that node's
  entry. In edit mode each outgoing link is followed by an icon button "Remove connection from
  <source> to <target>" that removes the edge and focuses the next link of that list, else the
  previous one, else the entry.
