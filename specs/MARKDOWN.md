# Markdown

Reference: ui-components `specs/MARKDOWN.md`, `labs/reference/markdown.css`.

`parse_markdown` reads CommonMark with `pulldown-cmark` (tables, task lists and strikethrough
on, HTML output off) and turns its events into ui-components' node model; ui-components' own
parser is not ported, so edge cases follow `pulldown-cmark`'s reading of CommonMark. Not ported:
streaming (incomplete syntax, settled blocks, cached finished blocks), inline node overrides
(`render_block` sees blocks only),
images and display math on lines of their own inside table cells (RC-MARKDOWN-2.19), find
highlighting, images inside a line of text (an image that shows draws on
a line of its own), the code-reads-left-to-right isolation, caller attributes and hook classes.

## RC-MARKDOWN-1 Parsing

- **1.1** `parse_markdown(source)` answers a `MarkdownDocument` whose `children` are
  `MarkdownBlock`s in source order: `Heading`, `Paragraph`, `CodeBlock`, `Blockquote`, `List`
  (of `MarkdownListItem`s), `Table` and `ThematicBreak`, holding `MarkdownInline`s: `Text` (a
  soft break is a `\n`), `InlineCode`, `Emphasis`, `Strong`, `Strikethrough`, `Link`, `Image` and
  `LineBreak`. Every construct the parser does not recognise is text.
- **1.2** Headings carry their level and an `id`: a slug of their plain text (accents folded,
  lower case, every run of characters other than letters and digits one hyphen, `section` when
  nothing is left), suffixed `-2`, `-3`, … after an earlier heading with the same slug.
- **1.3** to **1.9** Paragraphs and hard breaks, fenced and indented code (`language` the first
  word of the info string), block quotes, lists (`ordered`, `start`, `tight` when no paragraph of
  an item stands apart), task items (`checked`), tables (`align` per column, header, rows) and
  thematic breaks read as CommonMark and GitHub's extensions say.
- **1.5** Block quotes and lists open at most 32 deep; deeper markers keep their content in the
  enclosing container. Inline containers nest at most 32 deep the same way. The tree is built
  and walked without recursion.
- **1.10** to **1.11** Emphasis, strong, `~`/`~~` strikethrough, code spans, escapes and
  character references; inline, reference and autolinks (an email autolink gets `mailto:`), with
  their titles; images with the plain text of their description as `alt`.
- **1.14** A pair of single tildes of which one stands right before a `{` strikes nothing and stays
  as written: `~{RESET}/~{READY}` are names with a bar over them. `~~` strikes there too.
- **1.12** Raw HTML stays text. A link whose destination is not relative or `http`, `https`,
  `mailto` or `tel` (`is_safe_url`) is replaced by its content, and an image whose source is not
  relative or `http` or `https` by its alt text.
- **1.13** One parse pads short table rows with at most as many empty cells as the source has bytes,
  or 10,000 for a shorter source, so a few kilobytes under a wide heading cannot become hundreds of
  thousands of cells. A row that would pass that ends its table; it and the table's lines after
  it stay as a paragraph of text.

## RC-MARKDOWN-2 Drawing

- **2.1** `Markdown::new(id_salt, source).show(ui)` draws `source` (text, parsed once while it
  stays the same, a `MarkdownDocument`, or an `Arc` of one, which is drawn without a copy) top-down with the reference sheet's spacing: headings
  strong at 1.6, 1.3, 1.1 and 1 em with `1.2em` above and `0.5em` below, paragraphs, lists and
  quotes `0.75em` apart (margins collapse; none above the first block or below the last),
  paragraphs of tight list items without spacing. Lists draw their bullet or number in a `1.5em`
  gutter in the text's color: a disc `0.35em` across, a ring in a list inside a list, a square
  below that; block quotes after a 3-point border in the muted color; thematic breaks as a
  separator. The document takes the width of its place; in a bubble (RC-BUBBLE-1.1) its text,
  lists and quotes take the width of their words, and code, tables, rules and display math the
  whole line.
- **2.2** With `.heading_id_prefix`, the response's document carries prefixed ids; for a document
  the host parsed itself, `list_markdown_headings` puts the same prefix before them. A link to
  `#slug` of one of the document's headings, or to its prefixed id (as written or percent-decoded
  once), scrolls to it.
- **2.3** Links draw in the accent ink, underlined, as link nodes named by their text. A link
  over several lines is one link and one Tab stop, with its ring on each line. A click
  reports the destination in `clicked_link` and opens it through egui (an `http` or `https` URL,
  in any case, or in a web page `//host`, in a new tab), unless it scrolls to a heading. Outside a
  web page nothing resolves a relative address, and the platform would open it as a file or a
  network share, so it is only reported; an address that starts with `\` or holds a control
  character never opens. A link holds no other link. A press on a citation reports its source's
  address in `clicked_link` too, and its card opens it.
- **2.18** Hovering a link, or focusing it with the keyboard, shows its title, if any, and its
  address in a tooltip, unless the link has no title and its text is the address; a citation
  keeps its card. The address shows at most 200 characters, cut in the middle of its path so its
  host stays, with control, direction and invisible characters and white space percent-encoded.
  The link's node carries the address (`url`). ui-components leaves the address to the browser's
  status bar.
- **2.4** Code blocks draw monospace at `0.9em` on the surface with a border, scrolling
  sideways; while the code is wider than its box, the box joins the tab order and the arrows, Home
  and End scroll it. Inline code draws monospace in a
  rounded box on the surface, whose padding is no part of its text.
- **2.5** Tables draw through Prose Table, aligned as the divider row says, scrolling sideways
  when wider than the document; the frame of such a table joins the tab order, named by the
  table's headings, and scrolls by key as code does.
- **2.6** A task item draws a checkbox in the place of its bullet, or after its number, and its blocks
  beside it as any item's: they wrap, with their emphasis, code and links. The box is read-only, named
  by the item's first paragraph: no press, hover or Tab reaches it.
- **2.8** `.render_block(&mut |ui, block| -> bool)` is called for every block before it is
  drawn; answering `true` means it drew it. The lab draws code blocks through Code Block this
  way.
- **2.9** `list_markdown_headings(document, prefix)` lists the headings in order as Outline
  headings (prefixed id, plain text, level); `markdown_plain_text` gives inline nodes' text.
- **2.14** `.images(MarkupImagePolicy::Show)` (the default) loads each image through Image, with
  its alt text as the fallback; `Link` loads none and draws each as an italic link to its
  source, named by its text or its source. Inside a link an image is its italic text.
- **2.15** `.tokens(&tokens)` draws byte ranges of the source as pills, never read as Markdown;
  `.references(resolve)` draws the reference tokens among them as record chips with the host's
  presentation (RC-MESSAGE-REFERENCE), in the flow of the text: a chip's icon links work there,
  and `clicked_link` reports the destination of one followed. Inside a Markdown link a chip
  keeps no link of its own.
- **2.16** In an address, a title or an image's text a token stays as the source writes it.
  Inside the crate, tokens may stand for math (comment and chat math,
  RC-COMMENT-THREAD-3.7, RC-CHAT-PARTS-2.5): inline math is typeset in the flow of its line at 1.1
  em, on the text's baseline, its row made tall enough for it with the text centered; display math
  sits on a line of its own, centered, with 4 px above and below, through MathPreview. Each is a
  math node named by its source. Math that does not typeset, that is longer than 10,000 characters, or
  while its renderer works, shows its source as written.
- **2.17** A document, quote or list of more than 100 blocks or items draws, and hands to assistive
  technology, those within a view's height of the view, the one that holds focus and the nearest
  ones with links before and after it, so Tab goes on from link to link; the others keep the
  height they had when last drawn. A run of thousands is measured over its first frames, at most
  1,000 blocks or items past the view in each, so it opens at once; the rest stands at the average
  height until then. In a text of more than 100 links, those near the view, the
  focused one and their neighbours are link nodes.
- **2.19** A table cell draws its emphasis, strong text, strikethrough, code spans, links and
  token pills and reference chips as a paragraph does; a link or a chip's link in a cell is
  followed and reported as one in a paragraph is. An image in a cell draws as its link does
  (RC-MARKDOWN-2.14), whatever `images` says, and display math in the line, as inline math does.
  The cell's node is named by its plain text.
- **2.20** A reader selects text by dragging across it with the mouse, as across any egui label,
  also from one paragraph or cell to the next and across pills and reference chips; a finger's
  drag scrolls what is behind the text; Ctrl+C (Cmd+C on a Mac)
  copies the selected text whole, a chip as its label and the name it resolves to. A link or a
  chip's link still takes a press. Turning egui's `selectable_labels` off turns selection off, as
  the library's own pressable rows do for the text inside them.
- **2.21** Inside `with_text_match` the document marks each hit of the published query as
  `TextMatch` does (`TextMatch` through `renderNode` in ui-components): headings, paragraphs,
  lists, quotes, link text, table header and body cells, citations, inline and fenced code, pills
  and the label and name of reference chips. The marks change no text, size or link.
- **2.22** Not in ui-components: `web_links(true)` makes each web address written as plain text in a
  text source a link of the same words: one that starts with `http://`, `https://` or `www.`, in any
  case, which opens with `https://` before it. It ends before white space, `<`, `>`, quotes, `|`, a
  bracket it did not open, characters that do not show, and the punctuation that closes the
  sentence, and does not start inside a word, a path or a mail address; one in emphasis is found
  whether the emphasis is written with `*` or `_`. Authored links and images,
  link definitions, code, math and HTML stay as written, and so does an address that names a user
  or password, holds a backslash or has no valid host. Finding an address fetches nothing. A
  document the host parsed itself keeps its links as they are. A reference token whose id and label
  are such an address, and which the host's resolver does not present, draws as a chip with a globe
  that opens it.
- **2.23** `link_schemes` keeps links of the host's own schemes, which are only reported
  (RC-LINK-3.1); a document the host parsed itself has lost them already.
- **2.24** `line_breaks(true)` draws each line break inside a paragraph, a heading or a list item as
  a line break, for text a person typed line by line; without it a single one is a space, as
  Markdown says. The document keeps the same `\n`.

## RC-MARKDOWN-3 Accessibility

- **3.1** Headings are heading nodes with their level, paragraphs label nodes, in which assistive
  technology reads letter by letter (a paragraph broken by an image or display math is one
  paragraph node), lists and
  their items list and list item nodes, block quotes blockquote nodes, code blocks code nodes
  holding their text, task checkboxes read-only. Raw HTML is never interpreted.
