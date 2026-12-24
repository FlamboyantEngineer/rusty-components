# Unsaved changes guard

## RC-UNSAVED-1 Registration

- **1.1** Each pass, every editor registers with the guard under its key: whether it is dirty,
  its label and whether it can save. An editor that stops registering leaves the guard.
- **1.2** `is_dirty` says whether any registered editor is dirty.
- **1.3** While anything is dirty, a request to close the window is cancelled and the question
  opens instead (on by default, `confirm_close`).
- **1.4** Once the reader let the window go (Discard, or a save that finished) the guard closes it,
  and the close request that follows goes through though editors are still dirty.

## RC-UNSAVED-2 The question

- **2.1** `confirm_leave` returns `Clean` at once while nothing is dirty.
- **2.2** Otherwise it opens the question: a confirmation listing the dirty editors' labels.
- **2.3** When every dirty editor can save, it offers Save, Discard and Stay. Save reports the
  editors to save and holds the question pending until `finish_save` reports the result; a
  failure shows as the question's error, a success reports `Leave`.
- **2.4** When one cannot save, it offers Discard, destructive, and Stay. Discard reports the
  dirty editors.
- **2.5** Stay, Escape and Cancel close the question and change nothing, also while its save runs:
  the save's late result is then ignored, and nothing leaves.
- **2.6** Asking again while the question is open replaces it, but not while its save runs: that
  question stays, its actions pending, and the window, if that is what asked, closes once the save
  is done.
