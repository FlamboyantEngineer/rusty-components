# Completion list

Reference: ui-components `specs/COMPLETION-LIST.md`, `labs/reference/completion-list.css`. The
ids follow ui-components' numbering, so `RC-COMPLETION-LIST-1.2` is `UIC-COMPLETION-LIST-1.2`
there.

`CompletionList` is the list of completions for an editor that keeps focus and owns the caret. It
draws options only: the editor moves the active option, names it as its active descendant and
inserts it. The code editor runs the engine (section 2) itself (RC-CODE-EDITOR-4).

Not ported: option icons and custom option content (`renderItem`), the text field's and message
composer's use of this list (the message composer keeps its own mention list), sources that
answer later (a source answers at once), trigger-character sources (`createTriggerCompletions`),
enter animations, drawing a list of more than 100 matches in chunks (UIC-COMPLETION-LIST-1.7: every
match is laid out), hook classes and caller attributes.

## RC-COMPLETION-LIST-1 List

- **1.1** `CompletionList::new(id, anchor, &items).show(ctx)` draws a floating panel on the
  foreground layer against `anchor` (an editor's caret): below it, aligned with its start, or
  above it when there is more room there, unless `flip(false)` keeps it below. It is as wide as
  its content (`min-width: 120px; max-width: min(420px, 100vw - 16px)`), on the raised surface
  with the border, radius and shadow of a popup, and never takes focus.
- **1.2** Each item is an option in a listbox named "Suggestions" (or `label`), named by its
  label and description separated by a space. Options line up in content-sized kind, label and
  description columns (`min-height: var(--ref-control-height-xs); padding: 2px 6px`; the listbox
  `max-height: 240px; padding: 3px`, scrolling): a kind is a small tag in the text color tinted by what it
  names
  (keywords and operators, functions, methods and snippets, fields, properties and columns,
  values, variables and constants, people and mentions each in their own category color, others
  muted); the description is quieter, at most 12em, truncated. The option at `active` is
  selected, on the selected fill with its description in the text tone, and
  `scroll_to_active(true)` scrolls it into view within the list.
  `completion_option_id(list, index)` is the option's id, which an editor names as its active
  descendant.
- **1.3** Moving the pointer onto an option that is not active reports it in `hovered`; opening
  the list under a still pointer reports nothing. Pressing an option reports it in `action`, and
  a press anywhere on the list in `pressed_inside`, so the editor keeps focus.
- **1.4** While the active item has `documentation`, it shows after the listbox
  (`padding: 4px 9px`, a rule above, small muted type, at most 320px wide); `footer` shows after
  that the same way. With no items, `empty_state` shows instead of the listbox in a status
  (`padding: 6px 9px`, muted); without it the list stays closed and `show` answers `None`.
- **1.6** Neighbouring items that name the same `group` show under a heading of its text
  (`padding: 4px 6px 2px`, extra-small strong muted type, 4px after an earlier group). Grouping
  never reorders items.
- **1.7** A list of more than 100 items draws, and hands to assistive technology, only the options
  and headings within a list's height of the view and the active option; each option says its place
  among all of them. The columns and the panel keep the width all the items need. The scroll bar
  spans every row, each counted at its usual height until it has been drawn, and
  `scroll_to_active(true)` brings an option that is not drawn into view. A list of 100 or fewer
  draws each option.

## RC-COMPLETION-LIST-2 Matching

- **2.1** `match_completions(&completions, query)` keeps the completions whose label matches the
  query, ignoring case, composition and accents as Text Match does (so `jose` finds `José`, and
  `Café` typed composed finds a label written decomposed), best first and otherwise in their order: labels that start with it, then
  labels holding its characters in order from the start of a word (after a space, `.`, `_`, `-`,
  `/` or `:`, or at a lowercase-to-uppercase change). A label equal to the query is left out, and
  an empty query keeps them all. `score_completion` gives the rank: 0 for a prefix, 1 for a word
  prefix, more for a scattered match, `None` for none.
