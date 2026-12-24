# Merge View

Reference: ui-components `specs/MERGE-VIEW.md`, `labs/reference/merge-view.css`.

Not ported: chunked drawing of long merges (rows and, by RC-MERGE-VIEW-2.7, conflicts outside
the view are skipped while drawing, their nodes left out of the accessibility tree), the input
panes' own vertical scrollers (they share one, so their rows stay level by construction, and the
result pane follows it chunk by chunk), `dir="auto"`, the editor's undo history reset beyond a
new editor id per pair of texts, caller attributes and hook classes.

## RC-MERGE-VIEW-1 Panes

- **1.1** `MergeView::new(id_salt, base, ours, theirs).show(ui)` draws a group named by `.label`
  holding a header, the input panes side by side (ours, base, theirs; the base only while
  `show_base`, on by default) and the result pane below. Each pane has a title (`titles`, by
  default "Ours", "Base" and "Theirs", and "Result") over its rows; each input pane is a
  focusable group named by its title.
- **1.2** The texts merge with `merge_three_way` (RC-DIFF-4). For each chunk every input pane
  draws its lines, numbered through its text, then hatched fillers up to the most lines any side
  has in the chunk. Conflict lines take the warning fill's tint; the base's lines of a clean
  change and the lines of the side that made it take the info tone's subtle tint.
- **1.3** The input panes scroll vertically together (at most 240 points; Up, Down, Page Up and
  Page Down while focused) and sideways each on its own (the other arrows, Home and End while
  focused, Shift and the wheel). The result pane (at most 320) follows them, and they follow it, to
  the same share of the same chunk.

## RC-MERGE-VIEW-2 Result

- **2.1** A clean chunk's block shows the lines it merges to (the side that changed it, the
  shared change, or the base), tinted when a side changed them.
- **2.2** A conflict's block is a group named "Conflict {n} of {total}", bordered in the warning
  tone (success once resolved), with "Unresolved" or "Resolved", the "Take {ours}", "Take
  {theirs}", "Take both" and "Take {base}" buttons, and a monospace textarea named "Result of
  conflict {n}" holding its result: while unresolved, our and their lines between conflict
  markers (`<<<<<<< {ours}`, `=======`, `>>>>>>> {theirs}`).
- **2.3** A take action resolves the conflict with our lines, theirs, ours then theirs, or the
  base's; another replaces it.
- **2.4** Editing the textarea resolves the conflict as `Edited(text)`; a take action replaces it.
- **2.5** After each take action or edit the response's `changed` holds `MergeViewResult`: `text`
  (clean lines and each conflict's result lines joined by the first line break `ours` uses,
  ending with one when the merge keeps a final break, ours's when ours changed it from the base,
  else theirs's), `resolutions` and `unresolved`. New texts start every conflict over,
  unresolved. `merge_view_result(base, ours, theirs, &markers)` answers the result before any
  change.
- **2.6** `.resolutions(&mut list)` holds each conflict's resolution in order (a missing one is
  unresolved, an extra one ignored) and is written on each change.

- **2.7** Only the conflicts in view of the result pane are drawn and in the accessibility tree,
  with the current one, the one that holds focus, the ones beside any of these, the first and the
  last; the others keep their height, so the pane scrolls as if all were drawn, and Tab and the
  conflict navigation reach every one. All are drawn once to measure them: at first, and when the
  pane's width changes. A conflict the host resolves is measured again.

## RC-MERGE-VIEW-3 Conflicts

- **3.1** The header's status reads "{n} of {total} conflicts unresolved", "All {total}
  conflicts resolved", "Conflict resolved" or "No conflicts", politely live.
- **3.2** "Previous conflict" and "Next conflict" icon buttons move between conflicts: Next goes
  to the first before any move; each disables (staying focusable) at its end and without
  conflicts. Moving makes the conflict current, tints its rows with the selected color, doubles
  its block's frame in the block's own tone and focuses its textarea; a take action, an edit or focusing a textarea also
  makes its conflict current. The current conflict resets with the texts.

## RC-MERGE-VIEW-4 Accessibility

- **4.1** Each line's marker shows `•` for a changed line and `!` for a conflict line; its row
  reads "Changed, line {n}", "Conflict, line {n}" or "Line {n}", its value the line's text.
