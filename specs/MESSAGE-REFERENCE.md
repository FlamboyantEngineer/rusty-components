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
  which a press or Enter follows through egui's `open_url` (in a new tab when `external` or the
  destination is absolute) and the response reports in `opened`. `label_link: false` keeps the
  label from linking, so only the icon links navigate.
- **1.3** Icon links: each of `links` draws, after the label and before the description, as a
  small icon-only ghost link (1.5em square) with the host's glyph (`MessageReferenceLink::icon`,
  any `Glyph`, such as `Glyph::outline` with the host's own path), named by its `label`, which
  is also its tooltip. A press or Enter follows its `href` as 1.2 does, in a new tab with
  `external`, and reports it in `opened`. Each link takes focus in turn after the label. They
  serve a record that opens in several places, such as one link per editor.
- **1.4** Alone: `MessageReference` frames the chip as `.ui-message-reference` (field fill,
  1 px field border, the default radius, padding 0.125em 0.375em, gap 0.25em). `.removable(true)`
  adds an extra-small remove button named "Remove <label>", which `removed` reports.
