# Chat Sources

Reference: ui-components `specs/CHAT.md` (Chat Sources and citations, UIC-CHAT-36 to UIC-CHAT-38),
`labs/reference/chat.css`.

`ChatSources` lists the sources an answer cites under a "Sources (n)" disclosure; `ChatCitation` is
an inline numbered marker (`[1]`) that links to one source and previews it in a hover card;
`Markdown::citations` turns the `[n]` markers of a Markdown text into citations.

Not ported: the long-press preview on touch (a press on a marker without a URL holds its card
instead), an external-link mark after an outbound marker, hook classes and caller attributes.

## RC-CHAT-SOURCES-1 List

- **1.1** Trigger: a button "Sources (n)" (small, medium weight, muted, its text color on hover,
  padding 2px 6px, a chevron after it) that toggles the list and publishes `expanded`. The list
  starts collapsed; `.default_expanded(true)` opens it, and `.expanded(&mut bool)` holds the choice
  with the caller.
- **1.2** List: a numbered list (`Role::List` named like the trigger), 8 px between items, each
  number muted and the item a list item named by its title. `.start(n)` numbers it from `n`, so
  numbering continues across lists of one message.
- **1.3** Summary: each source shows its title (a link when its URL is safe: http, https, mailto
  or tel, or in a web page a relative address; plain text otherwise), then its site name, else its
  URL's host as ui-components' `URL.hostname` reads it (an `http` or `https` address in any case,
  or `//host`: lower case, without the user and the port) without `www.`, small and muted, then its snippet, clamped to two lines.
- **1.4** The panel opens and closes by easing its height over `--ref-duration`, its list
  clipped to it ([MOTION](MOTION.md)).

## RC-CHAT-SOURCES-2 Citation

- **2.1** Marker: `[n]` at 0.75 em, medium weight, accent ink, raised, 1 px after the text before
  it, underlined on hover. It is a link named "Source n: <title>" that opens the source's URL when
  the URL is safe, else a button of the same name.
- **2.2** Preview: resting the pointer on the marker or reaching it with the keyboard shows a hover
  card (a dialog named by the title) with the source's summary. A marker without a URL holds its
  card open on a press (RC-HOVER-CARD-1.5) until Escape or a press elsewhere.

## RC-CHAT-SOURCES-3 Citations in Markdown

- **3.1** Markers: `[n]`, or `[n, m]` for several (1 to 4 digits each, spaces or tabs around the
  commas), whose every number is a source between 1 and the number of sources, become one citation
  per number; any other bracketed text stays text.
- **3.2** Places: markers in text become citations, inside emphasis and lists as elsewhere;
  markers in code, and in a link, where a citation must not nest, stay text. The paragraph's name
  keeps the markers as written.
