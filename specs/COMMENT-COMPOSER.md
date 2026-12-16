# Comment Composer

Reference: ui-components `specs/COMMENT-COMPOSER.md`, `labs/reference/comment-composer.css`,
`labs/reference/message-composer.css` (pills and the suggestion list).

`CommentComposer` is a plain-text box for writing a comment, with submit and cancel buttons and
optional `@` mentions. The host owns saving: egui has no promises, so a submit is reported in the
response and the host reports how it goes with `submission` from the next frame on.

Not ported: composers that share one pending submit through the same storage key, the storage
write debounce (egui saves its memory itself), React `Activity` reveal, custom token formats
(`serialize`, `parse`) and `resolvePaste` (the default format only), `getListBoundary` (the list
places itself in the window), the deferred mention field (`deferMentions`: the pill text box costs
no more than a plain one here), Markdown-blind editing extras (code fences survive as text), hook
classes and caller attributes.

## RC-COMMENT-COMPOSER-1 Contract

- **1.1** Parts: a multi-line text box (autosized from `min_rows`, 2 by default) named by
  `label` ("Add a comment" by default) with `placeholder` (the label by default), then a row of
  buttons at the end edge (`gap: 6px`): a ghost Cancel when it applies (1.4) and a primary submit
  button reading `submit_label` ("Comment" by default), which publishes the `Ctrl+Enter` shortcut
  and is disabled while the draft is blank. The parts stand 6 px apart.
- **1.2** Submitting: the button, or Ctrl+Enter or Command+Enter in the text box, reports the
  whole draft once in `submitted`, whitespace included. Enter alone breaks the line; a blank
  draft submits nothing; a key that belongs to an input method composition neither submits nor
  cancels. A submit from the button moves focus to the text box.
- **1.3** Pending and failed submits: the frames after a submit, `submission(Pending)` keeps the
  composer pending: the submit button spins and refuses presses, the chord submits nothing,
  there is no Cancel and the text box, drawn at 80 % opacity, stays editable. A submit seen
  through as `Idle` was accepted: the draft clears if it is still the submitted text. `Failed`
  keeps the draft and shows the "could not be completed" inline error, unless
  `failure_alert(false)`; an edit, a cancel or another submit clears it.
- **1.4** Cancelling: Cancel shows while the draft is not blank, or always with `cancellable`
  (`onCancel`), unless the composer is disabled or pending. It, or Escape in the text box while
  it shows, clears the draft, reports `cancelled` and moves focus to the text box. Escape with
  nothing to cancel is left to the surface around.
- **1.5** Draft: controlled with `value(&mut String)`, which the composer edits and never stores;
  uncontrolled it starts at `default_value` (empty) and lives in egui memory, in persisted memory
  with `persist(true)` and the `persistence` feature. `changed` and `draft` report each frame.
- **1.6** Disabled: `enabled(false)` disables the text box and the submit button and drops
  Cancel; Escape leaves the draft as it is.
- **1.7** Accessibility: the text box is the only labelled control besides the buttons;
  `auto_focus` focuses it when the composer first shows.
- **1.8** Compact start: with `actions_on_focus`, the buttons show only while focus is in the
  composer, the draft is not blank or a submit is pending; while focus is inside, Cancel shows
  even for an empty draft, and Cancel or Escape then take focus out of the composer.

## RC-COMMENT-COMPOSER-2 Mentions

- **2.1** Suggestions: with `mentions(search)`, typing `@` at the start of a line or after a
  space, outside a code span and not after a backslash, asks `search` with the text after it,
  every frame the list is open (a host keeps its answers by query). `MentionSearch::Loading`
  shows "Loading", `Failed` "The action could not be completed." and an empty answer "No
  results". Each character narrows the query, spaces included (`@Ana Lo`); once a query with a
  space finds nobody, the list closes and typing on there stops asking. The list, named
  "Suggestions", opens under the text box aligned with its start, or above it when there is no
  room; options show the avatar, the name and the description. The text box publishes a listbox
  popup, its expanded state and the active option.
- **2.2** Choosing: Up and Down move the active option, wrapping at the ends. Enter or Tab
  inserts the active option as a pill followed by a space, reusing a space already there, and
  places the caret after it; without a visible option Enter breaks the line. A press on an
  option inserts it the same way. Ctrl+Enter submits even while the list shows. Escape closes
  the list until the next edit or caret move; a second Escape cancels. Backspace or Delete next
  to a pill, or any deletion that takes part of one, removes it whole and announces "<name>
  removed" in a status region. The caret steps over a pill whole. Typing that arrives in the same
  frame after the choosing key lands after the pill, the next frame, as a browser keeps keys in
  order.
- **2.3** Tokens: the draft and `submitted` hold plain text in which each pill is its token,
  `serialize_mention`'s `@[Name](id)`, quoting `\` and `]` in the name and `\` and `)` in the id
  with a backslash. Text is read back with `parse_mentions` into `CommentTextSegment::Text` runs
  and `Mention`s (raw token, `id`, `name`, `kind`); a pill shows the name in the medium weight on
  the accent tinted subtly, `padding: 0 4px` and the small radius, the rest of its token hidden.
- **2.4** Kinds: a `MentionCandidate` has a `kind`, `person` by default; suggestions are told
  apart by kind and id (`mention_key`). A group's `count` follows its description after a middle
  dot ("4 members"). `serialize_mention` writes `@kind[Name](id)` for other kinds; a kind is a
  lower-case ASCII letter then up to 63 lower-case letters, digits or hyphens, and a name or id is
  a nonblank line of at most 256 UTF-16 units, else it answers a `MentionError` and the list
  skips that candidate. `parse_mentions` holds the same bounds.
- **2.5** Typed tokens: a complete token typed or pasted becomes a pill; `\@[Ana](7)` stays
  literal, and `@Ana` stays text. A backslash quotes a backslash, an `@` or the part's closer; a
  fresh unquoted opener starts a new token, so `@[First](oops and @[Ana](a)` mentions Ana. A code
  span may cross one line break; a blank line ends it. The runs always join back into the text.
