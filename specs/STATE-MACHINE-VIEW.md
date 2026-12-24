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

`StateMachineSequence` shows the same states and transitions read only, as one row of chevrons in
the owner's order with the transitions in lanes above (forward) and below (reverse) it; it takes
the states and transitions by `&[...]` and reports presses, selections and context menu requests
in `StateMachineSequenceResponse` for the owner to apply. The sequence reads the sequence-only
fields of a state: `disabled`, `status` with its `Tone`, `count`, `notification_count` and
`count_label`, and a transition's `description`.

Not ported: numeric keys (ids are strings, so `1` and `"1"` cannot differ), the surface-colored
edge labels of a vertical graph, custom transition label content (`renderTransitionLabel`), hints
opened by keyboard focus and their placement (`stateTooltipPlacement`; hints show on hover and
are always read in the description), the Context Menu key (Shift+F10 and the secondary click
only), the hook classes and data attributes, and the library-composed menu: the owner opens its
own at `SequenceContextMenu::anchor`.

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

## RC-STATE-MACHINE-VIEW-4 Sequence presentation

- **4.1** The sequence is a group named by `label` (default "State machine") holding one row of
  equal-width states in the owner's order, whatever the transitions, the initial or the current
  state; the row sits 8 points in. An empty sequence keeps a 16-point square, a single state is
  a rectangle. Equal widths fill the viewport when it is wider than the row needs; otherwise
  the row scrolls horizontally (`ScrollArea`), and a state reached by keyboard scrolls into view.
  A state measures its content (adornment, label, count) plus 32 points and its padding, and
  never less than its size's minimum (4.6).
- **4.2** Transitions to later states and loops run in lanes above the row, to earlier states
  below it, with their labels on their lanes (`layoutSequence`). Transitions with an unknown end
  are left out. Routes sort by span (in states), then by id in code point order; shorter spans
  take nearer lanes, each span group starts past the shorter ones, and a lane is shared only
  where the routes and their labels, 8 points apart, do not overlap. Forward routes leave from
  the right half of a state and reach the left half of their target (reverse routes the
  opposite), and parallel routes fan out (outer routes around inner ones, loops between incoming
  and outgoing ends), so the layout does not depend on the transitions' order. `SequenceGeometry`
  holds `lane_pitch` (26), `state_gap` (0), `row_spacer` (15, from the row to the nearest
  label) and `corner_radius` (10); a negative or non-finite distance takes its default. The lane
  pitch grows to the label height plus 4. Each route bends twice with the same radius, at most
  half its horizontal and vertical room.
- **4.3** Routes are painted, not widgets: no hit target, no focus. Each transition with a
  non-blank label has a label button (Tab stop, after the states, in the owner's transition
  order) named by its label; an unnamed transition keeps its route without a button.
- **4.4** Routes start and end on the row's top edge (forward and loops) or bottom edge
  (reverse) with an open arrowhead 4 points wide and 6 deep outside the state. A state is a
  chevron (`clip-path`, 12-point point and notch; the first has a flat start, the last a flat
  end) on `--ref-raised` with a 1-point `--ref-border-strong` outline; the current state is
  filled `--ref-accent` with `--ref-on-fill` ink and reads `aria-current` step; the selected
  state is washed with the accent (`--ref-tint`) and reads toggled. Routes are 1.5-point
  `--ref-border-strong`, routes leaving the selected state and the selected transition 2-point
  `--ref-accent`, painted over the others; labels sit over every route on `--ref-surface`
  (`--ref-raised` hovered) with a `--ref-border-strong` frame, `--ref-accent` when it leaves the
  selected state; the selected transition's label is filled with `--ref-selected`. Every
  state's description reads current, initial (`initial`, by default the first state) and final
  as in 1.2.
- **4.5** The layout is measured each pass from the state content and label text, so a content
  or size change re-lays it out without touching selection or focus.
- **4.6** `SequenceSize` (`Xs` to `Xl`, default `Md`) and `SequenceDensity` (`Default`,
  `Compact`) are independent. Minimum state width / height in points:

  | Size | Default  | Compact  |
  | ---- | -------- | -------- |
  | Xs   | 112 / 28 | 80 / 24  |
  | Sm   | 128 / 36 | 96 / 28  |
  | Md   | 144 / 44 | 112 / 32 |
  | Lg   | 160 / 52 | 128 / 36 |
  | Xl   | 176 / 60 | 144 / 40 |

  Type and padding scale with the size (reference CSS: xs 10/2, sm 14/3, md 18/4, lg 22/6,
  xl 26/8 points of horizontal/vertical padding; compact uses 10 horizontally).

## RC-STATE-MACHINE-VIEW-5 Sequence interaction

- **5.1** Every press, Enter or Space on an enabled state reports `state_action` with its id, the
  current and selected state included; a press on a state that is not selected first changes the
  selection (`selection_changed`). A press on a transition label reports `transition_action`,
  after selecting it (`transition_selection_changed`). Focus never selects or activates, and
  nothing changes the current state. With `selection` (`&mut Option<String>`) or
  `transition_selection` the owner holds the selection: the sequence writes the new key and
  reports the change, and the highlight follows whatever the owner leaves there, so an owner that
  puts the old key back declines it. Without them the sequence holds each selection itself,
  starting from `default_selection` / `default_transition_selection` (none by default). States
  and transitions are separate key spaces.
- **5.2** The states are one Tab stop: the state focused last, else the selected one, else the
  current one, else the first enabled one. ArrowRight and ArrowDown move to the next enabled
  state, ArrowLeft and ArrowUp to the previous, Home and End to the first and last, without
  wrapping. A disabled state is skipped and cannot be focused, selected or activated. When the
  focused state is removed or disabled, focus moves to its nearest survivor in the previous order
  (the next first), or to the empty note when none is left.
- **5.3** When the selected state, shown and enabled in an earlier pass, is removed or disabled,
  the selection becomes `None` once; likewise the selected transition when its label button goes.
  A key not shown yet is left alone, so the owner may select ahead of its data.
- **5.4** A secondary click, Shift+F10 or the Context Menu key on a state reports `context_menu`
  with `SequenceMenuTarget::State`, on a label `Transition`, and on the viewport background or the
  empty note `Background`; a request on a state or label never also reaches the background. The
  request carries the `anchor` (the pointer, or the target's bottom left from the keyboard) and
  whether it came from the `keyboard`.

## RC-STATE-MACHINE-VIEW-6 Sequence content

- **6.1** A state's `status` and `tone` are the owner's own; `adornment(state)`, asked once a pass, draws a glyph
  before the label in the tone's color, hidden from assistive technology, and the state's
  `description` is read after current, initial and final.
- **6.2** A structural `count` shows its exact value, zero included, in a neutral subtle badge
  after the label; a positive `notification_count` shows in a solid danger badge capped at `9+`;
  a structural count wins when both are given. The description reads the count once, as
  `count_label` or "<n> items" with the exact value.
- **6.3** `state_hint(state)` and `transition_hint(transition)` give a hover hint, also read at
  the end of the button's description; a transition's `description` is read on its label button.
- **6.4** With no states the sequence holds a focusable note (`Role::Note`) named by the `empty`
  label (default "No states") and described by its text, in a dashed `--ref-border-strong`
  frame; Shift+F10, the Context Menu key or a secondary click on it reports a `Background` request.
  Adding states replaces it.
