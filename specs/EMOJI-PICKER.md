# Emoji Picker

`EmojiPicker` follows ui-components' Emoji Picker: it chooses a standard or custom emoji from a
search field, category tabs over a grid of emoji, the recently used emoji and a skin tone choice,
inline or in a popover from a button. It bundles ui-components' English emoji data and takes
everything host-specific as data: recent keys in and out, custom emoji as image URIs with
shortcodes, the skin tone, and which categories and emoji to offer.

egui draws text with monochrome fonts only, so the picker draws emoji as images: by default from
the system's color emoji font, as ui-components does in the browser (the `system-emoji`
feature), falling back to the bundled color Twemoji images (the `color-emoji` feature), or with
`art(EmojiArt::Font)` in the font's glyphs (5.1). The `full` feature turns both on.

Not ported: asynchronous loading and its messages (the data is bundled; a host passes another set
through `emoji`), the bundled translations, caller-composed parts and `renderEmoji`.

## RC-EMOJI-PICKER-1 Browsing and choosing

- **1.1** The picker is a `Dialog` named by `label`, else "Emoji picker", 320 by 380 px with a
  1 px border, the `--ref-radius` corners and the raised ground (`framed(false)` drops the
  border and ground). It holds a search field, then the category tabs or the search results,
  then a footer.
- **1.2** Without a query, a `TabList` named "Emoji categories" holds a tab for the recently used
  emoji when there are any, one for custom emoji when there are any, then one per offered
  category in order. Each tab shares the row's width, shows the category's icon emoji (or its
  first emoji when the font cannot draw the icon), is named by the category's name and shows it
  as a tooltip; the selected tab has the 2 px accent underline and is `selected`. The first tab
  is selected at first and the selection is kept by its id, so a recently used or custom tab that
  arrives later, as after a choice, is added before it without taking over; only when the
  selected tab goes does the first take its place. Left and Right move between tabs, Home and
  End to the ends, and the selected tab is the row's one Tab stop.
- **1.3** The selected tab's emoji show in a `Grid` named by the category (sm, strong, muted
  label above it, 4 px padding) in a section padded 4 px 8 px 8 px: eight square cells to a row,
  2 px apart and at most 64 px, each a `Row` named by the emoji's label (`:shortcode:` for a
  custom emoji without one) drawing the glyph in the current tone at the xl size, or a custom
  emoji's image at 22 px, or its `:shortcode:` while the image cannot load. The grid is one Tab
  stop holding an active emoji, which it names as its active descendant and rings with the
  focus inset while the keyboard moved focus there. Left, Right, Up and Down move the active
  emoji in two dimensions (Down from a row above a shorter last row lands on its last emoji),
  Home and End to the first and last, typed letters to the next label starting with them
  (not while Command or Alt is held; forgotten after a second); a click or Enter chooses. The arrows never leave the grid.
- **1.4** Choosing reports the selection once in `chosen`: for a standard emoji its record, the
  glyph and hexcode in the current tone and the tone applied (`Default` for one that takes
  none); for a custom emoji its record. The emoji's key then leads the recent list, at most 24
  long, one key per emoji (2.2).
- **1.5** The footer, 36 px under a 1 px border and padded 4 px 8 px, previews the emoji last
  hovered or focused: its glyph or image, 6 px, then its label (sm, truncated). It is painted
  only; the grid's active emoji already reads its name. `active` in the response reports it as
  choosing it would.
- **1.6** Only the rows in view are drawn; the grid scrolls on its own and scrolls the active
  emoji into view when keys move it. A frame makes at most eight new color images, so those a
  group, a search or a scroll shows for the first time appear over a few frames, each place blank
  until then. A host that draws `emoji_image_uri` itself sees egui's spinner for those frames
  unless it turns it off.

## RC-EMOJI-PICKER-2 Search, recent and custom emoji, skin tone

- **2.1** The search field is named and hinted "Search emoji". A non-blank query replaces the
  tabs with one grid named "Search results" holding the best 60 matches among the offered and
  custom emoji (4.2), or a `Status` reading "No results". `search_changed` reports each change.
  Down in the field moves focus to the grid's first emoji, Enter chooses the first emoji shown,
  and Escape empties the field or, when it is empty, closes an overlay around the picker.
- **2.2** Recent keys are a standard emoji's glyph in any tone or `:shortcode:` for a custom one,
  most recent first. Keys that match no offered emoji are skipped, as are keys naming an emoji
  already listed. `recent` gives the owner's list, which a choice updates; without it the picker
  keeps its own, in egui's persisted memory with `persist(true)` and the `persistence` feature.
  When a choice reorders the recent tab on show, the active emoji stays the chosen one.
- **2.3** `custom_emoji` adds image emoji, each with a `shortcode`, an image URI loaded by egui's
  image loaders, an optional `label` and `keywords`, under their own tab and to the search.
- **2.4** The footer holds a `RadioGroup` named "Skin tone" with six 22 px radios, 1 px apart
  (`Default`, `Light`, `Medium-light`, `Medium`, `Medium-dark`, `Dark`), each a raised hand in
  that tone; the checked one has the selected ground. Arrow keys move
  the choice. The tone is the owner's with `skin_tone`, else the picker's own, and applies to the
  grid, the preview and the selection (the recent key stays the plain glyph). `hide_skin_tones`
  hides the group, and so does a monochrome font that cannot draw a toned hand as one glyph
  (5.1).

## RC-EMOJI-PICKER-3 Popover and accessibility

- **3.1** `popover(&trigger, placement)` opens the picker in a popover from a button: a click on
  the trigger opens it against the trigger with focus in the search field, flush with the
  panel's border; choosing, Escape or a press outside closes it and focus returns to the
  trigger. The popover is then the dialog, named like the picker.
- **3.2** A picker shown again after it was away, in its popover or inline, starts afresh: no
  query, the first tab, no preview; the recently used emoji and the skin tone stay.
  `auto_focus` focuses the search field each time an inline picker comes to show; without
  it the picker moves no focus.

## RC-EMOJI-PICKER-4 Emoji data

- **4.1** The bundled set is ui-components' English data (`emoji-data.ts`, from Emojibase):
  every standard emoji in the nine categories with its glyph, hexcode, label, shortcodes,
  keywords, Emoji version and, for an emoji that takes a skin tone, its five toned glyphs.
  `tools/sync.mjs` writes it to `crates/components/src/emoji_picker/generated.txt` in the same
  compact text, which `parse_emoji_data` reads once.
- **4.2** `search_emoji` ranks entries by their best match: the emoji itself (without tones or
  variation selectors), shortcode exact, shortcode prefix, label exact, label prefix, shortcode
  substring, label substring, keyword exact, keyword prefix, keyword substring; ties sort by the
  folded label. Matching ignores case, accents and surrounding colons, and a blank query matches
  nothing. The picker builds the folded index once for its entries.
- **4.3** A skin tone applies only to an emoji that takes one; any other keeps its glyph and
  reports the `Default` tone.

## RC-EMOJI-PICKER-5 Offered emoji

- **5.1** `art` chooses how the picker draws each standard emoji, the tab icons, the preview
  and the tone hands; `EmojiArt::available` resolves what the build and platform allow.
  `EmojiArt::System`, the default with the `system-emoji` feature, draws the system's color
  emoji font. Natively that is the platform's own at its usual path (Apple Color Emoji on macOS,
  Segoe UI Emoji on Windows, Noto Color Emoji elsewhere), else the first installed of Apple
  Color Emoji, Segoe UI Emoji, Noto Color Emoji, Twemoji Mozilla, EmojiOne Color and JoyPixels
  (found with fontdb once; its shaping tables are copied once and the file is mapped for each
  glyph it draws, not copied), and an emoji is drawn when the font shapes its text (without
  variation selectors) to one glyph with a color outline (COLR version 0) or color bitmap (CBDT,
  sbix), shaped with harfrust, read with skrifa and filled with vello_cpu; two regional
  letters that are no flag of the emoji data stay text, and a black flag with unknown tags is
  the plain one. The native
  availability check excludes monochrome letters in mixed fonts such as Segoe UI Emoji.
  On the web it is
  the browser's emoji font stack, drawn on an offscreen canvas, and an emoji is drawn when
  ui-components' probe passes: something is drawn, red and blue fills draw it alike, and it is
  no wider than one emoji and a half. Each image is 1.25 em square with the glyph's em box
  centred (an emoji glyph is often wider than its em), drawn at 64 pixels per em and kept once
  drawn. An emoji the font does not draw falls back to its Twemoji image, and without a font, or
  without the feature, `System` is `Twemoji`; `system_emoji_font` names the font found.
  `EmojiArt::Twemoji`, with the `color-emoji` feature, draws the bundled Twemoji image of its
  glyph (matched as is, then without variation selectors), one em of its text size square,
  decoded from PNG by a loader the picker adds to egui's context once (`install_emoji_images`
  and `emoji_image_uri` let other widgets draw them too). In color the picker offers the emoji
  the system font or an image draws, which with Twemoji is every bundled emoji up to Emoji 17,
  sequences, flags and tones included. With `EmojiArt::Font`, or without either feature, it
  draws the font's glyphs and offers only the emoji its font family draws as one
  glyph: every code point but variation selectors has a glyph and the text is no wider than a
  quarter more than one emoji. Sequences joined by zero-width joiners, flags and keycaps that
  draw as several glyphs are then left out, and so is the skin tone choice when a toned hand
  does not draw as one. The result is kept per art and font family. egui's built-in fonts draw
  about half the bundled set, none of the tones and no flags; `font_family` draws and measures
  in a family the host set up. Custom emoji are never left out. The Twemoji graphics are
  Copyright Twitter, Inc and other contributors, licensed under CC-BY 4.0.
- **5.2** `emoji_version` leaves out the standard emoji newer than that Emoji version; emoji
  without a version stay.
- **5.3** `categories` chooses the standard categories offered, in the order given, for the
  tabs and the search; the recently used and custom tabs keep their place first.
- **5.4** `filter_emoji` keeps only the standard emoji for which it returns `true`: the others
  show nowhere, the recent tab included.
- **5.5** `install_color_emoji` draws emoji in all egui text in color, as ui-components' text is
  in the browser: a glyph rasterizer egui asks before its fonts takes each grapheme cluster with
  emoji presentation (UTS #51: emoji by default, an emoji selector U+FE0F, a tone sequence) and
  draws it with the system font when it draws it, else as its Twemoji image, 1.25 em square and
  as wide, its middle 0.34 em above the baseline, never tinted by the text color. A cluster with
  a text selector (U+FE0E) and anything else stay with the fonts. Labels, text boxes, Markdown,
  the comment thread, the composers and reaction chips draw through it; the widgets that show
  emoji install it themselves, once per context. `EmojiArt::Font` draws and measures its glyphs
  with U+FE0E, so it keeps the monochrome glyphs.
