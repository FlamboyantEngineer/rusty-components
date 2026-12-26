# Breadcrumb

Reference: ui-components `specs/BREADCRUMB.md`, `labs/reference/breadcrumb.css`.

## RC-BREADCRUMB-1 Structure

- **1.1** `Breadcrumb` draws its crumbs in order in one row, a navigation landmark.
- **1.2** The last crumb is the current page: drawn in the text color and told to
  assistive technology as the current page, a disabled link that is not focusable and cannot be
  activated.
- **1.3** Every other crumb is a link in the tab order, in the accent ink, underlined on hover.
  Activating it reports its `id` (its position without one) and opens its `url` through egui, in
  a new tab with Ctrl or Cmd.
- **1.4** A small separator glyph (chevron right by default, 4 px each side) sits between
  crumbs, never after the last; `separator(None)` draws none.
- **1.5** Sizes xs, sm, md and lg use 11, 12, 13 and 14 px type on 16, 20, 24 and 28 px lines.
  With `Truncate` (the default) labels shrink by their width when the row runs out of room and
  are cut with an ellipsis.
- **1.7** With `Menu`, a trail of three crumbs or more keeps the first and current crumbs, then
  as many as fit from the current end; the hidden ones are listed by an icon menu after the first
  crumb, named `N more items`, which reports the chosen crumb. Once every middle crumb is hidden
  the first and current crumbs shrink and cut their labels.
- **1.8** A crumb with `places` draws a chevron menu after its link, named
  `Places beside <crumb>`, whose entries report their ids.

## RC-BREADCRUMB-2 Behaviour

- **2.1** The landmark is named "Breadcrumbs" unless `label` names it.
- **2.2** On a focused crumb, Left and Right move to the previous and next crumb other than the
  current one, stopping at both ends; Home and End reach the first and last. Keys with a
  modifier are left alone.
- **2.3** `enabled(false)` disables every crumb and menu.
- **2.5** A cut label shows the whole label in a tooltip on hover and keyboard focus.
- **2.6** Trails with one name and the same crumbs in one place are apart: each has its own links,
  focus and presses.

Not ported: right-to-left mirroring, the provider's link renderer (links open through egui's
`open_url`, which a host can intercept).
