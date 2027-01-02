# Attachment

Reference: ui-components `specs/ATTACHMENT.md`, `labs/reference/attachment.css`.

Not ported: the attachment itself taking script focus, same-origin downloads (Download opens the
address in a new tab, or the host saves the file), lazy loading and referrer policy (egui's loaders
fetch), caller attributes and hook classes.

## RC-ATTACHMENT-1 Attachment

- **1.1** `Attachment::new(&data)` draws one `AttachmentData` (`id`, `remote_id`, `name`,
  `media_type`, `size`, `url`, `thumbnail_url`, `dimensions`, `status`, `progress`, `error`).
  `attachment_kind(media_type, name)` reads the media type without parameters: `image/*` is an
  image, `application/pdf` a PDF, the zip, gzip, tar, 7-Zip, RAR, bzip2 and xz types archives,
  `text/*`, JSON, XML and YAML text, anything else a file; an empty or
  `application/octet-stream` type leaves the kind to the name's extension. The status defaults to
  `Error` with an error, else `Complete`.
- **1.2** An image with a safe `thumbnail_url` or `url` (the thumbnail preferred) shows as a tile
  on the hover color in the image's shape, scaled to fit 320 by 240 and at least 120 by 107, or
  160 tall (80 to 480 wide) in a list of several, or 112 tall (56 to 336 wide) in the attachments of
  a message composer; past those bounds it is cropped, keeping its
  middle across and its top down. `dimensions` give the shape before the image loads. With
  `previews(true)` the image is a button named `viewAttachment`; without, an image named by the
  file name. An address that fails to load gives way to the next, the `url` after the
  `thumbnail_url`, and to the chip only once every address failed, so a dead thumbnail address
  does not hide a picture the `url` still gives (UIC-ATTACHMENT-1.2); only the failed addresses
  give way, so a replaced address shows again. Failed addresses expire when their attachments
  stop drawing.
- **1.3** Any other attachment is a chip (220px, `padding: 6px 6px 6px 10px`, surface, border,
  `--ref-radius`): its type glyph (PDFs in the danger tone, archives in the warning tone, images
  in the accent ink, others muted: the PDF document, the archive box, the text document, else the
  media family's glyph), its name in medium weight, cut with an ellipsis, and its size from
  `format_bytes`, small and muted.
- **1.4** An uploading attachment shows a small progress bar named `attachmentUploading` at
  `progress`, or sliding without it.
- **1.5** A failed attachment has a danger border and shows its `error`, else
  `attachmentFailed`, as an inline error; with `retries(true)` its Retry reports `retried`.
- **1.6** A complete attachment with a safe `url` offers a small ghost Download button, its arrow in
  the accent ink, named `downloadFile`, which opens the address in a new tab (outside a web page none is offered for a
  relative address, which the platform would take for a file of its own), or with
  `host_downloads(true)` reports `downloaded` for the host to save the file.
- **1.7** With `removes(true)` the attachment ends with a small ghost remove button (`close`
  glyph) named `removeItem`, which reports `removed`. On a tile, Download and remove float over
  its top corners on the surface, shadowed.
- **1.8** An address is used only when it is relative or uses `http`, `https`, `blob`, `data`,
  `bytes` or `pasted-image` (a composer's pasted picture, RC-MESSAGE-COMPOSER-3.12), or a scheme the host's loaders serve, given with `schemes`; any other is ignored, as if
  the data had none. Download opens `http` and `https` addresses only, and in a web page relative
  ones (1.6): a browser would show `data` and `blob` content as a page, and `bytes` lives inside
  egui, so for these it is offered only with `host_downloads(true)`, which reports it.

## RC-ATTACHMENT-2 Attachment list

- **2.1** `AttachmentList::new(&attachments)` lays its attachments out in order in rows that wrap,
  8px apart, as a list named by `label` or `attachmentList`; every control stays in the Tab order
  in reading order. An empty list draws nothing.
- **2.2** Each image that shows a thumbnail is a preview button; pressing it reports the
  attachment's id in `previewed` and opens a `MediaViewer` on that image, with every listed image
  that shows a thumbnail, in order, to page through. This includes images identified by extension
  when the media type is `application/octet-stream`. The viewer shows an image's safe `url`, else
  its thumbnail, uses the thumbnail in its strip and offers Download for a complete attachment
  with a `url` (reported in `downloaded` with `host_downloads`). The viewer follows the list: when
  its image leaves, it shows the image now at its place, else the last; an empty gallery ends it.
  Closing it returns focus to the opener. A viewer that ends with its gallery stays closed when
  images are listed later, and leaves the focus to `final_focus`, else to the list's first control.
- **2.3** `removes(true)`, `retries(true)` and `host_downloads(true)` apply to every attachment,
  and the list reports the id of the attachment whose control was pressed.
- **2.4** When the owner drops an attachment whose remove button held focus, focus moves to the
  next attachment's remove button, else the previous one's, else to `final_focus`. When Retry goes
  with its error, focus moves to that attachment's remove button, else to the nearest control of the
  list, else to `final_focus`.

- **2.5** A list of more than 100 attachments draws only those in view, the one with the focus and
  its neighbours. The others keep last frame's size and are left out of the accessibility tree.
  A change to the list's layout, allowed schemes or an attachment's size or status refreshes
  affected rows, including off-screen thumbnails. Tab still walks through every attachment, and
  the viewer still pages through every image.
- **2.6** In a message composer's attachments (RC-MESSAGE-COMPOSER-1.5) a list keeps its
  attachments in one row: its chips share the room its pictures leave, from 220 down to 180 points
  wide, cutting their names and sizes short, and past that the row scrolls sideways instead of
  wrapping, showing the control that takes focus. While files reach past its end a button after it
  says how many (`+3`, named "3 more files") and scrolls on to them (not in ui-components), a thin bar shows
  where the row stands, and the wheel over it turns the row, not what is behind.

## RC-ATTACHMENT-3 Composed attachments

- **3.1** `AttachmentParts::new(title)` composes an attachment, after shadcn/ui's: media (a
  `glyph` or an `image` covering its box) beside the title (medium weight) and `description`
  (small, muted), or above them when `vertical` (140px wide, square media), and small ghost icon
  `action`s at the end, reported by index. `size` sets the media box 32, 24 or 18px with padding
  6, 4 or 2 by 4px; an `Error` status draws the border, the media and the description in the
  danger tone.
- **3.2** `attachment_group` lays composed attachments in a row, 8px apart, that scrolls sideways
  when they do not fit.
