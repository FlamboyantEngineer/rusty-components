# Message Scroller

Reference: ui-components `specs/MESSAGE-SCROLLER.md`, `labs/reference/message-scroller.css`.

`MessageScroller` is the scrolling part of a conversation without the transcript's feed, focus
movement or read tracking: a viewport over rows the host draws, which opens at an end or at the
last marked row, follows or anchors new prompts, keeps its place when history is prepended, and
offers jump buttons to its edges. egui has no children to inspect, so the host passes each row's
message id and marks (`ScrollerItem`) and draws the rows in `show`'s closure. As in the chat
transcript, the scroll position is settled in the same frame: when rows measure differently from
their estimates, the pass is discarded and drawn again at the corrected position.

Not ported: a caller turning off a streaming row's busy state, nested conversations with their own
scroll range (a scroller inside a row works, but is not tied to its parent), hook classes and
caller attributes.

## RC-MESSAGE-SCROLLER-1 Transcript semantics

- **1.1** Composition: a region (`Role::Region`) named by `label` ("Conversation" by default)
  holding a log (`Role::Log`) of the rows, 12 px apart with 12 px padding. The region is one Tab
  stop that scrolls by keyboard: Up and Down by 40 points, Page Up and Page Down by the viewport
  less 40, Home and End to the edges. A row is a message when it has a message id
  (`ScrollerItem::message`); rows without one (`ScrollerItem::decorative`) take no part in
  anchors or announcements. `height` sets the viewport's height, the space left by default.
- **1.2** Live announcements: completed messages appended after the scroller opened are counted
  in one polite announcement ("1 new message", "3 new messages"). A streaming row
  (`.streaming(true)`) is busy and counts once it completes. The history present at opening and
  prepended history are not announced.

## RC-MESSAGE-SCROLLER-2 Reading position

- **2.1** Anchoring and following: `scroll_mode` is `ScrollerMode::None` (the default; the reader's
  place is kept), `Follow` (the latest message stays in view) or `Anchor` (each newly appended or
  newly marked `scroll_anchor` row is held at the top of the view, with a trailing spacer
  reserving room below it for the reply that shrinks as the reply grows). Only `Anchor` holds a
  row; leaving it lets go. In `Follow` and `Anchor` the scroller follows the end once growth uses
  up the reserve or the reader returns to the end. A reader scrolling away keeps their place as
  the reply grows; an offset past the previous frame's end that egui clamps before the content
  grows is not the reader's scroll.
  A frame drawn past the content's new end (the rows got shorter as the scroller widened) is
  laid out again at that end, and the scroller raises egui's `max_passes` to at least 3, as the
  chat transcript does (RC-CHAT-TRANSCRIPT-1.9), so a resize never shows a frame off its place.
- **2.2** Opening, history and jump buttons: `default_position` is `ScrollerOpening::End` (the
  default), `Start`, or `LastAnchor` (the latest marked row at the top of the view, as far as the
  scroll range allows). The opening position is held against the rows' measured heights until it
  settles or the reader scrolls. History prepended while reading keeps the first visible message
  at the same offset. `jump_button(edge, label)` adds a small outline button on the surface color over the viewport's
  top (`ScrollerEdge::Start`, "Scroll backward" by default, an up arrow) or bottom (`End`, "Jump to
  latest", a down arrow), shown while that edge is out of view; pressing it scrolls the edge into
  view at once, reports the edge in `ScrollerResponse::jumped` and returns focus to the viewport.

ui-components' observers of the scroller's own window have no counterpart: egui measures every row
as it draws it, in whichever viewport it is drawn.
