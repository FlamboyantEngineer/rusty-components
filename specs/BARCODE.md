# Barcode

`Barcode` follows ui-components' Barcode: a value drawn as a linear barcode between light quiet
zones and named for assistive technology, with the human-readable value under it on request. It
supports Code 128 for short ASCII text and the retail formats EAN-13, UPC-A and EAN-8. The bars
come from `encode_barcode`, a pure encoder ported from ui-components' own (no crate), which a host
can also call.

## RC-BARCODE-1 Encoder

- **1.1** `encode_barcode(value, format)` returns `Ok(BarcodeSymbol)` (`format`, `text`: the
  value, or the digits with their check digit; `modules` from the first bar to the last, `true` a
  bar, no quiet zone; `quiet_zone`: the light modules the format requires before and after) or
  `Err(BarcodeInvalid)`: `Characters`, `Length` or `Checksum`. It never panics.
- **1.2** `Code128` takes 1 to 80 ASCII characters, control characters included; an empty or
  longer value is `Length`, any other character `Characters`. It starts in code set C when the
  value is two or more digits and nothing else or begins with four digits, else in A or B,
  whichever holds the first control character or lower-case letter ahead (B when neither). It
  switches to C for a run of four digits at the end or six in the middle, and between A and B as
  characters need, then adds the modulo 103 check symbol and the stop pattern. The quiet zone is
  10 modules on each side. `code128_values` exposes the symbol values.
- **1.3** `Ean13`, `UpcA` and `Ean8` take digits only: 12, 11 and 7 digits get their check digit
  (`ean_check_digit`: weights 3 and 1 from the rightmost) added, 13, 12 and 8 keep theirs, which
  must match; any other length is `Length`. The symbol is a start guard, the left half in the
  parity sets of the first digit (EAN-8: all odd), a centre guard, the right half and an end
  guard: 95 modules for EAN-13 and UPC-A (the EAN-13 symbol of its digits after a `0`), 67 for
  EAN-8. Quiet zones: 11 and 7, 9 and 9, 7 and 7.
- **1.4** The symbols match the standards' examples ui-components records (EAN-13
  `4006381333931`, UPC-A `036000291452`, EAN-8 `96385074`, Code 128 `Wikipedia` with check symbol
  88, and `PACK-0042-LISBON`).

## RC-BARCODE-2 Drawing

- **2.1** `Barcode` draws one rectangle per bar, all in one shape and cut to whole pixels,
  `module_width` whole points per module (2 by default) and `height` points tall (64 by default),
  between quiet zones of `quiet_zone` modules, never fewer than the format requires and 1000 at
  most, centred in a white ground with black bars in both themes, inside a 1 px border in the border
  token with the `--ref-radius` corners, at least 120 × 48. The value is encoded again only when it
  or the format changes.
- **2.2** `format` chooses the symbology; `Code128` by default.
- **2.3** `show_value(true)` draws the symbol's `text` under the bars, centred, in the mono font
  at the sm size with 0.08em letter spacing, 2 px below the bars and 4 px above the bottom.
- **2.4** A value the format cannot hold draws no bars and no value: the frame takes the surface
  color and a dashed border, and the image is named "This value cannot be encoded in <format>."
  unless the caller names it.

## RC-BARCODE-3 Accessibility

- **3.1** `Barcode` is an `Image` named by `label`, or else "<format> barcode: <text>", the format
  by its name (`Code 128`, `EAN-13`, `UPC-A`, `EAN-8`) and the text with its check digit. The
  shown value adds nothing to the name. It is not a Tab stop.

## Not ported

Caller `className`, `id`, `aria-labelledby` and data attributes; the `data-format` and
`data-invalid` hooks (`BarcodeSymbol` and `BarcodeInvalid` carry both).
