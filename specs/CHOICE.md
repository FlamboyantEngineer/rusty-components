# Checkbox, radio, switch, segmented choice, tabs

## RC-CHECKBOX-1 Checkbox

- **1.1** A box before its label flips its bound value on click and on Space once focused; role
  checkbox.
- **1.2** Checked and mixed fill the box with the accent and draw a check or a dash; invalid
  borders it in danger; hover borders it in accent ink. Box sizes follow `--ref-mark-size-*`.

## RC-CHOICE-1 Radio

- **1.1** A radio sets the bound value to its own on click; the current one draws a filled dot.

## RC-SWITCH-1 Switch

- **1.1** A track with a sliding thumb flips its bound value on click; role switch. Tracks are
  22×12, 26×14, 30×18 and 34×20 px with 6, 8, 10 and 12 px thumbs; the thumb slides over
  `--ref-duration-fast`.

## RC-SEGMENTED-1 Segmented choice

- **1.1** Segments inside one bordered frame as tall as a control; a click selects one.
- **1.2** The focused segment takes the arrow keys: Right and Down move the choice forward, Left
  and Up back, wrapping, and focus follows the choice.
- **1.3** Equal segments share the widest label's width.
- **1.5** Icon-only segments (`icon_only`) are squares holding their glyph, named by their
  label, which shows in a tooltip on hover and keyboard focus.
- **1.6** One selected-color thumb slides from the segment selected before to the new one over
  `--ref-duration` (`.ui-segmented-choice__indicator`, [MOTION](MOTION.md)).

## RC-TABS-1 Tabs

- **1.1** A row of tabs (30, 36 or 42 px) over a bottom border; a click or the Left and Right
  keys select a tab, drawn in the text color at the strong weight over a 2 px accent bar. Each tab
  reserves its strong width so selection never moves the others. The caller draws the panel.
- **1.2** Home and End select the first and last tab; the arrow keys wrap at the ends.
- **1.3** Icons and descriptions: `.icons` puts a glyph (icon size small, 6 px before the label)
  in a tab, and `.descriptions` describes a tab to assistive technology.
- **1.6** The accent bar slides from the tab selected before to the new one, easing its position
  and width over `--ref-duration` (`.ui-tabs__indicator`, [MOTION](MOTION.md)).
