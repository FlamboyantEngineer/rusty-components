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
  and is disabled while the draft is blank. The parts stand 6 px apart. The text box keeps its
  border while it has focus, with no focus color or ring, as every composer (UIC-LABS-3.8).
- **1.2** Submitting: the button, or Ctrl+Enter or Command+Enter in the text box on every
  platform (the button names the platform's own), reports the
  whole draft once in `submitted`, whitespace included. Enter alone breaks the line; a blank
  draft submits nothing; a key that belongs to an input method composition neither submits nor
  cancels, and a composition ends when focus leaves the text box. The chord held down submits
  once. A submit from the button moves focus to the text box.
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
  with `persist(true)` and the `persistence` feature: the saved drafts are one value, so a long
  one drops no other, and the 200 changed last are kept. `changed` and `draft` report each frame.
- **1.6** Disabled: `enabled(false)` disables the text box and the submit button and drops
  Cancel; Escape leaves the draft as it is.
- **1.7** Accessibility: the text box is the only labelled control besides the buttons;
  `auto_focus` focuses it each time the composer comes to show.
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
  places the caret after it; without a visible option Enter breaks the line. Shift+Tab moves the
  focus back and picks nothing. A press on an
  option inserts it the same way. Ctrl+Enter submits even while the list shows. Escape closes
  the list, also one that shows only "Loading", a failure or "No results", until the next edit or
  caret move; a second Escape cancels. Backspace or Delete next
  to a pill, or any deletion that takes part of one, removes it whole and announces "<name>
  removed" in a status region; an edit is placed where the caret is after it, so deleting or
  typing a plain `@` right before a mention keeps the mention. The caret steps over a pill whole.
  Typing that arrives in the same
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

## RC-COMMENT-COMPOSER-3 Images

egui has no promises or file chooser: the host opens its own chooser, stores files and reports
each upload's state, as it reports submits.

- **3.1** Image tokens: the draft names each image as `![alt|size](source)`, Markdown's image
  syntax with an optional size word (`small`, `medium` or `full`) after a bar at the end of the alt
  text. `source` is the host's own name for a stored image (an asset id, a file it keeps on disk),
  a nonblank run of up to 2048 UTF-16 units without spaces, line breaks or control characters.
  A backslash quotes `\`, `[`, `]` and `|` in the alt text and `\`, `(` and `)` in the source.
  `serialize_comment_image` writes a token (line breaks in the alt text become spaces, the first
  thousand characters kept) or answers `InvalidImageSource`; `parse_comment_images` splits text
  into `Text` runs and `Image` segments that join back into it; a token in a code span, which may cross one line
  break but no blank line, after a backslash or with a break in its source or alt text stays text. A host or an agent writes
  comments with images without the composer: an image alone on its line stands as a block at its
  size, images sharing a line with only spaces between them form a row, and an image inside a
  sentence sits in it at the text's height (RC-COMMENT-THREAD-3.6).
- **3.2** Adding: with `images(resolve)`, the button row starts with an icon-only ghost button
  with the `image` glyph (`Photo`), named and tipped "Add image"; a press reports
  `images.add_image`, and the host puts the images its chooser answered with into the draft with
  `insert_images`, on a line of their own at the caret. Image files dropped on the composer (by
  extension: png, jpg, jpeg, gif, webp, bmp, svg, avif) go in the same way under pending sources
  the composer names and reports in `images.dropped`; other files are counted in
  `images.refused` and announced ("1 file is not an image this comment can take.").
  RC-FILE-UPLOAD-2.9 says which widget of a page a drop goes to. egui hands
  over no pasted images, so paste is not ported.
- **3.3** Uploads: until stored, an image's source is `pending_image_source(id)` and `uploads`
  reports it as an `ImageUpload` of that id: `Uploading(share)` shows a small progress bar named
  "Uploading image" (indeterminate without a share), `Failed` shows "The image could not be
  uploaded." with Retry, reported in `images.retried`; a pending image with no upload, as after a
  restart, shows the error without Retry. `Stored { source, alt }` writes the host's source in
  place of the pending one, keeping the reader's size and alt text (the host's alt text when the
  reader gave none). While the draft holds a pending image the submit button is disabled and the
  chord submits nothing. A pending image that leaves the draft (removed, cut, cancelled) is
  reported in `images.dropped_uploads` so the host stops its upload.
- **3.4** Images in the draft: in the text box each image token is a pill showing its picture at
  the text's height (the host's address for its source, or the upload's `preview` while
  pending) and its alt text, without quoting or the size word; the caret steps over it and one
  Backspace or Delete removes it whole, as a mention pill (2.2). Below the text box each image of
  the draft has a row: a 32 px thumbnail (the image glyph while there is no picture), its alt
  text or "Image", its upload state (3.3) or "Image unavailable" for a source `resolve` keeps
  nothing for, and while the composer is editable a ghost menu button named "Image options" with
  the sizes under "Size" as check items ("Small", "Medium", "Full width", the current one
  checked; checking it again clears it), "Edit description", which shows a focused "Image
  description" field with Cancel and Save under the row (Enter or Save writes it, Escape or Cancel
  leaves the image as it was, and focus returns to the menu button), and "Remove image". The
  field belongs to its image: it stays while images around it come and go or its upload is
  stored, and goes with the image. Each change rewrites the image's token.
- **3.5** Sources the host keeps: `resolve(source)` is the only way an image's address reaches
  the composer; a source it answers nothing for, such as a web address typed as a token, shows
  its alt text and loads nothing.
