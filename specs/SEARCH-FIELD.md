# Search field

Reference: ui-components `specs/SEARCH-FIELD.md`, `labs/reference/search-field.css`.

Not ported: forms (`name`, `form`, native reset and constraint validation).

## RC-SEARCH-FIELD-1 Contract

- **1.1** `SearchField::new(label, &mut query)` is a search box: a decorative search glyph, the
  query input (role `SearchInput`) and, while it holds text and is editable, a clear button. The
  query is not a stored value: there is no dirty state or commit. `read_only` and `enabled` lock
  it. It is 240 px wide by default.
- **1.2** `size` (`xs` to `lg`, `md` by default) sets the box to the control height of that size;
  `xs` and `sm` boxes are fully rounded and take a 14 px glyph.
- **1.3** The clear button is a ghost button with a cross, or `clear_text`, named by
  `clear_label` ("Clear search" by default). Pressing it empties the query, reports `changed` and
  `cleared`, and puts focus back in the input.
- **1.4** Escape in a box holding text empties the query and stops there; in an empty box it goes
  on to the surface around it. Enter reports `submitted` with the query, but not from a
  read-only box. An Enter or Escape inside
  an input method composition is the input method's.

## RC-SEARCH-FIELD-2 Label, messages and loading

- **2.1** In the `ControlOnly` layout (the default) the box is all the field draws and `label`
  names the input. In `LabelControl` the label comes above the box and the description and
  message below it, as a [field](FIELD.md) with compact density lays them out.
- **2.2** `validate` returns [field issues](FIELD.md): an error marks the query invalid (danger
  border, `invalid` for assistive technology), a warning only advises; `SearchFieldResponse::
  validation` reports it.
- **2.3** While `pending`, a spinner named "Loading" shows after the input, before the clear
  button; the query stays editable.
