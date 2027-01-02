# PDF Viewer

Reference: ui-components `specs/PDF-VIEWER.md`, `labs/reference/pdf-viewer.css`.

The engine is hayro (pure Rust, MIT or Apache-2.0) instead of pdf.js: the library depends on it
behind the default `pdf` feature, so there is no engine to inject, no worker script and no loader
options. The text layer is not a layer of transparent text but each page's glyphs read by
hayro-interpret, with their Unicode and boxes, which the find searches and the pointer selects. Not
ported yet: keyboard selection and Select all; printing (egui has no print dialog); Escape
cancelling a sidebar drag; links to other files and JavaScript actions; pinch zoom,
`showAnnotations` (UIC-PDF-VIEWER-2.5: annotations always show), caller toolbar actions, the toolbar
elsewhere, hook classes and caller attributes.

## RC-PDF-VIEWER-1 Document

- **1.1** `PdfViewer::new(id_salt, source)` reads `source`, the document's bytes as an
  `Option<&Arc<[u8]>>`. Other bytes are a new document; the same bytes in another `Arc`, as from a
  host that read the file again, are the same one, and the reader's place, zoom and sidebar stay.
  Each new document, and each retry, is a new lifetime: the engine's
  work of the previous one is dropped and its late results change nothing. Natively the engine opens
  documents and draws pages on a worker thread; on the web, where a page cannot leave the UI thread,
  it runs one job a frame.
- **1.3** From the moment it has a source until the document opens, and while `source` is `None`
  (a host still fetching the bytes), the viewer reports `PdfStatus::Loading`, marks its page
  scroller busy, covers the stage with a loading overlay and disables its zoom and page controls.
- **1.4** Bytes the engine cannot open report `PdfStatus::Failed` with the reason, report the
  reason once in `error`, and show an inline error "The document could not be opened." over the
  stage; its Retry loads the same bytes again. A document that makes the engine panic while it opens
  is reported the same way, and the viewer opens the next one.
- **1.6** A protected document reports `PdfStatus::Locked` and shows, over the stage, a password
  text field "Password" described by "This document is protected. Enter its password to open
  it." and an Open button. Open, or Enter in the field, tries the password and marks the button
  pending until the engine answers; a refused password stays in the field, marked "The password
  is incorrect. Try again." until it changes. The field takes the focus as it appears and after a
  refused password, unless the reader types in another field. The document opens once a password opens it.
- **1.7** The viewer opens documents of at least 250 pages and draws only the pages within one
  view height above or below the view (RC-PDF-VIEWER-2.1).
- **1.8** A viewer that its window has not shown for 60 passes, or whose window closed, gives back
  its engine and worker thread, the parsed document, the document's bytes, the bitmaps, the pages'
  texts and the attached files it read. A file that was shown, or being saved, is read again. It keeps the reader's place, zoom, rotation, sidebar and find. Shown again with the same
  bytes, in the same `Arc` or another, it opens the document again (a protected one with the password
  that opened it) and its pages draw again where the reader left them, without a loading state; other
  bytes are a new document.
- **1.9** No document ends the application or keeps the viewer. A page that reaches an image which
  says it has more than 2²⁸ pixels or 2³⁰ colour values is not drawn (RC-PDF-VIEWER-2.6). Natively,
  a document opened, or a viewer given back, while the worker is still on a page leaves that worker
  behind and takes another, so the new document opens at once; a page or a page's text that takes
  over 20 s, or a document that takes over 60 s to open, fails, and the rest goes on with another
  worker. While 8 workers left behind are still busy no other starts: the document fails to open,
  with that reason. A file without pages, such as one cut short, fails to open. On the web, where
  the engine runs in the frame, there is no time limit; a page whose forms draw one another more
  than 2¹⁸ times is not drawn, nor its text read.

## RC-PDF-VIEWER-2 Pages

- **2.1** Each page is white paper with a 1 px border, sized to the page at the applied zoom,
  where 100% shows it at its printed size (96 points an inch), in a column padded 12 px with
  12 px between pages and centred in the view. Its bitmap is drawn at the screen's pixels per
  point, capped at 2²⁵ pixels a page and at the longest side the graphics card takes. A page whose
  box is no size (not a number, or over 1,000,000 points a side) shows as A4. Only pages within one
  view height above or below the view draw; a page further away gives back its bitmap and its
  drawing in flight. A page draws again when the zoom or the pixels per point change, keeping its
  previous bitmap, stretched, until the new one arrives. `drawing` reports pages near the view still
  being drawn.
- **2.3** The pages scroll in a focusable document named by `.label(…)` ("Document" by default).
  A new document starts at its first page unless it opens elsewhere (RC-PDF-VIEWER-4.4). A page
  that leaves the view with the focused link on it leaves the focus to the document.
- **2.2** Each page's text is read once from its glyphs, in the order the page draws them, on
  the engine's worker: a glyph's box spans its advance and the font's usual descent and ascent;
  a glyph on another baseline starts a new line, and a gap wider than 0.15 of the text's height
  between two glyphs reads as a space. Text that runs upright or at any other angle reads along its
  own line in the same way, so it is found, selected and copied as words. Pages near the view are read for the selection, and every
  page while the find has a query, at most four at a time so drawing keeps going. A page whose
  text fails to read is asked for again by the next new query (RC-PDF-VIEWER-5.10).
- **2.4** The document's link annotations are links over their pages, reached by Tab after the
  page scroller and named by their web address, "Page {n}" or "Next page" and the like; they
  show the pointing hand and the focus ring. A click, or Enter on the focused link, follows it:
  a place in the document goes there (RC-PDF-VIEWER-4.5), a page action (next, previous, first,
  last page) goes to that page, and a web address opens in a new tab through egui's
  `open_url`. An address makes a link by the rule every widget checks addresses by
  (RC-MARKDOWN-2.3), without the white space at its ends, which the link does not carry either:
  its scheme is `http`, `https` or `mailto`, in any case, `//` follows `http` and `https`, and it
  holds no ASCII control character. A relative address makes no link, in a web page neither: it is
  relative to the document's own place, which the viewer does not know. `https:page`, without
  `//`, is such an address: a browser reads it against a page served over the same scheme.
  Hover and keyboard focus show a web address in a tooltip as RC-MARKDOWN-2.18 says.
  `link_followed` reports the target, once. Up to 1,000 links a page and 20,000 a document are
  read, cut to their page; links out of view are left out of the frame but for the ones next to
  those in view and next to the focused one, so Tab still goes through all of them. Destinations,
  link actions and outline entries are read when the document opens: explicit destinations (`XYZ`,
  `Fit`, `FitH`, `FitV`, `FitR` and their bounding-box forms), names from the catalog's `/Dests` and
  the `/Names` tree, and `GoTo`, `URI` and `Named` actions, with at most 200,000 nodes and names of
  the tree and destination dictionaries at most 4 deep, so a tree or a dictionary that holds itself
  ends; text strings are read as UTF-16 with a byte order mark, UTF-8 with one, or PDFDocEncoding.
- **2.7** A document whose Chinese, Japanese or Korean font names a predefined character map this
  build does not have opens and draws without that font's text. The predefined maps other than
  `Identity-H` and `Identity-V` come with the `pdf-cmaps` feature (RC-FEATURES-1.10). A dismissible
  warning under the toolbar says that some text may not show or be found and names the maps, and
  `missing_character_maps` reports them, as the pages that name them are drawn; the notice returns
  when a page names another one.
- **2.6** A page whose bitmap fails to draw shows an inline error "Page {n} could not be drawn."
  with Retry over the page, and reports `page_error` once; other pages keep working. Retry, a new
  zoom or the page coming back into view draws it again.
- **2.8** For assistive technology each drawn page is a region named "Page {n}" inside the document,
  which tells the page's text by lines, each where it stands on the page, then holds the page's
  links and the caller's overlay.

## RC-PDF-VIEWER-3 Zoom

- **3.1** The toolbar's zoom control steps a 25% grid from 25% to 1000% and shows the applied
  zoom rounded to a whole percent; a step from a fit lands on the next level on that side.
  `zoom_changed` reports the requested zoom and the percent it applies on every request, and
  whenever the applied zoom changes otherwise (a fit resolved again), once a document is open.
  `.zoom(&mut PdfZoom)` holds the zoom for the caller: requests write it.
- **3.2** "Fit page width" and "Fit whole page" toggle buttons sit after the zoom control,
  selected while their mode applies. Fitting the width fits the widest page into the page column,
  at 200% at most; fitting the page fits the largest page whole. Both go below the lowest level,
  down to 5%, where a large sheet needs it (ui-components stops the width's at 50%, which cut it off). The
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
  `resolve_zoom_percent` takes levels in any order, and a zoom that is not a number applies 100%.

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
- **4.5** `.destination(Option<&str>)` goes to the document's named destination each time the
  name changes value, and again with a new document: the place's top and left land 12 px inside
  the view's edges, or its page lands as a page does (RC-PDF-VIEWER-4.2) when the place gives no
  top. A name the document lacks does nothing.

## RC-PDF-VIEWER-5 Find

- **5.1** The toolbar's find row, a [find bar](FIND-BAR.md) named "Find in document" (not a
  landmark of its own), finds the query in the text of every page, ignoring case and
  whatever the composition of either text; a match covers whole letters with their marks, and
  whitespace in the query matches any run of whitespace, a line break included, so a phrase is found across
  lines. Each page is searched once, as its text arrives. Every match is highlighted over its page with `--ref-highlight`, the current one with
  `--ref-highlight-current`, 1 px beyond the glyphs with the small radius. A blank query finds
  nothing.
- **5.2** The bar reads the current match of the total ("2 of 4"), "No results" once a query
  has none, "Searching…" while pages' text is still coming, and nothing for a blank query.
- **5.3** Previous match and Next match, and Enter and Shift + Enter in the find box, step the
  current match, wrapping at either end. A new query, or new matching options, starts at the
  first match on or after the current page once every page was searched. The current match is
  centred in the view when it is not fully visible. `match_changed` reports each move.
- **5.4** `.search_query(&mut String)` holds the query for the caller: the find runs on it and
  the find box shows it; `query_changed` reports each query typed or cleared in the box.
- **5.5** `.match_index(&mut usize)` holds the current match: a new value, taken modulo the
  number of matches, becomes current and is brought into view; the viewer's steps write it.
- **5.6** `.find_controls(false)` draws no find row: the caller's own controls drive the find
  through `.search_query` and `.match_index` and read `search` (query, options, status,
  `pending`, `total`, `current`).
- **5.7** The bar's "Find options" menu toggles "Highlight all" (on by default; off, only the
  current match is highlighted), "Match case", "Ignore accents" (an accented letter matches its
  base letter, a composed accent or a combining mark alike; a composed syllable such as Hangul
  also matches its decomposed letters; each page's folded text is read once) and "Whole words"
  (no letter, mark, digit or underscore on either side). `.search_options(&mut
  PdfSearchOptions)` holds them for the caller and `options_changed` reports each choice.
- **5.8** With focus in the viewer, Ctrl or Command + F focuses the find box and selects its
  text; without the find row the shortcut is left to the host.
- **5.9** Without the find row, `search.results` lists every match in order: its page, the text
  matched and its character offsets in the page's text. The list is shared, not copied, from
  frame to frame until the matches change.
- **5.10** `search.status` is `Idle` for a blank query, `Loading` while the document or pages'
  text are coming, `Ready` once every page was searched, `Unavailable` when no page has text and
  `Error` when the document or some page's text could not be read; matches found remain.

## RC-PDF-VIEWER-6 Toolbar

- **6.1** The controls sit above the pages in a horizontally scrolling toolbar named
  "{label} controls": the sidebar toggle, zoom, the fit modes, then page navigation, the find
  row and the commands menu, each after a separator. In a narrow viewer the zoom slider goes first,
  then the find box shrinks, then the zoom and the fit modes go to the top of the commands menu and
  the word before the page field goes, then the find row takes a line of its own, so the arrows of pages and matches stay in sight;
  the controls that still do not fit scroll, by the vertical wheel too, and fade out at the edge
  they go past, while the commands menu keeps its place at the end. The toolbar is one Tab stop, and the arrow
  keys move between its controls (RC-FOCUS-1.6).

## RC-PDF-VIEWER-7 Overlays

- **7.1** `.page_overlay(|ui, viewport| …)` draws the caller's content over each drawn page, in a
  child `Ui` clipped to the page, after the page's highlights and links. `PdfPageViewport` gives
  the page, its rectangle on screen and the zoom's scale; `to_screen` and `rect_to_screen` map
  page coordinates (points from the page's top-left corner as displayed) onto it.
- **7.2** `page_viewports` reports the same viewport for each page drawn this frame.
- **7.3** `.reveal_rect(Option<PdfRevealRect>)` brings a page's rectangle into view each time it
  changes value, and again with a new document: its top lands 12 px below the view's top, and it
  is centred across when it is narrower than the view, else its left lands 12 px inside. A page
  the document lacks does nothing.

## RC-PDF-VIEWER-8 Context menu

- **8.1** A secondary click over the pages opens the viewer's [context menu](MENU.md) at the
  pointer, only when it has entries.
- **8.2** While the reader's selection is not blank, the menu offers Copy first, which copies the
  selected text; Ctrl or Command + C (the platform's copy) in the focused pages copies it too.
- **8.3** `.selection_menu(|selection| entries)` adds the caller's entries after Copy, given the
  selection located where it starts (`PdfSelection`: its text, page, first line in page
  coordinates and the zoom's scale).
- **8.4** Without a selection, `.page_menu(|spot| entries)` gives the entries for the page spot
  under the pointer (`PdfPageSpot`: page, point in page coordinates, scale); none, or off the
  pages, opens no menu. `menu_action` reports the chosen entry's key with what the menu was
  opened for.

## RC-PDF-VIEWER-9 Document commands

- **9.1** After the find, a "More options" icon button (the vertical ellipsis glyph) opens a
  [dropdown menu](MENU.md): "Rotate clockwise", "Rotate counterclockwise", a separator, then
  "Download". It is disabled until the document opens.
- **9.2** Rotating turns every page a quarter turn clockwise or counterclockwise on top of the
  page's own rotation, keeping the reader's place as a zoom does (RC-PDF-VIEWER-3.3). A quarter
  turn swaps each page's width and height, so the fits fit the turned pages; the pages, the
  thumbnails, the find's highlights, the selection and the links are drawn turned, and page
  coordinates (`page_click`, `selection`, `page_viewports`, `reveal_rect`) are those of the page
  as displayed; a destination's place turns with its page. `rotation` reports the turn in
  clockwise degrees and `rotation_changed` the one chosen this frame. A new document opens
  unturned.
- **9.4** "Download" reports `download` once: the document's bytes as the viewer opened them and
  the file name `{label}.pdf` (`Report.pdf`), for the host to save; egui writes no files.

## RC-PDF-VIEWER-10 Sidebar

- **10.1** A "Sidebar" toggle button (the view-columns glyph) starts the toolbar; it shows and
  hides a panel at the stage's start, before the pages, is selected while the panel shows and is
  disabled until the document opens. `.default_sidebar_open(true)` opens it with the viewer;
  `sidebar_open` reports whether it shows. The panel (canvas fill, a 1 px border at its end)
  holds small tabs: "Pages", "Outline" when the document has an outline, which it then
  opens on, and "Attachments" when it carries files (RC-PDF-VIEWER-12.2). A new document opens
  on its own default tab.
- **10.2** The "Pages" tab is a list box named "Pages" with an option "Page {n}" for each page:
  the page drawn as white paper with a 1 px border at the option's content width (12 px list
  padding, 8 px between options, 6 px option padding) and its number below, muted. The reader's
  page is selected (selected fill, hover fill on the others) and is the list's one Tab stop.
  Choosing an option goes to its page; Down, Up, Home and End in the focused list go to the
  next, previous, first and last page and move focus to its option, scrolling it into view;
  the list also scrolls the reader's page into view each time it changes or the list shows.
  Thumbnails draw at the screen's pixels while within a sidebar's height of the list's view and
  give back their bitmaps and drawings in flight when they leave it or the sidebar closes or
  shows the outline; one that fails to draw stays blank paper, and is drawn again only at another
  size, when the panel shows it anew or when the page's Retry is pressed.
- **10.3** `outline` reports the document's outline as `PdfOutlineItem`s (title, target, whether
  the document opens it, children), read up to 32 levels and 10 000 entries; empty while no
  document is open. The "Outline" tab shows it as a [tree](TREE.md) named "Outline" (padded 8 px
  by 4 px), nested as the document nests it, with the entries the document opens expanded;
  choosing an entry follows it as a link does (RC-PDF-VIEWER-2.4) and reports `link_followed`.
- **10.4** A vertical resize handle named "Sidebar" follows the open panel. Dragging it, its
  arrow keys (5% of the stage, 1% with Shift), Home and End resize the panel between 120 and
  480 px, and to at most half the stage when that leaves at least 120 px; it opens at 200 px and
  keeps its width while closed and across documents. Its keys never move focus or the pages.

## RC-PDF-VIEWER-11 Reading gestures and position

- **11.1** While a document is open, `document` gives a `PdfDocument` handle: `page_count()`, and
  `page_text(page)`, which gives the page's text (its lines, each followed by a line break) once
  the engine has read it, `Pending` while it reads (the viewer repaints when it has), and
  `NoSuchPage`, `Failed` or, once the viewer moves to another document or is released
  (RC-PDF-VIEWER-1.8), `Closed`.

- **11.2** A primary click on a page reports `page_click`: the page, the spot in page
  coordinates (points from the page's top-left corner as displayed) and the scale. The drag that
  makes a selection reports no click; a click clears the selection.
- **11.3** Dragging over the pages selects their text, from the caret nearest the press to the
  caret nearest the pointer, across pages; the selection is painted with the accent at
  `--ref-tint-strong`, and the text cursor shows over text. When the drag ends, and when the
  selection is cleared or the document closes, `selection` and `selection_changed` report it,
  once for each change.

- **11.4** `visible_position` reports where the top edge of the view falls, once it moves by at
  least a hundredth of a point: the page there (the next page when the edge falls between two
  pages) and how far down it, in PDF points, 0 above the page.

## RC-PDF-VIEWER-12 Attached files

Port of UIC-PDF-VIEWER-12. The viewer opens PDFs and pictures itself; every other file, 3D
models included, is drawn by the caller's reader.

- **12.1** When a document opens, the engine reads the files it carries with hayro-syntax: those
  its catalog's embedded files name tree lists, in their order, then those pinned to its pages by
  file attachment annotations, in page order, a file pinned twice showing once at its first pin;
  up to 10 000 files, 100 000 tree nodes and 32 levels. An entry that cannot be read is passed
  over; those after it still count. `attachments` reports each as a
  `PdfAttachment`: its `name` without folders (the specification's `UF`, else `F`), its
  `description` (empty when none), the `page` of its pin (`None` for a catalog file), and a
  `kind` and `media_type` from its name's extension, in any case: `Pdf`, `Image` (PNG, JPEG,
  GIF, WebP, AVIF), `Model` (STEP, IGES, STL, glTF and GLB) or `File`. STEP includes P21, STPZ, STEPZ
  and STPA. Gzip-compressed STEP models keep the model kind with media type `application/gzip`. A file's bytes are read on
  the engine's worker, decrypted and decoded, only when it first opens or saves, once while that
  read lasts, and kept once it succeeds; a failed read is forgotten so it can be read again. A
  new document drops them. 3D content drawn inside a page (U3D and PRC) is not a file: the page
  shows its poster as the engine draws it.
- **12.2** The sidebar's "Attachments" tab holds a [list](LIST-ROW.md) named "Attachments" (padded
  8 px by 4 px), one small action row per file showing the glyph of its kind (`document-pdf`,
  `file-badge-image`, `document-3d-model`, `document`), its name and its description, which opens
  it (12.4), followed by a ghost "Download {name}" icon button (the arrow-down-tray glyph) that
  saves it (12.5).
- **12.3** Over each page drawn, each file pinned to the page gets a button named "Open attachment
  {name}" over the pin's rectangle as displayed (at the zoom and the reader's rotation), which
  opens it; hovered or focused, it is filled with the accent at 18% and outlined 2 px in the
  accent. The page's bitmap draws the pin itself.
- **12.4** Opening a file shows it in place of the toolbar and the pages, which keep the reader's
  place: a bar (padded 4 px by 8 px, a 1 px border below) holding a ghost "Back to {label}" icon
  button (the arrow-left glyph), which takes focus, the file's name (medium weight, truncated) and
  the file's Save button, over a group named by the file holding it. While its bytes are read the
  content shows a loading region, and a failed read an inline error "{name} can't be shown
  here." with Retry. A PDF opens in a nested `PdfViewer` labelled with its name and the same
  reader, so its own files open in turn; a picture opens zoomable (a zoom control over a zoom
  view, wheel and keys stepping the zoom, padded 8 px) once the host's image loaders decode it
  (`install_picture_loader`), else it counts as a file without a reader. Every other file is
  drawn by `.attachment_reader(|ui, file| ..)`, which receives the `PdfAttachmentFile` (the file
  and its bytes) and returns whether it drew it; `false`, or no reader, shows an empty state with
  the kind's glyph and "{name} can't be shown here.". `attachment_shown` reports the file shown.
  Back returns to the pages and gives focus back to what opened the file, its row or its pin.
- **12.5** Save, in the Attachments tab or the file view, reads the file and reports
  `save_attachment` once with the file and its bytes, for the host to write under its name;
  egui writes no files. Files that are ready in the same frame are reported one a frame. A read that fails, as a file opens or saves, reports
  `attachment_error` with the file and the reason. These reports reach the host even from
  inside an attached PDF. Download in that PDF's menu saves the PDF itself through
  `save_attachment` under its original name. The outer viewer's `attachment_shown` continues
  to identify the attached PDF.
