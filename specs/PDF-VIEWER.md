# PDF Viewer

Reference: ui-components `specs/PDF-VIEWER.md`, `labs/reference/pdf-viewer.css`.

The engine is hayro (pure Rust, MIT or Apache-2.0) instead of pdf.js: the library depends on it
behind the default `pdf` feature, so there is no engine to inject, no worker script and no loader
options. Not ported yet: the text layer, find, the context menu, selection and page clicks
(part 2); links, named destinations, the sidebar with thumbnails and outline, page overlays,
revealed rectangles, the commands menu (rotation, printing, saving) and document access (part 3);
pinch zoom, caller toolbar actions, the toolbar elsewhere, hook classes and caller attributes.

## RC-PDF-VIEWER-1 Document

- **1.1** `PdfViewer::new(id_salt, source)` reads `source`, the document's bytes as an
  `Option<&Arc<[u8]>>`. A different `Arc`, even with the same bytes, is a new document; each new
  document, and each retry, is a new lifetime: the engine's work of the previous one is dropped
  and its late results change nothing. Natively the engine opens documents and draws pages on a
  worker thread; on the web, where a page cannot leave the UI thread, it runs one job a frame.
- **1.3** From the moment it has a source until the document opens, and while `source` is `None`
  (a host still fetching the bytes), the viewer reports `PdfStatus::Loading`, marks its page
  scroller busy, covers the stage with a loading overlay and disables its zoom and page controls.
- **1.4** Bytes the engine cannot open report `PdfStatus::Failed` with the reason, report the
  reason once in `error`, and show an inline error "The document could not be opened." over the
  stage; its Retry loads the same bytes again.
- **1.6** A protected document reports `PdfStatus::Locked` and shows, over the stage, a password
  text field "Password" described by "This document is protected. Enter its password to open
  it." and an Open button. Open, or Enter in the field, tries the password and marks the button
  pending until the engine answers; a refused password stays in the field, marked "The password
  is incorrect. Try again." until it changes. The document opens once a password opens it.
- **1.7** The viewer opens documents of at least 250 pages and draws only the pages within one
  view height above or below the view (RC-PDF-VIEWER-2.1).

## RC-PDF-VIEWER-2 Pages

- **2.1** Each page is white paper with a 1 px border, sized to the page at the applied zoom,
  where 100% shows it at its printed size (96 points an inch), in a column padded 12 px with
  12 px between pages and centred in the view. Its bitmap is drawn at the screen's pixels per
  point, capped at 2²⁵ pixels a page. Only pages within one view height above or below the view
  draw; a page further away gives back its bitmap and its drawing in flight. A page draws again
  when the zoom or the pixels per point change, keeping its previous bitmap, stretched, until the
  new one arrives. `drawing` reports pages near the view still being drawn.
- **2.3** The pages scroll in a focusable document named by `.label(…)` ("Document" by default).
  A new document starts at its first page unless it opens elsewhere (RC-PDF-VIEWER-4.4).
- **2.6** A page whose bitmap fails to draw shows an inline error "Page {n} could not be drawn."
  with Retry over the page, and reports `page_error` once; other pages keep working. Retry, a new
  zoom or the page coming back into view draws it again.

## RC-PDF-VIEWER-3 Zoom

- **3.1** The toolbar's zoom control steps a 25% grid from 25% to 1000% and shows the applied
  zoom rounded to a whole percent; a step from a fit lands on the next level on that side.
  `zoom_changed` reports the requested zoom and the percent it applies on every request, and
  whenever the applied zoom changes otherwise (a fit resolved again), once a document is open.
  `.zoom(&mut PdfZoom)` holds the zoom for the caller: requests write it.
- **3.2** "Fit page width" and "Fit whole page" toggle buttons sit after the zoom control,
  selected while their mode applies. Fitting the width fits the widest page into the page column
  and keeps the zoom between 50% and 200%; fitting the page fits the largest page whole. The
  column is the view less its 12 px padding; a fit resolves again when the view resizes.
  `.default_zoom(…)` (fit page width by default) is the zoom the viewer opens at.
- **3.3** A zoom change keeps the reader's place: the page at the top of the view, the depth
  into it, and the view's horizontal centre.
- **3.4** Ctrl or Command with the wheel over the viewer steps the zoom along the ladder (up
  zooms in); point deltas add up into whole 100-point notches, and a line or page delta steps
  once per event.
- **3.5** With focus in the viewer and the document open, Ctrl or Command with `+` (or `=`,
  Shift allowed) and `-` step the zoom, and with `0` return to the default zoom; egui's own
  interface zoom does not see these keys.
- **3.7** `.zoom_levels(…)` takes at least two finite, positive, strictly increasing
  percentages, else the default ladder; every way of zooming uses its ends and steps.

## RC-PDF-VIEWER-4 Page navigation

- **4.1** The toolbar shows the page the reader is on, the one filling most of the view, in a
  number field named "Page" after a "Page" label, followed by "of {total}".
- **4.2** "Previous page" and "Next page" buttons go to the neighbouring page and are disabled,
  but focusable, on the first and the last page. A page number committed in the field with
  Enter or by leaving it goes to that page, limited to the document's pages; Escape restores the
  current page's number. A page lands where the first page sits at the top of the document.
- **4.3** `.page(&mut usize)` (zero-based) holds the page for the caller: a value other than
  the page the viewer last wrote goes there once the document is open, and the reader's moves
  write it. `page_changed` reports the page the reader moved to.
- **4.4** Without `.page`, a document opens at `.default_page(…)` (zero-based, limited to its
  pages).
- **4.6** In the focused page scroller, Home and End go to the first and the last page. Page Up
  and Page Down go to the previous and the next page while the zoom fits the whole page, and
  otherwise scroll by a view, as Space and Shift + Space do; the arrow keys scroll by 40 points.

## RC-PDF-VIEWER-6 Toolbar

- **6.1** The controls sit above the pages in a horizontally scrolling toolbar named
  "{label} controls": zoom, the fit modes, then page navigation after a separator.

## RC-PDF-VIEWER-11 Reading position

- **11.4** `visible_position` reports where the top edge of the view falls, once it moves by at
  least a hundredth of a point: the page there (the next page when the edge falls between two
  pages) and how far down it, in PDF points, 0 above the page.
