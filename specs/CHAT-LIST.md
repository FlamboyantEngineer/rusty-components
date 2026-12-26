# Chat List

Reference: ui-components `specs/CHAT.md` (UIC-CHAT-16, UIC-CHAT-17),
`src/components/chat/chat-list*.tsx`, `labs/reference/chat.css` (`.ui-chat-list`).

`ChatList` lists conversations to open: an optional New chat row, search field and heading, one
row per conversation and an optional Load more row. A row shows its title and only what else the
conversation gives: a glyph, avatar or participants at its start, the time and text of its last
message, a muted mark, the host's status mark, what a participant is doing and an unread count.
One conversation is selected at a time. Rows hold no controls: the host's commands for a
conversation live in its context menu. The host owns the conversations, the selection (or leaves
it to the list) and what loads; `ChatListResponse` reports what the reader did.

Not ported: hook classes and caller attributes, a promise from `onLoadMore` (the host sets
`loading(Some(ListLoading::LoadingMore))` while the next page loads), `onLoadMoreError`, a
custom empty-state element (a text replaces the default), memoization (egui draws every frame)
and reduced motion for the activity dots.

## RC-CHAT-LIST-1 List

- **1.1** Top to bottom inside an 8 px padding: given `new_chat` or `show_search`, a header (New
  chat, then the search field, 8 px apart, 12 px below); then the body, which scrolls: the
  heading, the rows (a `Grid` named by `label`, else the heading, else "Conversations") and the
  Load more row.
- **1.6** The list fills the width and the height it is given (`height`, else the space left),
  down to none.
- **1.7** Past 100 conversations, only the rows in view, the tab stop and a row being focused are
  drawn. Keys, typed letters and focus reach every row and scroll it in. An avatar's picture is
  fetched once its row comes into view, in a shorter list too.

## RC-CHAT-LIST-2 Rows

- **2.1** Each row shows, in order: a start hidden from assistive technology (the conversation's
  `avatar`, else its one participant as a medium avatar with their presence, else its
  participants as a small group of two and a count, else its `glyph`; none without them), the
  title on one line, cut with an ellipsis, then the muted mark (`BellSlash`), the `status` glyph
  at 80% opacity, three activity dots that pulse in turn and the time (relative words against
  `now` in the reader's zone, a date past `fallback_after_days`, 7 by default). The last message
  shows on the second line, its line breaks as spaces; the unread count, capped at "99+", ends
  that line, or the first line of a row without a last message.
- **2.2** A row is at least 34 px tall with 2 px by 10 px padding; rows are 1 px apart. An unread
  row's title is strong and its last message takes the text color unless muted; a muted row's
  count sits on the surface.
- **2.3** Hovered, pressed or with its menu open, a row takes the hover fill; selected, a fill
  between hover and pressed. Focus moved by keys draws an inset ring.

## RC-CHAT-LIST-3 Names

- **3.1** A row is a `Row` named by its title, the presence of its one participant in words
  (unless it has its own avatar), its unread count ("2 unread messages"), "muted", its status
  label, its activity and its time as shown; its last message is its description.
- **3.2** Typing letters on a focused row moves focus to the next row whose title starts with
  them, as in a list view (RC-LIST-ROW-3.2): case and accents are ignored, letters within a
  second of each other join one search, and a letter that matches no title ends the search.

## RC-CHAT-LIST-4 Selection

- **4.1** A press, Enter or Space on a row selects it and reports `selected` with its id;
  pressing the selected row reports it again. `selected(Some(id) | None)` controls the
  selection; left out, the list keeps the reader's choice.

## RC-CHAT-LIST-5 Keyboard

- **5.1** The rows are one Tab stop, entering on the row focused last, else the selected row,
  else the first.
- **5.2** Up and Down move focus between rows without selecting, Home and End to the first and
  last, Page Up and Page Down by the rows that fit the view; the focused row scrolls into view.
  Letters jump to the row whose title starts with them; a space among them goes on with the
  search, and only a space typed first chooses the focused row. A row that leaves while it or its
  menu has focus, as after a Delete in the menu, hands it to the nearest one left (RC-FOCUS-1.5).

## RC-CHAT-LIST-6 Search

- **6.1** `show_search` shows a small search field named and hinted "Search conversations";
  without it the list filters nothing, whatever the field held.
- **6.2** By default the list keeps the conversations whose title and last message together hold
  every word of the text, in any order, ignoring case and accents, and marks the matching text. With
  `host_search`, it reports each change as `search`, shows the conversations as given and still
  marks the text.

## RC-CHAT-LIST-7 New chat

- **7.1** `new_chat` shows a ghost row, 36 px tall, of the `Plus` glyph and "New chat" in the
  medium weight; a press reports `new_chat`.

## RC-CHAT-LIST-8 Loading

- **8.1** With `loading(Some(ListLoading::Loading))`, six placeholder rows stand in for the rows,
  shaped by `loading_rows` (`Titles` a title line of varied lengths, `Icons` a square before it,
  `Avatars` a circle before a title and a last message), with a status reading "Loading
  conversations", and no Load more row shows.

## RC-CHAT-LIST-9 Empty

- **9.1** A list without rows that is not loading shows "No matching conversations" while the
  search text is not blank, else `empty_state` or "No conversations yet".

## RC-CHAT-LIST-11 Load more

- **11.1** With `load_more` and while not loading, a ghost row reading "Load more" follows the
  rows; a press reports `load_more`. With `loading(Some(ListLoading::LoadingMore))`, two
  placeholder rows follow the rows, a status reads "Loading more conversations", and the row
  reads "Loading" with a spinner at its end, named "Loading more conversations".
- **11.2** When the Load more row leaves while it holds focus, focus moves to the row that was
  listed last when it was pressed, else the last row.
- **11.3** `edge_fades` (off by default) veils the last two rows with the canvas, 20% then 38%,
  while the Load more row shows.

## RC-CHAT-LIST-12 Row menus

- **12.1** With `context_menu`, every row offers a menu, or those `has_context_menu` accepts. A
  secondary click or a long touch opens it at the pointer, first focusing the row; Shift+F10 or
  the Menu key on a focused row opens it below the row. The menu is named "Actions for {title}"
  and holds what `context_menu` draws for that conversation.
- **12.2** A row without a menu leaves the keys alone.
