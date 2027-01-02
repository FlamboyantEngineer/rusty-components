# Code editor

Reference: ui-components `specs/CODE-EDITOR.md`, `labs/reference/code-editor.css`. The ids follow
ui-components' numbering, so `RC-CODE-EDITOR-6.4` is `UIC-CODE-EDITOR-6.4` there.

The editor is an egui `TextEdit` whose layout is coloured by the code editor presets
(`code_syntax.rs`, shared with the code block), with a gutter, frame and decorations drawn around
it. Enter, Tab, Shift+Tab, Backspace and closing brackets take their edits from
`code_editor/indent.rs`, brought in from the crate alumina-code 0.1.1 (MIT or Apache-2.0,
[THIRD-PARTY.md](../THIRD-PARTY.md)); bracket and quote pairs follow ui-components' own rules.

Not ported: bold keywords (egui's monospace face has one weight), right-to-left pages (egui lays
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
  refuses focus, and any text that assistive technology sets.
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
  without an edit lays nothing out again, and a typed key lays out its own line only. At 5,000
  lines of a preset language it takes about 8 ms on the test machine (release build), at 300 lines
  under 1 ms.
- **1.11** What marks a place in the source holds for the text on screen: after an edit the
  problems mark the edited text in the same frame, a source replaced from outside closes the hover
  tip and ends a snippet's fields, and an offset inside a character counts as its start. No edit
  or replacement ends the application, whatever characters the source holds.
- **1.12** The text is laid out again when the display's scale changes and when egui clears its
  font atlas, so it stays sharp and whole.
- **1.13** An editor that its window has not shown for 60 passes (about a second of drawing), or
  whose window closed, gives back its undo steps, each a copy of the source; within another second
  its tokens, its checked JSON and its caches follow. It comes back with the caller's source, the
  caret, a height or width the reader dragged and an open find row, but nothing to undo. An editor
  in view keeps its steps, and so does one hidden for a shorter while. Editors under ever new ids
  so leave nothing behind but what egui keeps for a text edit and a scroll area. A code field does
  the same and keeps its committed value while its text differs from it.
- **1.14** `height` gives a multiline source its height, at least 72, in place of its size's
  starting height, as a document that fills the room it is in does. With a grip it is where the
  reader starts from; with `CodeResize::None` the source keeps to it as it changes.

## RC-CODE-EDITOR-2 Line numbers

- **2.1** `line_numbers(true)` draws a gutter at the start of a multiline editor: the surface fill
  (`width: calc(3ch + 2 * pad)`, wider for more digits) with a rule at its end, each line's number
  muted and right-aligned `pad` from the rule, level with the line.
- **2.2** A wrapped line keeps one number, level with its first row.
- **2.3** `first_line_number` (1 by default) numbers the first line, for an excerpt.

## RC-CODE-EDITOR-3 Diagnostics

- **3.1** `diagnostics(&[CodeDiagnostic])` lists the problems below the source, `padding: 4px 8px`
  in small type, each in its severity's tone (danger for errors, warning for warnings), reading
  `line:column message`, `line message` or the message alone, in a polite live list.
  `list_diagnostics(false)` drops the list; the marks, the gutter, the hover tip and F8 remain.
- **3.2** `invalid(true)`, or an error diagnostic, draws the danger border and marks the text area
  invalid. Warnings alone leave it valid.
- **3.3** A line number whose line a diagnostic points at takes the tone of the worst severity
  reported there.
- **3.4** Each diagnostic's range gets a wavy underline in its severity's tone: from its `column`
  to its `end` (counted from 1, the end excluded, the end line defaulting to the line), else the
  word at its column (at least one character, the one before the line end when the column is
  past it); a diagnostic with a line and no column marks the line's text without its
  indentation.
- **3.5** F8 in the text area selects the next marked range after the caret and Shift+F8 the
  previous one, wrapping at either end, scrolls it into view, shows its hover tip and reads its
  message out in a polite status, present while the editor has diagnostics. Without a marked
  range the keys do nothing.
- **3.6** When the pointer rests on a marked range, or on an offset for which `hover(source,
  offset)` answers text (`source` being the text the byte offset belongs to, this frame's edits
  included), a tooltip under that character lists each problem marked there in its severity's tone,
  then the caller's text (`max-width: 360px; padding: 6px 8px`, the popup surface). The tip
  stays while the pointer moves into it, hides 0.3 s after the pointer leaves both, and closes on
  Escape (which goes no further), on an edit and when the text area loses focus. `hover` is asked
  when the pointer reaches another character and after an edit, not again while the pointer rests:
  an answer that changes meanwhile shows at the next move.

## RC-CODE-EDITOR-4 Completions

- **4.1** `completions(&[Completion])` completes the word before the caret (a letter, `_` or `$`
  followed by letters, digits, `_`, `$` and `.`) with the completions that match it
  (RC-COMPLETION-LIST-2.1). A label equal to the word is left out; an empty word is completed with
  nothing unless the reader asks.
- **4.2** Typing or moving the caret in an editable editor opens the list of matches, and
  Ctrl+Space opens it whatever the word before the caret, an empty word matching every
  completion. The list is a completion list (RC-COMPLETION-LIST-1) with its first option active.
  The text area autocompletes from a list, has a listbox popup, names the list it controls and
  the active option as its active descendant, and keeps focus. An open input method composition
  closes the list.
- **4.3** While the list is open, ArrowDown and ArrowUp move the active option, wrapping, Enter
  or Tab insert it once the list has been drawn, and Escape closes it until the next edit; those
  keys go no further than the editor. Without `indent_with_tab`, Tab while no list shows asks for
  the completions at the caret and shows them without inserting; with nothing to show it moves
  focus. Moving the pointer onto an option activates it and pressing it inserts it, focus staying
  in the text area. Losing focus closes the list.
- **4.4** Inserting an option replaces the word before the caret (or the range its source names)
  with its label as an editor edit (6.1), puts the caret after it and closes the list. Options
  found for text that has changed since insert nothing, and an edit made while the pointer holds
  an option closes the list.
- **4.5** The list opens at the caret: below its line, or above it when there is more room there;
  `flip_completions(false)` keeps it below. It follows the caret as the reader types.
- **4.6** `completion_source(&source)` instead calls `source(&CompletionRequest { value, caret,
  query, explicit })` on each edit, caret move, Ctrl+Space and revealing Tab, which answers at
  once `None` or a `CompletionAnswer` of options and, optionally, the text they replace (`from`,
  defaulting to the start of the word, `to`, defaulting to the caret, in bytes; an offset
  inside a character takes the whole character). The options are matched
  against the text from `from` to the caret unless the answer sets `filter(false)`; when that
  text is empty, all of them show after an edit or Ctrl+Space and none after a bare caret move.
- **4.7** An option shows its completion's `kind` as a tag; while an option with
  `documentation` is active, the list shows it (RC-COMPLETION-LIST-1.4).
- **4.8** A completion's `insert_text` is inserted instead of its label; only it reads `${…}` as
  a field holding its default text, and a backslash before `$`, `}` or a backslash quotes it.
  Completion text reads CRLF and CR as LF, and the lines after the first take the indentation of
  the line the insertion goes into. The first field is selected (else the caret goes after the
  insertion); while the selection stays in the current field, Tab selects the next field, then the
  end of the insertion, and Shift+Tab the previous field. Tab elsewhere or after the end, any
  change outside the current field, Escape, locking the editor and leaving it end the stepping;
  edits inside the current field keep it and move the later fields.

## RC-CODE-EDITOR-6 Editing

- **6.1** The editor's own edits go on the text area's undo stack, one step each, among the
  reader's typing, and report a change. Read-only and disabled editors make none. While an input
  method composes, its keys and the Enter that commits it are the input method's.
- **6.2** Enter keeps the indentation of the line, goes a level (`indent` spaces, 2 by default) in
  after an opening bracket and moves the matching closer right after the caret to a line of its
  own. The spaces between the caret and that closer go, so the brackets line up (ui-components
  leaves them).
- **6.3** With `indent_with_tab(true)`, Tab inserts spaces to the next stop, or indents every
  non-blank line of a selection across lines, and Shift+Tab takes a level off each line the
  selection touches; focus stays. After Escape, Tab and Shift+Tab move focus as usual. Without
  it, Tab moves focus and inserts nothing. Backspace in the leading spaces of a line steps back
  to the previous stop, and a closer typed on a blank indented line takes a level off first
  (alumina-code's keys, beyond ui-components). A tab already in the text counts as 4 columns, as
  wide as it is drawn, and a line of only spaces inside a selection stays as it is (ui-components
  counts 1 and indents every non-empty line).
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
- **6.6** `tab_characters(true)` makes a level a tab character instead of `indent` spaces: Tab
  inserts one at the caret, in place of the selection, or before each non-blank line of a selection across lines, and
  Enter after an opening bracket adds one. Shift+Tab takes one tab or up to 4 spaces off. An
  addition of this port.
- **6.7** In a multiline editor, also a read-only one, Page Down and Page Up move the caret by the
  lines in view less one, in its column, and the view as far; with Shift they move the end of the
  selection. Past the first or the last line they go to the start or the end of the source. An
  addition of this port: the browser does it in ui-components.

## RC-CODE-EDITOR-7 Find and replace

- **7.1** With `allows_search(true)`, Ctrl+F (Cmd+F) in the text area opens a find bar between the
  toolbar and the source, on the surface fill, and moves focus to its find box, seeded with the
  text area's selection when that is one line. The bar reads the current match of the total, its
  Previous and Next buttons are disabled without matches, and it ends with a Close button.
- **7.2** Each place the literal query occurs, matched case-insensitively by Unicode lowercase
  and without overlaps, is drawn on the highlight fill, the current one on the current
  highlight with a warning outline. Ranges always refer to the source, also after characters
  whose lowercase form changes length. Changing the query makes the first match at or after the
  caret current; the buttons, Enter and Shift+Enter move to the next and previous match,
  wrapping, and the text area scrolls the current match into view.
- **7.3** An editable editor's bar also holds the replacement box, Replace (replaces the current
  match and moves to the next one) and Replace all (every match in one edit, one undo step).
  When no match is left, focus moves to the find box. A read-only or disabled editor shows none
  of them.
- **7.4** Escape in the bar, or its Close button, closes it and returns focus to the text area
  with the current match selected.
- **7.5** On Windows and Linux Ctrl+H, in the text area or in the bar, opens it at the replacement box of an
  editable editor (at the find box of another). Ctrl+H, Ctrl+K and Ctrl+U, with which egui's text
  areas delete text there, change nothing in the source and stay for the host.

## RC-CODE-EDITOR-8 Field

- **8.1** `CodeField::new(label, &mut value)` is a field (label, description, message line) whose
  control is a code editor named by the label, with line numbers unless `line_numbers(false)`,
  long lines scrolling sideways unless `wrap(CodeWrap::Soft)`, the starting height of `size`
  (`sm`, `md` by default, `lg`, also the field's size) and the caller's `placeholder`.
- **8.2** `language("json")` colours JSON with tokens covering the text exactly: object keys,
  other strings, numbers (`-?(0|[1-9]\d*)(\.\d+)?([eE][+-]?\d+)?`), `true`, `false` and `null`
  (literals, not followed by a word character), braces, brackets, colons and commas
  (punctuation), and any other character outside JSON's white space
  (invalid; a no-break space or another wide or thin space is one). A string without its
  closing quote ends with its line. The code editor's `language("json")` colours it the same way.

## RC-CODE-EDITOR-9 JSON validation

- **9.1** Text that does not parse as JSON makes a JSON field invalid with "Enter valid JSON:
  check line L, column C." naming where parsing stopped; this check runs before the caller's
  `validate`. Blank text parses as no value: valid unless the field is required. Otherwise the
  caller's first error diagnostic makes the field invalid with its message.
- **9.2** The line and column, counted from 1 (the column in characters, the line as the gutter
  numbers it), are those of the first token that breaks JSON's grammar (a missing value, a
  trailing comma, an unclosed bracket at the end of the text), read with an explicit stack so
  deep nesting costs no recursion; when the tokens follow the grammar, the first character a
  string refuses (a bad escape, a raw control character).
- **9.3** That place is an error diagnostic with the field's message: underlined, its line number
  in the danger tone, read by the hover tip and F8. The editor does not list it below the source
  (`list_diagnostics(false)` by default), since the field shows it.

## RC-CODE-EDITOR-10 JSON formatting

- **10.1** A JSON field that is not read-only shows a Format button (an extra-small ghost button)
  in the editor's toolbar. Pressing it lays the text out with `indent` spaces a level (2 by
  default, at most 10; levels past the 100th keep its indentation), an empty container on one line,
  and commits it. Formatting changes only
  white space, so every number, string and repeated key keeps the text it was written with. The
  button is disabled while the field is disabled, the text is blank, does not parse or is
  already formatted; a read-only field shows none.

## RC-CODE-EDITOR-11 Field behaviour

- **11.1** The field commits its text when focus leaves the field (moving between the text and
  the toolbar buttons does not) and reports it in `committed`; a text that assistive technology
  sets without focus commits at once. `committed(&text)` lets the caller hold the committed value;
  without it a text the caller changes while no part of the field has focus (another record, a late
  load) is the committed one from then on. While the text differs from it the field is dirty and, with
  `show_restore_button(true)`, the toolbar offers "Restore <label>", which puts the committed text
  back and returns focus to the text.
- **11.3** A read-only field keeps its text and line numbers visible and refuses edits; a disabled
  field disables its editor. Neither is ever dirty.

Not ported from section 11: the field's own undo history (the editor's undo applies) and the
field menu.

## RC-CODE-EDITOR-12 Scrollbar marks

- **12.3** A multiline editor with diagnostics draws a mark for each marked range along the right
  edge of the source (`min-height: 2px`), the danger tone for errors and the warning fill for
  warnings, at the range's place in the whole laid-out source, wrapped rows and excerpts
  included. F8 still reaches each one.

## RC-CODE-EDITOR-13 JSON schema

- **13.1** With `schema(&JsonSchema)`, text that parses is checked against this subset of JSON
  Schema, built with `JsonSchema`'s keyword methods: `type` (one or a list of object, array,
  string, number, integer, boolean, null), `enum`, `const`, `properties`, `required`,
  `additionalProperties` (`false`, or a schema for the other keys), `items` (one schema for every
  item), `minimum`, `maximum`, `minLength`, `maxLength` (in characters), `pattern` (matched
  anywhere in the string with Rust's regex syntax; a pattern that does not compile is ignored),
  `minItems` and `maxItems`. The text is checked again only when it or the schema changes, and the
  first 1,000 problems are reported. Both `enum` and `const` apply when both are given. Numbers
  compare by their decimal digits and exponent, never rounded to a float nor expanded by the
  exponent; a schema's number compares by its decimal spelling. Structured values compare by value:
  array order matters, object key order does not, a repeated key takes its last value. A value of
  the wrong type or outside its `enum` or `const` is not checked further. Parsing, checking and
  comparing use explicit stacks. Each problem is an error diagnostic marking the value (a missing
  property marks the object's `{`, a key `additionalProperties(false)` refuses marks the key),
  reading "Expected …", "Missing property …", "Property … is not allowed", "Use at least N items",
  "Use N items or fewer" or the field limits' messages. The field reports the first one as "Line L,
  column C: message", before the caller's `validate`.
- **13.2** At a key of an object the schema describes (through `properties`,
  `additionalProperties` and `items`, in text that may not parse yet), the field completes with
  the properties the object lacks: the quoted name, its types as description and its
  `description` as documentation. Inserting one replaces the key typed so far, never past the
  caret's line, and adds `: ` and a starting value as a snippet field (4.8): the `const`, first
  `enum` value or `default`, else `""`, `0`, `false`, `null`, `{}` or `[]` by type. A key already
  followed by a colon is replaced alone. Literal `$`, `}` and backslashes stay as written.
- **13.3** At a value it completes with the values the schema lists (`const` or `enum`), else
  `true` and `false` for a boolean, `null` for a null and the `default`, as JSON text.
- **13.4** Schema completions open while a key or value is typed, after a colon and on
  Ctrl+Space, never after a complete root value. Completions or hover content the caller gives
  replace the schema's.
- **13.5** Resting the pointer on a key or value (or F8 reaching a problem there) shows its
  schema's `description` in the hover tip after any problem marked there. Escapes in keys are
  decoded before the lookup.

## RC-CODE-EDITOR-14 JSON editing

- **14.1** A JSON field marks the bracket at the caret and its partner (6.5), pairs brackets and
  quotes with `auto_close_brackets(true)` (6.4) and keeps the indentation on Enter with `indent`
  spaces a level (6.2).
