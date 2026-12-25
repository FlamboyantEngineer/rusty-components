# Media Viewer

Reference: ui-components `specs/MEDIA-VIEWER.md`, `labs/reference/media-viewer.css`.

Not ported: right-to-left mirroring of the arrows, lazy thumbnail loading (egui's loaders fetch
each thumbnail when drawn), the narrow-header wrap, moving focus to the viewport when a refresh
disables the focused control, caller attributes and hook classes. The dialog keeps its body
padding. Thumbnails scroll with the wheel as egui's horizontal scroll areas do.

## RC-MEDIA-VIEWER-1 Viewer

- **1.1** `MediaViewer::new(id_salt, &items).show(ctx, &mut open)` shows a full-size `Dialog`
  with a close button and no action bar, titled by the shown item's `name` and described by its
  `caption`, while `open` is true; Escape and Close set it false and report `closed`. With no
  items it draws nothing and keeps `open`.
- **1.2** `.selected(&mut key)` holds the shown item's key; moving writes the new key and reports
  it in `selected`. A key naming no item shows the item shown before while it is listed, else the
  first. With more than one item the stage starts with a Previous button and ends with a Next
  button, each disabled but focusable at its end of the set, and the header shows "{n} of
  {total}" in a polite status.
- **1.3** With more than one item, the footer holds a "Thumbnails" group: one 64 by 48 button per
  item, named by its name, showing its `thumbnail_url`, an image's `src`, or else its type glyph,
  the shown one framed in the accent and marked current. Pressing one shows its item.
- **1.4** Page Up and Page Down, and Arrow Left and Arrow Right, show the previous and next item,
  except while the focused viewport scrolls sideways, when the arrows pan; `+` (or `=`) and `-`
  zoom a loaded image. These keys leave the focus where it is: on the stage, which stays the same
  focus stop for every item, or on the button that holds it. Presses with a modifier, and presses
  in a text field, a slider, or a dialog or menu above, are left alone, and a control of a
  rendered file keeps the arrows and the page keys.

## RC-MEDIA-VIEWER-2 Images

- **2.1** An image item (`media_type` `image/*` or none) draws in the zoomable viewport shared
  with image hotspots: at 100% it fits the stage and is never larger than its own size; the
  header's `ZoomControl` scales that fit (`.show_zoom_reset(true)` adds reset to
  `.default_zoom(…)`). A larger image pans by dragging, the wheel and the arrow keys; a new zoom
  keeps the viewport's centre in place.
- **2.2** "Rotate clockwise" turns the image a quarter turn; a sideways image fits and scrolls by
  its turned size.
- **2.3** Another item shows unturned at the default zoom; coming back to an item shows it afresh.
- **2.4** While the image loads the stage says "Loading" in a status, and the zoom control, the
  rotate button and the zoom keys are disabled. An image that fails shows an alert with its type
  glyph, "“{name}” could not be loaded." and Retry, which forgets the image and requests it again;
  `image_failed` reports the item once per address. `status` reports `Loading`, `Loaded` or
  `Failed` (`Loaded` for a file that is not an image).
- **2.5** With `.zooms_on_wheel(true)`, the wheel over a loaded image steps its zoom one level a
  notch, as do a pinch and the wheel with Ctrl or Cmd, keeping the point under the pointer in
  place, and does not scroll.
- **2.6** `.zoom(&mut f64)` holds the zoom; a zoom that is not finite and above 0 shows as
  100%; every request shows in `zoom_requested`, and moving to
  another item asks for the default zoom.
- **2.7** A new `src` for the same `id` keeps the zoom, the turn and the last decoded size while it
  loads, and keeps the viewport's centre once it has.

## RC-MEDIA-VIEWER-3 Other files

- **3.1** An item that is not an image shows what `.render_item(&mut |ui, item| …)` draws for it,
  without the zoom and rotate controls; the closure returns whether it drew anything. Each item's
  rendering takes ids of its own.
- **3.2** When there is no renderer or it drew nothing, the stage shows the type glyph and "No
  preview is available for this file.".

## RC-MEDIA-VIEWER-4 Accessibility

- **4.1** The stage is a focusable group named "{name}, viewer", which takes focus when the viewer
  opens. An image is named by its `alt`, else its name.
- **4.2** An item with a `download_url` offers "Download {name}" in the header: it opens the
  address in a new tab, or with `.host_downloads(true)` reports the item in `downloaded`.
  It opens `http` and `https` addresses only, and in a web page relative ones; for any other it is
  offered only with `.host_downloads(true)`, as on an attachment (RC-ATTACHMENT-1.8).
