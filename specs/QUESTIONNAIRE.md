# Questionnaire

Reference: ui-components `specs/QUESTIONNAIRE.md`, `labs/reference/questionnaire.css`.

Not ported: composed parts (a questionnaire here is data: `Question`s with choices or an input),
input types other than text, native form submission and portals, per-action tooltips and
pending states, a custom progress text. Answers are always the caller's (`answers`, as
UIC-QUESTIONNAIRE-1.4).

## RC-QUESTIONNAIRE-1 Questions

- **1.1** `Questionnaire::new(id_salt, &questions, &mut answers).show(ui)` draws each question as
  a group named by its title, described by its description, with its answer and, while invalid,
  its error. A question is answered while its answer list holds a non-empty value, skipped once
  passed over with Skip while it has none, else unanswered (`Questionnaire::status`). A
  `disabled` question disables its controls. Without `stepping` every question shows.
- **1.2** With `stepping(true)` one question shows at a time: `current` when held, else the kept
  one, else the first. Above it a progress indicator named "Questions" reads "Question 2 of 3".
  Every step sets `current`, reports `moved`, and then focuses the question's chosen radio, else
  its first enabled control. A question that is not shown in the next frame, since the host set
  `current` back, takes no focus when it shows later.
- **1.3** `Question::choices` draws bordered options (an accent tint when chosen), a
  radio group of one choice or checkboxes for `multiple`; `Question::input` draws a text input
  named by the title. Changes write `answers` and report `changed`. Enter in an input acts as
  Next, or submits from the last question (or when every question shows).
- **1.4** `read_only(true)` shows the answers without letting the reader change them, its radios and
  boxes edged in dashes (RC-CHOICE-1.3, RC-CHECKBOX-1.6); the actions still step, but Submit is
  unavailable (focusable) and Enter never submits.

## RC-QUESTIONNAIRE-2 Actions

- **2.1** The actions row holds Previous at the start while stepping past the first question,
  then Skip (ghost) while stepping before the last question when the shown one is optional or
  disabled, which marks it skipped and steps on, and Next (primary) before the last question.
- **2.2** Next stops at an enabled required question without an answer: it marks it invalid
  (danger borders, an invalid input, "Answer this question to continue.") and focuses its answer
  unless focus is already in it. An answer, or disabling the question, ends the mark.
- **2.3** Submit shows on the last question while stepping, and always without stepping. When
  every enabled required question has an answer it reports `submitted` with every question's
  non-empty values by name (an empty list for one without); otherwise it marks each such
  question invalid, steps to the first and focuses its answer.
