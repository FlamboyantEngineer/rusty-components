# Step List Editor

`StepListEditor` follows ui-components' Step List Editor: it edits an ordered list of steps, such
as the steps of a procedure or a recipe. Each step is a numbered row with one growing text field
per column; steps are added, inserted, duplicated, moved and deleted from their menus, reordered
by dragging their handles or with Alt+Arrow keys, and marked dirty against the steps as last
saved. The owner keeps the steps as plain data (`Vec<EditorStep>`).

## RC-STEP-LIST-EDITOR-1 Steps and editing

- **1.1** The editor draws a row of the columns' labels (sm, strong, muted, over the fields and
  hidden from assistive technology), then its steps 4 px apart. Each step is a grid of a 28 px
  handle cell, a 28 px number cell, the fields and a 32 px menu cell, 6 px apart, with 4 px
  padding and a 1 px border with the radius, transparent unless dirty. The number
  (`format_outline_number` of its position, so the first step is `1`) is muted and end-aligned,
  6 px down. The fields share the width equally, 6 px apart, each a multiline
  [Text Field](TEXT-FIELD.md) named by its column's `label` with no visible label, showing its
  `placeholder` while empty, one row tall and growing with its text up to six rows.
- **1.2** While it holds no steps the editor draws a small empty state reading "No steps yet." in
  place of the header and the steps.
- **1.3** The value is the steps (`EditorStep { id, values }`), a missing column reading as empty;
  `changed` reports each edit, insertion, removal or move, and every step keeps its `id`. Typing
  in a field replaces that column's text in its step. Steps the editor adds, inserts or
  duplicates get ids (`step-N`) that no step of the list, of the committed steps or of the
  editor's past holds, so a new step is never taken for one that was deleted.
- **1.4** Column ids are any unique strings.

## RC-STEP-LIST-EDITOR-2 Adding, removing and moving

- **2.1** A ghost sm "Add step" button with a plus after the steps appends an empty step. Each
  step's menu (a ghost sm icon button named "Actions for step N") offers, in order, "Insert step
  above" and "Insert step below", "Duplicate" (a copy of its text after it under a new id), "Move
  up" and "Move down", and "Delete" in the danger tone. After an insertion or a duplication focus
  moves to the new step's first field; after a deletion to the first field of the step that took
  its place, else of the step before it, else to the add button.
- **2.2** "Move up" and "Move down" move the step one place and are disabled on the first and the
  last step; focus moves to the moved step's menu button. A step the owner does not keep
  takes no focus.
- **2.3** Alt+Arrow Up and Alt+Arrow Down (with no other modifier) on a step's handle or menu
  button move the step one place, doing nothing at either end; focus stays where it was and the
  move is announced politely, "Step moved to position P of N", through `announcer` or the
  editor's own. In a text field the chord stays with the field.
- **2.4** Each step starts with a drag handle named "Move step N", in the tab sequence. A step
  removed during its drag ends the drag. A pointer
  drag starts only from the handle; while it drags, the dragged step draws at the dragging opacity
  and the step under the pointer shows an accent rule on the side the dragged step would land.
  Released over another step it takes that step's place: after it when dragged down, before it
  when dragged up. Escape abandons the drag.

## RC-STEP-LIST-EDITOR-3 Dirty marks and read-only

- **3.1** With `committed`, the steps as last saved, a step that is new or differs from the
  committed step with the same id draws its border in the dirty color; each field of a committed
  step compares itself with the committed text ([Field](FIELD.md) dirty state); and `dirty`
  reports whether the steps differ from the committed ones in any way, a step removed or moved
  included. Without `committed` nothing is marked, and fields of steps without a committed
  counterpart track no changes.
- **3.2** `read_only(true)` draws the steps without handles, menus or the add button, with
  read-only fields, and ignores Alt+Arrow moves.

## RC-STEP-LIST-EDITOR-4 Accessibility

- **4.1** The editor is a group named by `label` ("Steps" by default); each step's fields form a
  group named "Step N". The handle, the fields and the menu button of every step are in the Tab
  sequence in reading order, and the arrow keys in a field belong to it.
- **4.2** When the application removes the step holding the focus, the focus moves as after a
  deletion from that step's menu. Focus that the reader moved elsewhere stays.

## Not ported

The keyboard drag that starts from the handle (Alt+Arrow moves steps by keyboard instead), drops
from another editor (refused there too), per-step render memoization (egui redraws every frame),
caller `className`, `id` and data attributes, and the focus request's retry loop (egui focuses on
the next frame).
