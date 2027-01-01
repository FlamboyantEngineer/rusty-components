# Rich Text Editor

Reference: ui-components `specs/RICH-TEXT-EDITOR.md`, `labs/reference/rich-text-editor.css`.

`RichTextEditor` is a field for formatted text whose value is the document as ProseMirror JSON
(`RichTextDocument`). ui-components runs it on ProseMirror in the browser; here the engine is
[canvist](https://github.com/canvist/canvist) 0.3.0 (pinned exactly, Unlicense), whose document
model, commands, keymaps, history and input rules follow TipTap's StarterKit, the same node and
mark names and shortcuts ui-components uses. canvist's layout breaks lines, stacks blocks and
answers hit tests and caret motion; this crate measures its text with egui's fonts and paints its
display list with egui. Every use of canvist goes through `rich_text/engine/`.

Ported so far: the editor and its field, the commands and controller (block commands
included), the format toolbar, the selection toolbar, the insert menus, the block handle and the
HTML and text export. Not ported: block markers (12.2), caller schemas and extensions (2.2,
13), engines and views outside the field (14), form submission (4.3, egui has no forms) and the
block type select's `preview` labels (6.2: a host's styles cannot reach egui's options, so
options show a glyph and a name). The slash menu's caret placement under a scaled ancestor (8.1)
has no egui counterpart: the menu opens at the slash's box on screen.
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
- **1.5** `toolbar` draws a row above the document (`padding: 4px 6px`, a border below) and
  `chrome` draws after it, each with the editor's controller (5.2): ui-components' `toolbar` and
  `children`.
- **1.6** Only the part of the document in view is laid out and drawn: blocks out of view keep
  estimated heights until they scroll in.
- **1.7** Assistive technology is told the lines in view as text runs, with the place of each
  character, and where the caret or the selection stands among them; a placeholder is no text. Text
  it enters, as a dictation program does, takes the selection's place in an editable document.

## RC-RICH-TEXT-EDITOR-2 Schema

- **2.1** The schema holds `doc`, `paragraph`, `heading` (`level` 1 to 3), `blockquote`,
  `codeBlock`, `horizontalRule`, `bulletList`, `orderedList` (`start`), `listItem`, `taskList`,
  `taskItem` (`checked`), `text` and `hardBreak`, and the marks `link` (`href`, `title`), `bold`,
  `italic`, `underline`, `strike` and `code`, named as ui-components names them, so their JSON
  loads unchanged.
- **2.3** Task items draw a checkbox (the `Checkbox` mark, checked while the task is done) before
  their content: a checkbox named "Task done" (`taskDone`) and described by the item's text, so
  each task's checkbox is told apart. Pressing it (or Space while it has focus) toggles the item's
  `checked` attribute as an edit. A read-only editor's checkboxes stay focusable but do not
  change; a disabled editor's take no focus.

## RC-RICH-TEXT-EDITOR-3 Editing

- **3.1** The shortcuts are canvist's StarterKit bindings, ui-components' own (`Mod` is Ctrl, or
  Cmd on Apple platforms): Mod+B bold, Mod+I italic, Mod+U underline, Mod+Shift+S strike, Mod+E
  inline code; Mod+Alt+0 paragraph, Mod+Alt+1 to 3 headings, Mod+Alt+C code block; Mod+Shift+7
  numbered list, Mod+Shift+8 bullet list, Mod+Shift+9 task list, Mod+Shift+B quote; Mod+Z undo,
  Mod+Shift+Z and Mod+Y redo; Alt+Shift+Up and Down move the block (5.5); with the base keys: arrows, Home, End, word and line motion and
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
  composition (shown at the caret, which the editor reports as the input method's place), an
  input method's deletion around the caret or composition (Backspace and corrections on an Android
  keyboard), copy, cut and paste act at the selection. egui's clipboard carries text: a paste of the
  text this editor last copied keeps its blocks and marks; other text pastes one paragraph per line,
  verbatim inside code.
- **3.6** A composition ends with the text it shows, as a browser commits it, when focus leaves the
  document, when the editor turns read-only or disabled, and when a press moves the caret, which
  the input method is told of. The editor then takes typing and keys as before.
- **3.7** Text an input method commits becomes one paragraph per line, as pasted text does. A line
  break committed alone ends the composition and adds nothing: the Enter key arrives by itself.
- **3.8** An editor that its window has not shown for 60 passes (about a second of drawing), or
  whose window closed, closes its document, layout and undo steps. It opens the caller's value
  again when it comes back, scrolled as it was, with the caret at the start and nothing to undo.
  An editor in view, or hidden for a shorter while, keeps them.

## RC-RICH-TEXT-EDITOR-4 Field behaviour

- **4.1** A read-only editor keeps its document focusable and selectable (caret motion,
  selection and select-all) and refuses every edit; a disabled one is dimmed and takes no
  focus. `invalid` marks the field invalid. A required editor is invalid while its document is
  empty: nothing but structure (whitespace-only text, line breaks, and empty paragraphs, lists,
  quotes or code blocks); any other leaf, such as a divider, counts as content. In a
  [form](FORM.md) that shows when the form's mode says (RC-FORM-1.4), else from the start.
- **4.2** When the value changes to a document other than the one shown, the editor replaces
  its document as one undo step. Only the top-level blocks that differ are replaced, so the
  selection stays where it was in the others, and in a changed text that keeps its place, before or
  after the part that changed. The field commits when focus leaves it (`committed` in the
  response) while the value differs from the committed one; moving between the document, the
  toolbar and the restore button does not leave it. `committed(&document)` lets the caller hold the
  committed document; without it a document the caller changes while no part of the field has focus
  (another record, a late load) is the committed one from then on. The field is dirty while the value differs from it, and
  `show_restore_button` shows a restore button that puts it back.

## RC-RICH-TEXT-EDITOR-5 Commands and controller

- **5.1** `RichTextCommand` is plain data naming schema types: `ToggleMark` (at a caret it
  applies to what is typed next), `SetBlock` (with JSON attributes), `ToggleWrap` (wraps in a list
  or quote, turns a list into another kind, task lists converting their items, or lifts out of
  it), `Insert` (a text block type by turning the block into it; another block, such as
  `horizontalRule`, in place of an empty text block or after the current one, the caret going
  into the text block after it, added when none follows), `InsertText`, `SetLink`, `Undo`,
  `Redo`, `MoveBlock`, `DuplicateBlock` and `DeleteBlock` (5.5). canvist runs them: its mark,
  block, wrap and list commands, as its StarterKit binds them to keys, and block moves, inserts
  and removals in one transaction each.
- **5.2** The `RichTextController` that `toolbar` and `chrome` receive answers `is_editable`,
  `is_selection_empty`, `link` (the address of the link at the selection), `supports` (the schema
  has its types), `can` (it would change the document or the selection now, worked out once per
  editor state), `is_active` (a mark on every selected character or among the caret's marks;
  every selected text block of the type and attributes; the selection inside the list type or
  quote), and runs commands with `run` (which sends focus back to the document) and `focus`.
  `track_focus` counts a caller control's focus as focus inside the editor, so moving to the
  chrome neither commits the value nor hides the selection.
- **5.3** A caller's own controls drive the editor through the controller in `toolbar` or
  `chrome`, beside `FormatToolbar` and `SelectionToolbar`.
- **5.4** `SetLink` with an address links the selected text, changes the whole link around a
  caret (every adjacent run carrying the same link, whatever its other marks), or at a caret
  outside a link inserts the address as linked text; with `None` it removes the link from the
  selection or around the caret. An empty or unsafe address (`javascript:`) is refused. At a
  caret the caret stays where it was; the address a link already has applies and changes
  nothing (no undo step), as ui-components' `setLink`.
- **5.5** The block commands act on the top-level blocks the selection touches, one or several (a
  select-all touches them all): `MoveBlock` swaps them with the block before (`Up`) or after
  (`Down`) and keeps the selection in them (refused when there is no such block),
  `DuplicateBlock` inserts a copy of them (fresh block ids) after them and moves the selection
  into the copy, and `DeleteBlock` removes them, the caret going to the start of the block after
  them or the end of the one before, leaving an empty paragraph when they were the whole
  document. Alt+Shift+Up and Down in the document run `MoveBlock`.

## RC-RICH-TEXT-EDITOR-6 Format toolbar

- **6.1** `FormatToolbar::new().show(ui, controller)` draws a toolbar (role `Toolbar`, named
  "Text formatting" or its `label`) of undo and redo, the block type select, the marks (bold,
  italic, underline, strike, code), the link button and the bullet, numbered and task lists and
  the quote, with separators between the groups. Each command is a small icon button with a
  tooltip naming its shortcut in the platform's notation (RC-SHORTCUT-1.2); marks, lists and the quote are toggle buttons, pressed while
  active; a button is disabled while its command cannot run and left out when the schema lacks
  its types. A press runs the command and returns focus, and the selection, to the document. The
  toolbar, with a caller's controls in it, is one Tab stop whose arrows walk its controls
  (RC-FOCUS-1.6).
- **6.2** The block type select ("Block type", no visible label) lists the text block types the
  schema supports (paragraph as "Text", headings 1 to 3, code block) with their glyphs, shows the
  type of the selected blocks, or its placeholder when they differ, and choosing one turns the
  selected blocks into it. `show_with` draws a caller's controls after the toolbar's own, such
  as `InsertMenuButton` (ui-components' `children`). Each editor's select is its own, so Tab
  reaches the toolbars of several editors in one place, read-only ones among them.
- **6.3** The link button (pressed on a link; disabled where a link could not go, unless the
  selection has one) opens a popover with a "Link address" field holding the current address and
  focused, an Apply button (disabled for an empty or unsafe address) that Enter also presses, and
  a "Remove link" button while the selection has a link. An address without a scheme that is not
  relative (`/`, `#`, `?`, `.`), such as `www.example.org` or `localhost:3000`, links to
  `https://` and that address; `name@example.org` links to `mailto:`. A refused address shows the
  `urlMismatch` message. Applying or removing closes the popover and returns focus to the
  document.

## RC-RICH-TEXT-EDITOR-7 Selection toolbar

- **7.1** `SelectionToolbar::new().show(ui, controller)` floats a toolbar (`FloatingToolbar`,
  named "Selection formatting" or its `label`) of the mark buttons and the link button above a
  selected text range while the document or the toolbar has focus and the editor is editable,
  following the selection; a caret shows none, and neither does a range scrolled out of view.
- **7.2** Alt+F10 in the document moves focus to the toolbar's first enabled button; Escape in
  the toolbar returns focus to the document and hides the toolbar until the selection changes.
  Escape in the document keeps focus there.

## RC-RICH-TEXT-EDITOR-8 Insert menu

- **8.1** `InsertMenu::new().show(ui, controller)` in `chrome` opens a `CompletionList` (named
  "Insert commands" or its `label`) at the slash while the focused, editable document has a `/`
  at the start of a text block or after white space, followed by a query up to the caret (no
  white space; not in a code block or inline code). It lists the built-in entries the schema
  supports (`insert_items`: paragraph, headings 1 to 3, code block, bullet, numbered and task
  lists, quote, divider) then the caller's `items` (`InsertMenuItem`: `id`, `label`,
  `description`, `glyph`, `keywords`, `command`), matched by label or keyword as completions
  match (`match_insert_items`, best first, ties in order, stopping at a prefix match), and keeps
  those that can run at the block once the query is removed (a block type already in effect
  counts). It closes when none match or apply.
- **8.2** While the menu is open, ArrowDown and ArrowUp move the active entry (wrapping), Enter
  or Tab replace the slash and query with the active entry's command, and Escape closes the menu
  until that slash query ends; the document leaves these keys to the menu. Pressing an entry
  inserts it. Removing the query and running the command are one edit with an undo step of its
  own, so undo restores the query; a refused command leaves the query in place. Keys pressed
  while an input method composes are left alone. Focus stays in the document, which
  autocompletes from a list (`AutoComplete::List`, `HasPopup::Listbox`) and, while open, names
  the list as controlled and the active entry as its active descendant.
- **8.3** `InsertMenuButton::new().show(ui, controller)` draws an icon-only menu button ("Insert",
  the `Plus` glyph, `margin-inline-start: 4px`) listing the same entries with their glyphs;
  choosing one runs its command at the selection and returns focus to the document. It is
  disabled while the editor is not editable.

## RC-RICH-TEXT-EDITOR-9 Block handle

- **9.1** `BlockHandle::new().show(ui, controller)` in `chrome` draws the handle 2 px from the
  surface's start at the top of the top-level block level with the pointer (over its text or the
  gutter beside it; in a gap between blocks the nearer one; over the handle itself the block
  stays), or else of the first top-level block the selection touches while the document, the
  handle or its menu has focus. It draws nothing otherwise, or while the editor is not editable.
  Hovering never selects, focuses or changes the document; the handle follows its block as the
  document changes and scrolls.
- **9.2** The grip (the `GripVertical` glyph, 14 px wide, muted, no accessibility name and no
  focus) drags its block between the top-level blocks: while the pointer is over the surface a
  2 px accent drop indicator (inset 4 px) marks the gap before the first block whose middle lies
  below the pointer, or after the last block. Dropping there moves the block into that gap as one
  edit with its own undo step, never into a list or quote, and selects it. A drop that would leave
  it in place, a drop outside the surface and a drag cancelled with Escape change nothing and show
  no indicator. The handle stays on the dragged block at the dragging opacity until the drag
  ends. A drag belongs to the document it started in: once the document changes, it shows no
  indicator and its drop changes nothing. The block menu and Alt+Shift+Up and Down are the
  keyboard alternative.
- **9.3** The menu button (an extra-small icon button "Block actions", `EllipsisVertical`)
  selects the block when it opens (a selection over several blocks including it stays, so the
  menu acts on all of them) and offers a "Turn into" submenu of the block types and wrappers the
  schema supports, then "Move up", "Move down", "Duplicate" and "Delete" (disabled when they
  cannot run). Choosing an entry runs it and returns focus to the document.
- **9.4** `grip(false)` leaves out the grip and dragging, `menu(false)` the menu button (so the
  handle holds no focus target); with both off the handle draws nothing. While a handle with
  either control is shown, the surface keeps a gutter before the document for the controls it
  is drawn with (`data-gutter`: 36 px for both, 22 px for the grip, 24 px for the menu); without
  one it keeps its 12 px padding.

## RC-RICH-TEXT-EDITOR-10 Export

- **10.1** `RichTextDocument::to_html` (ui-components' `serializeRichTextHtml` with the default
  schema) writes the document as HTML, each node and mark as the default schema renders it: `p`,
  `h1` to `h3`, `blockquote`, `pre` and `code`, `hr`, `ul`, `ol` (with `start` when it is not
  1), `li`, task lists as `ul data-type="taskList"` and task items as `li data-type="taskItem"
  data-checked` holding a disabled checkbox (checked when done) and a `div` of their content,
  `br`, and the marks nested link, `strong`, `em`, `u`, `s`, `code`, outermost first. Runs of
  shared marks stay in one element. Text and attribute values are escaped, so a mark's element
  stays whole whatever its attributes hold; void elements have no closing tag. A link renders an
  `a` with its safe `href` and its `title` only, opening in the same tab. It needs no engine.
- **10.2** `RichTextDocument::to_text` (`serializeRichTextText`) writes the document's text: one
  line per text block, empty ones included, and a line break for each hard break.

## RC-RICH-TEXT-EDITOR-12 Long documents

- **12.1** `max_height` bounds the document's height: past it the document scrolls inside the
  frame with the wheel and keeps the caret in view, under an overlay scrollbar thumb. Without it
  the field grows with its document, and an enclosing scroll area keeps the caret in view.
