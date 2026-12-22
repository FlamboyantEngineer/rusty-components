# rusty-components

ui-components' design and basic widgets for [egui](https://github.com/emilk/egui).

- **`rusty-theme`** turns the ui-components design tokens (colors, type scale, control heights,
  radii, shadows, focus and motion) into egui styles for light and dark, in both of its
  stylesheets (reference and shadcn/ui), and installs the Geist fonts. The tokens are resolved
  from ui-components by a browser and generated, so ui-components stays their single source.
- **`rusty-components`** draws ui-components' widgets with those tokens, under the same names:
  actions and menus, fields and pickers, forms and commands, layouts and dock panels, navigation,
  display pieces and overlays, collections and trees, charts, data views (table, pivot table,
  timeline, calendar, board, dashboard grid), text and comparison, Markdown and the chat and
  comment family, canvases, the code editor, the rich text editor, the PDF viewer, and every
  ui-components glyph. [specs/README.md](specs/README.md) lists every widget with its behaviour.
- **`rusty-labs`** shows every widget in a standalone lab, natively or on the web.

## Use

```toml
[dependencies]
rusty-components = { git = "https://github.com/FlamboyantEngineer/rusty-components" }
```

```rust
use rusty_components::{Button, DropdownMenu, Glyph, Variant, theme};

// Once, at startup (e.g. in eframe's app creator):
theme::install(&cc.egui_ctx, theme::Flavor::Reference);

// In your ui:
if ui.add(Button::new("Save").variant(Variant::Primary)).clicked() { /* … */ }
DropdownMenu::new("Edit").show(ui, |menu| {
    if menu.item("Undo").clicked() { /* … */ }
    menu.separator();
    let _ = menu.add(rusty_components::MenuItem::new("Delete").glyph(Glyph::Trash));
});
```

An application frame with a panel docked at the end:

```rust
use rusty_components::{DockPane, DockPanel, Glyph};

let dock = DockPanel::new("details", "Details")
    .pane(DockPane::new("properties", "Properties").glyph(Glyph::AdjustmentsHorizontal))
    .pane(DockPane::new("comments", "Comments").glyph(Glyph::ChatBubbleLeft).count(3))
    .show(ui, |pane| {
        let text = if pane.id() == "comments" { "No comments yet." } else { "Properties" };
        pane.content(|ui| { ui.label(text); });
    });
dock.main(ui, |ui| { /* the main content, beside the panel */ });
```

A bar chart with a legend, tooltips, keyboard values and a table view:

```rust
use rusty_components::{BarChart, BarSeries, Reference, Tone};

let chart = BarChart::new("crates", "Crates sold")
    .categories(["Q1", "Q2", "Q3", "Q4"])
    .series(BarSeries::new("apples", "Apples", [42.0, 55.0, 61.0, 48.0]))
    .series(BarSeries::new("pears", "Pears", [24.0, 31.0, 28.0, 35.0]))
    .reference(Reference::line("goal", "Goal", 50.0).tone(Tone::Info))
    .show(ui);
if let Some(value) = chart.active { /* the hovered or focused value */ }
```

A linked line chart: channels on one shared x axis with cursors A and B and a readings table:

```rust
use rusty_components::{LinkedChannel, LinkedLineChart};

let wave: Vec<(f64, f64)> = (0..200).map(|i| f64::from(i) / 20.0).map(|t| (t, t.sin())).collect();
let response = LinkedLineChart::new("capture", "Capture")
    .channel(LinkedChannel::new("v", "Voltage", wave).unit("V").threshold(0.5))
    .format_x(|t| format!("{t:.2} s"))
    .x_label("Time")
    .show(ui);
if response.changed { /* response.cursors moved */ }
```

A number field for an exact decimal, read on Enter or on leaving the field:

```rust
use rusty_components::{Decimal, NumberField};

let edit = NumberField::new("Level", &mut self.level) // Option<Decimal>
    .min(10).max(6000).step(10)
    .end_adornment("mV")
    .show_stepper(true)
    .show(ui);
if edit.entered && !edit.validation.is_invalid() { /* submit self.level */ }
```

Enable the `persistence` feature to keep split view and dock panel sizes in egui's persisted
memory, which eframe saves between runs. The emoji picker draws emoji in the system's color
emoji font, as ui-components does (`system-emoji`: fontdb and swash natively, a canvas on the
web), and falls back to the bundled color Twemoji images (`color-emoji`).

egui's own widgets (labels, text edits, sliders, windows, scroll bars) pick up the theme too.
Only the theme, without the widgets: depend on `rusty-theme` alone.

## Building

Use the [clean build entry point](BUILDING.md) for every workspace build, check, lint, test,
run or benchmark. Python 3.10+, Git and Cargo are required. A fresh local build is intentional
on every invocation. In Windows PowerShell, replace `python3` with `py -3`.

```sh
python3 tools/clean-build.py --preview
python3 tools/clean-build.py check --workspace
python3 tools/clean-build.py test --workspace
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

Every feature is on by default. An application that wants a smaller binary or a shorter build
turns the defaults off and names what it shows:

```toml
rusty-components = { git = "…", default-features = false, features = ["geist", "fallback-fonts", "code"] }
```

Measured with a minimal eframe app (release, stripped, x86-64 Linux; egui alone is 12.6 MB and
251 crates). One `Button` with no features costs 0.5 MB and 5 crates; with every default
feature 2.2 MB and 116 crates. Showing Markdown with the defaults costs 9.6 MB, of which 4.9 MB
are the Twemoji images: an app that leaves out `color-emoji` draws emoji with the system's font.

| Feature | What it adds | Dependencies | Cost alone (one-button app) |
| --- | --- | --- | --- |
| `geist` | Geist and Geist Mono, installed by `theme::install` | | 0.56 MB |
| `fallback-fonts` | egui's Hack and Ubuntu Light behind Geist, for the glyphs it lacks | | 0.7 MB in apps without egui's `default_fonts` |
| `monochrome-emoji` | egui's emoji fonts, for the monochrome emoji drawing | | 0.74 MB |
| `color-emoji` | the Twemoji images (3,994 PNGs) | twemoji-assets, image | 4.9 MB once emoji are drawn |
| `system-emoji` | emoji drawn with the system's color emoji font | fontdb, swash | 9 crates |
| `charts` | the charts, sparklines, heatmap and linked line charts | | |
| `data-views` | table, pivot table, timeline, calendar, board, dashboard grid, filter bar, condition builder, facet and transfer lists, relation matrix and columns, time zone field | jiff | 2 crates |
| `canvas` | diagram canvas, state machine views, annotation layer, image hotspots, signature pad | | |
| `compare` | text, tree, block and redline comparison, merge view | | |
| `codes` | QR code, barcode | | |
| `rich-text` | the rich text editor | canvist, serde_json | 46 crates |
| `math` | the math preview | pulldown-latex | 2 crates |
| `code` | code block, code editor, JSON editing, expression field | regex-automata, alumina-code, serde_json | 8 crates |
| `conversation` | Markdown, chat, comments, composers, message scroller (with `code` and `compare`) | pulldown-cmark, jiff | 12 crates; Markdown alone 1.0 MB |
| `time-zones` | the IANA time zone database on every platform, for `data-views` and `conversation` | jiff's bundle | 0.2 MB once zones are read |
| `pdf` | the PDF viewer | hayro | 39 crates |
| `persistence` (off) | split view and dock panel sizes kept by eframe | serde | |
| `system-time-zones` (off) | reads `/usr/share/zoneinfo` instead of bundling; use without `time-zones` | | |

The linker drops widgets an app does not call, so a feature mostly costs build time until its
widgets are used. `charts`, `data-views`, `canvas`, `compare` and `codes` together are a third of
the source that an application of basic widgets would compile for nothing. Build the application's release binary small:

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

See [specs/](specs/README.md) for what each widget does, and [CONTRIBUTING.md](CONTRIBUTING.md).

## Licenses

MIT. The embedded Geist fonts are under the SIL Open Font License 1.1
(`crates/theme/fonts/OFL.txt`); the glyph paths carry the Heroicons MIT notice. The emoji data
comes from Emojibase (MIT) through ui-components, and the color emoji images (the `color-emoji`
feature, through the MIT `twemoji-assets` crate) are Twemoji graphics, Copyright Twitter, Inc and
other contributors, licensed under CC-BY 4.0 (https://creativecommons.org/licenses/by/4.0/). The PDF viewer (the default
`pdf` feature) renders with hayro, hayro-interpret and hayro-syntax (MIT or Apache-2.0), which embed
standard fonts and character maps under their own permissive notices.
