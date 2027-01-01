# rusty-components

[![CI](https://github.com/FlamboyantEngineer/rusty-components/actions/workflows/ci.yml/badge.svg?branch=dev)](https://github.com/FlamboyantEngineer/rusty-components/actions/workflows/ci.yml)

Widgets for [egui](https://github.com/emilk/egui) that follow one design system, in light and dark:
from buttons, fields and menus to tables, charts, a code editor, a PDF viewer and a chat. They port
the design and behaviour of ui-components, a web component library, and work natively and on the web.

![Buttons, an open dropdown menu, closable tabs and radio groups, in light and dark](docs/images/controls.webp)

![A date field with its calendar, a color field with its picker and number fields with units, in light and dark](docs/images/fields.webp)

![A sortable table and a timeline in light, a board with lanes in dark](docs/images/data-views.webp)

![A grouped bar chart in light, a linked line chart with cursors and a band in dark](docs/images/charts.webp)

![A code editor with diagnostics in light, a text diff and a diagram canvas in dark](docs/images/editors.webp)

![An assistant chat in light, a tool call asking for approval and a comment thread in dark](docs/images/conversation.webp)

These are screenshots of the labs ([how they are made](docs/images/README.md)).

## The crates

| Crate | What it holds |
| --- | --- |
| `rusty-components` | The widgets, under the names ui-components gives them |
| `rusty-theme` | The design tokens (colors, type, sizes, radii, shadows, motion) as egui styles for light and dark, in two looks: the reference stylesheet and shadcn/ui's neutral theme, whose own shapes the basic controls take (RC-THEME-1.3); the Geist fonts |
| `rusty-labs` | A lab per widget, native and on the web: every variant, size and state |

egui's own widgets (labels, sliders, windows, scroll bars) pick up the theme too. For the theme
without the widgets, depend on `rusty-theme` alone.

## What is supported

| | |
| --- | --- |
| egui | 0.38 |
| Rust | 1.95 or later, edition 2024 |
| Platforms | Windows, macOS, Linux and the web (WASM) |
| Accessibility | Names, roles, states and values through egui's AccessKit support; keyboard use of every widget; reduced motion |
| Language | English texts, dates and numbers. Other locales are not supported |
| Right-to-left | Not supported: layouts read left to right |
| Files | File fields report what the reader asks for; the application opens the file chooser |
| Drawing the Geist fonts lack | egui's fonts, the system's color emoji font, or fonts the application adds |

What a widget leaves out of its ui-components original is listed in its specification.

## Widgets

The [specifications](specs/README.md) describe every widget. By family:

| Family | Widgets |
| --- | --- |
| Actions | [button, toggle button, button group](specs/BUTTON.md), [dropdown, context menu, menubar, select](specs/MENU.md), [action row](specs/ACTION-ROW.md), [floating toolbar](specs/FLOATING-TOOLBAR.md), [command palette](specs/COMMAND-PALETTE.md), [zoom control](specs/ZOOM-CONTROL.md), [reaction bar](specs/REACTION-BAR.md), [drag handle](specs/DRAG-HANDLE.md) |
| Text and choice | [input, text field](specs/TEXT-FIELD.md), [textarea](specs/TEXTAREA.md), [input group](specs/INPUT-GROUP.md), [inline text field](specs/INLINE-TEXT-FIELD.md), [inline edit](specs/INLINE-EDIT.md), [search field](specs/SEARCH-FIELD.md), [number field, exact decimals](specs/NUMBER-FIELD.md), [pin input](specs/PIN-INPUT.md), [masked text field](specs/MASKED-TEXT-FIELD.md), [tags input](specs/TAGS-INPUT.md), [tag group](specs/TAG-GROUP.md), [checkbox, radio, switch, segments, tabs](specs/CHOICE.md), [choice group](specs/CHOICE-GROUP.md), [checkbox matrix](specs/CHECKBOX-MATRIX.md), [boolean field](specs/BOOLEAN-FIELD.md), [rating](specs/RATING-FIELD.md) |
| Pickers | [combobox](specs/COMBOBOX.md), [select field](specs/SELECT-FIELD.md), [cascader field](specs/CASCADER-FIELD.md), [people picker](specs/PEOPLE-PICKER.md), [date time field](specs/DATE-TIME-FIELD.md), [multi date field](specs/MULTI-DATE-FIELD.md), [relative date field](specs/RELATIVE-DATE-FIELD.md), [period field](specs/PERIOD-FIELD.md), [color field](specs/COLOR-FIELD.md), [color swatch](specs/COLOR-SWATCH.md), [grid size picker](specs/GRID-SIZE-PICKER.md), [character grid](specs/CHARACTER-GRID.md), [emoji picker](specs/EMOJI-PICKER.md), [asset picker](specs/ASSET-PICKER.md), [file field](specs/FILE-FIELD.md), [file upload](specs/FILE-UPLOAD.md) |
| Forms | [field](specs/FIELD.md), [form](specs/FORM.md), [form layout](specs/FORM-LAYOUT.md), [problem list](specs/PROBLEM-LIST.md), [property panel](specs/PROPERTY-PANEL.md), [four-side property strip](specs/FOUR-SIDE-PROPERTY-STRIP.md), [settings](specs/SETTINGS-DIALOG.md), [wizard](specs/WIZARD.md), [questionnaire](specs/QUESTIONNAIRE.md) |
| Layout | [stack, cluster, grid, toolbar row, status bar](specs/LAYOUT.md), [split view](specs/SPLIT.md), [split tabs](specs/SPLIT-TABS.md), [dock panel](specs/DOCK-PANEL.md), [scroll region](specs/SCROLL-REGION.md), [section header, section, headings, expand toggle](specs/SECTION.md), [disclosure, accordion](specs/DISCLOSURE.md), [card, card grid](specs/CARD.md) |
| Navigation | [breadcrumb](specs/BREADCRUMB.md), [navigation menu](specs/NAVIGATION-MENU.md), [navigation rail](specs/NAVIGATION-RAIL.md), [outline](specs/OUTLINE.md), [overflow list](specs/OVERFLOW-LIST.md), [carousel](specs/CAROUSEL.md), [find bar](specs/FIND-BAR.md), [search pane](specs/SEARCH-PANE.md) |
| Lists and trees | [list, list view](specs/LIST-ROW.md), [tree](specs/TREE.md), [prose table, segmented bar, pagination, load more](specs/COLLECTIONS.md), [step list editor](specs/STEP-LIST-EDITOR.md) |
| Display and feedback | [link, badge, shortcut, separator](specs/TEXT.md), [marker, label, meta line, skeleton](specs/CONTENT.md), [image, text match](specs/CONTENT-MEDIA.md), [avatar, avatar group, user identity](specs/PEOPLE.md), [spinner, progress bar, seek bar](specs/PROGRESS.md), [steps, description list, relative time](specs/STEPS.md), [banner, inline error, empty state, save status, copy button](specs/FEEDBACK.md), [bubble, message](specs/CONVERSATION.md), [trace](specs/TRACE.md), [attribution](specs/ATTRIBUTION.md), [attachments](specs/ATTACHMENT.md), [media viewer](specs/MEDIA-VIEWER.md), [glyphs](specs/GLYPHS.md) |
| Overlays | [tooltip](specs/TOOLTIP.md), [popover](specs/POPOVER.md), [hover card](specs/HOVER-CARD.md), [dialog, confirmation](specs/DIALOG.md), [drawer](specs/DRAWER.md), [toast](specs/TOAST.md), [tour](specs/TOUR.md), [loading overlay](specs/LOADING-OVERLAY.md), [unsaved changes guard](specs/UNSAVED-CHANGES.md), [announcer](specs/ANNOUNCER.md) |
| Charts (`charts`) | [bar, line, donut, scatter and event charts, linked line chart, calendar heatmap, sparkline, numeric color legend](specs/CHART.md) |
| Data views (`data-views`) | [table](specs/TABLE.md), [pivot table](specs/PIVOT-TABLE.md), [timeline](specs/TIMELINE.md), [calendar view](specs/CALENDAR-VIEW.md), [board](specs/BOARD.md), [dashboard grid](specs/DASHBOARD-GRID.md), [filter bar](specs/FILTER-BAR.md), [condition builder](specs/CONDITION-BUILDER.md), [facet list](specs/FACET-LIST.md), [transfer list](specs/TRANSFER-LIST.md), [relation matrix](specs/RELATION-MATRIX.md), [relation columns](specs/RELATION-COLUMNS.md), [time zone field](specs/TIME-ZONE-FIELD.md) |
| Canvases (`canvas`) | [diagram canvas](specs/DIAGRAM-CANVAS.md), [state machine graph and sequence](specs/STATE-MACHINE-VIEW.md), [annotation layer](specs/ANNOTATION-LAYER.md), [image hotspots](specs/IMAGE-HOTSPOTS.md), [signature pad](specs/SIGNATURE-PAD.md) |
| Comparison (`compare`) | [diff functions](specs/DIFF.md), [text diff](specs/TEXT-DIFF.md), [tree compare](specs/TREE-COMPARE.md), [merge view](specs/MERGE-VIEW.md), [redline compare](specs/REDLINE-COMPARE.md) |
| Code and math (`code`, `math`) | [code block](specs/CODE-BLOCK.md), [code editor](specs/CODE-EDITOR.md), [completion list](specs/COMPLETION-LIST.md), [expression field](specs/EXPRESSION-FIELD.md), [math preview and field](specs/MATH-PREVIEW.md) |
| Documents (`rich-text`, `pdf`) | [rich text editor](specs/RICH-TEXT-EDITOR.md), [PDF viewer](specs/PDF-VIEWER.md) |
| Conversation (`conversation`) | [chat](specs/CHAT.md), [transcript](specs/CHAT-TRANSCRIPT.md), [message parts](specs/CHAT-PARTS.md), [reasoning, steps and plans](specs/CHAT-ACTIVITY.md), [tool calls](specs/CHAT-TOOL-CALL.md), [sources](specs/CHAT-SOURCES.md), [questions](specs/CHAT-QUESTION.md), [message actions](specs/CHAT-MESSAGE-ACTIONS.md), [model picker](specs/CHAT-MODEL-PICKER.md), [voice](specs/CHAT-VOICE.md), [approval picker](specs/CHAT-APPROVAL-PICKER.md), [reply stream](specs/CHAT-STREAM.md), [chat controller](specs/CHAT-CONTROLLER.md), [conversation list](specs/CHAT-LIST.md), [message composer](specs/MESSAGE-COMPOSER.md), [message scroller](specs/MESSAGE-SCROLLER.md), [record chip](specs/MESSAGE-REFERENCE.md), [comment thread](specs/COMMENT-THREAD.md), [comment composer](specs/COMMENT-COMPOSER.md), [Markdown](specs/MARKDOWN.md) |
| Codes (`codes`) | [QR code](specs/QR-CODE.md), [barcode](specs/BARCODE.md) |

## Use

```toml
[dependencies]
rusty-components = { git = "https://github.com/FlamboyantEngineer/rusty-components", features = ["charts", "code"] }
```

or, with a checkout beside the application, `path = "../rusty-components/crates/components"` in
place of `git`. The basic widgets are always there; a family with a name in parentheses above is
behind that feature, and `features = ["full"]` turns everything on ([what each one
costs](#size-and-features)). Use the same egui version: the widgets draw into the application's own
`egui::Ui`.

Install the theme once, then add widgets to any `egui::Ui`:

```rust
use rusty_components::{Button, DropdownMenu, Glyph, MenuItem, Variant, theme};

/// Once, at startup: in eframe's app creator, with `&cc.egui_ctx`.
fn setup(ctx: &egui::Context) {
    theme::install(ctx, theme::Flavor::Reference);
}

fn toolbar(ui: &mut egui::Ui) {
    if ui.add(Button::new("Save").variant(Variant::Primary)).clicked() { /* … */ }
    DropdownMenu::new("Edit").show(ui, |menu| {
        if menu.item("Undo").clicked() { /* … */ }
        menu.separator();
        if menu.add(MenuItem::new("Delete").glyph(Glyph::Trash)).clicked() { /* … */ }
    });
}
```

A field for an exact decimal, read on Enter or on leaving it:

```rust
use rusty_components::{Decimal, NumberField};

fn level(ui: &mut egui::Ui, level: &mut Option<Decimal>) {
    let edit = NumberField::new("Level", level)
        .min(10).max(6000).step(10)
        .end_adornment("mV")
        .show_stepper(true)
        .show(ui);
    if edit.entered && !edit.validation.is_invalid() { /* submit *level */ }
}
```

An application frame with a panel docked at the end:

```rust
use rusty_components::{DockPane, DockPanel, Glyph};

fn frame(ui: &mut egui::Ui) {
    let dock = DockPanel::new("details", "Details")
        .pane(DockPane::new("properties", "Properties").glyph(Glyph::AdjustmentsHorizontal))
        .pane(DockPane::new("comments", "Comments").glyph(Glyph::ChatBubbleLeft).count(3))
        .show(ui, |pane| {
            let text = if pane.id() == "comments" { "No comments yet." } else { "Properties" };
            pane.content(|ui| { ui.label(text); });
        });
    dock.main(ui, |ui| { ui.label("The main content, beside the panel"); });
}
```

A bar chart with a legend, tooltips, keyboard values and a table view (feature `charts`):

```rust
use rusty_components::{BarChart, BarSeries, Reference, Tone};

fn crates_sold(ui: &mut egui::Ui) {
    let chart = BarChart::new("crates", "Crates sold")
        .categories(["Q1", "Q2", "Q3", "Q4"])
        .series(BarSeries::new("apples", "Apples", [42.0, 55.0, 61.0, 48.0]))
        .series(BarSeries::new("pears", "Pears", [24.0, 31.0, 28.0, 35.0]))
        .reference(Reference::line("goal", "Goal", 50.0).tone(Tone::Info))
        .show(ui);
    if let Some(_value) = chart.active { /* the hovered or focused value */ }
}
```

Channels on one shared x axis, with cursors A and B and a readings table (feature `charts`):

```rust
use rusty_components::{LinkedChannel, LinkedLineChart};

fn capture(ui: &mut egui::Ui, wave: &[(f64, f64)]) {
    let response = LinkedLineChart::new("capture", "Capture")
        .channel(LinkedChannel::new("v", "Voltage", wave.to_vec()).unit("V").threshold(0.5))
        .format_x(|t| format!("{t:.2} s"))
        .x_label("Time")
        .show(ui);
    if response.changed { /* response.cursors moved */ }
}
```

Enable the `persistence` feature to keep split view and dock panel sizes, drafts and recent emoji in
egui's persisted memory, which eframe saves between runs. The emoji picker draws emoji in the system's color
emoji font, as ui-components does (`system-emoji`: fontdb and egui's own text crates natively, a canvas
on the web), and falls back to the bundled color Twemoji images (`color-emoji`).

With `conversation`, a focused `MessageComposer` or `Chat` that accepts files reports pasted
images in `pasted_files` when the integration sends `egui::Event::PasteImage`. Supply
`clipboard_files` to read a platform file list on paste. Return an empty list to keep text
paste working. A pasted picture carries a `thumbnail_url` that shows at once; build its
attachment with `ChatFile::attachment`. In a web page the composer decodes pasted pictures itself,
since eframe passes only text. With an upload handler, `ChatController::apply` attaches the files
automatically, and `ChatController::poll` frees a pasted picture once its file is removed or its
upload gives a thumbnail of its own. A host that keeps the files itself calls
`egui::Context::forget_image` with the `thumbnail_url` when it no longer shows it, or the copy (up
to 4 MB) stays until the application ends.
See [pasting files](specs/MESSAGE-COMPOSER.md#rc-message-composer-3-conversations).

## Building

Use the [clean build entry point](BUILDING.md) for every workspace build, check, lint, test,
run or benchmark. Python 3.11+, Git and Cargo are required. A fresh local build is intentional
on every invocation. In Windows PowerShell, replace `python3` with `py -3`.

```sh
python3 tools/clean-build.py --preview
python3 tools/clean-build.py check --workspace
python3 tools/clean-build.py test --workspace --features rusty-components/full
```

## Labs

```sh
python3 tools/clean-build.py run -p rusty-labs                          # all labs behind a picker
python3 tools/clean-build.py run -p rusty-labs -- select --theme dark   # opened on one lab
tools/build-web.sh                                  # the same labs for the web, in dist/web/
```

Pick a lab in the bar's picker, or pass its id (the picker's ids are the `?lab=` values of the
web labs). The web build uses the small `web` profile; `tools/build-web.sh --debug` keeps
function names for reading a panic in the browser console.

## Size and features

The defaults are the text fonts, `geist` and `fallback-fonts`. An application names the families it
shows, and turns the defaults off when it brings its own fonts:

```toml
rusty-components = { git = "…", features = ["code"] }
rusty-components = { git = "…", features = ["full"] }                            # everything
rusty-components = { git = "…", default-features = false, features = ["code"] }  # own fonts
```

Emoji need `system-emoji`, `color-emoji` or `monochrome-emoji`, or an emoji font the application
installs: without one the emoji picker and the reactions draw boxes. A desktop application that
shows time zones wants `time-zones` too.

Measured with a minimal eframe app (release, stripped, x86-64 Linux; the app without this library is
12.6 MB and 251 crates). One `Button` with no features costs 0.5 MB and 5 crates; with `full`
2.2 MB and 116 crates. Showing Markdown with `full` costs 9.6 MB, of which 4.9 MB
are the Twemoji images: an app that leaves out `color-emoji` draws emoji with the system's font.

"Crates" counts what a feature alone adds on Linux to the 65 crates of a build without features,
egui's included; features share crates, and `full` comes to 175.

| Feature | What it adds | Dependencies | Crates | Size |
| --- | --- | --- | ---: | --- |
| `geist` (default) | Geist and Geist Mono, installed by `theme::install` |  | 0 | 0.56 MB |
| `fallback-fonts` (default) | egui's Hack and Ubuntu Light behind Geist, for the glyphs it lacks |  | 1 | 0.7 MB in apps without egui's `default_fonts` |
| `monochrome-emoji` | egui's emoji fonts, for the monochrome emoji drawing |  | 1 | 0.74 MB |
| `color-emoji` | the Twemoji images (3,994 PNGs) | twemoji-assets, png | 9 | 4.9 MB once emoji are drawn |
| `system-emoji` | emoji drawn with the system's color emoji font | fontdb, png | 14 |  |
| `picture-loader` | `install_picture_loader`, which decodes the PNG, JPEG, GIF, BMP and WebP pictures of images, avatars and comments; without it the host installs a loader of its own | image | 19 |  |
| `picture-formats` | TIFF, PNM and TGA pictures for that loader, which it turns on | image | 24 |  |
| `charts` | the charts, sparklines, heatmap and linked line charts |  | 0 |  |
| `data-views` | table, pivot table, timeline, calendar, board, dashboard grid, filter bar, condition builder, facet and transfer lists, relation matrix and columns, time zone field | jiff | 2 |  |
| `canvas` | diagram canvas, state machine views, annotation layer, image hotspots, signature pad |  | 0 |  |
| `compare` | text, tree, block and redline comparison, merge view |  | 0 |  |
| `codes` | QR code, barcode |  | 0 |  |
| `rich-text` | the rich text editor | canvist, serde_json | 46 |  |
| `math` | the math preview, with its script, Fraktur, double-struck and bold Greek letters | pulldown-latex | 2 | 54 kB for the letters |
| `code` | code block, code editor, JSON editing, expression field | regex-automata, serde_json | 7 |  |
| `conversation` | Markdown, chat, comments, composers, message scroller (with `code` and `compare`) | pulldown-cmark, jiff | 11 | Markdown alone 1.0 MB |
| `time-zones` | the IANA time zone database on every platform, for `data-views` and `conversation` | jiff's bundle | 0 | 0.2 MB once zones are read |
| `pdf` | the PDF viewer | hayro | 35 |  |
| `pdf-cmaps` | the predefined character maps of Chinese, Japanese and Korean fonts in PDFs; without it such text is missing, and the viewer says so | hayro | 39 (with `pdf`) | 0.45 MB |
| `persistence` (not in `full`) | split view and dock panel sizes kept by eframe | serde | 7 |  |
| `system-time-zones` (not in `full`) | reads `/usr/share/zoneinfo` instead of bundling; use without `time-zones` |  | 0 |  |

The bundled text fonts lack many math signs (`∇`, `∈`, `∀`, `⇒`, `ℝ` and others, which draw as boxes;
the math preview has its own `ℝ` and other styled letters):
an application that shows math turns on eframe's `system_fonts`, or adds a math font to
`egui::FontDefinitions`.

The linker drops widgets an app does not call, so a feature mostly costs build time until its
widgets are used. `charts`, `data-views`, `canvas`, `compare` and `codes` together are a third of
the source, which an application of basic widgets need not compile. For a small release binary:

```toml
[profile.release]
opt-level = "s"
lto = "fat"
codegen-units = 1
panic = "abort"
strip = true
```

Widgets that take lists or data each frame copy what they are given: build long option lists,
rows and chart channels once and keep them, rather than rebuilding them every frame.

## Updating the tokens

With a ui-components checkout beside this one:

```sh
cd tools && npm install && npm run sync   # rewrites the generated tokens and glyphs
```

## Documentation

- [specs/](specs/README.md): what every widget does, as numbered requirements.
- API documentation: `python3 tools/clean-build.py doc --no-deps --workspace --all-features`, then
  open `.rc-build/target/doc/rusty_components/index.html`.
- [CONTRIBUTING.md](CONTRIBUTING.md): how to add or change a widget.

## License

[MIT](LICENSE). The embedded Geist fonts are under the SIL Open Font License 1.1
([text](crates/theme/fonts/OFL.txt)), and so are the math letters, cut from STIX Two Math
([text](crates/theme/fonts/RustyMath-OFL.txt)), so `rusty-theme` is `MIT AND OFL-1.1`.

With the `color-emoji` feature an application ships Twemoji graphics, Copyright Twitter, Inc and
other contributors, licensed under [CC-BY 4.0](https://creativecommons.org/licenses/by/4.0/): it has
to give that credit. [THIRD-PARTY.md](THIRD-PARTY.md) lists everything bundled, with its license.

Unless you explicitly state otherwise, any contribution you intentionally submit for inclusion in
this work is licensed under the MIT license, without any additional terms or conditions.
