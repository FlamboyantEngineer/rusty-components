# Chat Transcript

Reference: ui-components `specs/CHAT-TRANSCRIPT.md`, `labs/reference/chat-transcript.css`.

`ChatTranscript` is a conversation: rows oldest first in a feed that is one tab stop. It follows
the latest message (or anchors the reader's sent message), keeps the reader's place as history
loads above, offers jump buttons to the latest and to the first unread message, scrolls to a
highlighted message, moves by keyboard, announces arrivals through its own live region and
reports what the reader read. egui has no children to inspect, so the host passes each row's key
and what it knows of each message (`TranscriptEntry`, `TranscriptMessage`) and draws the rows in
`show`'s closure, a message usually as a `ChatMessage` given the row (`ChatMessage::row`).
`group_chat_messages` turns messages into the rows to draw. The scroll position is settled in the
same frame: when the rows measure differently from their estimates the pass is discarded and
drawn again at the corrected position.

Not ported: controls inside a message stay in the Tab order (egui has no per-widget tab index;
Enter still moves into a message and Escape back out), Tab cycling inside a message, focus
recovery when Retry leaves, the visually hidden Sending words of a faded message (they join the
message's name instead), the tooltip delay before a tooltip time, `collapseFooterTime`'s slide,
the reading of paging stops by a pointer press or a wheel, the half-viewport retention band of
the virtual window, transient overlays following the loading boundary, `Activity` hiding,
scaled ancestors, hook classes and caller attributes. Message announcements use the message's
`text` given by the host rather than the drawn content.

## RC-CHAT-TRANSCRIPT-1 Transcript

- **1.1** Feed: a log with 12 px padding holding a feed (`Role::Feed`) named by `label`
  ("Conversation" by default) whose rows stand 12 px apart. With no rows, `empty_state` draws in
  the log instead. `height` sets the transcript's height, the space left by default.
- **1.2** Following: in `ScrollMode::Follow` (the default) the transcript opens at the latest
  message and keeps the bottom in view as rows arrive or grow while the reader is there. Only
  the reader's own scrolling (a move of a whole pixel or more that is not the scroll range
  clamping) and a move of focus (3.2) stop it; reaching the bottom, by either, or sending a
  message (a `Sent` arrival) follows again.
- **1.3** Jump to latest: while the reader is more than 2 px from the bottom, an outline button with
  the arrow-down glyph shows centred 12 px above the log's bottom edge, icon-only and named "Jump to
  latest", or reading the count of new messages (4.4), on the surface color, so no text shows
  through it. Pressing it follows again, clears the count and focuses the latest message.
- **1.5** Anchoring: in `ScrollMode::Anchor` a `Sent` arrival glides to the top of the view
  (below the padding) and is held there while the reply fills in below; a spacer after the feed
  keeps the scroll range. The glide speeds up evenly through the first 6/13 of its time, travels
  at full speed and slows down evenly through the last 6/13, over 292.5 to 520 ms (195 ms plus
  0.2925 ms a point of travel); with reduced motion (`animation_time` 0, RC-MOTION-1.3) it jumps.
  Rows that appear or change height above the message move the glide along, so the message only
  ever comes closer to the top.
  The reader's own scroll, or a press on the log, stops it where it is, and no jump button shows while it runs. A reply that fills
  the space below the message is followed to the end from then on. A message sent while
  `replying` that steers keeps the view: one that stopped the running reply (its last reply
  `Cancelled`), or one the reply took and runs on after (`TranscriptMessage::steer`, the
  message's `steer` in a chat, RC-CHAT-CONTROLLER-1.9), keeps the view, and the message held at the top, where they are; one sent once the reply ended, such as a queued message sent
  automatically, glides. Scrolling away lets go: the space below then shrinks to what the view
  still shows and never grows back, so scrolling back down stops at the end of the
  conversation. Reaching the bottom follows; removing the anchored message releases its space.
  When the reader's last sent message leaves and another `Sent` one stands in its place with no
  fewer messages after it, as when the server's id replaces a temporary one, it is the same
  message under a new key: the view stays held, or where the reader left it, and nothing glides.
  An offset past the previous frame's end, which egui clamps before the content grows, is not
  the reader's scroll, so the anchor holds as the reply streams in.
- **1.6** Virtualized: with `virtualized`, only rows within one view height above and below the
  view are drawn, plus the focused, anchored, pending-focus, highlighted and `keep` rows (each
  with a part right before it), the newest two and streaming messages; each run of undrawn rows keeps
  its measured height (the average measured height until measured). `loading_initial` holds
  announcements until the opening history settles.
- **1.7** `presentation`: `Embedded` (the default) draws no frame, so the messages sit directly
  on the surrounding surface, and its received bubbles take a faint wash of the text color
  (half the subtle tint) over that surface, so they stand off a canvas and a panel alike;
  `Framed` draws the canvas in a 1 px border with the radius.
- **1.8** `overlay` draws over the log. `inert` makes the log unavailable (drawn disabled, no
  scrolling, no jump controls), pauses read reports and holds announcements until it ends.
- **1.9** Resizing: while the transcript's width changes (a side panel dragged, a window
  resized), every frame shows the messages where they settle, whatever they hold (Markdown,
  tables, code, pictures). A frame drawn at an offset past the content's new end (text that
  wraps into fewer lines as the transcript widens) is laid out again at that end, and the
  transcript raises egui's `max_passes` to at least 3, never lowering a host's own: one pass
  places end bubbles by their new widths (RC-BUBBLE-1.3), one settles the scroll position against
  the rows it measured and one draws them there.

## RC-CHAT-TRANSCRIPT-2 Message

- **2.1** `ChatMessage` is an article: a small avatar in a 28 px slot (8 px gap) on the author's
  side, then a body column (2 px gap) of the header (the author's name in the strong weight and
  a relative time, 6 px apart, 4 px in), the quote, the content in a bubble (`Secondary` for
  sent, `Muted` for received), the footer, the error, the reactions and the readers. A message
  takes up to 85 % of the row (`ChatWidth::Inset`), sent ones at the end edge.
- **2.2** `origin` (sent, received or system: centred, muted, small) and `status` (complete,
  streaming: busy unless `awaiting_response`, error: the bubble outlined in the danger color, a
  plain message, which has none, only by its error line, cancelled: "Stopped" in the footer).
- **2.4** Its name is the author (with the presence, "Ana, Away") and the absolute time.
- **2.5** An author with a presence `status` draws it on the avatar.
- **2.6** `group_position`: a middle or last message sits 8 px closer, has no avatar or name, and
  shows its time beside the bubble while hovered or holding focus.
- **2.7** While hovered or holding focus (on it or a control inside it), `actions` float just
  above the bubble's top corner, as buttons with no border, shadow or box of their own: the end
  for a received message, the start for a sent one, reaching 4 px into the bubble. The pointer or
  focus on the bar counts as on the message, so the bar stays while the pointer moves onto it.
  `actions_held` keeps the bar shown while one of its overlays is open (`data-open`).
- **2.8** `delivery` on a sent message shows a 14 px glyph (clock, check, check in a circle, eye,
  error) and the words (Sending, Sent, Delivered, Read, Not sent) in the footer, in the danger
  color when failed, the bubble outlined. A failed message with `retry` and no error adds a Retry
  button to the footer. `DeliveryPresentation::Fade` dims a sending message's content to 70 %
  and leaves its words to the message's name.
- **2.9** `error` shows the text in the danger color, small, and with `retry` a Retry button; an
  alert outside a transcript.
- **2.10** `edited` adds "Edited" in italics to the footer, and a received message's markers stand
  before its footer time, so they start at its bubble and stay there when the time shows; `deleted`
  replaces the content with "Message deleted" in muted italics and leaves out the quote, markers,
  error, reactions and actions.
- **2.11** `quote` shows a `ChatQuote` before the content; with a `message_id` it is a button
  reported in `quote_pressed`.
- **2.12** `reactions` draw under the content, ending where the message's bubble does; a row wider
  than a received message's bubble starts where the bubble starts, and wraps only at the message's
  whole width. `readers` draw last, at the end of a sent message. The first frame that shows them
  has them in their place.
- **2.13** `show_avatar`, `show_author_name`, `time_placement` (header, footer shown on hover and
  focus, tooltip, none), `collapse_footer_time`, `streaming_caret` (a muted `▍`, painted without a font, after a streaming
  received message's text), `variant` (`Plain`: no bubble; a plain received message takes the
  whole width) and `width`.
- **2.14** The actions bar fades in over `--ref-duration-fast` and a footer time over
  `--ref-duration`, both easing out ([MOTION](MOTION.md)).
- **2.15** `utc_offset_minutes` puts the message's absolute time (in its name, its tooltip and,
  once old, the time itself) on the reader's clock; UTC by default.

## RC-CHAT-TRANSCRIPT-3 Navigation and announcements

- **3.1** The feed is one tab stop. It starts at the newest message. Returning from a control
  outside the feed restores the last focused message while that message remains. When the
  message that holds focus, or that opened the overlay holding it,
  leaves and focus is lost with it, focus moves to the message now in its place, else to the one
  before it. Each message carries its position among the messages and their count (unknown while
  `has_older`).
- **3.2** On a focused message Up and Down move to the previous and next message, Home and End
  to the first and last, and the focused message is brought into view: just far enough, or its
  top (with a part right before it) to the top for Home or when it is taller than the view.
- **3.3** Enter moves focus to the message's first control; Escape in a control inside a message
  that has no use for it (an open list, an edited field, an approval take it first) returns focus
  to the message.
- **3.4** Escape on a focused message reports `escaped`, for a chat to focus its composer.
- **3.5** Page Up and Page Down scroll by the view's height less 40 px; once 150 ms pass with
  focus still on that message, focus moves to the first message whose top is in view, or the one
  covering the top.
- **3.6** Arrivals from others (after the messages already there, not the history present at
  first, older history or another conversation) are announced politely as "New message from
  Ana: text" ("New message: text" for a notice); the reader's own are not; a streaming message
  is announced once it completes; an error is announced by its text when it arrives or appears.
  Announcements are at most one a second: what arrives meanwhile is grouped ("3 new messages"),
  with statuses such as "Loading older messages" after it.
- **3.7** Rows are known by their keys. When no message of last frame remains, or
  `conversation` changes, the transcript starts over: place, focus, measurements, paging, read
  state and announcements. An only message under a new key (1.5) is known again just in a
  transcript with a `conversation`, since another one can start with a sent message too.
- **3.8** A click or tap inside a message that no control there takes, and that leaves no control
  there with the focus, focuses the message, so its actions show on a touch screen and the arrow
  keys go on from it. A drag, such as one that selects text, does not.

## RC-CHAT-TRANSCRIPT-4 History and unread

- **4.1** With `has_older` and not `loading_older`, coming within one view height of the top
  reports `load_older` once, and again only after leaving that zone, older messages arriving or
  loading ending. While `has_older` or `loading_older` a 24 px row (12 px below) sits above the
  feed, holding a spinner named "Loading older messages" while loading; the feed is busy then.
  Arrived older messages are announced as "N older messages loaded".
- **4.2** While the reader is away from the bottom and nothing is anchored, the first message in
  view keeps its place as rows above it are added or resized, even with a divider at the top of
  the view.
- **4.3** `highlighted` scrolls that message to the middle of the view (its top to the top when
  taller), focuses it (unless a text box has focus, as a search box stepping through matches
  does) and tints it with the warning fill at the tint amount on the canvas, with
  the large radius.
- **4.4** Messages from others arriving while the reader is away are counted on the jump button
  ("3 new messages"). One that is removed again leaves the count even if a divider takes its
  old key. Reaching the bottom, jumping or sending clears the count.
- **4.5** While `first_unread` is wholly above the view, a raised pill bar centred 8 px below the
  log's top reads "N unread" (the messages from it to the end) with a ghost "Jump" button
  (arrow-up glyph) that brings the first unread message, with the part before it, to the top and
  focuses it.
- **4.6** `read` reports the newest message at least half in view (or half the view for a taller
  one) or holding focus, once it stayed the newest seen for 500 ms. A message that lost focus
  can remain the tab stop without counting as focused. A frame with no such message, a hidden
  or inert transcript or a minimized window restarts the wait. Discarded layout passes within a
  frame do not interrupt the wait. Only a newer message reports again.
- **4.7** `in_view` reports, on every frame the transcript is drawn, the newest message at least
  half in view (or half the view for a taller one), without the read delay. Both reports count
  the row area visible through the parent panel, excluding the feed's side padding. A hidden,
  fully clipped or inert feed, an invisible sizing pass and a minimized window report nothing.
  A [chat](CHAT.md) advances its seen position from this report (RC-CHAT-46.3).

## RC-CHAT-TRANSCRIPT-5 Conversation parts

- **5.1** `ChatQuote`: the author (strong) and a one-line excerpt (muted), small, on a subtle
  tint with a 3 px strong border on the start side, `padding: 4px 8px`, the small radius; with
  `pressable` a button named "Quote from Ana: excerpt" whose bar turns to the accent with focus.
- **5.2** `ChatDateSeparator`: Today, Yesterday or "Saturday, April 18, 2026" between two lines,
  extra small, muted, medium weight (`chat_day_label`); nothing for an unreadable date. With
  `time_zone` a date and time stands under its own day in either half of the year. While it says
  Today or Yesterday it asks for a frame at the next midnight of that clock.
- **5.3** `ChatUnreadDivider`: "New messages" in the danger color and the strong weight between
  danger lines.
- **5.4** `ChatTypingIndicator`: three 5 px dots pulsing one after another and "Ana is typing…",
  "Ana and Ben are typing…" or "Ana and 2 others are typing…", small and muted, 20 px tall, a
  polite status that stays (empty) when nobody types.
- **5.5** `ChatReadReceipts`: an extra-small avatar group of at most `max_visible` (3) with a
  `+N` count, one button named "Seen by Ana, Ben, and Cleo" or "Seen by Ana, Ben and 3 others"
  that opens a popover listing every reader. Receipts of the same readers in one Ui are buttons
  of their own.

## RC-CHAT-TRANSCRIPT-6 Grouping

- **6.1** `group_chat_messages` returns a date item (`date-YYYY-MM-DD`) before each day's first
  message, the unread item (`unread`) before `first_unread_id` after that day's date, and each
  message keyed by its id with its group position; a divider whose key a message or earlier
  divider owns takes a spare key (`#` in front).
- **6.2** Consecutive messages by one author group while each follows the last within `max_gap`
  (5 minutes); a day change, the unread divider, a system notice, a message without an author or
  readable time, and a failed send break groups.
- **6.3** Days follow `time_zone`: a time with an offset is that instant, a floating one wall
  time in the zone.
