# Dock panel

Reference: ui-components `specs/DOCK-PANEL.md`, `labs/reference/dock-panel.css`. Not ported: the
rail footer, the strip edge fades (off by default there) and arbitrary count variants. In egui
the caller draws only the selected pane, so "every pane stays mounted" becomes the caller keeping
each pane's state in its own data.

## RC-DOCK-PANEL-1 Structure

- **1.1** `DockPanel` sits against the start, end or bottom edge of the space it is shown in, on
  `--ref-surface`, and leaves the rest of that space to the main content, which
  `DockResponse::main` lays out. Its panes are `DockPane`s, in order: an id, a label, an optional
  glyph and count, and whether it is disabled.
- **1.2** Expanded, a 30 px header holds a strip of small tabs, one per pane (glyph, label as given,
  count capped at `9+` in a subtle badge, the selected tab strong with an accent underline,
  disabled tabs dimmed and refused), over a border line, and the collapse toggle after the strip,
  outside it, so the strip scrolls without it. Tabs that do not fit scroll sideways by wheel or
  trackpad, with no bar, and the strip brings the selected tab toward its middle whenever the
  selection changes and on first show (UIC-TABS-2.4); like Tabs it keeps the wheel at both ends
  while it overflows (RC-TABS-1.4), as does a bottom rail of launchers. The strip is a `Tabs`
  (RC-TABS-1), as ui-components' dock draws its `TabsList`, so its keys and sliding underline are
  the tabs'. A non-neutral `DockPane::count_tone` gives that tab a solid count badge in
  the chosen tone (RC-TABS-1.7). The selected pane fills the body below.
- **1.3** Collapsed, the panel is a 40 px rail: the expand toggle, then a toolbar of launchers,
  one per pane, 2 px apart, vertical beside a side edge and horizontal at the bottom. A launcher
  is 32 px across, `--ref-radius-sm`, muted small text that turns `--ref-text` on `--ref-hover`
  while hovered, holding the pane's glyph, its label and, above zero, its count, capped at `9+`, in a solid badge.
  Beside a side edge the launcher reads bottom to top: glyph at the bottom, the label turned a
  quarter, the count upright. It keeps the pane's count tone when collapsed.
- **1.4** `DockPaneUi` draws the selected pane: an optional row of actions at its top over a line
  (4 by 8 px padding, small controls), an optional footer at its bottom under a line (8 px
  padding), then its content in the space left with 8 px padding, scrolling when it overflows.
- **1.5** `DockPaneUi::content_flush` draws the content in the whole space left instead, without
  padding or a scroll area, so it fills the pane to its edges; content that overflows scrolls
  itself. ui-components has no option for it: there the pane's padding is the stylesheet's.

## RC-DOCK-PANEL-2 Panes

- **2.1** One pane is selected at a time and stays selected while the panel is collapsed. Without
  a kept selection, or when it names no enabled pane, the first enabled pane shows. That does not
  change the choice: a chosen pane that comes back, or is enabled again, shows again. Only a tab,
  a launcher or a command chooses, and `selection_changed` reports that alone.
- **2.2** The toggle (a small ghost icon button named "Collapse <label>" or "Expand <label>")
  flips the panel; its chevron points toward the edge to collapse and away from it to expand
  (double chevrons beside a side edge, single at the bottom). It is refused without an enabled
  pane. Activating a launcher selects its pane and expands the panel.
- **2.4** In the expanded strip the arrow keys, Home and End move focus between the enabled tabs
  and select the tab they reach. Along the launcher toolbar the arrow keys of its axis, Home and
  End move focus between the enabled launchers without activating them; Enter or Space
  activates one.
- **2.5** Focus stays with the reader's work: the toggle keeps it as the panel collapses and
  expands; from a launcher that expands the panel, or a control of the pane that goes, it moves to
  the selected pane's tab; from the tabs or the pane it moves to the selected pane's launcher when
  the host collapses the panel.
- **2.6** A host commands the panel by its id (`DockPanel::id_of`): `open_pane` selects and
  reveals a pane, `select_pane` changes only the selection, `open`, `close` and `toggle` address
  the current selection. Commands apply in order the next time the panel shows; unknown or
  disabled panes, a panel without an enabled pane and a forced collapse accept none. In a narrow
  frame they open and close the drawer.

## RC-DOCK-PANEL-3 Size

- **3.1** Expanded and docked, the panel takes its size along its axis (width beside a side edge,
  height at the bottom): 320 px by default, between 200 and 640; `min_main_size` lowers the
  largest size so the panel leaves that much of the frame to the main content, never below the
  smallest size. A frame too small for the kept size shows the largest that fits, and drags and
  keys go from there.
- **3.2** While docked, a 6 px separator straddles the panel's inner edge: a fill of the surface
  mixed with 6 % text between two border lines, a 2 by 40 px grip that turns accent while
  hovered, focused or dragged, named "Resize <label>" and reporting the size. Moving it toward
  the main content grows the panel. Expanded, it takes keyboard focus: the arrow keys step 10 px,
  Shift+arrows 2, Home and End jump to the bounds. Collapsed, it is no Tab stop: Tab passes from
  the rail to the main content. Without the separator (drawer or forced
  collapse) the panel draws one border line along its inner edge.
- **3.3** Unless `resizable_while_collapsed(false)`, a drag on the collapsed separator expands the
  panel at its first move and keeps resizing it in the same gesture, from its remembered size.
- **3.4** `DockResponse` reports `size_changed` while a drag or key step changes the size and
  `size_changed_end` when it ends, the moment a host saves it, and `selection_changed` and
  `expanded_changed` when those change.
- **3.5** With the `persistence` feature and `persist(true)` the panel keeps its selection,
  expansion and size in egui's persisted memory; otherwise for as long as the app runs.
- **3.6** While the frame is smaller than `collapse_below` along the panel's axis (and not
  narrow enough for the drawer), the panel stays collapsed with its toggle and launchers
  disabled and no separator; its expanded state is kept as it was.
- **3.7** A kept size that is not finite or below 0, as a damaged file may hold, takes the size at
  first.
- **3.8** While the separator resizes the panel (docked and expanded, or collapsed unless
  `resizable_while_collapsed(false)`), `DockResponse::main_rect` stops at the separator's outer
  edge, 3 px past the panel's inner edge, so the main content never takes a drag that starts on
  the separator. Otherwise it starts at the panel's inner edge. ui-components needs no such rule:
  there the separator is an element above the main content.

## RC-DOCK-PANEL-4 Overlay

- **4.1** While the frame is narrower than `overlay_below`, the panel keeps only its rail of
  launchers, without the toggle or the separator. A launcher selects its pane and opens it in a
  drawer at the panel's edge: the shared `Drawer` (specs/DRAWER.md) at its default size on the
  panel's side, titled by the pane's label with a "Close" button, as ui-components' dock panel
  uses its `Drawer`. It slides in and out; Escape (only while nothing opened above it holds
  Escape, RC-OVERLAY-2), the close button, a press on the scrim or a swipe closes it.

## RC-DOCK-PANEL-5 User menu

ui-components `DockPanelUserMenu` and `DockPanelUserAppearance` (UIC-DOCK-PANEL-1.7, 1.8).

- **5.1** `DockPanel::user_menu` adds a `DockUserMenu` at the panel's foot in both states, after
  its content. Expanded, the foot is a 40 px row under a border line holding, with 8 by 12 px
  padding, a bare 24 px button: the outlined small avatar of the person (initials, picture or
  color key) with an optional 12 px badge text on the canvas 2 px past its bottom end corner,
  6 px apart the name at the medium size and the description in strong, extra-small capitals
  spaced 0.06 em at the end, then a 12 px muted caret pointing up while closed and down while
  open. The name ends in an ellipsis when it does not fit. Without its own `label` the button is
  named by the name and description.
- **5.2** A press opens a menu of the caller's rows by growing the foot upward inside the panel:
  above the whole foot at its start, with no gap, as wide as the foot, on the panel's surface
  with no corners or shadow, the foot's border line moved up to the menu's top edge. It never
  opens below the foot, above the panel or over the half of the separator inside the panel
  (nor the line on the inner edge without one): shorter room makes its rows scroll. It rises
  out of the foot while fading in over `--ref-duration` (ease-out), and sinks back into it while
  fading out (ease-in), clipped at the foot's edge so it never covers the button; without motion
  it opens and closes at once. Escape, a press outside or a row closes it. In a side rail the
  foot holds the medium avatar alone, 4 px below the foot's top and with no line above it, named
  "Account menu for <name>" and showing the name in a tooltip while closed; at the bottom edge's
  rail it sits at the inline end. Opened from the docked rail, the menu expands the panel in the
  same press and stays open above the expanded foot; in a drawer layout or a forced collapse the
  panel stays as it is and the menu keeps its own width as a raised menu, fading in over
  `--ref-duration-fast`.
- **5.3** `DockUserAppearance`, added to the menu's rows, is a section of the menu: its label
  ("Theme", small, muted) at the start and, at the end, a group named by the label ("Appearance
  mode" without one) of three checkable menu items (role `menuitemradio`; sun, moon and desktop
  glyphs, named "Light appearance", "Dark appearance" and "System appearance", the short name in a
  tooltip), joined 28 px cells in one border, the picked one checked and ringed inside its cell.
  The arrow keys, Home, End and typing the short name reach them as the menu's rows. A press picks
  its mode, reports a change and keeps the menu open.

## RC-DOCK-PANEL-6 Segment

- **6.1** `DockPanel::segment` holds a `DockSegment`, which the expanded, docked panel draws
  under its panes and above the user menu, off the separator's inner half; collapsed or in a
  drawer it does not show. `DockSegment::show` draws one at the bottom of any other space and
  gives the rest above it (UIC-DOCK-PANEL-1.9).
- **6.2** A segment is a region named by its label with a top border, a 26 px header holding the
  title in small, strong, muted capitals (8 px from the start) and an actions row after it to
  2 px from the end (`DockSegmentUi::actions`), where a `GitGraph` draws its toolbar, then its
  content (`DockSegmentUi::content`). A title too long for what the actions leave is cut with an
  ellipsis, so the actions stay inside the segment; the region and its title keep the whole
  label. Its top edge is a 5 px sash, a separator named `Resize
  <label>`, invisible until hovered, focused or dragged, when it takes the accent color:
  dragging up or pressing Up grows the segment, by 10 px a key, between `size_range` (120 to
  480 by default) and the room its area leaves 60 px above it. It starts at `default_size` (240)
  and keeps its preferred height (`DockSegment::size_of`, `persist`). When the available space
  shrinks temporarily, the segment returns to that height as space permits. It has no collapse
  control.

