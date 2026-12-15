# State Machine View

Reference: ui-components `specs/STATE-MACHINE-VIEW.md`, `labs/reference/state-machine-view.css`.

`StateMachineGraph` draws a state machine on a [Diagram Canvas](DIAGRAM-CANVAS.md): its states as
nodes laid out in layers from the initial state, its transitions as labelled edges, a marker on
the initial state, final states framed twice and the current state filled. It is read only by
default; in edit mode the reader moves and removes states and adds and removes transitions. The
owner keeps the states (`StateMachineState`: id, label, final, optional position and
description) and transitions (`StateMachineTransition`: id, from, to, optional label) and passes
them by `&mut`: moves and removals write them back (`states_changed`, `transitions_changed`), and a
new transition is reported (`transition_add`) for the owner to add with its own id and label. The
layout is `layout_layered_graph`, a pure function.

Not ported yet: the sequence presentation (`StateMachineSequence`, RC-STATE-MACHINE-VIEW-4 to 6),
and with it the sequence-only fields (disabled, status, tone, counts). Not ported: numeric keys
(ids are strings), the surface-colored edge labels of a vertical graph.

## RC-STATE-MACHINE-VIEW-1 Diagram

- **1.1** The graph is a `DiagramCanvas` named by `label` (default "State machine") with a node
  of 144 by 44 points per state and a curved edge per transition, labelled with its label,
  without a minimap. The canvas's outline view lists the same states and transitions;
  `default_view` chooses the view shown at first, or `view` owns it.
- **1.2** A state is a pill (`radius-full`) with its label centred and truncated, 12 points in:
  `--ref-raised` with a `--ref-border-strong` frame; the current state (`current`) is filled with
  `--ref-accent` and its label `--ref-on-fill`; a selected state that is not current is washed
  with the accent (`color-mix(in srgb, var(--ref-accent) var(--ref-tint), var(--ref-raised))`);
  a final state has a second `--ref-border-strong` frame 3 points out. The initial state
  (`initial`, by default the first state) has a 10-point `--ref-text` dot 10 points before it
  (above it when vertical). Each node's description reads "Current state.", "Initial state." and
  "Final state." as they apply, then the state's own description, before its transitions; the
  outline's entries read the same.

## RC-STATE-MACHINE-VIEW-2 Layout

- **2.1** `layout_layered_graph(nodes, edges, orientation, layer_gap, node_gap)` places a
  directed graph in layers and returns each node's top left corner and layer, in the order of
  `nodes`: edges that close a cycle (found depth first, in node order) are reversed, edges to
  unknown nodes and loops are ignored, a repeated edge counts once, each node goes one layer
  after the deepest node that leads to it, the nodes of each layer are ordered by the average
  position of their neighbours in the layers before and after (four sweeps each way), and each
  layer is centred across the widest one. `Horizontal` places the layers left to right,
  `Vertical` top to bottom. `DEFAULT_LAYER_GAP` is 80 and `DEFAULT_NODE_GAP` 32.
- **2.2** The graph places the states with `layout_layered_graph`, starting from the initial
  state, in its `orientation`, with 112 points between layers for the transition labels; a state
  with a `position` keeps it. The layout is kept while the states, the transitions' ends, the
  orientation and the initial state stay the same.

## RC-STATE-MACHINE-VIEW-3 Editing

- **3.1** Without `editing(true)` the reader selects, pans, zooms and moves between states but
  changes nothing: states have no ports and do not move.
- **3.2** In edit mode, a move (pointer or keyboard) gives every state the position it is drawn
  at; a removal drops the states removed and the transitions that touched them; each state has
  one port named "<state>, new transition" on its right side (bottom when vertical), and
  connecting it to a state reports `transition_add` (`StateMachineTransitionRequest { from, to }`).
- **3.3** A state and a transition may share an id: the canvas's node and edge ids are
  namespaced by kind, so selecting, moving or removing a state never touches a transition with
  its id, and everything reported uses the owner's own ids.
