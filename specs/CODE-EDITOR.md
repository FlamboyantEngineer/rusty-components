# Code editor

Reference: ui-components `specs/CODE-EDITOR.md`, `labs/reference/code-editor.css`. The ids follow
ui-components' numbering, so `RC-CODE-EDITOR-6.4` is `UIC-CODE-EDITOR-6.4` there.

The editor is an egui `TextEdit` whose layout is coloured by the code editor presets
(`code_syntax.rs`, shared with the code block), with a gutter, frame and decorations drawn around
it. Enter, Tab, Shift+Tab, Backspace and closing brackets take their edits from the crate
alumina-code (MIT or Apache-2.0); bracket and quote pairs follow ui-components' own rules.

Not ported yet: diagnostics, the hover tip and problem navigation (section 3), completions and
snippets (section 4), find and replace (section 7), the field variant with JSON checks,
formatting and schemas (sections 8 to 14), custom scrollbars with diagnostic marks (12.3). Not
ported: bold keywords (egui's monospace face has one weight), right-to-left pages (egui lays
code out left to right already), hook classes and caller attributes, and redrawing only the
changed lines (egui lays the whole source out; its galley cache lays out again only the
paragraphs that changed).

## RC-CODE-EDITOR-1 Surface

- **1.1** `CodeEditor::new(&mut source)` edits the source in a monospace text area named by
  `label`, with a muted `placeholder` while it is empty, inside the field frame (field fill and
  border, the focus ring while the text area has focus). Imported CRLF and CR read as LF; that
  alone reports no change. `CodeEditorResponse::changed` reports each edit, `selection` the
  selection in bytes.
- **1.2** `tokenize` (the caller's tokenizer, run over the whole source on each change), else
  `syntax` (custom ordered rules), else the preset `language` colours the source: keywords, keys
  and links in the accent ink, strings in the success tone, numbers and literals in the warning
  tone, comments (italic) and punctuation muted, invalid text in the danger tone, underlined.
  After an edit a preset or custom syntax reads the source again only from the line above the
  edit to the first token past it that starts where an old one started.
- **1.3** The gutter and the decorations follow the text area's scroll offset in the same frame.
- **1.4** `size` (`Sm`, `Md` by default, `Lg`) sets the type (`font-size-sm`, `-md`, `font-size`),
  the line height (16, 18, 20) and the padding (6, 8, 10) every layer shares, and the starting
  height (120, 180, 280). `wrap` (`Soft` by default, `Off`): soft wrapping wraps long lines, off
  scrolls them sideways.
- **1.5** `toolbar` draws the caller's content in a row above the source (`min-height: 28px;
  padding: 2px 8px`, muted small type, a rule under it).
- **1.6** A `read_only` editor keeps its text selectable but refuses edits, draws the inactive
  fill and a dashed border and reports read-only; a disabled one (`enabled(false)`) dims and
  refuses focus.
- **1.7** `multiline(false)` keeps the source on one line, one line tall, as a text input: Enter
  inserts no line break and, without `submits`, stays for the caller; pasted line breaks go in as
  spaces, as one edit; line breaks that arrive another way become spaces in place. It never
  wraps and never resizes.
- **1.8** `resize` (`Vertical` by default, `Both`, `None`): a grip at the bottom end of a
  multiline surface resizes its height (at least 72), and with `Both` its width too (at least
  200, at most the room beside it). The size is kept for the editor.
- **1.9** With `submits(true)`, Enter in a single-line editor and Ctrl+Enter or Cmd+Enter in a
  multiline one report the source in `submitted` and insert no line break. Shift or Alt with
  Enter never submits; read-only and disabled editors and keys an input method owns never submit.
- **1.10** Only the lines within one viewport above and below the visible ones draw their tokens;
  the rest are plain runs, which lay out exactly as tall. The window follows scrolling. A frame
  without an edit lays nothing out again. A typed key at 5,000 lines of a preset language takes
  about 13 ms on the test machine (release build).
- **3.2** `invalid(true)` draws the danger border and marks the text area invalid.

## RC-CODE-EDITOR-2 Line numbers

- **2.1** `line_numbers(true)` draws a gutter at the start of a multiline editor: the surface fill
  (`width: calc(3ch + 2 * pad)`, wider for more digits) with a rule at its end, each line's number
  muted and right-aligned `pad` from the rule, level with the line.
- **2.2** A wrapped line keeps one number, level with its first row.
- **2.3** `first_line_number` (1 by default) numbers the first line, for an excerpt.

## RC-CODE-EDITOR-6 Editing

- **6.1** The editor's own edits go on the text area's undo stack, one step each, among the
  reader's typing, and report a change. Read-only and disabled editors make none. While an input
  method composes, its keys and the Enter that commits it are the input method's.
- **6.2** Enter keeps the indentation of the line, goes a level (`indent` spaces, 2 by default) in
  after an opening bracket and moves the matching closer right after the caret to a line of its
  own.
- **6.3** With `indent_with_tab(true)`, Tab inserts spaces to the next stop, or indents every
  non-blank line of a selection across lines, and Shift+Tab takes a level off each line the
  selection touches; focus stays. After Escape, Tab and Shift+Tab move focus as usual. Without
  it, Tab moves focus and inserts nothing. Backspace in the leading spaces of a line steps back
  to the previous stop, and a closer typed on a blank indented line takes a level off first
  (alumina-code's keys, beyond ui-components).
- **6.4** With `auto_close_brackets(true)`, `(`, `[`, `{`, `"`, `'` and `` ` `` typed at a caret
  before the end, white space, a closer, `,`, `;` or `:` go in with their partner, the caret
  between them (a quote not right after a letter, digit, `_` or `$`, combining marks included);
  over a selection they wrap it. Typing the closer the editor inserted, right before it, steps
  over it; once the caret has passed it, or the source is replaced from outside, it is forgotten.
  Backspace between an empty pair deletes both.
- **6.5** While the text area has focus with a collapsed caret, the bracket right before the
  caret (else right after it) and its partner are drawn on the selected fill with a strong
  outline; a bracket without a partner on the danger tint with a danger outline. Brackets match
  by type in order; a mismatched one in between leaves it unmatched; brackets in strings, keys
  and comments do not count.
