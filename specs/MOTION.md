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
  `--ref-duration-spin` (2.4 s) and keeps frames coming only while it is drawn.
- **1.3** Reduced motion: a host sets the egui style's `animation_time` to 0 (the counterpart of
  `prefers-reduced-motion: reduce`); every transition then jumps to its target and every loop
  rests.
- **1.4** Durations are seconds, as egui takes them.

## RC-MOTION-2 Inventory

Every animation of the reference stylesheet and where it lives here.

| Reference | Here |
| --- | --- |
| `.ui-tabs__indicator` slides (translate, width) | [Tabs](CHOICE.md) RC-TABS-1.6 |
| `.ui-segmented-choice__indicator` slides | [Segmented choice](CHOICE.md) RC-SEGMENTED-1.6 |
| `.ui-switch` thumb slides | [Switch](CHOICE.md) RC-SWITCH-1.1 |
| `.ui-button` background and border colors | [Button](BUTTON.md) RC-BUTTON-1.10 |
| `.ui-dropdown-menu__caret` turns | [Dropdown menu](MENU.md) RC-MENU-3.5 |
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
