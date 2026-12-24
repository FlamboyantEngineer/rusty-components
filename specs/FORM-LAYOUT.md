# Form layout

Reference: ui-components `specs/FORM-LAYOUT.md`, `labs/reference/form-layout.css`.

Not ported: a type's own `render` for containers (the layout draws every container: its label
and its children; the host draws the leaves), keyboard drags started from the handle (the
Alt+Arrow keys move a node instead), and drags between designers (each keeps its own drag).
The edits change the layout in place rather than returning a new one.

## RC-FORM-LAYOUT-1 Layout tree

- **1.1** A layout is a `Vec<FormLayoutNode<D>>`. A node has an `id` unique within the layout, a
  `kind` naming a key of the layout's `FormLayoutTypes`, and optionally a `label`, `children`
  (containers only), a grid's `columns`, `locked` and the host's `data`, carried untouched. A
  type is a leaf (`FormLayoutType::leaf`) or a container with an `Arrangement` (stack, row or
  grid) and an `accepts` rule for its children; `root_accepts` rules the top level. A node goes
  by its label, else its type's, else its type key.
- **1.2** `validate_form_layout` lists every rule the layout breaks, in document order:
  `DuplicateId`, `UnknownType`, `NotContainer` (children on a leaf) and `Placement` (a node its
  container or the top level refuses).
- **1.3** `insert_`, `move_`, `remove_` and `update_form_layout_node` keep every node they do not
  change, with its id and data. A place is a container's id (`None` for the top level) and an
  index; a move's index counts the children without the moved node. A move to a missing
  container, into the node itself or its descendant leaves the layout as it was.
  `can_place_form_layout_node` refuses a missing container, a leaf, a refused type, a locked
  moved node and a move into itself; `next_form_layout_place` gives the next place in document
  order, into and out of containers, that the node's type may go to.
- **1.4** The tree is the only contract with the host's schema: the library never creates an id
  (a palette entry's `create` does) and never reads `data`.

## RC-FORM-LAYOUT-2 Renderer

- **2.1** `FormLayout::new(&layout, &types).show(ui, |ui, node, mode| …)` draws the nodes 12
  pixels apart. A container draws its label in strong type, 6 pixels above its children, and is
  a group named by it; its children sit 12 pixels apart in one column (stack), equal columns
  (row) or `columns` columns, two by default (grid).
- **2.2** The host draws every leaf with `FormLayoutMode::Render`, its own fields, so a
  `Form` around the layout registers them, validates them on submit and focuses the first
  invalid one (RC-FORM-1).

## RC-FORM-LAYOUT-3 Designer

- **3.1** `FormLayoutDesigner::new(&mut layout, &mut selected, &types)` draws, 10 pixels apart: a
  wrapping palette of small buttons (a group named "Add to form") while editable and given a
  `palette`; the canvas, a group named by `label` ("Form layout"), padded 8 pixels inside a
  dashed strong border, at least three lines tall, reading "No fields yet. Add one from the
  palette." and taking focus itself while empty; and the inspector. Each node is a group named
  by its label, padded 4 by 6 pixels in a bordered box: a header at least 28 pixels tall with the
  drag handle ("Move <node>"), the label (small, muted, cut with an ellipsis) and the Remove
  button ("Remove <node>"), then its body: a leaf's preview, drawn by the host with
  `FormLayoutMode::Design`, or a container's children 8 pixels apart by its arrangement, ending
  with a 12 pixel end slot ("End of <container>").
- **3.2** `selected` holds the selected node's id; the response reports `change`
  (`FormLayoutChange::{Move, Insert, Remove, Update}`) and `selection_changed`. Clicking a node,
  or its body outside a nested node, selects it, and so does focusing it. The selected node is
  drawn on the selected fill and is the canvas's one Tab stop, the first
  node when none is selected.
- **3.3** On a focused node, ArrowUp, ArrowDown, Home and End select and focus the previous,
  next, first and last node in document order; Alt+ArrowUp and Alt+ArrowDown move it to the
  next place its type may go to (RC-FORM-LAYOUT-1.3); Delete and Backspace remove it and focus
  its next sibling, else the one before, else its container, else the canvas. Keys pressed in a
  field of a preview stay with it. Every node is described by "Alt+Arrow keys move, Delete
  removes.". Each move, insert and removal is announced in a polite status ("<node> moved to
  <container>, position <n>", "added to", "removed"; the top level reads "the form")
  by the designer's own announcer ([ANNOUNCER](ANNOUNCER.md)), which reads the same words again
  and drops each message after seven seconds, and focus follows the moved or added node.
- **3.4** A node drags only from its handle. Over a node, a drop lands before or after it by the
  pointer's half along its container's arrangement (vertical in a stack, horizontal in a row or
  grid), drawn as a 3 pixel accent line inside its top or bottom edge; over an end slot, at the
  end of that container, drawn as an accent dashed border. A drop lands only where
  `can_place_form_layout_node` allows; Escape cancels the drag; a drop on the node's own place
  changes nothing. The dragged node is drawn at the dragging opacity. A palette entry drags
  too, adding a node of its type where it drops.
- **3.5** Pressing a palette entry adds the node its `create` returns into the selected
  container at its end, else after the selected node, else at the end of the top level, the
  first of these the rules allow; a node whose subtree repeats an id adds nothing. `inspector`
  draws under the canvas, after an 8 pixel gap and a border line, and edits a copy of the
  selected node; when it returns `true` the node takes the copy but keeps its id, unless the
  copy breaks a rule the layout kept, which changes nothing.
- **3.6** A locked node has a dashed border and no handle or Remove button, and neither keys
  nor drops move or remove it. A read-only designer, and a disabled one (whose previews are
  disabled too), draws no palette, handles, Remove buttons or end slots and refuses every
  edit, while nodes stay selectable. Each designer keeps its own state by `id_salt`.
