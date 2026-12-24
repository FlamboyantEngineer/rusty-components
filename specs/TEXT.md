# Link, badge, shortcut, separator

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

## RC-BADGE-1 Badge

- **1.1** A pill 18, 22 or 26 px tall in tone neutral, info, success, warning or danger and
  variant subtle (tinted wash and border), solid, outline or ghost, with an optional glyph. The
  1 px border is part of its width, as `box-sizing: border-box` makes it.

## RC-BADGE-2 Count badge

- **2.1** `Badge::count(n)` shows a whole count, thousands grouped, centred in a pill at least as
  wide as it is tall, 6 px padded (4 px small). The subtle variant has no border: a 12% muted
  wash with muted text, or its tone's wash.
- **2.2** `max(m)` caps it: a count past `m` reads `m+`; `more(true)` reads `n+`. Assistive
  technology reads the uncapped count, or `n or more` with more beyond it.
- **2.3** A count of zero shows by default, as `showZero` does; `show_zero(false)` draws nothing
  and takes no room while the count is zero and nothing more is beyond it.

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
  optional muted label centered in a horizontal rule.
- **1.2** A rule is decoration, with no node of its own for assistive technology, whose only
  separator is the movable bar between panes; its label is text.
