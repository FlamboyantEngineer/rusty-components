# Motion

Reference: ui-components `labs/reference/*.css` (every `transition` and `@keyframes`) and its
`--ref-duration-*` tokens.

## RC-MOTION-1 Transitions and loops

- **1.1** A transition eases a drawn value (a position, a size, a color, a turn) from where it is
  now to its new target over a theme duration: `--ref-duration-fast` (0.1 s), `--ref-duration`
  (0.2 s) or `--ref-duration-slow` (0.4 s), with the CSS timing function the reference names
  (`ease` when it names none). A new target mid-way starts from the current value; a value drawn
  for the first time takes its target at once, as CSS does.
- **1.2** A loop (a spinner, a pulse, a shimmer) repeats over `--ref-duration-loop` (1.2 s) or
  `--ref-duration-spin` (2.4 s) and keeps frames coming only while it is drawn. Its phase is
  exact however large the clock is.
- **1.3** Reduced motion: a host sets the egui style's `animation_time` to 0 (the counterpart of
  `prefers-reduced-motion: reduce`; `egui_kittest` does so by default); every transition then
  jumps to its target and every loop rests in its still state (a still spinner ring, an unlit
  skeleton, a resting indeterminate fill, dots at 35%). Installing the theme or switching its flavor
  keeps the 0.
- **1.4** Durations are seconds, as egui takes them.
- **1.5** An entrance (`[data-entering]` keyframes) plays when a part is drawn after a pass
  without it: it fades in from transparent and may slide in from an offset; layout does not move,
  and a press that starts during it and ends after it counts.
- **1.6** A reveal eases a panel's height open and closed, its content clipped to it.
- **1.7** A part that slides between the items of its parent (the tab bar, the segmented thumb)
  eases from one item to the next, not between pixel positions: it stands on its items as they are
  laid out now, so scrolling, moving or resizing the parent carries it along with no delay, as a
  CSS indicator inset into its item follows the item's layout.
- **1.8** What a transition keeps goes away soon after its part is no longer drawn, counted in the
  passes of its own window; a part that returns starts at its target. A window at rest keeps what it
  shows while another window of the application draws: a popover open in it does not fade in again.

## RC-MOTION-2 Inventory

Every animation of the reference stylesheet and where it lives here.

| Reference | Here |
| --- | --- |
| `.ui-tabs__indicator` slides (translate, width) | [Tabs](CHOICE.md) RC-TABS-1.6 |
| `.ui-segmented-choice__indicator` slides | [Segmented choice](CHOICE.md) RC-SEGMENTED-1.6 |
| `.ui-switch` thumb slides | [Switch](CHOICE.md) RC-SWITCH-1.1 |
| `.ui-button` background and border colors | [Button](BUTTON.md) RC-BUTTON-1.10 |
| `.ui-dropdown-menu__caret` turns | [Dropdown menu](MENU.md) RC-MENU-3.5 |
| `.ui-dock-panel-user-menu__popover` rises and sinks with the foot (`ref-dock-user-menu-rise`) | [Dock panel](DOCK-PANEL.md) RC-DOCK-PANEL-5.2 |
| `.ui-card__toggle svg` turns | [Card](CARD.md) RC-CARD-6.5 |
| `.ui-navigation-menu__indicator` turns | [Navigation menu](NAVIGATION-MENU.md) RC-NAVIGATION-MENU-1.4 |
| `.ui-choice__indicator` border width | [Choice group](CHOICE-GROUP.md) RC-CHOICE-GROUP-1.5 |
| `.ui-disclosure__panel` height | [Disclosure](DISCLOSURE.md) |
| Popover, tooltip, hover card, select, emoji picker, tour fades (`ref-fade`) | [Overlay](OVERLAY.md) |
| Drawer slide | [Drawer](DRAWER.md) |
| Toast exit | [Toast](TOAST.md) |
| Loading overlay fade | [Loading overlay](LOADING-OVERLAY.md) |
| `ref-spinner-turn`, `ref-spinner-arc`, `ref-progress-slide` | [Feedback](FEEDBACK.md), progress |
| `ref-skeleton-pulse` | [Content](CONTENT.md), skeleton |
| `ref-segmented-progress` | [Collections](COLLECTIONS.md), segmented bar |
| `ref-chat-list-activity` | [Chat list](CHAT-LIST.md) |
| `ref-chat-transcript-typing` | [Chat transcript](CHAT-TRANSCRIPT.md) |
| `ref-chat-status-shimmer`, `ref-chat-status-pulse` | [Chat activity](CHAT-ACTIVITY.md) |
| `ref-banner-enter` | [Banner](FEEDBACK.md) RC-BANNER-1.5 |
| `ref-toast-enter`, toast exit opacity | [Toast](TOAST.md) RC-TOAST-1.6 |
| Save status `ref-fade` | [Save status](FEEDBACK.md) RC-SAVE-STATUS-1.5 |
| `.ui-progress-bar__fill` width | [Progress bar](PROGRESS.md) RC-PROGRESS-2.3 |
| `.ui-tour__spotlight` top, left, width, height | [Tour](TOUR.md) RC-TOUR-1.4 |
| `.ui-annotation-layer__card` top | [Annotation layer](ANNOTATION-LAYER.md) RC-ANNOTATION-LAYER-2.12 |
| `.ui-inline-edit__icon` opacity | [Inline edit](INLINE-EDIT.md) RC-INLINE-EDIT-1.9 |
| `.ui-image__img` opacity | [Image](CONTENT-MEDIA.md) RC-IMAGE-1.6 |
| Chat message actions and footer time opacity | [Chat transcript](CHAT-TRANSCRIPT.md) RC-CHAT-TRANSCRIPT-2.14 |
| `.ui-chat-sources__panel` height | [Chat sources](CHAT-SOURCES.md) RC-CHAT-SOURCES-1.4 |
| `.ui-navigation-menu__viewport` width, height | [Navigation menu](NAVIGATION-MENU.md) RC-NAVIGATION-MENU-1.5 |
| `.ui-dashboard-grid__tile` box-shadow, opacity | [Dashboard grid](DASHBOARD-GRID.md) RC-DASHBOARD-GRID-2.8 |
| `ref-fade` on popovers, selects, pickers, hover cards, tours; `ref-fade-in` on dialogs; `ref-command-palette-in` | [Overlay](OVERLAY.md) RC-OVERLAY-1.3 |

Not ported, because the component is not in this port or draws differently: the status light
pulse (`ref-status-light-pulse`; no status light here), the meter, progress ring and segmented
progress (`stroke-dashoffset`, segment colors), the number field's slider thumb label, the
collapsing footer time's height (`max-block-size`), the overlays' exit fades (egui stops drawing
a closed overlay) and the shadcn flavor's hover color transitions on fields.
