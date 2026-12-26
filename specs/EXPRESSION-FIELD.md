# Expression field

Reference: ui-components `specs/EXPRESSION-FIELD.md`, `labs/reference/expression-field.css`. The
ids follow ui-components' numbering, so `RC-EXPRESSION-FIELD-1.2` is `UIC-EXPRESSION-FIELD-1.2`
there.

`ExpressionField` edits authored expression or decimal text, such as `2 * width + 1` or
`9007199254740993.0000000000000001`, as the string the reader typed. It is a field around a
single-line code editor ([CODE-EDITOR.md](CODE-EDITOR.md)). The host owns parsing, units,
constants, references and evaluation: it passes a tokenizer, completions and diagnostics, and its
evaluation comes back as `result`. The field never evaluates the source nor converts it to a
number.

Not ported: hook classes, `data-status`/`data-stale` and caller attributes (egui has no styling
hooks; the drawing follows the reference partial instead), the form value `name` (forms read
fields through their own reports), the field menu and the field's own undo history (the editor's
undo applies).

## RC-EXPRESSION-FIELD-1 Source

- **1.1** The field draws its label, a single-line code editor named by the label (no line
  numbers), then the optional `unit` in the muted tone and the host's `actions`, on one row
  (`gap: 6px`; the editor takes the rest of the width), then the result 4 px under them. The
  editor is as high as a control of the field's size, in its type size. `placeholder`
  shows while the source is empty.
- **1.2** The value is the source string exactly as typed, pasted or passed in: `1e-100`, `0.10`,
  `-0` and literals with more digits than a float holds come back unchanged through the value,
  `committed` and the restore value. A pasted line break becomes a space, as in every single-line
  editor.
- **1.3** Enter, when no completion list is open, commits the source and asks the form around the
  field to submit; focus leaving the field commits too, and a source that assistive technology
  sets without focus at once. Escape on a changed source restores the
  committed source, keeps focus and goes no further; with nothing to restore it goes on.
  `committed(&text)` lets the caller hold the committed source; without it a source the caller
  changes while the field has no focus is the committed one from then on. A read-only field keeps the
  source selectable but refuses edits and commits; a disabled field refuses focus too.
- **1.4** `tokenize`, `completions` (or `completion_source`) and `diagnostics` pass to the editor,
  which highlights, completes and marks problems as a code editor does; the editor reads as
  invalid while an error is marked there. Diagnostics never change the field's validity, which
  comes from `required` and `validate` alone.

## RC-EXPRESSION-FIELD-2 Result

- **2.1** `result(&ExpressionResult)` shows the host's evaluation under the source in small
  monospace text: `Ready` the host's value as given, `Pending` "Evaluating…" (muted), `Invalid`
  the host's message (danger tone), `Unavailable` the host's message or "No result" (muted). It
  reads as "Result" and its text, and describes the editor. Without a result nothing is drawn.
- **2.2** Every result but `Unavailable` names the `source` it was evaluated from. While that
  differs from the shown source the result is stale: muted and struck through (an invalid one
  keeps the danger tone), read with "(Out of date)" after it. A result never changes the source,
  the caret or the selection.
- **2.3** Each field keeps its own source and state under its label (or `id_salt`), so several
  fields on a page are independent, also those of one label ([RC-FIELD-6.8](FIELD.md)).
