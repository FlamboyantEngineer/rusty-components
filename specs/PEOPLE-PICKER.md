# People picker

Reference: ui-components `specs/PEOPLE-PICKER.md`, `labs/reference/people-picker.css`.

`PeoplePicker` chooses one person or group, or several. It is a configured combobox field
([COMBOBOX.md](COMBOBOX.md), RC-COMBOBOX-8): the caller searches people as the reader types, the
list starts with the current user, known people and recent people before a search, each person
shows with their avatar ([PEOPLE.md](PEOPLE.md)) and a multiple picker's chosen people show as
chips with their avatars. People are plain data (`PickerPerson`: id, name, initials, color key,
person or group, description, disabled and its reason); the value is the chosen id, or the list
of chosen ids.

Not ported: avatar pictures, search delays and minimum lengths (the caller decides when to
search), result pages, restore, undo and the field menu, form values and an owner's open state.

## RC-PEOPLE-PICKER-1 Field

- **1.1** The picker is a combobox field 280 px wide by default, named by its label, with the
  field's description, validation and required marker, the combobox's structure, states and
  keys, a placeholder and the sizes `sm`, `md` (the default) and `lg`.
- **1.2** `PeoplePicker::single` writes a picked person's name to the input and their id to the
  value; `PeoplePicker::multiple` holds the list of ids and shows each chosen person as a chip
  that leads with their 16 px avatar.

## RC-PEOPLE-PICKER-2 People

- **2.1** Each option shows the person's avatar (`xs`, `sm` or `md` for a `sm`, `md` or `lg`
  picker), their name and description, and is named by them. A person without a description, or
  with a blank one, is one line tall.
- **2.2** A group is drawn with the group glyph and its name in italics, on the row and the chip.
- **2.3** A disabled person is a disabled option the keys pass over and a press does not pick;
  their reason, when given and not blank, replaces the description.

## RC-PEOPLE-PICKER-3 Search and shortcuts

- **3.1** The response's `query` holds the text the reader typed (empty before a search, after a
  pick and after clearing) and `query_changed` tells when it changed; the caller searches and
  passes the people found to `results` (with `loading` while it searches), which the list shows
  as given. The last 1,000 people that searches returned stay known while `search_key` stays the
  same, and a chosen one always, so their chip and name keep showing after later results leave
  them out, also when the caller sets a value that holds them afterwards; an id no source gives
  shows itself.
- **3.2** Before a search the list starts with `current_user`, whose name is followed by a muted
  "(you)" that their option's name includes, wherever they are listed.
- **3.3** Before a search, `known_people` follow without a heading and then `recent` people under
  "Recent", each person once at their first place.
- **3.6** The picker draws one copy of each person by id in every place, the row, the chip and the
  input: the one a search returned while the person is chosen or among its results, as the newest;
  otherwise the caller's, the current user over a known person over a recent one.
