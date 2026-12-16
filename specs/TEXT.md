# Link, badge, shortcut, separator

## RC-LINK-1 Link

- **1.1** Accent-ink text (secondary: the text color) that reports clicks and, with a URL, opens
  it through egui's `open_url` in a new tab.
- **1.2** Underline on hover and keyboard focus (default), always, or never; links that are not
  always underlined are medium weight. External links end in an arrow glyph. Disabled links are
  muted.

## RC-BADGE-1 Badge

- **1.1** A pill 18, 22 or 26 px tall in tone neutral, info, success, warning or danger and
  variant subtle (tinted wash and border), solid, outline or ghost, with an optional glyph.

## RC-BADGE-2 Count badge

- **2.1** `Badge::count(n)` shows a whole count, thousands grouped, centred in a pill at least as
  wide as it is tall, 6 px padded (4 px small). The subtle variant has no border: a 12% muted
  wash with muted text, or its tone's wash.
- **2.2** `max(m)` caps it: a count past `m` reads `m+`; `more(true)` reads `n+`. Assistive
  technology reads the uncapped count, or `n or more` with more beyond it.
- **2.3** A count of zero shows by default, as `showZero` does; `show_zero(false)` draws nothing
  and takes no room while the count is zero and nothing more is beyond it.

## RC-SHORTCUT-1 Shortcut

- **1.1** Keys pressed together as monospace keycaps whose bottom border is a pixel thicker, or
  as muted text; named to assistive technology as `Ctrl+K`.

## RC-SEPARATOR-1 Separator

- **1.1** A one-pixel border-colored rule across the width (or the row's height), with an
  optional muted label centered in a horizontal rule.
