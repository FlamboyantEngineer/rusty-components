# Rich Text Editor

Reference: ui-components `specs/RICH-TEXT-EDITOR.md`, `labs/reference/rich-text-editor.css`.

`RichTextEditor` is a field for formatted text whose value is the document as ProseMirror JSON
(`RichTextDocument`). ui-components runs it on ProseMirror in the browser; here the engine is
[canvist](https://github.com/canvist/canvist) 0.3.0 (pinned exactly, Unlicense), whose document
model, commands, keymaps, history and input rules follow TipTap's StarterKit, the same node and
mark names and shortcuts ui-components uses. canvist's layout breaks lines, stacks blocks and
answers hit tests and caret motion; this crate measures its text with egui's fonts and paints its
display list with egui. Every use of canvist goes through `rich_text/engine/`.

This first part ports the editor and its field. Not ported yet: the controller and commands as
data (5), the format toolbar (6), the selection toolbar (7), the insert menu (8), the block handle
(9), HTML and text export (10), block markers (12.2), caller schemas and extensions (2.2, 13),
engines and views outside the field (14), toggling a task item's checkbox with the pointer (2.3),
form submission (4.3, egui has no forms) and the move-block keys (3.1, Alt+Shift+Up and Down).
The browser-specific parts (styles the engine needs, the browser selection, structural sharing
of reported documents) have no egui counterpart: each edit reports the whole document.

## RC-RICH-TEXT-EDITOR-1 Editor

- **1.1** `RichTextEditor::new(label, &mut document).show(ui)` draws a `Field` whose control is
  the document: an accessibility node of role `MultilineTextInput` named by the label, whose
  value is the document's text (one line per text block) and which carries the placeholder,
  read-only, disabled, invalid and required states. The control sits in the field's frame (the
  control frame, colored by focus, dirty, invalid, read-only and disabled) with the optional
  toolbar row above the document. The field is 640 pixels wide by default
  (`.ui-field.ui-rich-text-editor { width: 640px }`).
- **1.2** The engine is canvist, measured and painted with egui: text in Geist (code in Geist
  Mono, headings and bold in the strong face), line height 1.55, headings 1.6, 1.3 and 1.1 em with
  `1em 0 0.4em` margins, `0 0 0.6em` margins after paragraphs, lists, quotes and code blocks,
  lists indented 1.5 em, quotes with a 3 px border-colored bar, muted, code blocks and inline code
  on the surface color in the mono face at 0.9 em (code blocks padded 8 by 10 pixels with a border),
  links in the accent ink underlined, dividers a 1 px strong border with 12 px around them, and
  done tasks muted and struck through, as the reference sheet draws them.
- **1.3** The value is a `RichTextDocument`, ProseMirror JSON (`{ "type": "doc", "content" }`
  with nodes of `type`, `attrs`, `content`, `text` and `marks`); each edit sets it to the new
  document, without canvist's block ids. `RichTextDocument::empty()` is the schema's empty
  document (one empty paragraph); `from_json` refuses a document the schema cannot read.
  Documents are shared: cloning is cheap, and equal values compare equal at once.
- **1.4** While the document holds one empty text block, it shows the placeholder in the muted
  color, and the content names it as its placeholder.
- **1.5** `toolbar` draws a row above the document (`padding: 4px 6px`, a border below).
- **1.6** Only the part of the document in view is laid out and drawn: blocks out of view keep
  estimated heights until they scroll in.

## RC-RICH-TEXT-EDITOR-2 Schema

- **2.1** The schema holds `doc`, `paragraph`, `heading` (`level` 1 to 3), `blockquote`,
  `codeBlock`, `horizontalRule`, `bulletList`, `orderedList` (`start`), `listItem`, `taskList`,
  `taskItem` (`checked`), `text` and `hardBreak`, and the marks `link` (`href`, `title`), `bold`,
  `italic`, `underline`, `strike` and `code`, named as ui-components names them, so their JSON
  loads unchanged.
- **2.3** Task items draw a checkbox (the `Checkbox` mark, checked while the task is done) before
  their content.

## RC-RICH-TEXT-EDITOR-3 Editing

- **3.1** The shortcuts are canvist's StarterKit bindings, ui-components' own (`Mod` is Ctrl, or
  Cmd on Apple platforms): Mod+B bold, Mod+I italic, Mod+U underline, Mod+Shift+S strike, Mod+E
  inline code; Mod+Alt+0 paragraph, Mod+Alt+1 to 3 headings, Mod+Alt+C code block; Mod+Shift+7
  numbered list, Mod+Shift+8 bullet list, Mod+Shift+9 task list, Mod+Shift+B quote; Mod+Z undo,
  Mod+Shift+Z and Mod+Y redo; with the base keys: arrows, Home, End, word and line motion and
  deletion, Shift to extend, and Mod+A select all.
- **3.2** Typed at the start of a text block, `# ` to `### ` make headings, `- `, `* ` or `+ ` a
  bullet list, `1. ` a numbered list from that number, `[ ] ` or `[x] ` a task, `> ` a quote,
  ` ``` ` and a space a code block and `---` a divider; `**text**`, `*text*`, `_text_`,
  `~~text~~` and `` `text` `` format their text. Backspace right after a shortcut undoes it.
- **3.3** In a list item Enter splits the item (an empty item leaves the list), Tab nests it and
  Shift+Tab lifts it; outside a list Tab moves focus. Shift+Enter inserts a hard break.
- **3.4** The editor keeps one undo history, typing grouped by time; each document replaced from
  outside is one step of it.
- **3.5** Pointer: a press puts the caret, a drag selects, Shift+press extends the selection, a
  double press selects a word and a triple press its block. Typed text, an input method's
  composition (shown at the caret, which the editor reports as the input method's place), copy,
  cut and paste act at the selection. egui's clipboard carries text: a paste of the text this
  editor last copied keeps its blocks and marks; other text pastes one paragraph per line,
  verbatim inside code.

## RC-RICH-TEXT-EDITOR-4 Field behaviour

- **4.1** A read-only editor keeps its document focusable and selectable (caret motion,
  selection and select-all) and refuses every edit; a disabled one is dimmed and takes no
  focus. `invalid` marks the field invalid. A required editor is invalid while its document is
  empty: nothing but structure (whitespace-only text, line breaks, and empty paragraphs, lists,
  quotes or code blocks); any other leaf, such as a divider, counts as content.
- **4.2** When the value changes to a document other than the one shown, the editor replaces
  its document as one undo step. The field commits when focus leaves it (`committed` in the
  response) while the value differs from the committed one; `committed(&document)` lets the caller
  hold the committed document. The field is dirty while the value differs from it, and
  `show_restore_button` shows a restore button that puts it back.

## RC-RICH-TEXT-EDITOR-12 Long documents

- **12.1** `max_height` bounds the document's height: past it the document scrolls inside the
  frame with the wheel and keeps the caret in view, under an overlay scrollbar thumb. Without it
  the field grows with its document, and an enclosing scroll area keeps the caret in view.
