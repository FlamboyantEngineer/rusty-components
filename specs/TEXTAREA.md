# Textarea

Reference: ui-components `specs/TEXTAREA.md`, `labs/reference/textarea.css`. Editing is egui's
multiline `TextEdit`.

## RC-TEXTAREA-1 Native multiline input

- **1.1** `Textarea::new(&mut value)` is a framed multiline input with no label, description or
  message of its own, named for assistive technology by `label`. Enter inserts a line break. It
  takes a placeholder, `rows(min, max)` (two rows by default, 64 px at least, scrolling past the
  maximum), a type size, a width, `invalid` (danger border, marked invalid), `read_only` (dashed
  frame, text still selectable) and `enabled`. Its frame is the field frame (RC-FIELD-2.1), with
  the focus ring only on keyboard focus, as `data-focus-visible` draws it. `monospace(true)` sets
  the text in the monospace face, as a merge conflict's editor does.
