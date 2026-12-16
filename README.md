# rusty-components

ui-components' design and basic widgets for [egui](https://github.com/emilk/egui).

- **`rusty-theme`** turns the ui-components design tokens (colors, type scale, control heights,
  radii, shadows, focus and motion) into egui styles for light and dark, in both of its
  stylesheets (reference and shadcn/ui), and installs the Geist fonts. The tokens are resolved
  from ui-components by a browser and generated, so ui-components stays their single source.
- **`rusty-components`** draws basic widgets with those tokens, after the ui-components components
  of the same names: button, toggle button, button group, link, badge, checkbox, radio, switch,
  segmented choice, tabs, tooltip, menu rows, dropdown menu, context menu, menubar, select, input,
  text field (with the field around it: label, description, validation message), number field (exact
  decimals), combobox and combobox field, select field, date time field, spinner, progress bar,
  shortcut and separator, plus every ui-components glyph; and the layouts that hold them: stack,
  cluster, grid, toolbar row, status bar, resize handle, split view and dock panel; and charts: bar,
  line, donut and scatter charts, calendar heatmap, sparkline, and, on a zoomable numeric axis, the
  event chart and the linked line chart with measuring cursors; and navigation: breadcrumb, overflow
  list, navigation menu, action row, zoom control, drag handle, trace, reaction bar, list rows, the
  list view, card, card grid and attribution; and display pieces: marker, skeleton, label, meta
  line, bubble, message, expand toggle, copy button, save status, inline error, banner, empty state,
  section header and section; and overlays: disclosure and accordion, popover, hover card, dialog
  and confirmation, unsaved changes guard, drawer, toast, announcer, loading overlay and tour; and
  people and facts: avatar, avatar group, user identity, steps, description list and relative time;
  and prose table, segmented bar, pagination, load more, image and text match; and scroll region,
  outline, navigation rail, carousel and tree; transfer list, facet list, relation columns and step
  list editor; character grid, emoji picker, QR code
  and barcode; and the PDF viewer.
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
emoji font, as ui-components does (the `system-emoji` feature: fontdb and swash natively, a
canvas on the web), and falls back to the color Twemoji images that the `color-emoji` feature
bundles (about 4 MB). Both are on by default; turn default features off to draw emoji in the
font's monochrome glyphs instead.

egui's own widgets (labels, text edits, sliders, windows, scroll bars) pick up the theme too.
Only the theme, without the widgets: depend on `rusty-theme` alone.

## Labs

```sh
cargo run -p rusty-labs                          # all labs behind a picker
cargo run -p rusty-labs -- select --theme dark   # opened on one lab
tools/build-web.sh                               # the same labs for the web, in dist/web/
```

Every lab: `button`, `link`, `badge`, `checkbox`, `switch`, `segmented-choice`, `tabs`, `motion`, `tooltip`,
`menu`, `dropdown-menu`, `context-menu`, `menubar`, `select`, `input`, `text-field`, `number-field`, `progress`, `shortcut`, `separator`,
`layout`, `toolbar-row`, `split-view`, `dock-panel`, `chart`, `calendar-heatmap`, `sparkline`,
`event-chart`, `linked-line-chart`, `marker`, `skeleton`, `label`, `meta-line`, `bubble`,
`message`, `expand-toggle`, `copy-button`, `save-status`, `inline-error`, `banner`, `empty-state`,
`section-header`, `disclosure`, `popover`, `hover-card`, `dialog`, `drawer`, `toast`,
`loading-overlay`, `tour`, `tokens`, `glyphs`.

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
