# QR Code

`QrCode` follows ui-components' QR Code: a text, usually a URL, drawn as a QR code inside a light
quiet zone and named for assistive technology. The symbol comes from `encode_qr`, a pure encoder
ported from ui-components' own (no crate), which a host can also call to draw symbols its own way.

## RC-QR-CODE-1 Encoder

- **1.1** `encode_qr(text, level)` encodes `text` as its UTF-8 bytes in one byte-mode segment
  (mode indicator, a character count of 8 bits up to version 9 and 16 from version 10, the bytes,
  a terminator of up to four zero bits, zero bits to a whole codeword, then the pad codewords
  `0xEC` and `0x11` in turn) in the smallest version from 1 to 40 that holds them at the level.
  It returns a `QrSymbol` (`version`, `error_correction`, `mask`, `size` = `version × 4 + 17`,
  `modules`: rows top to bottom, `true` dark, no quiet zone), or `None` when the text is too long
  for version 40; a text longer in bytes than version 40 holds is refused before any work.
- **1.2** The level is `Low`, `Medium` (the default), `Quartile` or `High` (about 7, 15, 25 and 30
  percent recoverable). The data codewords are split into the standard's blocks for the version
  and level, each block gets its Reed–Solomon codewords over GF(2^8) with the polynomial `0x11D`,
  and the sequence interleaves the data codewords block by block, then the error correction
  codewords.
- **1.3** The encoder draws the finder patterns with their separators, the timing and alignment
  patterns, the dark module, both copies of the format information and, from version 7, the
  version information; places the codeword bits in two-module columns from the lower right,
  alternately upward and downward, skipping function modules; and applies the one of the eight
  masks whose symbol scores the lowest penalty (runs of five or more, 2 × 2 blocks, finder-like
  patterns with the quiet zone counted as light, and the dark share away from half), the first
  mask winning a tie. Its symbols match ui-components' reference vectors module for module.

## RC-QR-CODE-2 Drawing

- **2.1** `QrCode` draws the dark modules, one rectangle per horizontal run, all in one shape and
  cut to whole pixels, `module_size` points each (4 by default), inside `quiet_zone` light modules
  on every side (4 by default, 1000 at most), on a white ground with black modules in both themes,
  as scanners need, inside a 1 px border in the border token with the `--ref-radius` corners, at
  least 84 × 84. The text is encoded again only when it or the level changes.
- **2.2** `error_correction` chooses the level.
- **2.3** A text too long for version 40 draws no symbol: the frame takes the surface color and a
  dashed border, and the image is named "The text is too long for a QR code." unless the caller
  names it.

## RC-QR-CODE-3 Accessibility

- **3.1** `QrCode` is an `Image` named by `label`, or else "QR code: <text>", so a reader who
  cannot scan it still learns what it holds. It is not a Tab stop.

## Not ported

Caller `className`, `id`, `aria-labelledby` and data attributes; the `data-version` and
`data-error-correction` hooks (`QrSymbol` carries both).
