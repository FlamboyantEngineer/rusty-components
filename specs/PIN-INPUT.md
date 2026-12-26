# Pin input

Reference: ui-components `specs/PIN-INPUT.md`, `labs/reference/pin-input.css`,
`labs/shadcn/pin-input.css`.

Not ported: forms (`name`, the hidden joined value), autocomplete hints, input method
composition inside a cell, undo and redo chords, the field menu, cells wrapping onto a second row.

## RC-PIN-INPUT-1 Contract

- **1.1** `PinInput::new(label, &mut value, length)` is a [field](FIELD.md) around a group
  (role `Group`) named by the label, holding `length` cells (1 to 64). Its value is the code as
  one string.
- **1.2** Each cell is named `Character n of length` and, unless concealed, carries its
  character as its value. Assistive technology can set the text of a cell that can be edited,
  which counts as a paste into it: a whole code set on the first cell fills all of them.
- **1.3** `kind` chooses what a cell takes: `Numeric` (the default) the digits 0 to 9,
  `Alphanumeric` Latin letters and digits, `Alphabetic` Latin letters. A decimal digit of any
  script (`٤`, `４`) is entered as its ASCII digit; other characters are dropped.
- **1.4** `concealed` draws a dot for each character and makes each cell a password input that
  never exposes its character, in the tree or in the response's `Debug`. `placeholder` shows in
  each empty cell.
- **1.7** A read-only field refuses typing, pasting and Backspace while the arrows still move; a
  disabled one takes no focus.
- **1.9** `separators` lists cell counts after which a decorative dash sits between the cells
  (`[3]` reads a code as two groups of three). Reference: cells a step taller than the field's
  controls, 6 apart, a 10 by 2 muted dash. Shadcn: square cells sharing their borders in one box
  per group, a focused cell drawn over its neighbours, a 9 by 1.5 dash in the text color.

## RC-PIN-INPUT-2 Entering a code

- **2.1** A character typed into a cell replaces its character and moves focus to the next cell;
  the last cell keeps focus. Typing the character a cell already holds moves on without a change.
- **2.2** Backspace erases the focused cell's character, or in an empty cell the previous one's,
  and moves focus back; later characters move up, so the value keeps no gap.
- **2.3** Left and Right move to the previous and next cell, Home to the first and End to the
  active cell: the first empty one, or the last. Focus never lands past the active cell: a press
  there focuses the active cell. One cell is a Tab stop (the focused, else the active one).
- **2.4** A paste writes the characters the cells take over the cells from the focused one on,
  keeping the characters after them and dropping what does not fit, and moves focus after the
  last pasted character.
- **2.5** An edit that makes a full code commits it (`committed`) and, when it filled the last
  empty cell or brought a whole code at once (a paste of `length` characters or more, even over a
  full code), reports it in `completed`. Overwriting a cell of a full code commits without
  completing; Enter on a full code completes it, a held one once. Focus leaving a changed code
  commits it.
- **2.6** A value is checked as it is: a character its cells do not take is a pattern mismatch,
  then more characters than `length` too long and fewer too short (an empty code is the field's
  to require), before the caller's `validate`.
- **2.7** Given `committed`, the field is dirty while the code differs and `show_restore_button`
  puts it back; without it each commit is the committed value, and so is a code the caller changes
  while no part of the field has focus (another record, a late load).
- **2.8** Delete removes the focused cell's character and keeps focus; later characters close up.
- **2.9** Ctrl+A (Cmd+A) selects the whole code, drawn in the selection color. On that selection
  Backspace or Delete empties it and focuses the first cell, a typed character or a paste
  replaces it from the first cell, and copy and cut take the whole code. Any other key ends it.
- **2.11** However many keys one frame brings, each goes to the cell the one before it left
  focused.
- **2.10** The focused cell of a code that can be edited asks for the on-screen keyboard, as a
  password while `concealed`. Text its input method commits counts as typed, and a deletion before
  the caret as Backspace.
