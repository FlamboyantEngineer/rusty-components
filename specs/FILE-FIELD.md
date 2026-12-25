# File field

Reference: ui-components `specs/FILE-FIELD.md`, `labs/reference/file-field.css`.

`FileField` is a field whose value is an ordered list of stored files (`FileFieldItem`: id, name,
size, MIME type, thumbnail, download URL), built on the field base and the
[file upload](FILE-UPLOAD.md): the upload chooses and checks new files and hands the accepted ones
to the owner (`selected`), who uploads them, lists the uploads (`uploads`) and adds the stored
files to the value.

Not ported: form values, undo and the field menu, focus on restore.

## RC-FILE-FIELD-1 Field

- **1.1** The field draws its label, description and validation around a file upload, 360 px wide
  by default. The command is named by the field's label and its own text (`Attachments Add
  files`, or `Attachments Browse` for the drop zone) and is the field's control. `variant`
  chooses the button or the drop zone.
- **1.2** Without `allows_multiple` or `accept_directory` the field holds one file: `max_files`
  defaults to 1 and the command reads `Add a file`; with them it reads `Add files`.
- **1.3** The upload's checks apply, `max_files` counting the held files and the uploads.
- **1.4** A required field with no file is invalid; `validate` checks the list. An invalid drop
  zone has a danger border.
- **1.5** A read-only field lists its files with their download links but no command and no
  removal; a disabled field disables the command and the remove buttons and dashes the rows.

## RC-FILE-FIELD-2 Files

- **2.1** Each held file is listed before the uploads; a file with a `download_url` has a link
  `Download <name>` that opens it in a new tab.
- **2.2** `file_actions` adds the caller's actions after the download link, `file_preview` the
  caller's preview; neither applies to uploads.
- **2.3** A held file's remove button commits the value without it; an upload's reports
  `upload_removed`.
- **2.4** Uploads list their progress or error after the held files; while one runs the field
  reports `pending` and its validation is pending (`Validating`), so a form around it blocks a
  submit until the upload ends.
- **2.5** With `allows_reordering`, the held files move by their handles or Alt+Arrow keys and
  each move commits the value.

## RC-FILE-FIELD-3 Changes

- **3.1** While the value differs from `committed`, each held file not in it is marked added.
- **3.2** The committed files the value no longer holds follow the list in a group named `Removed
  files` (its title hidden with `hide_removed_label`): each a row dashed in the danger color, with
  its glyph, its name struck in that color and cut to the room the rest leaves, and at the row's end
  its size, its download link and a restore button `Restore <name>` (with `show_restore_button`)
  that puts it back in its committed place (`restore_file_item`) and commits. The restore buttons are
  disabled while the field is full or locked.
