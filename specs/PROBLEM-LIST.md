# Problem list

Reference: ui-components `specs/PROBLEM-LIST.md`, `labs/reference/problem-list.css`.

## RC-PROBLEM-LIST-1 Problems

- **1.1** `ProblemList::new().show(ui)` draws a box (padding 10 by 12 pixels, the control
  radius, 12 pixels below it) tinted with the worst severity listed: danger for an error, warning
  for warnings only, success while empty. It holds a heading (`title`, "Problems" by default)
  one level below the enclosing section's, the count of errors and warnings under it in the
  muted type ("No problems", "1 error", "2 errors, 1 warning") and the problems 8 pixels below,
  2 pixels apart.
- **1.2** A problem (`Problem::new(id, message)` with `severity`, `label` and `target`) shows the
  glyph of its severity (16 pixels, in its tone), its label in strong type followed by a colon,
  and its message, wrapping under the label. Its accessible name leads with its severity in
  words: "Error: Name A value is required.".
- **1.3** A problem with a `target`, or every problem with `actions(true)`, is a button that
  underlines its message on hover; pressing it moves focus to its target on the next frame and
  reports its id in `action`. Any other problem is a list item.
- **1.4** Without `problems`, a list inside a `Form` lists the problems its fields show
  (RC-FORM-1.7), each targeting its field's control: in the default `Submit` mode it fills on the
  first submit and empties as the reader fixes the fields. `problems` wins over the form's;
  outside a form a list without `problems` is empty.
- **1.5** Past 100 problems only the problems in view, about three past each edge, and the focused
  one are drawn and in the accessibility tree; the others keep the room their text takes, so the
  list keeps its height, and Tab walks on through them. The count covers every problem.

## RC-PROBLEM-LIST-2 Accessibility

- **2.1** The count is a polite status live region that stays drawn, so a change in the number
  of problems, including the last one going, is announced; a severity is read as words, never by
  its glyph alone.
