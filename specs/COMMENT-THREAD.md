# Comment Thread

Reference: ui-components `specs/COMMENT-THREAD.md`, `labs/reference/comment-thread.css`,
`labs/reference/comment-text.css`.

`CommentThread` shows the comments on one anchor: a header with the quoted anchor, the resolved
status and Resolve, the comments, activity rows, an error and a reply box. The host owns the
comments and their saving: egui has no promises, so the response reports what the reader asked
for (a reply, a resolve, an edit, a deletion, a menu entry, a close) and the host shows the
outcome in the comments it passes on the next frames.

Not ported: uncontrolled resolution (the host always passes `resolved`), the `reply` render
prop's caller parts (the `body` and `reactions` closures stand in), focus recovery after a deleted
comment beyond egui's own, comment-text link cards and cards for mentions in Markdown comments,
inline Markdown editing (Markdown
comments are read-only text drawn by `Markdown`), virtualized long threads, hook classes and
caller attributes.

## RC-COMMENT-THREAD-1 Contract

- **1.1** Parts: a group named by `label` ("Comment thread" by default), drawn on the surface with
  a 1 px border, the radius and `padding: 10px`, its parts 8 px apart: the header, then each
  comment as an article named by its author, then activity rows, the error and the composer.
  `width` sets its width, at most 440 px by default.
- **1.2** `reply(ReplyOptions)` adds a composer after the comments. A posted reply is reported in
  `replied`; the host adds the comment and reports how saving goes with `ReplyOptions.submission`.
- **1.3** `resolvable` adds a ghost Resolve button (check glyph) in the header's end, reading
  Reopen (undo glyph) on a resolved thread; a press reports the opposite state in `resolve`.
  `resolve_pending` spins it and ignores presses; `resolve_icon_only` draws only the glyph, named
  and with the text as tooltip.
  Pressed, it keeps its focus as it turns into Reopen; when it goes, and when Retry or Cancel of
  an activity row goes, focus moves to the nearest control of the thread (RC-FOCUS-1.5).
- **1.4** A resolved thread is drawn on the canvas color, shows a success "Resolved" badge before
  Resolve and draws no composer. One that holds a text, or the focus, as the thread is resolved
  (by somebody else, say) stays until that is sent, cancelled or emptied, and so does one whose saved
  draft comes back. `keeps_composer(true)` keeps the host's own composer the same way.
- **1.5** `visible_replies(n)` shows the opening comment and the last `n` replies, with a ghost
  "Show N more replies" button between them that reveals the rest for good and focuses the first
  revealed reply. A reply that is being edited, confirmed or highlighted is never hidden.
- **1.6** `read_only` draws no composer, no Resolve and no comment menus.
- **1.7** `error` shows an inline error after the comments and activity.
- **1.8** `selected` lifts the thread onto the raised surface with the shared shadow (a resolved one
  keeps the canvas under it) and marks it with a short accent bar, 3 px wide, at the start of its
  padding, which shows in dark too, where the shadow hardly does; `ReplyOptions.only_when_selected` shows the composer only then.
- **1.9** A thread with no comments labels its composer "Add a comment" and its button "Comment";
  otherwise both read "Reply". `ReplyOptions.label` and `submit_label` override them.
- **1.10** `indent_replies` indents every reply 32 px under the opening comment.
- **1.11** `status_icon_only` draws the Resolved status as a small round check badge, a focusable image
  named "Resolved" with that tooltip.
- **1.12** `activity` rows follow the comments: a spinner for `Pending` and `Typing`, danger text
  for `Error`, the label in the small size, and ghost Cancel and Retry buttons as each row allows,
  reported in `cancel_activity` and `retry_activity` by the row's key. A pending or typing label
  is announced politely.
- **1.13** `highlighted` tints that comment with the highlight token over the thread's width at
  the radius, and scrolls it into view when it changes.
- **1.14** `closable` adds a ghost close button (x glyph) at the header's end, reported in
  `closed`.
- **1.15** `menu` entries go in a "More actions" header menu, reported in `action` with no
  comment; `first_in_menu` moves the opening comment's menu entries there too.
- **1.16** `resolve_in_menu` offers Reopen as a header menu entry instead of a button on a
  resolved thread.
- **1.17** `author(author, time)` shows who starts a thread that has no comments yet, above its
  composer.
- **1.18** The composer stands under a 1 px border line with `padding-top: 8px`.
- **1.19** `collapsible` leads the header with an expand toggle; folded, only the header shows.
  `expanded(&mut bool)` holds the state for the host, else `default_expanded` (true) seeds the
  thread's own; `expanded` in the response reports a toggle. A press on the quote toggles too, for
  the pointer only: the toggle beside it is the one tab stop, and Tab goes on to the comments.
  Folded, a press anywhere on the card but its controls opens it.
- **1.20** Folded, the quote keeps to one line, cut with an ellipsis, and shows whole in a tooltip
  while it is cut; expanded, it wraps. (ui-components' quote wraps either way.)
- **1.21** `composer` draws the host's own composer in place of the reply box (`composer`), under
  the same line and while a reply box would show, such as a `MessageComposer` with mention pills
  and its emoji button; the host posts what it sends.
- **1.22** `utc_offset_minutes` puts the comments' days and absolute times on the reader's clock;
  UTC by default. `time_zone` takes a time zone instead, as `Chat` does: each time reads with the
  offset the zone had then, so one of the other half of the year is not an hour off.
- **1.23** The thread draws at any width, down to none.

## RC-COMMENT-THREAD-2 Comments

- **2.1** A `ThreadComment` shows its author's avatar (initials and color from the name, unless
  set) and name in the strong weight, its `time` as a relative time against `now`, "· Edited"
  when `edited`, then its text and its reactions.
- **2.2** A comment that is `editable` or `deletable`, or has `menu` entries, gets a ghost
  "Comment actions" menu at its end: Edit, Delete (danger), then the host's entries, reported in
  `action` with the comment's id.
- **2.3** Edit replaces the text with a focused composer named "Edit comment" holding it, with
  Save and Cancel. Save reports `edited` (id, text); the editor stays pending until the comment
  shows that text, and the comment's `save` submission can report a failure, which keeps the
  editor open with an error. Cancel or Escape closes it. The editor opens in the pass after its
  choice, so the key or click that chose Edit neither edits the text nor takes focus from it.
- **2.4** Delete opens a confirmation dialog ("Delete comment", Delete and Cancel) and reports
  `deleted` once confirmed; `confirms_delete(false)` on the thread or the comment (which wins)
  reports it at once. A failed `delete` submission
  shows an error under the comment.
- **2.5** `body` draws a comment's content in place of its text (returning true when it did), and
  `reactions` draws after it, for a `ReactionBar` or the like.
- **2.6** An open editor and an open delete confirmation close when the thread turns `read_only` or
  their comment stops being editable or deletable; a draft goes with its editor, unless its save is
  under way. Focus moves to the comment's menu button, else to the nearest control.

## RC-COMMENT-THREAD-3 Text and mentions

- **3.1** `mentions` lets `@` mention people in the reply box and the comment editors, as the
  comment composer does (RC-COMMENT-COMPOSER-2).
- **3.2** `CommentText` draws stored comment text: each mention token as a chip with the name in
  the medium weight on the accent tinted subtly, the small radius and 4 px padding.
- **3.3** `CommentFormat::Markdown` draws the text as Markdown, each mention as a chip with its
  name that Markdown never reads; `Plain` (the default) keeps line breaks and wraps.
- **3.4** `mention_card` (on `CommentText` and the thread) gives a mention's chip a card
  (`renderCard`): the chip becomes a button named by the name that opens the card as a hover card
  while the pointer rests on it or focus reaches it, and holds it open after a press until a second
  press, Escape or a press elsewhere. Called without a `Ui` it answers whether the mention has a
  card; a mention without one stays a plain chip. Plain text only: Markdown chips open no card.
- **3.5** Emoji in comments, in the reply box and in reactions draw in color
  (RC-EMOJI-PICKER-5.5).
- **3.6** Images: with `images(resolve)`, `CommentText` shows each image token of the text
  (RC-COMMENT-COMPOSER-3.1) in both formats, outside code spans and escapes. The images of a line
  holding only images and spaces gather in one row that replaces the line and the line breaks
  around it (`gap: 6px`, `margin: 4px 0`): `small` is at most 96 px wide, `medium` half the width
  less 3 px, `full` the whole width, and the unsized ones share what is left evenly (48 px at
  least), wrapping when they do not fit; each picture keeps its aspect up to 320 px high and is
  fitted on the canvas inside a 1 px border at the small radius. An image inside a sentence sits
  in it at 1.25 times the text's size, its bottom on the line's. Each picture that loads is a
  button named "View image: <alt>" ("View image" without alt text) that opens the media viewer on
  it, paging through the comment's other pictures. A source `resolve` answers nothing for, or an
  address that fails to load, shows its alt text, else "Image unavailable", muted in a dashed
  border with 6 px padding, and is no button. In Markdown, an image inside a sentence is a chip
  naming it. Without `images`, tokens read as written. `CommentThread::images` gives the same
  resolver to each comment's text, the reply box and the comment editors, with `uploads` and
  `insert_images(ThreadComposerKey, images)`; the response's `add_image` names the composer whose
  button was pressed and `images` gathers the composers' drops, retries and dropped uploads.
- **3.7** With the `math` feature, `CommentFormat::Markdown` reads `$…$` as inline math and
  `$$…$$` as display math before Markdown, as ui-components does (UIC-COMMENT-THREAD-3.7): an
  inline span opens on a `$` followed by a non-space and closes on a `$` after a non-space that no
  digit follows, a `$` after an odd run of backslashes is escaped, and math holds no backtick and
  no blank line and is not blank, so prices and code spans stay text. Inline math also ends with
  its block: it never runs into another list item, heading, quote, fence, table row or table cell
  (a `|` with white space on both sides). A `$` before a digit opens no math when words follow and
  no LaTeX command does (`US$5 or CA$`), nor does a `$` before closing punctuation and a space, or
  before `**` (`**US$**`). Math is on by default;
  `math(false)` (on `CommentText` and the thread) keeps the dollars as text, and plain text never
  reads math. `math_renderer` typesets with the host's renderer instead of `render_latex_math`.
  The text is walked once however many `$` it holds, and again only when it changes. Math is drawn
  as RC-MARKDOWN-2.16 says; math that does not typeset, or waits for its turn
  (RC-MATH-PREVIEW-1.4), shows its source as written.
- **3.8** A Markdown image the host does not resolve (3.6) loads from its address once it comes near
  the view (RC-IMAGE-1.7); `markup_images(MarkupImagePolicy::Link)`, on `CommentText` and the
  thread, makes each a link instead, for writers the reader does not trust.
- **3.9** Not in ui-components, whose comment text has no host tokens: in Markdown text,
  `CommentText::tokens` (and `ThreadComment::tokens` in a thread) draws the host's byte ranges of
  the text as written as pills, and `references(resolver)` draws the reference tokens among them
  as record chips with their links, as Markdown does (RC-MARKDOWN-2.15); a token over a mention or
  an image is left out, and the resolver is asked only for the host's own tokens.
  `CommentText::show` and the thread's response report the link followed in a comment's text in
  `clicked_link`: a Markdown link or a chip's link.
- **3.10** Not in ui-components: `link_schemes` keeps the links of the host's own schemes in Markdown
  text (RC-LINK-3.1), and `web_links(true)` makes web addresses written there as plain text links
  (RC-MARKDOWN-2.22), on `CommentText` and the thread; both report in `clicked_link`.
