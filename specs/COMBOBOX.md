# Combobox

Reference: ui-components `specs/COMBOBOX.md`, `labs/reference/combobox.css`,
`labs/reference/tag-group.css`.

`Combobox` is a text input with a list of suggestions. The reader types to filter the list,
moves through it with the arrow keys while focus stays in the input, and picks one option, or
several shown as chips. `ComboboxField` puts it in the field around a control: label,
description, validation and dirty state. The picker vocabulary (`PickerOption`,
`PickerSection`, `PickerEntry`) is shared with the other pickers.

Not ported: remote search through a loader (`loadItems`, paging, search delay; the caller filters
`items` from the typed text and sets `loading` instead), custom option content, shortcuts and
tooltips on options, the composed input/content parts, native form reset, the typed-text value of
`ComboboxField` and focus on the input as it first shows (`autoFocus`, UIC-COMBOBOX-5.7).

## RC-COMBOBOX-1 Field

- **1.1** The field frame holds the chips of a multiple combobox, a search glyph for the `Search`
  variant and the text input, then the busy indicator and the clear button when they apply, and the
  button that opens the list ("Show suggestions", not a tab stop). The input is a combobox one types
  into, whose text, caret and selection assistive technology reads, named by `label`, reporting
  whether the list is open, the highlighted option as its active descendant, busy while loading and
  invalid when marked.
- **1.2** `size` sets the frame height and the type of the field and of the list's rows; the
  default width is 240 px (`width` changes it).
- **1.3** Disabled or read-only, the list never opens; read-only draws the dashed inactive frame
  and keeps the input focusable, so its text can be read and copied but not changed;
  disabled the inactive fill and muted text; assistive technology hears the one that holds. `invalid` draws the danger border; `loading` a
  muted spinner.
- **1.4** While the input holds text and the combobox is editable, a clear button empties the
  input and, for a single combobox, the value; focus stays in the input.

## RC-COMBOBOX-2 Suggestions

- **2.1** Suggestions are options (id, label, optional description, icon, disabled) or sections
  (an optional heading over options). A row is at least a control tall with `2px 8px` padding;
  the icon comes 8 px before the label, the description sits under the label in the small muted
  type, and an option without one, or with a blank one, is one line tall. The highlighted row takes the hover fill; the selected row's label takes the accent ink;
  a disabled row is faded and cannot be picked. A list of more than 100 rows draws, and hands to
  assistive technology, only those near the view and the highlighted one, as RC-SELECT-FIELD-3.7.
- **2.2** `default_items` are filtered by the typed text (labels containing it, ignoring case and
  accents; sections left empty are dropped). `items` are shown as given, for a caller that filters them.
  Deleting the whole text of a single combobox clears its value.
  `input_value` holds the text outside the combobox.
- **2.3** The list opens as the reader types (`MenuTrigger::Input`, the default), also on focus
  (`Focus`), or only on Arrow Down, Arrow Up and the button (`Manual`). Opened without typing, the
  list of a single combobox starts at the chosen option, highlighted and in view. It closes when
  focus leaves the input.
- **2.4** Arrow Down and Arrow Up move the highlight over enabled options; Enter or a press picks
  the option, writes its label to the input and closes the list; Escape closes it. Tab with a
  highlighted option picks it. Enter without a highlight picks the option whose label is the typed
  text, ignoring case and composition unless one label fits exactly, if it is the only one; else it
  closes the list.
- **2.5** With `allows_custom_value`, typed text stays when the input loses focus or Escape
  closes the list, and no option is chosen: a value whose label the text no longer is becomes
  `None`, reported as `Clear`. Text the host set stays the same way, and a value the host sets
  later shows its label. Without `allows_custom_value`, the input goes back to the chosen label
  or empties.
- **2.6** An empty list still opens (unless `allows_empty_collection(false)`) and says "No
  results", or "Loading" while loading.
- **2.7** The list floats 4 px below the field, at the field's width, in the raised panel with
  the border and shadow; it scrolls within 320 px.
- **2.8** An option can have a color (`swatch`): a color swatch of the icon's size before the label,
  after an icon. A select field shows it on its trigger as well. An addition of this port.
- **2.9** `default_items_with` takes a closure that builds the suggestions, called only while the
  list is open or being typed into, and in a pass whose press, key or request of assistive
  technology can open it. Hovering or focusing the field calls it never. `known_options` names the
  chosen value meanwhile. An addition of this port.

## RC-COMBOBOX-3 Picking and entering

- **3.1** A multiple combobox toggles the picked option, keeps the list open and clears the typed
  text. Its chosen options show in value order as chips before the input (22 px pills, 18 px at
  the small sizes), each with a remove button named "Remove <label>" while editable; Delete or
  Backspace on that button removes it too. A repeated id counts once.
- **3.2** `allows_create` ends the list with "Add “<text>”" while the trimmed text is not empty
  and no option has it as its label (ignoring case and composition). Enter on it or a press
  reports the text in `created` and closes the list.
- **3.3** `auto_highlight` highlights the first enabled row after each change of the text.
- **3.4** `completes_inline` completes text typed at the end of the input with the rest of the
  first label that starts with it, ignoring case and composition, and goes on, selecting the added
  part and highlighting that option; an option the text spells out whole is highlighted when no
  longer one is left. Every insertion completes, also one typed over the added part; deleting
  never does, and text being composed waits for its commit.
- **3.5** A chip draws its option's icon before its label.
- **3.7** The combobox remembers the option of every chosen id it listed or picked, as it was last
  listed, and `known_options` names
  chosen ids the suggestions do not list; a listed option names an id first.

## RC-COMBOBOX-4 Option content

- **4.3** `highlight_matches` marks the typed terms in the labels, as a text match does.

## RC-COMBOBOX-5 Open state and the list

- **5.4** `empty_state` replaces "No results".
- **5.5** `list_header` draws controls above the list, above a rule.
- **5.6** A list open when the combobox turns disabled or read-only closes once, with the reason
  `Lock`.

## RC-COMBOBOX-6 Change reasons

- **6.1** The response reports why the value changed (`Select`, `Remove`, `Clear`), why the text
  changed (`Input`, `Clear`, `Sync`) and why the list opened or closed (`Input`, `Focus`,
  `Manual`, `Select`, `Dismiss`, `Lock`).
- **6.2** Picking an option of a single combobox reports the value, closes the list with `Select`
  and writes the label as `Sync`; the clear button reports `Clear` for both value and text.

## RC-COMBOBOX-8 Field

- **8.1** `ComboboxField` names the combobox by its label, describes it, marks the frame dirty
  while the value differs from the committed one (without `.committed(…)`, the first value, or the
  last one the caller set while the field had no focus) and, when `required`, reports an empty value
  as invalid ("A value is required."), shown as its validation mode allows.
