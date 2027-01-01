# Color field

Reference: ui-components `specs/COLOR-FIELD.md`, `labs/reference/color-field.css`.

`ColorField` holds a color as text, lowercase `#rrggbb` by default (`#rrggbbaa` with alpha, or
CSS color text in a chosen `value_format`), or nothing. It builds on the field base
([FIELD.md](FIELD.md)) and draws its swatches as the color swatch does
([COLOR-SWATCH.md](COLOR-SWATCH.md)).

Not ported: the eye dropper (a browser API), the hue wheel, the opacity scale (`alphaScale`),
wheel stepping over a channel input, restore, undo and the field menu, form values, an owner's
open state and locales other than English.

## RC-COLOR-FIELD-1 Field

- **1.1** Without a value, committed value or default the field holds nothing; Clear returns to
  it.
- **1.2** The control is a button named by the label whose value is the color text: a small
  swatch (the control height less 10 px) and the text in the format, `hex` by default in upper
  case (`#3366FF`), else `rgb(51, 102, 255)`, `hsl(…)` or `hsb(…)` with saturation, lightness and
  brightness in percent to two decimals. Without a color the swatch is empty and the text is the
  placeholder ("No color"). A disabled trigger is disabled; a read-only one stays focusable but
  opens nothing and ignores the clearing keys.
- **1.3** Pressing the trigger (or Enter or Space on it) opens a popover below its start edge,
  flipping above when needed: a dialog named by the label, 192 px wide with 12 px padding and
  10 px gaps, with focus moved to its saturation and brightness area (192 × 160, saturation
  across, brightness up, a 2D slider) and below it a hue slider (16 px track), each with a 16 px
  thumb in a white ring, grown while it shows focus. The pointer moves a thumb; on the area the
  arrow keys step saturation and brightness by 1 (10 with Shift), Page Up and Down brightness by
  10, Home and End saturation to its ends; on a slider the arrows step by 1, Page Up and Down by
  10, Home and End reach its ends. Then come the format's inputs (2.4), preset swatches (3.1) and,
  unless the field is required, a Clear button, disabled without a color. Escape or a press
  outside closes the picker and returns focus to the trigger after Escape. Locking the field
  (read-only or disabled) closes it.

## RC-COLOR-FIELD-2 Value

- **2.1** Each change in the picker sets the value in its stored format at once (`changed`); the
  value commits (`committed`) when the picker closes after a change.
- **2.2** Clear empties the value, commits it, closes the picker and returns focus to the trigger.
  Delete or Backspace on the focused trigger (with Shift or no modifier; a chord with Alt, Control
  or Command is left alone) clears an optional value and commits it; a required field has no
  Clear and ignores those keys.
- **2.3** A value that is no color shows no color and is invalid ("Enter a color, such as
  #3366ff.", bad input).
- **2.4** The inputs follow the format: one hex input named "Hex color" for `hex`, else one per
  channel (Red, Green and Blue; Hue, Saturation and Lightness; Hue, Saturation and Brightness),
  each under its initial, then Alpha while the picker offers opacity, where the hex input is
  labelled `#`. The hue reads with `°` and percentages with `%`; a typed value may leave the sign
  out, and the hue takes `deg` too. The arrow keys up and down step a channel by 1 (alpha by 1%), and a typed value
  sets it on Enter or when focus leaves. An HSL saturation set at lightness 0 or 100 stays when
  the lightness comes back, as it does in ui-components' HSL color. The hex input reads any color text the field reads (4.1)
  and never changes the alpha; text that is no color stays, marked invalid, and the field reports
  "Enter a color, such as #3366ff." until it is corrected or the picker closes; empty text puts
  the color's text back.
- **2.5** `value_format` chooses the stored text: hex in lower case (`#336699`, `#33669980`) or
  CSS color text (`rgb(51, 102, 153)`, `hsla(210, 50%, 40%, 0.5)`), with HSL and HSB channels
  rounded to two decimals and the exact alpha.

## RC-COLOR-FIELD-3 Presets, formats and opacity

- **3.1** With `swatches`, the picker offers them as a small swatch picker named "Color
  swatches", whose swatch of the current color is selected; a pick sets the value and keeps the
  picker open. Without opacity a pick keeps the alpha.
- **3.2** With two `formats` or more the picker starts with a format choice ("Color format")
  of one segment per format (`HEX`, `RGB`, `HSL`, `HSB`). A pick reports `format_changed` and,
  unless the caller owns the format (`format`), switches the trigger text and the inputs, keeping
  the color. `default_format` sets the starting format.
- **3.3** The picker offers opacity, an alpha slider over a checkerboard after the hue slider and
  an Alpha input, always with `allows_transparency`, else while the color is translucent; once
  offered it stays until the picker closes. With `allows_transparency` the text and the stored
  value always carry alpha (`#3366FFFF`, `rgba(…, 1)`); without it only a translucent color does.

## RC-COLOR-FIELD-4 Typing

- **4.1** With `allows_typing`, the control is a frame holding a swatch button named "{label}
  picker", which opens the picker, and after a line a text input 13 digits wide, named by the
  label and showing the color text or the placeholder. It reads hex with or without `#`, `rgb()`, `hsl()` and `hsb()` with or without
  `a`, with commas or with spaces and an alpha after a slash (`rgb(1 2 3 / 50%)`,
  `hsl(120deg 50% 50%)`), fractions without a leading zero, percent RGB channels, HSL and HSB
  channels without `%`, and the CSS color names (`rebeccapurple`), in any case.
- **4.2** Typed text applies as it is typed: a color sets the value, empty text clears an
  optional value, other text leaves it and the field reports "Enter a color, such as #3366ff."
  (empty text in a required field: the required message). Enter or focus leaving ends typing and
  commits; text that is no color, or empty text in a required field, puts back the value typing
  started from, and the input shows the value in its format. Escape after typing puts back the
  value typing started from, without a commit, and keeps focus in the input; without typed text
  it is not the field's, so focus leaves.
