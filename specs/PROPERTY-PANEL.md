# Property panel

Reference: ui-components `specs/PROPERTY-PANEL.md`, `labs/reference/property-panel.css` and
`labs/reference/property-scope.css`.

The parts find each other through the ui stack: a scope publishes the query, and each section,
group and card publishes the texts its rows match against, the counter its parts report to and
the label column its rows share. A part decides whether it hides from what the parts inside it
reported the frame before; until they have reported it stays visible, and a change asks for
another pass.

## RC-PROPERTY-PANEL-1 Panel

- **1.1** `PropertyPanel::new(id).show(ui, content)` draws a column at least 192 pixels wide
  (`min-width: 12rem`), a region named by `label`. With `header` content or `searchable`, a
  header (padding 8 by 10 pixels, gap 8, a hairline under it) holds the content and then a
  search box named "Filter <label>" ("Search" without a label) that takes the rest of the line.
  The body has 4 pixels above and below its parts.
- **1.2** The panel's query is the caller's (`query(&mut String)`) or its own; it filters also
  without a search box. `query_changed` reports a change; `filter` replaces the term matching.
- **1.3** `enabled(false)` disables every row's control; section and card triggers keep working.
- **1.4** `title` names what the panel describes: a strong heading in the extra large size, on a line
  of its own at the top of the header, 8 pixels over the `header` content. It is one level under the
  heading around the panel (2 outside any), the sections one under it. A title too long for the
  line is cut with an ellipsis and shows whole in a tooltip.
- **1.5** `fill(true)` makes the panel as tall as the room it is given: the header stays in place and
  the parts under it scroll as one page. The place they are scrolled to is kept under the panel's
  id, so it stays while the panel is redrawn or shows other values.
- **1.6** `scroll_to_top(true)` scrolls a filling panel to its first part in that pass, for one that
  starts to describe something else.

## RC-PROPERTY-PANEL-2 Sections

- **2.1** `PropertySection::new(title)` is a collapsible category: a trigger (padding 10, gap 6,
  strong text, the hover fill, an inset focus ring) holding a 12 pixel chevron (down while open),
  the title marked by the query, the override mark, the count and `meta` in the muted type. The
  trigger is a button named by those parts in order, with its expanded state and heading level
  (one below the enclosing section's, 3 outside any, or `heading_level`); pressing it opens or
  closes the content (padding 0 10 12 pixels, `description` muted and small above the parts).
  The content stays drawn invisibly while closed, so its rows keep reporting. Sections after a
  visible one draw a hairline above them. The state is the caller's (`expanded`) or its own,
  open by default (`default_expanded`); `changed` reports a press.
- **2.2** The count is `count`, zero included, or the number of properties inside when any, in
  a small subtle badge (`count_variant`). A card counts as one property.
- **2.3** `actions` draws buttons after the trigger (gap 2, 6 pixels from the end); pressing
  them never toggles the section.
- **2.4** With `expanded_keys(&mut Vec<String>)` or `accordion(true)` the panel opens and closes
  its sections by `key` (the title by default); an accordion keeps one open, opening one closes
  the other, and without held keys starts with the first section that starts open.
  `expanded_changed` reports a change.
- **2.5** `hidden(true)` removes a section from layout and navigation, its rows still reporting
  and matching no query.

## RC-PROPERTY-PANEL-3 Groups and cards

- **3.1** `PropertyGroup::new().title(title)` is a run of rows sharing its parent's label
  column, under a heading in the extra small strong muted capitals (padding 4 pixels, a
  hairline under it, 2 pixels below); a titled group is a group named by its title. A group or
  card after a group, and a group after a card, starts 10 pixels down.
- **3.2** `PropertyCard::new(title)` is a collapsible group inside a section, closed by default:
  a 1 pixel border in the large radius, a trigger (padding 6 by 8, the large radius) with the
  chevron, the strong title, `summary` muted and small and the override mark, named by those
  parts; open, a hairline under the header and a body (padding 6 8 8) with its own label
  column. A card after a card starts 6 pixels down.

## RC-PROPERTY-PANEL-4 Rows

- **4.1** `PropertyRow::new(label).show(ui, control)` lays out the muted label, then the control
  (a group named by the label) with `unit` after it (muted, small, 4 pixels apart) and `hint`
  under it, then `actions` at the end (gap 2), on a row at least 32 pixels tall with 8 pixels
  between the columns, each centred on the row. `description` and the inherited value follow
  under the control, muted and small. `required` adds a danger asterisk 2 pixels after the
  label, which assistive technology does not read.
- **4.2** `overridden(true)` marks every section and card around with the override mark, a 6
  pixel dot in the accent ink named "Contains overridden values". `inherited` shows "Inherited"
  in the medium weight, the value (struck through while overridden) and its source in italics.
  `resettable(true)` adds a ghost "Reset to inherited value" button while overridden; `reset`
  reports a press.
- **4.3** A row on its own takes a 112 pixel label column, 128 in a panel at least 520 pixels
  wide. Rows in a panel body, a section or a card share their container's columns: the label
  column is as wide as the longest label there, up to 40% of the width, and the actions column
  as wide as the widest actions.
- **4.4** In a responsive panel (`label_layout`, the default) narrower than 360 pixels, labels
  stack over their controls in the small size, rows get 4 pixels above and below and actions
  centre on both lines. `wide(true)` puts a row's label above a control that spans the row,
  6 pixels down.
- **4.5** `details(name, content)` keeps more about the value, such as where it comes from, behind a
  button named "Show" and the name. Where the details open under the row, the button reads "Hide" and
  the name while they are open and says whether it is expanded; they start closed, end 8 pixels over the
  next row, and stay open while rows of the same label take the row's place.
- **4.6** `details_style` says how the details open:
  - `Arrow` (the default) has a 12 pixel chevron 4 pixels after the label, which counts as part of the
    label's width; the label and the chevron are the button. The details stand under the value, 12 pixels
    right of a border line on the value's left edge, or on the row's left edge where the label is above.
  - `Hint` has the hint as the button, in the accent ink with the chevron after its last line; without
    a hint the button shows its own name. The details take a box across the panel in the hover color, 12
    pixels in at the sides and 8 above and below.
  - `Card` has a small ghost information button after the other `actions`, which opens the details in a
    `Popover` titled with the label, so that no row moves.

  With an arrow or a hint as the button, the label stands level with the value's first line, not with
  the middle of the value and its hint.

## RC-PROPERTY-PANEL-5 Filtering

- **5.1** While a query has terms, a row stays only while the texts of its section, group and
  card, its label and its `keywords` hold every term; hidden rows keep their state. Sections
  and groups with no match hide; matching sections and cards open while the query lasts and
  ignore presses; titles and labels mark the terms.
- **5.2** `filter(|text, query| …)` decides instead, called with the joined texts and the query
  as typed, for any nonblank query.
- **5.3** When nothing matches, a polite status region shows "No properties match “query”."
  and, in a panel or a `clearable` scope, a "Clear filter" button; in a panel it empties the
  query and focuses the search box.
- **5.4** `PropertyScope::new(id, query)` filters the parts inside it the same way without a
  panel; `cleared` reports the clear button.

## RC-PROPERTY-PANEL-6 Strips and icon groups

- **6.1** `PropertyStrip` lays small controls inline, 8 pixels apart, wrapping;
  `PropertyStripCell::new(letter, label)` draws its letter (muted, extra small, the full name as
  its tooltip, not read out) 4 pixels before its control.
- **6.2** `PropertyIconGroup::new(label)` is a group of buttons named `label`: `Separate` (the
  default) frames each button, 4 pixels apart; `Segmented` frames the run once with dividers.

## Not ported

Read-only panels and the lifting of a query to reveal a field a hidden row holds (egui does not
focus invisible widgets); `persistKey`; an overridden row's accent input border; the group
heading's letter spacing.
