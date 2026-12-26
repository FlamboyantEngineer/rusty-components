# Facet List

`FacetList` follows ui-components' Facet List: the values of one facet of a collection, such as a
status or a city, as checkboxes with the number of records holding each, for narrowing the
collection by ticking values. Long facets fold past a limit behind a "Show more" button, can be
searched, and can list the ticked values first. The owner keeps the ticked values in a
`Vec<String>`.

## RC-FACET-LIST-1 Facet list

- **1.1** The `label` is a heading at the automatic level ([Section](SECTION.md)), drawn sm,
  strong, muted and uppercase, naming a `Group` of small checkboxes, one per shown option in
  order, 2 px apart, each the full width with its label (truncated) after the mark and, when the
  option has a `count`, the count in English grouping (`1,284`), sm and muted, at the end, 8 px
  from the label at least. The parts stand 6 px apart. A disabled option cannot be ticked. A
  checkbox takes the keys of [Checkbox](CHOICE.md): a press of Space ticks it once however long
  the key is held, and Enter ticks nothing.
- **1.2** A tick writes the ticked values in option order, then any ticked values no option shows,
  in their previous order, so a value whose option is gone for now stays ticked; `changed`
  reports it.
- **1.3** A filterable list (`filterable`, by default one of more than 10 options) starts with a sm
  search field named "Filter <label>" which narrows the options to those whose label holds every
  word of the query, in any order, ignoring case, composition and accents, shows the first 100
  matches whatever the limit, and reads "No results" when none matches. Ticked values hidden by the
  search stay ticked. The query narrows the options only while the field shows.
- **1.4** With more options than `limit` (5 by default) and no query, the list shows the first
  `limit` and ends with a ghost sm toggle in the accent ink reading "Show N more", N the options
  the press reveals, at most 100, reporting itself collapsed; once every option shows it reads
  "Show less", reports itself expanded and folds them again. A query showing more than 100
  matches has the same toggle, and a new query starts again from its first page.
- **1.5** `selected_first(true)` lists the ticked values before the others, each part in option
  order. The order is taken when focus (or a press) enters the list and held until focus leaves
  it, so ticking or clearing a value never moves it under the reader.

## RC-FACET-LIST-2 Accessibility

- **2.1** A checkbox whose option has a count is named "<label>, <count>" (`Oslo, 96`), so the
  count is read with the value.

## Not ported

Caller `className`, `id` and data attributes, the heading's 0.02em letter spacing, and
locale-aware number formats (counts use English grouping).
