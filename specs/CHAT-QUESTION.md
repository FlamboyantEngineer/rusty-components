# Chat Question

Reference: ui-components `specs/CHAT.md` (Chat Question, UIC-CHAT-31 to UIC-CHAT-35),
`labs/reference/chat.css`.

`ChatQuestion` is a card of questions an agent asks the reader (`ChatQuestionData`): one question
at a time under tabs, answered by choosing options, Other or the reader's own words, with Back,
Next, Submit and Dismiss. An answered card sums the answers up; a dismissed card says so. The host
records the answers and the status: the response reports Submit and Dismiss, and the host tells the
card how it handles them through `.request(QuestionRequest)` (`Pending` while it works, `Failed`
with why when it refuses), as ui-components awaits `onSubmit`'s promise.

Not ported: inline formatting in a question's title (its words show in the title's style; the
blocks after it render as Markdown), scroll buttons on a tab list that does not fit, focus moving
from a removed question's tab, the requests' lifetimes beyond what the host reports, hook classes
and caller attributes.

## RC-CHAT-QUESTION-1 Card and questions

- **1.1** Card: a group named "Question: <first question>", or "<n> questions: <first question>",
  on the surface with a border, an extra-large radius and 16px 18px padding, at most 640 px wide,
  its parts 12 px apart. A pending card announces its name once, politely, when it first shows.
- **1.2** Question: the shown question's title (large, one step above the chat's text, strong) and
  the Markdown blocks after it, then its answer, 8 px apart. A question that opens with another
  block (a list, a table, a quote or code) is all title: it is drawn as Markdown, and its words
  without their formatting name the card, its choices and its field. A `Single` question's options
  form a radio group named by the title with one Tab stop (the chosen radio, else the first); the
  arrow keys move to the next or previous radio, wrapping, and choose it; a press or Space chooses
  the focused radio.
- **1.3** Multiple choice: a `Multiple` question's options are checkboxes, each a Tab stop, in a
  group named by the title; a press or Space toggles one.
- **1.4** Free text: a `None` question is answered in a required single-line field named by the
  title, hinted "Type your answer", at most 360 px wide. Its options are ignored.
- **1.5** Options: each option is a row reaching 10 px past the text either side (padding 10px,
  40 px at its end), its label in medium weight, a small info "Recommended" badge after a
  recommended label (inside its name), and its description as muted Markdown under it, whose
  text, without its markup, describes the option. Rows are split by a border within the text's width; a hovered row takes
  the hover fill and a chosen one the raised fill with a border. A chosen radio row ends with a
  check; a checkbox row ends with its box. With `allows_other`, an Other option ends the list;
  while it is chosen, a required "Other answer" text area follows (two rows; egui has no resize
  handle, so it grows with its lines up to six before it scrolls). Choosing Other by a press or Space
  moves focus to the field; an arrow onto it keeps focus on the radio. In a single choice Other
  replaces the chosen option; in a multiple one it adds to them. The words are kept while another
  option is chosen. Pressing the label selects its row even when the surrounding transcript
  allows text selection. The card leaves that surrounding selection behaviour unchanged.
- **1.6** Previews: while an option with a nonblank `preview` has focus, or else for the first
  chosen option with one, its Markdown shows in a bordered box on the canvas (padding 8px 10px,
  at most 240 px tall, scrolling), named "Preview of <label>", beside the options when the card is
  wide enough (220 + 240 + 16 px) and under them otherwise.
- **1.7** The card draws at any width, down to none.

## RC-CHAT-QUESTION-2 Answering

- **2.1** Answers: a question is answered with an option or Other chosen, and words whenever Other
  is chosen; a free-text question once it has words. An answer holds the question's id, the chosen
  options' ids in offered order and, for Other or free text, the trimmed words. A draft is read
  against the question as it stands: options it no longer offers drop, a single choice keeps one
  option and none beside Other, Other counts only while allowed.
- **2.2** Submit: with `.answerable(true)` and at least one question, a primary Submit follows the
  last question; until every question is answered it is unavailable but focusable, with "Answer
  every question to submit." in its tooltip. Pressing it reports one answer per question in
  `submitted`; the card stays pending until its status changes.
- **2.3** Dismiss: with `.dismissible(true)` a ghost Dismiss ends the actions and reports
  `dismissed`.
- **2.4** Enter: Enter in the free-text or Other field of an answerable card goes on as the
  primary button would: to the next question, from the last one to Submit, or back to an earlier
  question still open. Without an answer, it shows the field's validation instead. The Enter that
  ends an input method composition is the input method's. In the Other text area, Enter with a
  modifier keeps its meaning, so Shift+Enter starts a new line.
- **2.5** Validation: the answer fields are required: once focus leaves them empty, or Enter finds
  them empty, they are invalid and say "A value is required.".
- **2.6** Focus once settled: when the card leaves pending with focus inside it, or lost, focus
  moves to the card.
- **2.7** Submitting: while the host's request is `Pending`, Submit is pending, the other actions
  are unavailable and the answers read-only.
- **2.8** Refused requests: while it is `Failed`, an inline error shows why (the host's message,
  else "The answers could not be sent. Try again." after Submit, or "The action could not be
  completed." after Dismiss) before the actions, and the choices and words stay.
- **2.9** Read-only: without `.answerable(true)` the options and fields take no changes and there
  is no Submit; a stepped card still offers Next to read each question.
- **2.10** Drafts kept: with a `persist_key`, the conversation's, the options chosen and the words
  written are saved under it and the card's id, and the card shows them again in a later run. They
  are removed once the card leaves pending. A chat with a `conversation` keeps those of its cards.

## RC-CHAT-QUESTION-3 Several questions

- **3.1** Tabs: a pending card shows small tabs, one per question, labelled by its `header`, else
  "Question <n>", in a tab list named "Questions"; the shown question's tab is selected. A click,
  the arrow keys, Home and End show a question at once, answered or not, keeping every draft.
- **3.2** Counter: "<position>/<count>" in small muted text at the end of the tab row, read as
  "Question <position> of <count>".
- **3.3** Answered tabs: an answered question's tab is described "Answered" and, with
  `AnsweredMark::Icon` (the default), shows a check before its label.
- **3.4** Back and Next: a card with several questions offers Back on every question but the first
  and a primary Next on every question but the last, where Submit takes its place. Next is
  unavailable but focusable while the shown question has no answer ("Answer this question to
  continue."). Back, Next and Enter move focus into the question shown: its chosen radio, else its
  first option or field.

## RC-CHAT-QUESTION-4 Status

- **4.1** Answered: each question's title (large, muted) over its answer: a list of raised rows
  with a check, one per chosen option (its label in medium weight and its description) and one for
  the words given; "No answer" for a question without one.
- **4.2** Dismissed: the first question's title in medium weight and "Dismissed" in small text,
  muted, on one row.
