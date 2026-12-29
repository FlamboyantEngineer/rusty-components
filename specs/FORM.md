# Form

Reference: ui-components `specs/FORM.md`, `labs/reference/form.css`.

Not ported: native validation and the validation behavior (egui has no browser constraint
validation; every form validates as the `aria` behavior does), external errors by field name (a
caller passes a field's `error` itself), drafts that block (UIC-FORM-2.1), the form element ref
and subscriptions (the response carries the verdict every frame).

## RC-FORM-1 Contract

- **1.1** `Form::new(id_salt).show(ui, |ui, form| …)` draws its content in a scope that the
  fields inside read: every `Field`-based control drawn inside registers with the form as it
  draws (its label, its control, the validation it shows and the validation its value has), in
  drawing order. The content calls `form.submit()` (a submit button) or `form.validate()`.
- **1.2** On a submit the form shows every field's validation from then on (`revealed`). While
  any enabled, editable field's value has an error or a check running (invalid or pending,
  shown or not), it blocks: `blocked` is set, `submitted` is not, and focus moves to the first
  such field's control: in a group (choices, ratings, segments, code cells, calendar days, a
  signature's methods) to its chosen option, else the first that takes focus. A disabled or
  read-only field never blocks and never takes focus; a read-only field still shows its validation
  and lists its problems. The focused field scrolls into view, here and when a problem list
  focuses it.
- **1.3** A submit that no field blocks reports `submitted` (`onSubmit`).
- **1.4** `validation_mode` sets when the fields inside show their validation (RC-FIELD-3.3),
  `Submit` by default: nothing until the first submit or check, then following the value. A
  field's own `validation_mode` wins; outside a form a field shows its validation from the start.
- **1.5** `form.validate()` does what a submit does before it goes through: shows every field's
  validation and focuses the first blocking field, reporting `blocked`. It never submits.
- **1.6** `blockers` lists, every frame, the fields a submit would block on now, in order, each a
  `FormBlocker` with its label, status, message and control id. Reading it reveals nothing and
  moves no focus.
- **1.7** `problems` lists the issues the fields show, in order, each labelled by its field and
  targeting its control; on the frame of a submit or check, the issues they show from then on. A
  `ProblemList` inside the form lists them (RC-PROBLEM-LIST-1.4).
- **1.8** A form's fields end at an overlay opened inside it (popover, dialog, drawer, menu):
  an overlay draws in a ui of its own, so its fields belong to a form inside it or to none.
- **1.9** Enter in a text field (`TextField` and the fields built on it), a number field or a pin
  input commits the value and submits the form around it, as Enter in a browser form does; in a
  tags input it does so once no text is left to add. So does Enter on a checkbox, a switch
  or a radio, alone or in a group (`ChoiceGroup`, `MultiChoiceGroup`, `RatingField`,
  `FacetList`), which keeps its value.
- **1.10** `pending(true)`, set by the caller while a save runs, makes Enter and `form.submit()` do
  nothing; the form cannot see its submit button, so the button's own `pending` is set beside it.
  `form.validate()` still works.
- **1.11** `form.reset()` in the content, or `Form::reset(ctx, id)` with the `id` of the response
  after a save, starts the form over from the next frame: no validation shows until the next
  submit, each field takes its value then as committed, and text a field could not read goes. The
  values are the caller's to clear.
- **1.12** Fields in a collapsed `Disclosure`, accordion item, `Section`, `PropertySection` or
  `PropertyCard` count too. A submit or check with such a section is decided one frame later:
  that frame draws the collapsed contents out of sight, so their fields register, and a section
  holding the first blocking field opens before focus moves there. Outside a submit, `blockers`
  and `problems` list the fields that are drawn only. Parts a property panel's query or `hidden`
  hides are not checked, nor is content a caller leaves out itself.
- **1.13** A wizard's step whose check runs locks the fields inside it (RC-WIZARD-2.2): every
  field, text box, checkbox, radio, switch, segmented choice, select, combobox, search field, file
  upload, tag group, transfer list, filter bar and condition builder is read-only, whatever its own `read_only`
  says, so it keeps its value and its focus and refuses edits. Widgets without a read-only state of
  their own refuse edits too: a facet list and a character grid keep what they hold; an inline
  edit, a grid size picker, a swatch picker and a composer are disabled. What changes only
  what is shown stays usable: the library's own list searches and view switches. As with 1.8, the
  lock ends at an overlay opened inside.
