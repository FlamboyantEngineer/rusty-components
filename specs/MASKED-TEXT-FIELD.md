# Masked text field

Reference: ui-components `specs/MASKED-TEXT-FIELD.md`, `src/components/masked-text-field/text-mask.ts`.

Not ported: forms (`formValue`), drag and drop, the announcement of a
refused paste (the description says it), tabular figures.

## RC-MASKED-TEXT-FIELD-1 Contract

- **1.1** `MaskedTextField::new(label, &mut value, mask)` is a [text field](TEXT-FIELD.md) whose
  value is the raw characters the mask's slots hold, never its separators. The text shows them
  formatted, each literal written once a slot after it holds a character; the placeholder is the
  mask with `_` in each slot unless given.
- **1.2** The mask reads `9` as a digit, `a` a letter, `A` a letter written in upper case and `*`
  a letter or a digit; every other character is a literal, and `\` makes the next one literal.
  `token(key, MaskToken)` adds or replaces a token. A decimal digit of any script reads as its
  ASCII digit. A value the caller gives may be raw or formatted;
  showing it never changes it, and an edit writes the raw value the mask keeps.
- **1.3** Typing and pasting keep only what each slot accepts, rewritten by its token (upper
  case for `A`); the caret stays after the same accepted characters.
- **1.4** A value with empty slots is invalid ("Enter the complete value.", pattern mismatch)
  before the caller's `validate`, which reads the raw value. `committed` (raw) reports the raw
  value; `complete` says every slot is filled.

## RC-MASKED-TEXT-FIELD-2 Editing

- **2.1** An edit bringing more accepted characters than the slots left free is refused whole
  rather than cut; a refused paste replaces the description with "Too long for this format.
  Nothing was pasted." (`refused`) until the next edit the field takes. An edit that would move
  later characters into slots that refuse them is refused too.
- **2.2** Backspace and Delete at a caret next to literals remove the nearest slot character past
  them, never a literal.
- **2.3** Text an input method is composing stays in the field as it stands, unmasked, and the
  value waits. When the composition ends, or focus leaves, the mask reads the text once, and a
  commit reports the value the mask kept.
