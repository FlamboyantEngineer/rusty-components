# Link, badge, shortcut, separator

Not ported for the link: options of its own for an action and for the disabled state
(UIC-LINK-2.3, 2.4). A `Link` without a URL only reports its press, so the caller runs the action,
and `ui.add_enabled` disables a link.

## RC-LINK-1 Link

- **1.1** Accent-ink text (secondary: the text color) that reports clicks and, with a URL, opens
  it through egui's `open_url` as a browser does: in the same tab, or in a new one while Ctrl (Cmd
  on a Mac) is held.
- **1.2** Underline always (the default), on hover and keyboard focus, or never. A standalone link
  (`standalone(true)`, `isStandalone`) is medium weight and defaults to the hover underline; a
  link in text that is not always underlined is medium weight too. External links end in an
  arrow glyph. Disabled links are muted.
- **1.3** An address that would run as script (`javascript:`, `vbscript:`) opens nothing, here and
  wherever a widget opens an address its owner gave (a row, a card, a menu row); the press is
  still reported.
- **1.4** An external link opens in a new tab, and with a URL its name ends in "(opens in a new
  tab)"; a disabled one opens nothing and does not say so (UIC-LINK-2.2).
- **1.5** A link is one line. With `.wrap(true)` it goes on over more lines where the room ends,
  each underlined, the arrow of an external link after the last; the whole block takes the press.

## RC-LINK-2 Host links

ui-components follows a link to its own page through the provider's `navigate`
(UIC-PROVIDER-5.2). egui knows no page origin, so the host names its own links with a predicate.

- **2.1** `set_host_links(ctx, accepts)` is one policy for every widget that opens a link: a link,
  a row or a card with an address, Markdown and the reference chips in it, a message reference,
  comment text and a comment thread, chat and its parts, citations, the redline comparison and the
  links of a PDF. A link `accepts` answers `true` for is never opened, on the desktop and in a web
  page alike: the widget reports it as it reports any followed link (`clicked_link`, `opened`,
  `clicked`). Other links open as before; without a policy every link does.
- **2.2** `host_link_followed(ctx)` reports the accepted link followed in the pass, whichever
  widget the reader followed it in. `clear_host_links(ctx)` removes the policy.

## RC-LINK-3 Host schemes

Authored text keeps only links with a web, mail or phone address, or a relative one. A host whose
texts name its own records by a scheme, such as `[Item 12](item:12)`, lists that scheme.

- **3.1** `link_schemes(&["item"])` on `Markdown`, `CommentText`, `CommentThread`, `ChatParts` and
  `Chat` keeps links of those schemes, in any case, as links. A followed one is only reported, as
  any followed link is (`clicked_link`): the platform never opens it, whatever `set_host_links`
  says, nor one of a reference chip inside those texts. `javascript`, `vbscript`, `data`, `file`,
  `blob` and `about` stay refused though listed, as does an address with a control character. A
  widget's schemes hold for the texts it contains, those a host draws in a thread's `body`
  included.

## RC-BADGE-1 Badge

- **1.1** A pill 18, 22 or 26 px tall in tone neutral, info, success, warning or danger and
  variant subtle (tinted wash and border), solid, outline or ghost, with an optional glyph. The
  1 px border is part of its width, as `box-sizing: border-box` makes it.
- **1.2** The shadcn flavor draws `labs/shadcn/badge.css`, counts included: a middle badge is 20 px
  tall in the xs type with 12 px glyphs, 6 px before one. Subtle and solid badges have no edge:
  neutral ones fill with the surface and with the accent, toned ones with 10% of the tone (danger
  20% in dark) under text in the tone, and with the tone. An outline badge has the border and the
  text color in every tone.

## RC-BADGE-2 Count badge

- **2.1** `Badge::count(n)` shows a whole count, thousands grouped, centred in a pill at least as
  wide as it is tall, 6 px padded (4 px small). The subtle variant has no border: a 12% muted
  wash with muted text, or its tone's wash.
- **2.2** `max(m)` caps it: a count past `m` reads `m+`; `more(true)` reads `n+`. Assistive
  technology reads the uncapped count, or `n or more` with more beyond it.
- **2.3** A count of zero shows by default, as `showZero` does; `show_zero(false)` draws nothing
  and takes no room while the count is zero and nothing more is beyond it.

## RC-STATUS-DOT-1 Status dot

- **1.1** `StatusDot::new(tone, description)` is a 6 px dot in the tone's fill that a widget draws on
  the thing it is about: a [tab](CHOICE.md) (RC-TABS-1.13) or a [tree](TREE.md) row (RC-TREE-3.12).
  It never stands without its words: the description is part of the accessible description of the
  tab or row.
- **1.2** The description shows in a tooltip while the pointer rests on the dot. The dot takes no
  press and no focus: a press on it is one on the tab or row under it.

## RC-SHORTCUT-1 Shortcut

- **1.1** Keys pressed together as muted text in the surrounding type (the default, as
  `appearance` defaults to `text`), or with `keycaps(true)` as monospace keycaps whose bottom
  border is a pixel thicker; named to assistive technology as `Ctrl+K`. Key names read as
  ui-components reads them: a single letter upper case, `Esc` as `Escape`, `Up` as `ArrowUp`.

- **1.2** A shortcut reads as the platform writes it, here and wherever a widget shows one (menu
  rows, the command palette, the rich text toolbar): `Ctrl` is the primary modifier, Command on a
  Mac and Control elsewhere, `Control` the Control key everywhere. A Mac draws `⌃⌥⇧⌘` without
  separators (`⇧⌘K`), or their names joined by `+` while the fonts lack them; other platforms
  `Ctrl+Shift+K` (UIC-SHORTCUT-1.1, 1.2). Text without a modifier shows as written.

## RC-SEPARATOR-1 Separator

- **1.1** A one-pixel border-colored rule across the width (or the row's height), with an
  optional muted label centered in a horizontal rule, 12 px above and below it, or 8 px at each
  side of a vertical one, unless `spacing` says otherwise. Only the solid rule is ported, not the
  dashed, dotted and wiggly ones.
- **1.2** A rule is decoration, with no node of its own for assistive technology, whose only
  separator is the movable bar between panes; its label is text.

## RC-FORMAT-1 Numbers

- **1.1** `format::integer(u64)` writes a whole count as the widgets write counts and
  `Intl.NumberFormat('en')` writes integers: a comma before every third digit from the right
  (`1,234,567`). ui-components leaves this to the browser's `Intl.NumberFormat`.
