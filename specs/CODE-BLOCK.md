# Code block

Reference: ui-components `specs/CODE-BLOCK.md`, `labs/reference/code-block.css`.

Not ported: drawing only the lines that changed (the lines in view are drawn each frame,
RC-CODE-BLOCK-1.9), the line cache for streaming, selecting the code's text (Copy copies it), bold
keywords (egui's monospace font has one weight), right-to-left pages, composed blocks as separate
parts (marks and a footer are options of the block instead), the Markdown override (with Markdown),
caller attributes and hook classes.

## RC-CODE-BLOCK-1 Block

- **1.1** `CodeBlock::new(code)` draws a bordered surface panel (`--ref-radius`) with a header
  (`padding: 2px 4px 2px 12px`, at least a small control tall, a rule under it) holding the title
  in small muted monospace and the actions; the block is a group named by `title`, or else
  `language`, or else "Code" or "Terminal".
- **1.2** The code shows exactly as given, in monospace at 0.9 of the body size with a 1.45 line
  height, `padding: 10px 12px`; the published text match query's hits are marked.
- **1.3** Long lines do not wrap: code wider than its box scrolls sideways by the wheel (sideways,
  or with Shift; past its edge the wheel goes on to the page), a drag (a finger that goes down it
  scrolls the page), or, once focused, the arrow keys, Home and End; only while it overflows
  it joins the tab order and shows the focus ring inset.
- **1.4** `tokens` (the caller's, covering the code in order; text they leave out shows plain and
  a character they cut goes with the later token, so tokens of a moment ago are safe) or else the
  preset of `language` colours the code: keywords in the accent ink, strings and keys in the success
  tone, numbers and literals in the warning tone, comments (italic) and punctuation muted.
  `tokenize_code(language, code)` reads the presets of ui-components' code editor, by name or short
  name ignoring case: `json`, `javascript` (`js`…), `typescript` (`ts`…), `html`, `css`, `sql`,
  `python`, `java`, `markdown`, `c`, `cpp`, `yaml`, `xml` and `shell` (`sh`, `bash`…); any other
  name leaves the code plain. The presets match ui-components' patterns by hand, with Unicode's
  word characters, decimal digits and white space. `CodeSyntax::new([(type, pattern)])` makes custom
  ordered rules in regex-lite's syntax (ASCII `\w`, `\d`, `\s` and `\b`, no Unicode classes such
  as `\p{L}`), each matched only where it starts, with the character before it in view. Lines
  over 5,000 bytes stay plain, and a custom rule's match is at most 10,000 bytes long. Highlighting
  takes time in proportion to the code's length, and code that grows at its end is read again from
  the line above its end only (from 10,000 bytes before it for `html` and custom rules).
- **1.5** `line_numbers(true)` numbers the lines, from `first_line_number` (1), in a muted gutter
  `digits * 1ch + 20px` wide that stays put while the code scrolls sideways; the empty line after
  a final line break gets no number, and the numbers never join the copied text.
- **1.6** `wrap(true)` wraps long lines, at spaces first and inside a word only when the word alone
  is wider than the block; they then neither scroll nor add a tab stop; a wrapped numbered
  line keeps one number.
- **1.7** `small(true)`: `padding: 8px 10px`, code at 0.8 of the body size, an extra-small title.
- **1.8** `mark_line(index, mark)` tints a line across the block: added in the success tone,
  removed in the danger tone, highlighted in the accent with a 2-point accent bar at its start;
  `footer(text)` adds muted small text under a rule.
- **1.9** Only the lines on screen are laid out and drawn. The others keep their place, and the
  widest of all lines still decides whether the code scrolls sideways.

## RC-CODE-BLOCK-2 Actions

- **2.1** Copy (a small ghost copy button) copies the block's value: the code exactly, or a
  terminal block's commands without their prompts, continuation lines kept, joined by the code's
  LF or CRLF; it is named "Copy code", "Copy command" or "Copy commands", or "Copy output" for a
  terminal block of output only.
- **2.2** `apply(label)` adds a small ghost button before Copy, named `label` or "Apply", whose
  press reports the value in `applied`.

## RC-CODE-BLOCK-3 Terminal

- **3.1** A `Terminal` block reads each line: one that is the prompt (`$`), or starts with it and a
  space, is a command, drawn after a muted prompt; a line after a command ending in an odd number
  of backslashes continues it; every other line is output, drawn muted. Tokens do not apply.
