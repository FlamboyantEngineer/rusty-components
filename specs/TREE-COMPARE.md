# Tree Compare

Reference: ui-components `specs/TREE-COMPARE.md`, `labs/reference/tree-compare.css`.

Not ported: nodes are plain `CompareTreeNode` data (id, label, children) rather than a generic
node type, and rows carry the labels, so a host's `render_label` finds anything else by
`node_id`; the alignment, the rows and the tree's nodes are built and dropped with explicit stacks
(four thousand levels are tested), while a host's own `CompareTreeNode`s drop as Rust drops nested
values; the move glyph is `Pan`; right-to-left chevrons; caller
attributes and hook classes.

## RC-TREE-COMPARE-1 Alignment

- **1.1** `compare_trees(left, right)` (or `compare_trees_with` and an `is_equal`, equal labels by
  default) answers `TreeComparison { rows, counts }`: rows nested like the trees, each with a
  unique `id`, its `node_id`, the `left` and `right` labels where it shows the node, its `change`
  and its child rows. Sibling lists align on their longest common run of ids (RC-DIFF-3); a node
  in that run on both sides is one row, `Unchanged` when `is_equal` holds, else `Changed`, its
  children aligned under it. `is_equal` runs in depth-first reading order; indexing and alignment
  use explicit stacks, and so do drawing the rows and dropping them.
- **1.2** A node only the right tree holds is an `Added` row, one only the left holds a `Removed`
  row, each with its subtree; where sibling lists differ, left-only rows come first.
- **1.3** A node under another parent or out of order is `Moved` and appears twice: at its old
  position (left only, no children, id `moved-from:<id>`) and at its new one (right only, its old
  and new children aligned below). Each names the other in `counterpart_id`. A colliding old id
  takes the first free suffix `:2`, `:3`…; a node and its parent that swap stay finite.
- **1.4** `counts` holds the added, removed, changed and moved nodes, a moved node once.

## RC-TREE-COMPARE-2 Rows

- **2.1** `TreeCompare::new(id_salt, &left, &right).show(ui)` draws the rows on one `Tree`
  (RC-TREE) through its label painter: each row holds the left cell, a 24 px change marker and
  the right cell, an empty side hatched. A cell shows `render_label(ui, row, side)`, else its
  label. Above the tree, the column labels read `column_labels` ("Before" and "After").
- **2.2** Removed left cells, added right cells and moved cells take their tone's subtle tint,
  changed cells the warning tint; the marker draws `Plus`, `Minus`, `PencilSquare` or `Pan` in
  the tone. A row's name and typeahead text say the difference: the label when unchanged, else
  "{label}, added", "{label}, removed", "{label}, changed from {old}" (or ", changed"), "{label},
  moved away" or "{label}, moved here".
- **2.3** Both cells indent from the row's level (16 px a level); the tree's expand button serves
  the left cell and the right cell repeats its chevron, decoratively.

## RC-TREE-COMPARE-3 Expansion and filtering

- **3.1** Expanding a row shows its child rows on both sides, from the expand button, the arrows
  or pressing a row with children. `.expanded(&mut set)` holds the expanded row ids; otherwise
  every row with a difference below it starts expanded, again whenever either tree changes.
- **3.2** The "Only differences" switch (`.changes_only(&mut bool)`) keeps the rows that differ
  and the rows above them. With nothing to show, the tree reads "No differences".
- **3.3** The comparison runs again only when the content of either tree changes; `is_equal` is
  read then.

## RC-TREE-COMPARE-4 Navigation

- **4.1** "Previous difference" and "Next difference" icon buttons, and Shift+F7 and F7 in a
  row, focus the previous or next row with a difference in reading order, from the row last
  focused, wrapping around, opening the rows above it and scrolling it into view. Both disable
  while the trees do not differ.
- **4.2** A moved row draws a "Go to new position" (old position) or "Go to old position" (new
  position) icon button in the tree's actions, which focuses the node's other row, opening the
  rows above it; pressing the row or Enter on it does the same.

## RC-TREE-COMPARE-5 Summary

- **5.1** The toolbar starts with one chip per kind of difference that occurs, in the order
  added, removed, changed, moved ("{n} added"…), tinted by its tone, or "No differences".

## RC-TREE-COMPARE-6 Accessibility

- **6.1** The tree is named by `.label`, "Comparison" by default, and keeps the tree's keyboard
  model.
