# Message reference

Reference: ui-components `specs/MESSAGE-COMPOSER.md` (Neutral references, UIC-MESSAGE-COMPOSER-10),
`labs/reference/message-composer.css` (`.ui-message-reference`).

`MessageReference` draws a record a message refers to: the token's label with the host's content
and navigation, and an optional remove action. Chat Parts draws the same chip in the flow of a
message (RC-CHAT-PARTS-2.4). The chip is one run of laid-out text: icons sit in room reserved
between its words and its links are areas over the text, so it wraps with the line it sits in.

Not ported: the hover preview, the chips in the composer's text box (a reference there stays a
pill of its label), hook classes and caller attributes.

## RC-MESSAGE-REFERENCE-1 Presentation

- **1.1** Host content: a `MessageReferencePresentation` gives a reference an optional label in
  place of the token's (a host's availability policy), a name after the label, an icon before it,
  a destination (`href`, `external`) and neutral supporting text (`description`) after it in the
  muted color. A `MessageReferenceResolver` takes an opaque `MessageReferenceData` (id and label)
  and returns the presentation, or `None` for the label alone. The chip reads as its label, name
  and description, separated by spaces.
- **1.2** Label link: with `href`, the label and name are a link in the accent ink, underlined,
  which a press or Enter follows and the response reports in `opened` (Markdown and Chat in
  `clicked_link`). An address with a scheme, the host's own included, opens through egui's
  `open_url`, in a new tab when `external` or on another site. A relative one, such as
  `#note-4`, opens so in a web page only; elsewhere the platform would take it for a file, so it
  is only reported, for the host to follow, as a link in Markdown (RC-MARKDOWN-2.3).
  `label_link: false` keeps the label from linking, so only the icon links navigate.
- **1.3** Icon links: each of `links` draws, after the label and before the description, as a
  small icon-only ghost link (1.5em square) with the host's glyph (`MessageReferenceLink::icon`,
  any `Glyph`, such as `Glyph::outline` with the host's own path), named by its `label`, which
  is also its tooltip. A press or Enter follows its `href` as 1.2 does, in a new tab with
  `external`, and reports it in `opened`. Each link takes focus in turn after the label. They
  serve a record that opens in several places, such as one link per editor.
- **1.4** Alone: `MessageReference` frames the chip as `.ui-message-reference` (field fill,
  1 px field border, the default radius, padding 0.125em 0.375em, gap 0.25em). `.removable(true)`
  adds an extra-small remove button named "Remove <label>", which `removed` reports.
- **1.5** In running text: a chip takes one line of text, like a word. `MessageReference`
  allocates the text line's height and paints its padding and border into the line's spacing
  (`margin-block: calc(-0.125em - 1px)`), and its icon links and remove button are as tall as the
  line, so a chip with links keeps a row of words at its height and baseline. A chip never wraps
  between its icons: the room before each icon is a no-break space, so a chip in a wrapped text
  wraps as a whole. Text with references flows best through `Markdown::tokens` and
  `Markdown::references` (RC-MARKDOWN-2.15); a host laying out its own wrapped row of words and
  chips sets `interact_size.y` to the text line's height, since egui gives each wrapped row at
  least a control's height.
- **1.6** Inline: `variant: MessageReferenceVariant::Inline` draws a reference without its box,
  as ui-components' `variant="inline"`: no frame alone and no pill in text, the label in the
  medium weight, and its icon buttons 1.25em square instead of 1.5em, so it takes a word's room.
  `Chip`, the default, keeps the box.
- **1.7** Links menu: `links_menu: Some(text)` puts `links` in a menu instead of icon buttons, as
  ui-components' `linksMenuLabel`: one small button after the label, showing a chevron and named
  by the text (such as "Open in…" or "View in…"), opens a menu headed by that text whose rows
  show each link's glyph and label and follow its `href` (reported in `opened`, or Markdown's
  `clicked_link`). A secondary click on the reference opens the same menu at the pointer. Without
  `links` there is no menu.
- **1.8** Link: `variant: MessageReferenceVariant::Link` draws a reference as an ordinary link in
  its text, as ui-components' `variant="link"`: the label and name in the theme's link style
  (accent ink, underlined), with no box, pill, icon, chevron, icon link or remove button and no
  room reserved for one, so it wraps across rows and sits on the baseline like the words around
  it, alone, in Markdown and in Chat in both formats. With `links` the text is one link, named by
  the label and name and focusable once (on its first row), whose press, Enter or secondary click
  on any of its rows opens the menu of 1.7 (the same rows, glyphs, labels and destinations,
  headed by `links_menu`, or by the reference's text without one): at the pointer for a click,
  below the text for a key. A press that becomes a drag opens nothing. Without `links` the label
  links to `href` as 1.2 says, or is plain text. `Chip` and `Inline` keep their behaviour.
