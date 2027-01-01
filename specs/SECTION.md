# Section header, section, headings, expand toggle

## RC-SECTION-HEADER-1 Section header

- **1.1** A title heading (large, strong) and an optional muted description, followed by actions
  8 px apart; the text takes the width the actions leave, 16 px from them.
- **1.2** The heading has `heading_level` 1 to 6, else the automatic level (2.1).
- **1.3** `Section` is a region named by its title only, holding its header and its content in a
  stack (`Space::Xxl` apart by default).
- **1.6** When the text would have less than 12rem (192 px), the actions drop below it.

## RC-SECTION-HEADER-2 Heading levels and collapsing

- **2.1** A header, section, or empty state without a level takes one below the nearest enclosing
  section's, down to 6, and 3 outside any; a section publishes its level to its content.
- **2.2** A collapsible section's title is a button holding a 16 px chevron (end while collapsed,
  down while expanded) and the title, inside the heading, with `expanded` state; pressing it shows
  or hides the content; the button is drawn and senses 4 px before the text's start
  (`margin-inline-start: -4px`). The state starts from `default_expanded` and is kept in egui
  memory by the section's `id_salt` when it has one, else by its title: a widget that comes or
  goes before it changes nothing, two sections of one title in one Ui open and close apart by
  their order, and a section whose title changes keeps its state with an `id_salt`.
- **2.9** A submit of the form around a collapsed section checks the fields in it, and opens it
  for the first field that blocks (RC-FORM-1.12).

## RC-EXPAND-TOGGLE-1 Expand toggle

- **1.1** A ghost icon button whose chevron points to the end while collapsed and down while
  expanded; it flips its `bool` on every press and reports the state as expanded.
- **1.2** Named "Expand" while collapsed and "Collapse" while expanded; `label` replaces both.
- **1.4** `enabled(false)` disables it.
- **1.5** `expandable(false)` draws an empty box of the toggle's size, hidden from assistive
  technology, and no button.
- **1.6** Sizes `Xs`, `Sm` (the default), `Md` and `Lg`.
- **1.8** `pending` shows the spinner in place of the chevron, refuses presses and is named with
  "Loading" after its name.
- **1.9** `glyph` replaces the chevron in both states.

Not ported: an expand toggle that takes its state from the disclosure around it, as that
disclosure's own trigger (UIC-EXPAND-TOGGLE-1.7); the caller binds both to one `bool`.
