# Color swatch

Reference: ui-components `specs/COLOR-SWATCH.md`, `labs/reference/color-swatch.css`, React
Aria's `parseColor` and `Color.getColorName`.

Not ported: other locales' color names, the picker inside a surrounding color picker, forms. The
font color and background color glyphs are not synced yet, so the lab's buttons use other glyphs.

## RC-COLOR-SWATCH-1 Swatch

- **1.1** `ColorSwatch::new(color)` draws a hex (`#369`, `#336699`, with alpha), `rgb()`/`rgba()`,
  `hsl()`/`hsla()` or `hsb()`/`hsba()` color over a checkerboard, as an image named by the
  color's English name (`dark grayish cyan blue`, from its OKLCH lightness, chroma and hue, with
  `, 50% transparent` for a translucent color) or by `color_name`.
- **1.2** Nothing, empty text or another notation (`red`, space-separated `rgb()`) draws an empty
  swatch named "No color".
- **1.3** `size` is `xs`, `sm`, `md` (the default), `lg` or `xl`: 12, 16, 20, 24 and 32 pixel
  squares, rounded, with an inset strong border; the checkerboard's tile is 8 pixels (6 at `xs`).

## RC-COLOR-SWATCH-2 Swatch picker

- **2.1** `ColorSwatchPicker::new(&mut value)` is a list box (named "Color swatches" unless
  `label` says otherwise) of `SwatchItem` options, laid out as a wrapping `Grid` (the default) or
  a `Stack`. Every option of the picked color is selected, whatever its spelling; an item whose
  color no swatch reads is left out.
- **2.2** The list is one Tab stop (the focused, else the first picked, else the first usable
  swatch); the arrow keys move between swatches (in two dimensions in a grid), passing over
  disabled ones, Home and End reach the ends, and Enter, Space or a press picks, reporting the
  item's color as it spells it (`picked`).
- **2.3** `size` sizes every swatch. An item has 2 pixels of padding, a 2 pixel ring in the
  strong border color on hover and in the text color while picked, and the focus ring outside it
  from the keyboard. A disabled item is dimmed.

## RC-COLOR-SWATCH-3 Swatch button

- **3.1** `ColorSwatchButton::new(glyph, label)` is an icon button named by its label whose glyph
  sits over a bar of `color` along the bottom of its icon box; the color's name (or "No color")
  describes the button. An empty bar shows the checkerboard with a border.
