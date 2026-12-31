# Features

The Cargo features of `rusty-components`, `rusty-theme` and `rusty-labs`. The
[README](../README.md#size-and-features) gives what each one costs in crates and size.

## RC-FEATURES-1 Widget families

- **1.1** Without default features the crate has every widget this section does not name: actions
  and menus, fields and pickers, forms, layouts, navigation, display pieces, overlays, lists,
  trees and the emoji picker. A widget behind a feature that is off is not exported.
- **1.2** `charts` adds the bar, line, scatter, donut and event charts, the sparkline, the calendar
  heatmap and the linked line chart ([CHART](CHART.md)).
- **1.3** `data-views` adds the [table](TABLE.md), [pivot table](PIVOT-TABLE.md),
  [timeline](TIMELINE.md), [calendar view](CALENDAR-VIEW.md), [board](BOARD.md),
  [dashboard grid](DASHBOARD-GRID.md), [filter bar](FILTER-BAR.md),
  [condition builder](CONDITION-BUILDER.md), [facet list](FACET-LIST.md),
  [transfer list](TRANSFER-LIST.md), [relation matrix](RELATION-MATRIX.md),
  [relation columns](RELATION-COLUMNS.md) and [time zone field](TIME-ZONE-FIELD.md).
- **1.4** `canvas` adds the [diagram canvas](DIAGRAM-CANVAS.md),
  [state machine views](STATE-MACHINE-VIEW.md), [annotation layer](ANNOTATION-LAYER.md),
  [image hotspots](IMAGE-HOTSPOTS.md) and [signature pad](SIGNATURE-PAD.md). The layered graph
  layout (`layout_layered_graph`) is there without it.
- **1.5** `compare` adds the [diffs](DIFF.md), [text diff](TEXT-DIFF.md),
  [tree compare](TREE-COMPARE.md), [merge view](MERGE-VIEW.md) and
  [redline compare](REDLINE-COMPARE.md).
- **1.6** `codes` adds the [QR code](QR-CODE.md) and the [barcode](BARCODE.md).
- **1.7** `code` adds the [code block](CODE-BLOCK.md), the [code editor](CODE-EDITOR.md) with its
  JSON editing and the [expression field](EXPRESSION-FIELD.md). The
  [completion list](COMPLETION-LIST.md) is there without it.
- **1.8** `math` adds the [math preview and math field](MATH-PREVIEW.md), with the font of the letters
  math styles (RC-THEME-3.4).
- **1.9** `rich-text` adds the [rich text editor](RICH-TEXT-EDITOR.md).
- **1.10** `pdf` adds the [PDF viewer](PDF-VIEWER.md) with the standard fonts. `pdf-cmaps` turns
  `pdf` on and adds the predefined character maps of Chinese, Japanese and Korean fonts, for files
  that name one instead of embedding their own (RC-PDF-VIEWER-2.7); the labs leave it out.
- **1.11** `conversation` turns `code` and `compare` on and adds [Markdown](MARKDOWN.md), the
  [chat](CHAT.md) family, the [comment thread](COMMENT-THREAD.md), the
  [comment](COMMENT-COMPOSER.md) and [message](MESSAGE-COMPOSER.md) composers, the
  [message reference](MESSAGE-REFERENCE.md) and the [message scroller](MESSAGE-SCROLLER.md). The
  plain bubble and message ([CONVERSATION](CONVERSATION.md)) are there without it. Math in messages
  and comments is typeset only with `math` too; without it the source shows as written.

## RC-FEATURES-2 Fonts, emoji and data

- **2.1** `geist` and `fallback-fonts` choose the text fonts (RC-THEME-3.1, RC-THEME-3.3).
- **2.2** `monochrome-emoji` turns on egui's emoji fonts, which draw `EmojiArt::Font`.
- **2.3** `system-emoji` and `color-emoji` choose what draws emoji in color (RC-EMOJI-PICKER-5.1).
  With neither, emoji draw in the font's glyphs, which are boxes unless `monochrome-emoji` or the
  application supplies an emoji font.
- **2.4** `time-zones` bundles the IANA time zone database for `data-views` and `conversation`, and
  does nothing without one of them. `system-time-zones` reads the system's database on Unix
  instead, for use with `time-zones` off. With neither on, Unix knows only UTC; Windows and the web
  bundle the database in any case.
- **2.5** `persistence` keeps kept widget state (split view and dock panel sizes,
  drafts, finished tours) in egui's persisted memory, which eframe saves between runs.
- **2.6** `picture-loader` adds `install_picture_loader` and `decode_picture`
  (RC-PICTURE-LOADER-1). Without it a host that shows pictures installs a loader of its own; with no
  loader at all images, avatars and comment pictures draw none.
- **2.7** `picture-formats` adds TIFF, PNM and TGA to that loader (RC-PICTURE-LOADER-1.4), and turns
  `picture-loader` on.

## RC-FEATURES-3 Defaults

- **3.1** `geist` and `fallback-fonts` are on by default, and nothing else: features add up across a
  build, so a dependency that keeps the defaults brings no widget family with it.
- **3.2** `full` turns on every feature but `persistence` and `system-time-zones`.
- **3.3** `rusty-theme` has `geist` and `fallback-fonts`, both on by default, and `math`, off by default.
- **3.4** `rusty-labs` has `a11y`, off by default (specs/LABS.md, Tools and process).

The lint gate compiles the crate with every feature, with `full`, with the defaults, without them
and with each feature that changes its source alone; the test gate runs the tests with `full` and
`persistence` and with no feature (`crates/components/tests/it/main.rs` names the feature of each
test module).
