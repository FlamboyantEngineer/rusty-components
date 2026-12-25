# Navigation rail

`NavigationRail` follows ui-components' Navigation Rail: an application's side navigation with a
collapse button, sections of links and groups, a footer and an optional resize handle.

## RC-NAVIGATION-RAIL-1 Rail

- **1.1** A `Navigation` node named by `label`, taking the full height at the start of its `Ui` on
  the surface color: a header (at least 44 px, the toggle 16 px from the start, then `header`
  content while expanded), a scrolling body (padding 4 px 8 px 12 px, 12 px between sections) and
  a `footer` above a top border (padding 8 px 12 px, 4 px inline while collapsed). It is 240 px
  wide expanded and 56 px collapsed.
- **1.2** The header starts with a small ghost icon button, "Collapse navigation" with a double
  chevron to the start while expanded and "Expand navigation" with one to the end while
  collapsed, reporting `expanded`. Pressing it flips `collapsed` and reports
  `collapsed_changed`.
- **1.3** `resizable(&mut width)` ends the expanded rail with a Resize Handle named "Resize
  navigation" on its end edge, bounded by `width_range` (180 to 400 px).
- **1.5** Down and Up move focus to the next and previous link or group button, Home and End to
  the first and last, skipping the items of closed groups.

## RC-NAVIGATION-RAIL-2 Sections and items

- **2.1** `section(title, ..)` titles its links in extra-small strong uppercase muted text
  (padding 4 px 8 px), hidden while collapsed; links are 2 px apart.
- **2.2** `item(RailItem)` is a `Link` at least 32 px tall (padding 4 px 8 px, 8 px gaps) with an
  18 px icon and its medium-weight label, truncated. A press reports its label in `pressed`.
  `current` marks it `aria-current="page"`, with the selected fill;
  hover takes the hover fill.
- **2.3** A positive `count` shows after the label as a small badge, capped as `99+`, and hanging
  off the icon's top end corner while collapsed; the link's name ends with it (`rail_count_text`).
- **2.4** Collapsed, labels hide and show in a tooltip; an item without an icon shows its initials
  in a 24 px monogram.
- **2.5** `group(label, icon, ..)` is a button with an indicator chevron (end, down while open)
  reporting `expanded`; open, its links follow, indented 16 px. A toggle reports
  `group_toggled`.
- **2.6** Collapsed, groups stay closed and show as icon tiles; pressing one expands the rail and
  opens it.

## RC-NAVIGATION-RAIL-3 Accessibility

- **3.1** Links stay links; the current page is `aria-current="page"`; group buttons and the
  toggle report whether they are expanded.

## Not ported

Persistence of the collapsed state and width (hosts keep `collapsed` and `width`), right-to-left
mirroring, `countLabel` (UIC-NAVIGATION-RAIL-2.3), and of groups (2.5): an open state the host holds
or starts, a group opening when the current page moves into it, a closed group marking that it holds
the current page, and focus moving to the group's button when it closes over the focused link.
