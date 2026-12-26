# Wizard

Reference: ui-components `specs/WIZARD.md`, `labs/reference/wizard.css`.

Not ported: promises and the abort signal (a check or finish answers `WizardCheck::Pending` and
is asked again each frame instead; leaving it reports `aborted`), the rejected-promise
`actionFailed` message, caller attributes and hook classes, focus within a modal (the overlay's
own focus trap applies).

## RC-WIZARD-1 Structure

- **1.1** `Wizard::new(id_salt, &steps).show(ui, |ui, step| …)` draws the [Steps](STEPS.md) list
  of every `WizardStep` (label, description, optional), then a [Form](FORM.md) holding the shown
  step's panel (a group named by the step's label): its heading, the closure's content and the
  footer. Only the shown step's panel draws; callers keep earlier steps' values.
- **1.2** The heading's level is `heading_level`, else one below the enclosing section's, else 3.
- **1.3** The footer holds Cancel (`cancellable`, reported as `cancelled`) at the start, then
  Back on every step but the first, Skip on an optional step that is not the last, and the
  primary Next, or on the last step Finish (`finish_label`). With no steps it offers only Cancel.
- **1.4** `vertical(true)` lays the steps in a column at least 140 pixels wide beside the panel,
  after a hairline; otherwise the steps sit 16 pixels above it.
- **1.5** The parts stack in a row and in a grid cell too, no wider than the room there.

## RC-WIZARD-2 Navigation

- **2.1** The shown step is `current` when held, else the kept one, else the first; a held or
  kept id that names no step shows the first, which then stays shown when a kept step comes back. Every move sets `current` and reports `moved`.
  Steps before the shown one are complete (or skipped), the shown one current.
- **2.2** Next or Finish, or Enter in a field, submits the form: an invalid field keeps the step
  and takes focus. Once the fields pass, `validate` runs: `Stay` keeps the step, `Fail(message)`
  keeps it and shows the message in an inline error, `Pass` moves to the next step or, on the
  last, runs `on_finish`. `Pending` keeps the wizard pending, asking again each frame: the
  primary button is pending, the other buttons and the steps list are disabled, the step's fields
  are read-only (RC-FORM-1.13: they keep focus and refuse edits, so the check answers for the
  values that move on), and a second submit is refused.
- **2.3** While the shown step's check has failed, its entry in the steps list has the error
  status, until the next attempt. Showing another step, or replacing the steps, drops the failure.
- **2.4** Back moves to the previous step without checking the shown one; pressing a complete or
  skipped step in the list moves to it the same way.
- **2.5** Skip moves on without checking and marks the step skipped until it passes through
  Next. Replacing the workflow (the steps' ids in order) clears the marks.
- **2.6** A check or finish under way belongs to its step and workflow: showing another step or
  replacing the steps ends it (`aborted`), and its later answer is never asked for.
- **2.7** When the last step passes and `on_finish` passes, the wizard is finished (`finished`
  that frame): every step shows complete (or skipped), none current, and Finish is disabled.
  Showing a step again makes it unfinished.
- **2.8** `Wizard::reset(ctx, id)`, with the `id` of the response, starts the wizard over: the
  first step (a held `current` is the caller's), no marks, no attempt, and forms that show no
  validation yet. The values are the caller's to clear.

## RC-WIZARD-3 Accessibility

- **3.1** After every move made from the wizard, focus moves to the new panel's heading, which
  takes focus only then and is never a Tab stop. When the host shows another step or removes the
  shown one, the new heading takes the focus that a control of the old step held; focus elsewhere
  stays. The first frame moves no focus, and a step the host held back takes none when it shows
  later.
