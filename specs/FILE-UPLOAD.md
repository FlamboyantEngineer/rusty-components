# File upload

Reference: ui-components `specs/FILE-UPLOAD.md`, `labs/reference/file-upload.css`.

`FileUpload` chooses files: through the owner's file chooser, and by dropping files on the drop
zone. It checks each file against the accepted types, the size and count limits and the owner's
own check, hands the accepted files to its owner and reports the refused ones. It holds no files
itself: the owner uploads them and passes them back as data (`FileUploadItem`: id, name, size,
MIME type, thumbnail, progress, error) to list them.

egui has no system file chooser: the command reports `browse_requested`, and the owner opens one
(with `rfd`, say) and passes the files it returns to `FileUpload::offer` on a later frame. Files
dropped on the window over the drop zone arrive by themselves (`OfferedFile::from_dropped`; their
MIME type comes from the extension, their size from the system or the browser), each with egui's
handle of it (`OfferedFile::handle`), which reads its contents also on the web.

Not ported: paste, answers the owner's check gives later (it answers at once), form submission
and the required refusal of a native form, the drop zone's own keyboard drop target, keyboard
drags from the handle (Alt+Arrow moves instead) and object URLs (thumbnails are image sources
egui's loaders read).

## RC-FILE-UPLOAD-1 Command

- **1.1** `variant` chooses the command: `Button`, the default, a button with the upload glyph
  reading the label; `Dropzone`, a dashed 56 px tall target holding the upload glyph, the label
  as its title, the description and a small Browse button named `Browse` and described by the
  title and description. Either one reports `browse_requested` when pressed.
- **1.2** Without a description of its own, the command is described by the accepted types as
  kinds (`.pdf` and `application/pdf` read `PDF`, `image/*` reads `images`, known office and
  text types by their short names; none when `*/*` accepts any file), the size limit
  (`Up to 10.0 MB`) and the count limit (`Up to 5 files`, `One file`) on one meta line.
- **1.4** A disabled upload disables its buttons and the drop zone, which takes no drops.
- **1.5** With `accept_directory`, a dropped folder is read through its subfolders, in name order,
  for its files; without it a dropped folder is ignored. A folder that cannot be read abandons the
  drop and shows its failure, reported as `read_failure`. Links to folders are not followed, and
  a link or file inside that cannot be read is passed over.
- **1.6** A read-only upload lists its files without the command, the refusals or the remove
  buttons.
- **1.7** An owner names the command by its own label followed by the command's text (a file
  field's `Attachments Add files`, or `Attachments Browse`).

## RC-FILE-UPLOAD-2 Checking files

- **2.1** A file passes when it matches one of the accepted types by extension, exact MIME type or
  MIME family, ignoring case, or always without types or when one of them is `*/*`.
  A dropped file has the type of its extension: every type the description names by a short name comes from its extension, as do the
  common image, audio, video, text, office and archive types; for another extension the type the
  drag told counts. Two names of one type match (`application/x-zip-compressed` and
  `application/zip`). A single-file upload considers only the
  first offered file (`MultipleFileBehavior::First`) or refuses a multi-file offer whole
  (`Reject`).
- **2.2** A file larger than `max_size` is refused (`Size`).
- **2.3** Refusals are reported as `rejected` and named in an alert below the command: by name
  for three refusals or fewer (`notes.txt is not an accepted type.`), else counted by reason;
  files over the limit are always counted, and each file the owner's check refused reads
  `<name>: <message>`. The next offer replaces the message, and one whose files all pass removes
  it.
- **2.4** Dropped files go through the same checks. While a drag of files is over the zone its
  border turns solid.
- **2.5** A file smaller than `min_size` is refused too (`MinSize`).
- **2.6** With `max_files`, the upload holds at most that many files, counting the listed files
  and the files handed on since the owner last gave a different list; the rest are refused as
  over the limit (`Count`). `full` reports a full upload.
- **2.7** `validate_file` checks each file that passed the type and size checks, given the files
  of the offer accepted before it: `Refuse(message)` refuses it (`Invalid`), `Unchecked` refuses
  it as unchecked. The checks run type, size, the owner's check, count.
- **2.8** A drag over the zone shows whether its files would pass what a drag tells (their count
  and the MIME rules): a success border and tint, else a danger border, tint and the no-drop
  cursor.
- **2.9** Of the widgets on a page that take files (drop zones, a message composer, a comment
  composer), at most one takes a drag or a drop: the innermost in sight under the pointer, on the
  layer on top there, so a file dropped on a dialog never reaches the page behind it and a zone
  scrolled out of sight takes nothing. egui's backends report no pointer position during a system
  drag. Without one, the widget the pointer was over when it was last seen takes the drop; when
  that was beside them all, the only such widget in sight, else the one holding focus, else the one
  the pointer was over before, else none. One behind an open modal never does. An
  application that knows the position (its own `dragover` handler, the system's cursor) sends it
  as `Event::PointerMoved` before the drop.
- **2.10** A file whose size nothing tells (`size_unknown`) passes `max_size` and `min_size`: its
  owner checks it once read.

## RC-FILE-UPLOAD-3 Listed files

- **3.1** The files are listed in a list named `Attachments`, one bordered row
  per file with its name cut with an ellipsis and its size (`format_bytes`: `512 B`, `1.5 KB`).
  A complete upload's name ends with a success check; a failed one's border is the danger color.
- **3.2** An uploading file shows a small progress bar named by the file name.
- **3.3** A failed file shows its error in an alert.
- **3.4** With `removable`, each file has a small remove button `Remove <name>`, reported as
  `removed`; once the owner drops the file, focus moves to the next file's remove button, else
  the previous one's, else the command.
- **3.5** A file with a `preview` shows it as a 24 px thumbnail; one that cannot load shows the
  type glyph.
- **3.6** `file_preview` may draw the caller's own preview instead.
- **3.7** Otherwise the file shows the glyph of its MIME type: the image badge, the film or
  the speaker, else the document.
- **3.8** `file_actions` draws the caller's actions after the size, before the remove button.
- **3.9** A file marked `added` has a success border and tint.
- **3.10** With `reorderable`, each row starts with a drag handle `Move <name>`. Dragging a row by
  its handle onto another file, or Alt+ArrowUp and Alt+ArrowDown anywhere in the row but a text
  control, reports a `FileUploadMove` (the file, the file it lands beside, before or after) and
  announces `<name> moved to position <n> of <count>`. The owner applies it
  (`FileUploadMove::apply`). While a drag runs, the dragged row dims and an accent line shows
  where it lands. Escape abandons the drag, and so does removing the dragged file.
- **3.11** A list of more than 100 files draws only the rows in view, the dragged one, the one with
  the focus and its neighbours; the others keep last frame's height and are left out of the
  accessibility tree. Tab still walks through every file.

## RC-FILE-UPLOAD-4 File drop zone

ui-components has no such widget: a browser delivers a drop to the element under the pointer, so
any element there can take files. egui hands every widget the same files, so `FileDropZone` lets
a host's own panel take part in the choice of 2.9. It checks nothing: the host checks the files.

- **4.1** `FileDropZone::new(id).label(..).show(ui, |ui| ..)` draws the contents in a group named
  by the label. It takes part in the choice of 2.9 with the upload's drop zone and the composers,
  every pass it is drawn and enabled, and reports `files_hovered` while it is the place a drag
  over the window would go to and `dropped`, the files dropped on it, each with egui's handle.
  The other places take none of them.
- **4.2** While files hover over it, it draws the drop zone's success border and tint (2.8)
  behind and around what it holds. A disabled zone takes nothing and draws nothing.
- **4.3** `file_drop_taken(ctx)` tells whether one of the page's places that take files took the
  pass's drop, so a window-level drop handler that runs after the page leaves it alone.
- **4.4** `only_when_pointed(true)` makes a zone take files only under the pointer or, without one,
  when the pointer was over it when it was last seen: never as the only place in sight or for the
  focus in it. A drop meant for the rest of the window then goes to the window.
- **4.5** `report_folders(true)` hands dropped folders over in `folders`, unread, with egui's handle,
  whose path says where each is; `dropped` holds the files beside them. Without it they are left
  out, or read for their files with `accept_directory`. A browser does not tell a folder from a
  file.

## RC-FILE-UPLOAD-5 Window drop overlay

- **5.1** `FileDropOverlay::new(message).show(ctx)`, called after the page and its overlays, takes the
  files dropped on the window that no place of 2.9 takes: `dropped` holds egui's handles of the
  files and folders, unread, and `file_drop_taken` is then true. Behind an open modal, or with
  `enabled(false)`, it takes nothing.
- **5.2** While files it would take are dragged over the window (`files_hovered`), the canvas color
  covers the page at 85% inside a success border, with the message in the extra large size in the
  middle, an optional glyph over it and an optional muted `description` under it. It is a polite
  status and lets the pointer through, so moving over a place that takes files gives the drag to
  that place and the overlay goes.
