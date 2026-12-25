# Theme

## RC-THEME-1 Tokens

- **1.1** The tokens are ui-components' `--ref-*` custom properties, read from
  `labs/reference/base.css`, `labs/shadcn/tokens.css` and `labs/shadcn/bridge.css`. A browser
  resolves every value (`tools/sync.mjs`), so `color-mix()`, `oklch()`, relative colors and
  `calc()` come out as the labs draw them. Colors are 8-bit sRGB with straight alpha; lengths are
  pixels at the default 16 px root.
- **1.2** `crates/theme/tokens.json` records the values and the ui-components commit they came
  from; `crates/theme/src/generated.rs` holds the same values as Rust constants. Neither is edited
  by hand. `npm run check-sync` in `tools/` fails when either is stale against a ui-components
  checkout.
- **1.3** Two flavors, each light and dark: `Reference` (the reference stylesheet, the labs'
  default) and `Shadcn` (shadcn/ui's neutral theme through the bridge). In `Shadcn` buttons,
  badges, banners, tabs, segmented choices and switches draw the look of their stylesheets in
  ui-components' `labs/shadcn/` (RC-BUTTON-1.12, RC-BADGE-1.2, RC-BANNER-1.7, RC-TABS-1.12,
  RC-SEGMENTED-1.9, RC-SWITCH-1.4), as text fields and the PIN field do; every other widget follows
  the tokens only and keeps the shapes of the reference look.

## RC-THEME-2 Styles

- **2.1** `install(ctx, flavor)` installs the fonts and the light and dark styles; egui keeps
  choosing between them by `ctx.set_theme`. `set_flavor` switches the flavor.
- **2.2** egui's own widgets draw with the tokens: panels on the canvas, windows and popups
  raised with the border and the token shadow, widgets on the surface, text in the text color,
  hyperlinks in accent ink, warnings and errors in their tones, disabled at the disabled opacity.
  Scrolling parts keep their edges: egui's fade there is off unless a caller turns it on.
- **2.3** Every single-line control of one `Size` takes that size's control height
  (`--ref-control-height-*`), and its type and icon sizes follow the scale ui-components uses.
- **2.4** `Theme::mix` is CSS `color-mix(in srgb, …)`, alpha included, for the tints the
  stylesheets compute per component.
- **2.5** A disabled widget is dimmed to the disabled opacity once: by its own colors when it is
  disabled itself, by egui when the `Ui` around it is, and once when both are. A text
  control is not dimmed (RC-FIELD-2.1).
- **2.6** A disabled control fades as one picture, as CSS `opacity` does: its fill is see-through at
  the disabled opacity, and a mark on that fill is `Theme::disabled_on`, the mark mixed with the
  canvas, so white text on the accent stays readable.

## RC-THEME-3 Fonts

- **3.1** With the default `geist` feature, Geist Regular, Medium and SemiBold and Geist Mono are
  embedded (SIL Open Font License, `crates/theme/fonts/OFL.txt`) and installed ahead of the fonts
  the context has, egui's and the host's, which remain fallbacks. A font the host wants before Geist
  is added after `install`, with `Context::add_font`; `Context::set_fonts` replaces every font, so
  it is called before `install`. Without the feature `install` leaves these families as they are. `Weight` picks the face.
  Until the fonts are installed, and from the pass after `set_fonts` has replaced them, every weight
  draws with the proportional family, so widgets never ask egui for a missing family.
- **3.3** With the default `fallback-fonts` feature, egui's own text fonts (Hack and Ubuntu Light,
  egui's `default_fonts`) are compiled in and draw the glyphs Geist lacks. Without it, and without
  a host that turns `default_fonts` on, only Geist and the host's fonts draw.
- **3.4** With the `math` feature, off by default and turned on by `rusty-components`' `math`, the
  script, Fraktur, double-struck and bold Greek letters of math are embedded: 407 letters cut from
  STIX Two Math by `tools/cut-math-font.py`, under the SIL Open Font License
  (`crates/theme/fonts/RustyMath-OFL.txt`). `install` puts them in a family of their own, which
  `math_family` answers, with or without `geist`, and in no other: ordinary text keeps its fonts and
  the host's. It answers `None` until then, and once `set_fonts` has replaced the fonts.
- **3.2** Lines of text are `line-height: 1.5` tall, as the reference document sets on its root:
  `Theme::line_height(size)` rounds 1.5 × the size (21 px at 14 px), and the style's
  `extra_text_line_spacing` adds what Geist's own line lacks at the body size, so plain labels
  and text edits take it, glyphs centred in the line. egui leaves the spacing out of a `RichText`:
  the widgets set the line height of theirs, and an application sets it on its own.
