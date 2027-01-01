# Checkbox, radio, switch, segmented choice, tabs

## RC-CHECKBOX-1 Checkbox

- **1.1** A box before its label flips its bound value on click and on Space once focused; role
  checkbox. Enter leaves it, and submits the form around it (RC-FORM-1.9).
- **1.2** Checked and mixed fill the box with the accent and draw a check or a dash; invalid
  borders it in danger, and assistive technology reads both states; hover borders it in accent ink.
  Box sizes follow `--ref-mark-size-*`. Its corners are `--ref-radius-sm`, in the
  shadcn flavor `--ref-radius-xs`, never round as a radio.
- **1.3** In a row, a checkbox placed right after another checkbox starts 16 px after it
  (`.ui-checkbox + .ui-checkbox`); switches do the same after a switch.
- **1.4** The label of a checkbox, a radio or a switch wraps in a column and in a wrapping row,
  making the row taller with the mark at its middle; in a plain row it stays on one line.

- **1.5** A disabled box that is ticked or mixed is see-through in one piece: its edge is no darker
  than its fill.
- **1.6** A read-only box (RC-BOOLEAN-FIELD-2.3, RC-CHOICE-GROUP-4.1) has a dashed edge that follows
  its corners. While it is ticked or mixed, one pixel of the ground shows between the dashes and the
  fill, as on a switch (RC-SWITCH-1.3).

## RC-CHOICE-1 Radio

- **1.1** A radio sets the bound value to its own on click and on Space; the current one draws a
  filled dot. Enter leaves the value, and submits the form around it (RC-FORM-1.9).
- **1.2** The mark is the choice group's (RC-CHOICE-GROUP-1.5): the ring thickens to its dot over
  `--ref-duration-fast` as the radio is picked, and thins back as another is. Picked or not, it is
  as wide as `--ref-mark-size-*` at rest.
- **1.3** A read-only radio (a choice group's, RC-CHOICE-GROUP-2.3, or a questionnaire's,
  RC-QUESTIONNAIRE-1.4) has a dashed edge, picked or not, and is as wide as any other. While it is
  picked the edge is in the accent color and one pixel of the ground shows between the dashes and
  the filled ring, as on a checkbox (RC-CHECKBOX-1.6): the ring is 1 px thinner and its dot 2 px
  smaller to make room.

## RC-SWITCH-1 Switch

- **1.1** A track with a sliding thumb flips its bound value on click and on Space; role switch. Enter
  submits the form around it, as on a checkbox. Tracks are
  22×12, 26×14, 30×18 and 34×20 px with 6, 8, 10 and 12 px thumbs; the thumb slides over
  `--ref-duration-fast`. While pressed the track draws the focus ring inside its edge.
- **1.2** A disabled track is see-through in one piece: its edge is no darker than its fill.
- **1.3** A read-only track (a boolean field's, RC-BOOLEAN-FIELD-2.3) has a dashed edge that follows
  its rounded ends. While it is on, one pixel of the ground shows between the dashes and the fill,
  since both are in the accent color; ui-components draws the dashes on the fill, where they cannot
  be seen.
- **1.4** The shadcn flavor draws `labs/shadcn/switch.css`: tracks of 24×14, 28×16, 32×18.4 and
  36×20 px without an edge, thumbs of 12, 14, 16 and 18 px, the label in medium type. An off track is
  the input color (80% of it in dark). The thumb is the page's color, in dark the text color while
  off and the ink of the accent while on. An invalid track is edged in danger within a 3 px ring of
  20% danger; the focused one has the ring of a control; a read-only thumb is 4 px smaller.

## RC-SEGMENTED-1 Segmented choice

- **1.1** Segments inside one bordered frame as tall as a control; a click selects one.
- **1.2** The focused segment takes the arrow keys: Right and Down move the choice forward, Left
  and Up back, wrapping, and focus follows the choice.
- **1.3** Segments are equal by default (`sizing="equal"`): in a column the group takes the whole
  width and shares it evenly, in a row every segment takes the widest label's width.
  `equal(false)` sizes each segment to its label, in a narrower column in proportion. A label
  longer than its share ends in an ellipsis; the segment is still named by all of it.
- **1.7** The group is one Tab stop: the focused segment, else the selected one, else the first.
- **1.5** Icon-only segments (`icon_only`) hold their glyph between their size's padding, named by
  their label, which shows in a tooltip on hover and keyboard focus.
- **1.8** The group is a radio group named by `.label` (`aria-label`), and its segments are inside
  it for assistive technology.
- **1.6** One selected-color thumb slides from the segment selected before to the new one over
  `--ref-duration` (`.ui-segmented-choice__indicator`, [MOTION](MOTION.md)); resizing the group
  moves and sizes it with its segment at once (RC-MOTION-1.7).
- **1.9** The shadcn flavor draws `labs/shadcn/segmented-choice.css`: no frame and no lines between
  the segments, which are as tall as the control, 8 px padded (6 at `Xs`) in medium type. An invalid
  group has a 3 px ring of 20% danger round it. In dark the segments lie on the field fill, so the
  chosen one, the selected color over it, is lighter than any ground the group stands on.

## RC-TABS-1 Tabs

- **1.1** A row of tabs (30, 36 or 42 px) over a bottom border; a click or the Left and Right
  keys select a tab, drawn in the text color at the strong weight. The bottom border lies under
  the tabs; the 2 px accent bar shows as the selected tab's last pixel row above it, as the
  scrolling list clips the pixel over the border in ui-components. Each tab
  reserves its strong width so selection never moves the others. The caller draws the panel.
- **1.2** Home and End select the first and last tab; the arrow keys wrap at the ends.
- **1.3** Icons and descriptions: `.icons` puts a glyph (16 px, 6 px before the label)
  in a tab, and `.descriptions` describes a tab to assistive technology. `Tabs` lives in
  `crates/components/src/tabs.rs`; `ui.add(tabs)` shows it, `tabs.show(ui)` also reports moves
  and close requests.
- **1.4** Tabs that do not fit scroll sideways by the wheel (the vertical wheel too) or a
  trackpad, with no bar; the list brings the selected tab toward its middle whenever the
  selection changes and on first show (UIC-TABS-2.4), and back into view, no further than needed,
  when the strip gets another width. While the pointer is over a strip that
  overflows it keeps the wheel at both ends, so the page around it never scrolls from under the
  pointer; tabs that fit, and the wheel with Control or Command, leave it to the page.
- **1.6** The accent bar slides from the tab selected before to the new one, easing its position
  and width over `--ref-duration` (`.ui-tabs__indicator`, [MOTION](MOTION.md)); scrolling the
  strip or resizing its tabs moves it with them at once (RC-MOTION-1.7).
- **1.7** `.counts` puts a count after a tab's label, 6 px apart, in a small subtle badge; zero
  shows nothing and counts above `.count_max` (99 by default) read `<max>+` (`TabsTrigger`
  `count`, `countMax`). Each tab reserves room for its count. A non-neutral tone in
  `.count_tones` fills the corresponding badge with that tone and uses its contrasting text
  color. Neutral and omitted tones keep the subtle badge.
- **1.8** `.disabled` dims a tab and refuses its presses; the arrow keys, Home and End pass over
  it (`isDisabled`).
- **1.9** A tab is told by itself, not by its place: when tabs come, go or change order around it,
  it keeps the keyboard focus, a drag that has begun, its menu and its description. `Tabs` knows a
  tab by its label (the first, second and so on of tabs that share one) and takes a new label in
  the place of one that went for a rename; `SplitTabs` and `DockPanel` know theirs by their keys.
- **1.10** Focus roves (UIC-TABS-2.1): the strip is one Tab stop, the focused tab, else the
  selected one, else the first that is not disabled. Assistive technology can focus any tab.
- **1.11** The tab list is named by `.label` (`TabsList`'s `aria-label`) and holds its tabs for
  assistive technology, which hears the current one as selected (`aria-selected`).
- **1.12** The shadcn flavor draws `labs/shadcn/tabs.css`: the list is a pill on the surface, as tall
  as a control and as wide as its tabs with 3 px of padding, without a rule or accent bar. Its tabs
  are 7 px lower than the control, 6 px padded (8 at `Lg`) in medium type, the text color at 60%, in
  full while hovered or selected; the selected one is a raised chip of the page's color, in dark 30%
  of the input color in its border. The focused one has the ring of a control.
- **1.13** `.statuses` draws a [status dot](TEXT.md) (RC-STATUS-DOT-1) on a tab, by position, such as
  one for unsaved changes: in the middle of the padding before its icon and label, so that a dot
  that comes or goes moves nothing. What it says follows the tab's own description.

## RC-TABS-2 Reordering tabs (UIC-TABS-3.3, 3.4)

- **2.1** With `.reorder(true)` a tab drags: the dragged tab fades to the dragging opacity and the
  tab under the pointer shows a 2 px accent edge on the half it would land beside. Dropping
  reports `TabsResponse::moved` as `{ key, target, position }`; a drop that leaves the tab where
  it is, or lands outside the strip, reports nothing, and Escape abandons the drag. The tabs never reorder themselves: the owner
  applies the move.
  While a tab drags, `TabsResponse::dragging` reports its key and, on the frame the pointer lets
  go, `released`, so a surface holding several strips can take the drop elsewhere
  ([SPLIT-TABS](SPLIT-TABS.md)); `tab_rects` gives each tab's rectangle on screen, clipped to the
  strip.
- **2.2** Alt+Left and Alt+Right on the focused tab move it one place and keep focus on it; at
  either end the keys are claimed and nothing moves. Plain arrows still select.
- **2.3** With a tab menu (RC-TABS-3.3), Move left and Move right lead it, disabled at the ends.

## RC-TABS-3 Closing tabs (UIC-TABS-2.8, 3.5, 3.12)

- **3.1** With `.closable(true)` each tab draws a 16 px close mark (the `x-mark` glyph, muted,
  on the pressed fill when hovered) after its label. Pressing it asks to close that tab without
  selecting it; the mark is no Tab stop and is hidden from assistive technology, as Delete does
  the same. Closing is off by default.
- **3.2** Delete or Backspace (no modifiers) on the focused tab asks to close it. Tabs announce
  the keys they take: `Delete`, `Alt+ArrowLeft Alt+ArrowRight`, `Shift+F10`.
- **3.3** A secondary click, Shift+F10 or the Menu key opens the tab's menu: Close (with the
  `x-mark` glyph), Close others and Close all, each disabled when it names no tab. `.menu` adds
  the caller's entries after the standard ones and gives tabs a menu without `.closable`.
- **3.4** `.pinned` and `.disabled` tabs (by position) draw no close mark and no request names
  them, so Close others and Close all leave them.
- **3.5** Every request reports `TabsResponse::removal` once as `{ kind, key, keys }`, `keys`
  in tab order. When it names the selected tab the selection moves to the next tab that stays
  and is not disabled, else the nearest such tab before it, in the same pass; a removal from the keyboard or the menu moves focus
  to that tab. The owner removes the tabs.
- **3.6** A middle click on a tab that can close, or on its mark, asks to close it as the mark does
  (`Close`), without selecting it. Tabs that are pinned, disabled or not `.closable` leave the
  middle click alone.
- **3.7** A tab of a `.closable` strip is at most 240 px wide, and no wider than the strip: a longer
  label ends in an ellipsis, so the close mark and the tabs beside it stay in reach. Hovering or
  focusing the tab shows the whole label in a [tooltip](TOOLTIP.md), and assistive technology
  always reads it.
