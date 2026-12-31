# Focus

## RC-FOCUS-1

- **1.1** A widget shows a focus ring only when the keyboard moved focus to it (CSS
  `:focus-visible`); a click focuses without a ring.
- **1.2** Free-standing controls draw `--ref-focus-halo` outside their box: a 2 px focus-colored
  ring clear of the box by 2 px of canvas in the reference flavor, a 1 px ring with a translucent 3 px halo in the
  shadcn flavor. Rows that fill their container (menu rows, tabs, segments) draw the 2 px inset
  ring. Checkboxes, radios and switches draw a 2 px outline 2 px off their mark.
- **1.3** A control that takes focus, a link inside text too, shows: the views around it (a scroll region, a dialog's body, a
  conversation, an egui scroll area) scroll the least that brings it into view, all of them where
  one stands in another (a table, a tab list or a rail in a page), as a browser does
  for Tab and `focus()`. A control focused by a press on it stays where it is. So does the page
  when a control takes focus by itself as it first appears (a field that asks for focus on mount):
  a page opens at its top. A control that a press or a key brought up within the last second, such
  as the field of a new row, scrolls into view. Focus that goes back to what opened a menu, a list, a
  picker or another overlay as it closes scrolls nothing either (`focus({ preventScroll: true })`):
  the reader opened it there.
- **1.4** A held Enter or Space presses the focused control once, when the key goes down: its
  repeats press nothing. A number field's steps repeat while their key or button is held.
- **1.5** A widget that takes away the control the reader pressed (a restore or reset button, a
  removed file's button, Retry, a dock's launcher) hands its focus to the control the action was
  about, else to the nearest one left, since egui starts Tab over at the top of the window when
  nothing has focus. The item of a collection that the application removes hands its focus to the
  one that took its place, else to the nearest before it, unless the reader moved on meanwhile.
- **1.6** A toolbar and a menubar are one Tab stop: Tab enters at the control that had focus last,
  else at the first (from behind, the last), and leaves for the control after the bar, Shift+Tab for
  the one before; Left and Right move between the controls in Tab order, with the ring of 1.1. A
  control that uses the arrows itself (a text field, a slider, a group of radios, an open select)
  keeps them; an arrow that points out of a field's text moves on, and Tab goes from such a control
  to the next one of the bar, so each control is in reach.
- **1.7** A key that scrolls the focused content (the arrows on code, math, a diff's pane or a merge
  view's side) leaves the focus on it.
- **1.8** The arrows, Home and End move within a group (tabs, segments, radios, a rating, tags, a
  navigation rail, a dock's launchers, search results, an outline, swatches, a chart's legend, menubar
  titles, an accordion, page thumbnails, an annotation margin, the character and emoji grids and their
  tabs and tones, relation columns, the states of a sequence, a chat list's rows, a calendar and a
  period grid) and in a tree or a diagram, only while no
  modifier key is held: with Ctrl, Alt, Shift or Cmd they are left to whoever else reads them, but
  for the uses a widget's own specification names. Tabs and radios go round at the ends; the others
  stop there.
- **1.9** A click on an item of a group that takes focus (a tab, a segment, a radio, a checkbox of
  a group, a cell of the grid size picker, an answer) leaves the focus on that item: the
  arrows and Tab go on from there. A plain button, and a checkbox or switch of its own, takes no
  focus from a click, as in browsers that leave buttons alone.
- **1.10** A control inside an item of a list, tree, grid, board or overflowing row keeps its focus,
  and its menu stays open, while items before it come, go or scroll out.

## RC-FOCUS-2 Assistive technology

- **2.1** Every slider and splitter tells assistive technology its value, bounds and step, and
  offers Increment, Decrement and Set value while it is enabled: a zoom control's and an effort's
  slider, a color's area (its saturation) and tracks, a column's resizer, a split's, a dock panel's
  and a resize handle's bar. A date or time segment offers Increment and Decrement. Each acts as the
  arrow keys do, with or without keyboard focus.
- **2.2** A container with a role (a list, a table, a region, a landmark, a named group), or a group
  of controls that takes focus itself (a message, a margin card, an outline entry, a compared row, a
  conversation), tells assistive technology its place once it is laid out.
- **2.3** The members of a collection or of a named group are inside its node, as in the page a
  browser reads: the rows of a table, a list or a grid and their cells and controls, the items of a
  tree, the options of a list box, the radios of a radio group, the buttons of a toolbar, the cards
  of a board's column. The container tells its place too.
- **2.4** What says whether it is open or closed answers Expand and Collapse, the only actions that
  Windows offers on it. A button, a menu, a select or a section opens and closes as by a click; a
  tree or table row, a group row, an outline entry and a branch of a choice open and close without
  being chosen or followed; a combobox and a date field open and close their list or calendar, and a
  text box with suggestions closes them.
- **2.5** The rows of a list, a tree and a list of conversations and the options of a completion
  list tell their place among all of them, and what holds them how many there are, also while only
  the ones in view are drawn (`aria-posinset`, `aria-setsize`). A tree row counts its siblings.

## RC-FOCUS-3 Drags

- **3.1** Only the primary button drags: tabs, list and table rows, columns, cards, steps, files,
  tiles, bars and events, separators, carousels, sliders, a color's area, a diagram's background,
  nodes, ports, palette and minimap, a chart's view, axes and cursors, a zoomed image, a
  document's text and blocks, toasts and drawers swiped away, the code editor's grip and code moved sideways. Another
  button starts no drag and sets no value, so its press opens the context menu wherever it is let
  go.
- **3.2** Another button pressed or let go during a drag neither moves the drag's start nor ends
  it; the drag lasts until the primary button is up or Escape.
- **3.3** A drag let go while its widget is not drawn (the page shows something else for a moment)
  is over: when the widget draws again nothing moves, nothing is dropped and nothing is left drawn
  where the drag had taken it.
- **3.4** A drag whose widget is disabled, or whose item leaves, in the middle of it is over: letting
  go moves nothing.
