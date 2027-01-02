# Settings dialog

Reference: ui-components `specs/SETTINGS-DIALOG.md`, `labs/reference/settings-dialog.css`.

`SettingsView` shows an application's settings as a tree of sections, which may nest, under a
search box beside the current section's page; `SettingsDialog` shows the same view in a dialog.
The host describes its settings as data (`SettingsSection`, `SettingsItem`) and draws each
setting's control in one callback, `control(ui, setting, &mut values) -> Response`; the values
are the host's own type.

Not ported: controlled and uncontrolled pairs (the caller holds `SettingsViewState` and
`SettingsDialogState`), a pending Save (a refusal is decided in the frame Save is pressed,
RC-SETTINGS-DIALOG-4.3, where ui-components waits on a promise and shows its error in the
footer), host-drawn empty states (`empty_text` replaces the text
only) and `aria-labelledby`. A custom page is drawn by one `page` callback for every section
marked `custom_page` instead of a callback per section.

## RC-SETTINGS-DIALOG-1 Sections and pages

- **1.1** `SettingsView::new(id, &sections).show(ui, &mut state, &mut values, control)` draws a
  region named by `label` ("Settings" by default) holding a search box, a navigation landmark
  with a tree of the sections (RC-TREE), both named as the view is, and the page. A section has
  an id unique in the tree, a label and optionally an icon (drawn before the label in the tree),
  a description, settings, children and `custom_page`. A top-level section's `category` groups
  it under a tree section heading (RC-TREE-8.1).
- **1.2** The page shown is `state.current`'s, else the first section with a page; a section has
  a page when it has settings or `custom_page`. Activating a tree row opens its section
  (`SettingsViewState::open`); a section without a page opens its first descendant with one.
  The current row carries the tree's current mark and the branches above it expand, also when the
  host sets `state.current`. Branches start expanded, those of sections that load later too, and
  the reader may collapse them. `current_changed` reports a new section.
  Opening another section, or starting or ending a search, shows the page or the results from
  their top.
- **1.3** A page starts with a header: the section's label as a level 2 heading in the large
  strong type and its description in the small muted type, 2 pixels apart, with 12 pixels above
  and 8 below. Its settings follow as rows: the label in the medium type and the description in
  the small muted type on the left, wrapping, and the control at the end, 16 pixels from them,
  centred on the row; 12 pixels above and below each row and a 1 pixel hairline between rows.
  A `wide` setting puts its control under the label, 8 pixels below, across the row. Settings
  that name a `group` gather under one group per name (a named group in the accessibility
  tree), headed by the name in the medium strong type with 20 pixels above and 4 below, in the
  order of each group's first setting, after the ungrouped settings.
- **1.4** With `show_with_pages`, a section marked `custom_page` draws its page through the
  `page` callback below its header instead of the rows. `SettingsPage` gives the ui, the
  section, the values and `setting(id)`, which draws one of the section's settings as its row
  (`false` for an unknown id). The section's settings still take part in searching.

## RC-SETTINGS-DIALOG-2 Searching

- **2.1** The search box is a search field (RC-SEARCH-FIELD) labelled "Search settings" with the
  placeholder "Search", editing `state.query`. A setting matches when the text of its section's
  path (the labels from the top level down), its group, its label, its description and its
  keywords holds every term of the query, as text match splits and compares them
  (`search_settings`, RC-TEXT-MATCH-1). A blank query matches nothing and shows the page.
- **2.2** While the query is not blank the page area lists every matching setting of every
  section, in tree order, in a group named "Search results": the matches of one section and
  group sit under a group headed by the section's path and the group's name joined by " › ",
  each its row with its live control, the query's terms marked in the headings, labels and
  descriptions. The tree keeps only the sections with matches and the branches above them,
  expanded, and is left out while nothing matches. Activating a tree row empties the query and
  opens that section. A query nothing matches shows "No settings match “<query>”." (or
  `empty_text`) as a polite status with a Clear search button, 24 pixels down, which empties
  the query and focuses the search box.

## RC-SETTINGS-DIALOG-3 Values

- **3.1** Each row calls `control` with the setting and the values; the view reports the setting
  whose control's response changed as `changed`. A control that names nothing in the
  accessibility tree takes its setting's label, and every control is labelled by its row's label.

## RC-SETTINGS-DIALOG-4 Dialog

- **4.1** `SettingsDialog::new(id, &sections).show(ctx, &mut state, &mut values, control)` draws
  a dialog (RC-DIALOG) while `state.open`, titled `title` ("Settings" by default), `Xl` wide by
  default, its panel 640 pixels tall or 85 % of the viewport when shorter, the view filling the
  body without padding. The host opens it by setting `state.open`. Its page shows from its top each
  time it opens, also the one that was scrolled as it closed. With
  `SettingsApplyMode::Immediate` (the default) it has a close button and no footer, and changes
  reach the values at once; `closed` reports the frame it closes.
- **4.2** With `SettingsApplyMode::Save` the controls edit a draft taken from the values each
  time the dialog opens (`state.draft()`). The footer holds Cancel and Save; Save is enabled
  while the draft differs from the values, writes the draft to the values, reports `saved` and
  closes. There is no close button. Cancel and Escape close a clean dialog at once; with a
  changed draft the dialog stays and asks in a danger confirmation titled "Unsaved changes"
  ("Your changes are not saved. Leave and discard them?") whose Discard closes the dialog and
  drops the draft and whose Stay returns to it; an outside press does nothing. A changed draft counts
  as a dialog's (RC-DIALOG-9.3): `has_draft` says so, `ask_about_draft` asks this question and
  `is_draft_asked_about` says while it waits.
- **4.3** `.validate(|draft| -> Result<(), SettingsError>)` checks the draft when Save is pressed
  and may tidy it first. `Err(SettingsError { section, message })` refuses the Save: the dialog
  stays open with its draft, the values stay as they were, `saved` is false and `refused` holds
  the error, and the view opens `section` (clearing a search) and shows `message` under its
  page's header as an inline error (RC-FEEDBACK, role alert). A section without a page of its own
  shows it on the page it opens, and an id no section has on the page that shows. The page shows
  from its top and its heading takes the focus. The message stays until the reader
  changes a setting, saves or closes the dialog; `state.refusal()` reads it. Without `validate`,
  Save always writes the draft.

## RC-SETTINGS-DIALOG-5 Layout

- **5.1** From 560 pixels wide (`SETTINGS_WIDE`) the view shows a 240 pixel column of the search
  box (12 pixels in, 8 below) over the tree (8 pixels in, 12 below) beside the page, after a
  1 pixel border; the page scrolls with 20 pixels of padding (4 on top). Below it, the search
  box spans the view and one part shows under it, as `state.pane` names: `Nav` until the reader
  opens a section, then `Page`, whose header leads with a ghost Back button (the chevron-left
  glyph) that returns to `Nav` and focuses the current tree row. Opening a section there moves
  focus from the row, which goes with the tree, to the page's heading, which is no Tab stop
  otherwise; beside the page the tree keeps it. While the query is not blank
  the page shows. The view takes `height`, else the ui's available height (480 pixels when that
  is unbounded).
