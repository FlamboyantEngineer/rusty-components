# Third-party material

`rusty-components`, `rusty-theme` and `rusty-labs` are under the [MIT license](LICENSE). This file
lists what they hold or embed from other projects, and the license of each. The Rust crates in
`Cargo.lock` keep their own licenses; those that embed fonts or images are listed too, since that
material ends up in an application's binary.

## In this repository

| Material | Where | Origin | License |
| --- | --- | --- | --- |
| Geist Regular, Medium and SemiBold, Geist Mono Regular | `crates/theme/fonts/` | [Geist](https://github.com/vercel/geist-font), Copyright (c) 2023 Vercel, in collaboration with basement.studio | SIL Open Font License 1.1, [text](crates/theme/fonts/OFL.txt) |
| Rusty Math: 407 script, Fraktur, double-struck and Greek letters cut from STIX Two Math 2.13 by `tools/cut-math-font.py`, which names the source commit | `crates/theme/fonts/RustyMath-Regular.otf` | [STIX Fonts](https://github.com/stipub/stixfonts), Copyright 2001-2021 The STIX Fonts Project Authors; portions Copyright (c) 1998-2003 MicroPress, Inc., with Reserved Font Name TM Math | SIL Open Font License 1.1, [text](crates/theme/fonts/RustyMath-OFL.txt) |
| Design tokens, widget designs and behaviour, syntax rules, texts and the glyphs Heroicons lacks | `crates/theme/tokens.json`, `crates/theme/src/generated.rs`, `crates/components/src/` | `FlamboyantEngineer/ui-components`, the design source, of the same owner | distributed here under this repository's MIT license |
| Glyph paths of the outline icons | `crates/components/src/glyph/generated.rs`, `crates/components/src/chat_voice/glyphs.rs` | [Heroicons 2.2.0](https://github.com/tailwindlabs/heroicons), Copyright (c) Tailwind Labs, Inc. | MIT, text in the file |
| Emoji names, tags and shortcodes | `crates/components/src/emoji_picker/generated.txt` | [Emojibase](https://emojibase.dev), through ui-components, Copyright (c) 2017-2019 Miles Johnson | MIT, text below |

## Code brought in from a crate

Where a small part of a crate was all this library used, that part lives here and the crate is no
longer a dependency. Each row names the crate, its version and the files and lines, so that a
correction made there can be carried over; the file's own comments repeat the lines item by item.

| Our code | What it does | Source | What was changed | License of the source |
| --- | --- | --- | --- | --- |
| `crates/components/src/code_editor/indent.rs` | The code editor's Enter, Tab, Shift+Tab, Backspace and closing-bracket edits | `alumina-code` 0.1.1, `src/indent.rs`: lines 1-396 (code), 398-583 (tests) | Rewritten after it: LF text, sorted ranges on char boundaries and spaces (the tab unit, CRLF and the serde support left out; tab characters as a level added here), byte ranges read through `get`, `Edit::apply` leaves a text it does not fit untouched | Offered as MIT OR Apache-2.0 (its `Cargo.toml`; the published crate holds no license file and names no author); used here under MIT, whose text is [below](#alumina-code). Repository: <https://github.com/sapphire-turtle/alumina> |

To bring such code up to date: get the listed version and the newer one of the crate (crates.io
keeps every version), compare the file and lines named above, carry over what changed, then move
the version here and in the header of our file.

The sample documents, `labs/samples/*.pdf`, were written for the labs and use PDF's standard fonts
without embedding any. The pictures in `docs/images/` are screenshots of the labs.

## In an application's binary

| Material | Feature | Crate | License |
| --- | --- | --- | --- |
| Geist and Geist Mono | `geist` | `rusty-theme` | SIL Open Font License 1.1 |
| Rusty Math, cut from STIX Two Math | `math` | `rusty-theme` | SIL Open Font License 1.1 |
| Hack | `fallback-fonts` | `epaint_default_fonts` | MIT, with parts under the Bitstream Vera License |
| Ubuntu Light | `fallback-fonts` | `epaint_default_fonts` | Ubuntu Font Licence 1.0 |
| Noto Emoji | `monochrome-emoji` | `epaint_default_fonts` | SIL Open Font License 1.1 |
| emoji-icon-font, Copyright (c) 2014 John Slegers | `monochrome-emoji`; its five-glyph subset with any egui | `epaint_default_fonts` | MIT |
| Twemoji images, Copyright Twitter, Inc and other contributors | `color-emoji` | `twemoji-assets` (MIT) | [CC-BY 4.0](https://creativecommons.org/licenses/by/4.0/): the application has to give this credit |
| Foxit fonts for PDF's 14 standard fonts, Copyright 2014 PDFium Authors | `pdf` | `hayro-font` | BSD 3-Clause |
| Adobe character maps | `pdf` | `hayro-cmap` | BSD 3-Clause |
| Compact ICC color profiles | `pdf` | `hayro-interpret`, `hayro-jpeg2000` | CC0 1.0 |
| IANA time zone database, public domain | `time-zones`; always on Windows and the web | `jiff-tzdb` | Unlicense or MIT |

The texts of these licenses are in the named crates.

## Emojibase

```text
MIT License

Copyright (c) 2017-2019 Miles Johnson

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## alumina-code

```text
MIT License

Copyright (c) the alumina-code authors, https://github.com/sapphire-turtle/alumina

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
