# Annotation Layer

Reference: ui-components `specs/ANNOTATION-LAYER.md`, `labs/reference/annotation-layer.css`.

`AnnotationLayer` anchors annotations (comments, suggestions, flags) to parts of the content it
wraps and draws each anchor as highlight marks over it. An anchor is a set of rectangles the
owner supplies, or a named target the content reports while it draws (`AnnotationTargets`).
`AnnotationLayer::show_with_margin` adds an `AnnotationMargin` beside the content that lays out a
card per annotation level with its anchor, stacked without overlap and keeping the current card
aligned, and moves between them from the keyboard. The stacking rule is the public function
`stack_annotation_cards`.

egui draws every pass, so there is nothing to observe or remeasure: targets report their boxes as
they are drawn and every mark is current (`handleRef`, `remeasure()`, the mutation, scroll, font
and resize observers are not needed). Not ported: element ids looked up in the layer's tree (the
content reports its targets instead), a scale an ancestor applies (egui has none), numeric keys
(ids are strings), `aria-haspopup` (egui widgets carry no such flag: see 2.10), right-to-left
margins, the card slide transition.

## RC-ANNOTATION-LAYER-1 Layer

- **1.1** The layer shows its content, then draws a mark per rectangle of each anchor over it, in
  the order of the annotations: a `--ref-highlight` fill with the `xs` token radius,
  `--ref-highlight-current` for the current annotation. Marks are paint only, absent from the
  accessibility tree, and are clipped to the content column.
- **1.2** An annotation's `rects` are its anchor, in points from the top left corner of the
  layer's content; one that is not finite is left out. Without them, an annotation with a `target` is anchored by the boxes the
  content reports for that target with `AnnotationTargets::mark(ui, target, rect)` (one call per
  box) or `mark_text(ui, target, galley_pos, galley, chars)` (one box per line of a run of a
  galley, as an inline element's client rects). An annotation with neither, or whose target the
  content did not report this pass, has no anchor.
- **1.3** The current annotation is the owner's `current(&mut Option<String>)`, else held by the
  layer from `default_current`; the response reports it and `current_changed`. A primary click on
  the content (outside the margin, on the layer's own egui layer) within a mark's rectangle makes
  its annotation current; where marks overlap, the annotation listed last wins
  (`find_annotation_at`).
- **1.4** Reported boxes are read every pass, so marks follow content that moves, scrolls,
  resizes or changes without any call from the owner; owner `rects` are drawn as given.
- **1.5** A reported box is cut to the clip rectangle of the `Ui` that reports it (a scroll area
  or any clipping container), and a box none of which shows is left out of the marks and the hit
  testing. A target clipped wholly out of view draws no mark and cannot be pressed but keeps its
  annotation: its card is not orphaned and stays level with the top of its boxes. A press outside
  the clip rectangle of the layer itself (below the scroll area it is in) reaches none of its
  marks, owner `rects` included, and none of its cards.

## RC-ANNOTATION-LAYER-2 Margin

- **2.1** The margin sits beside the content, 24 px after it (`column-gap`), 200 to 280 px wide
  for cards (`minmax(200px, 280px)`), and is a list named by its `label` (`Annotations` by
  default) holding a list item per annotation in the order of their anchors from the top, then
  the annotations without an anchor. Each item holds what the card closure draws, given the
  annotation and `AnnotationCardState { current, orphaned }`, and a card, which takes focus, is
  named "Annotation 2 of 4", as its marker is. A layer without annotations has no
  margin column (`data-empty`).
- **2.2** Cards stack as `stack_annotation_cards` places them: each at the top of its anchor
  unless the card before it reaches lower, then `gap` points (8 by default) under it; no card
  starts above the margin's top; the current card stays level with its anchor where the cards
  before it fit above it, and they start at the top and push it down where they do not. Cards
  without an anchor follow the lowest card, one under another. Each card's height is the one
  measured last pass (a new card is measured in a discarded pass first). An orphaned card has a
  dashed 1 px `--ref-border-strong` outline 2 px outside it.
- **2.3** The margin's height holds every card; the layer is as tall as its content or its
  margin, whichever is taller.
- **2.4** The cards are one tab stop: the card holding focus, else the current card, else the
  first is focusable, the others are not. While a card itself has focus, ArrowDown and ArrowUp
  focus the next and the previous card, and Home and End the first and the last; a scroll area
  around the layer scrolls to the card focused, and the card shows the focus ring. Focus moving into a card, onto it or a control inside it, makes its annotation
  current once no pointer button is held.
- **2.5** With `presentation(AnnotationPresentation::Icons)` each item is an entry holding a
  marker button (28 px round, `--ref-surface`, a 1 px `--ref-border` border, `--ref-warning-fill`
  for the current annotation, dashed while orphaned) named `Annotation {index} of {total}`,
  showing the `marker` closure's glyph or else its number in the `xs` type. Activating a marker
  toggles its annotation's card, drawn 6 px below it in a 260 px wide entry; the marker reports
  its expanded state. Several cards may be open at once: the owner's `open(&mut BTreeSet)`, else
  the margin's own from `default_open`; the response reports `open_changed`. The markers are the
  one tab stop and move as cards do (2.4). Escape inside an open card closes it and focuses its
  marker. Entries sit at the margin's end edge and stack as cards do.
- **2.6** The margin column is 28 px wide in icons while no card is open, 260 px while one is.
- **2.7** `inline_offset(|annotation| …)` places a card or entry that many points from the
  margin's start edge (negative reaches before it); `None` leaves it where the margin puts it. It
  never changes the stacking.
- **2.8** `crowding` says what the cards before the current one do where they do not fit above
  it: `Push` (the default) as in 2.2; `Overflow` starts them above the margin's top; `Overlap`
  spreads them evenly between the top and the current card, each no lower than its anchor and
  drawn over the one before it. With the last two the current card stays level with its anchor.
- **2.9** With `clears_current_on_blur`, focus leaving the margin, once no popup is open, makes no
  annotation current. Focus moving between cards, or into a popup a card opened, keeps it.
- **2.10** A press whose click opens a popup (a card's menu) does not make the card current, so
  a card's menu opens without the card moving: egui widgets carry no `aria-haspopup`, so the
  margin reads an open popup instead.
- **2.11** egui gives a pressed button no focus, so a primary press that starts and is released
  inside a card or entry (on the margin's own layer, with no popup open) makes its annotation
  current on release; nothing moves while the press is held, so the press acts on the control it
  started on. Focus from the keyboard activates at once.
- **2.12** A card whose place changes (a neighbour grows, the current card is drawn to its
  anchor) glides there over `--ref-duration-fast` ([MOTION](MOTION.md)).

## RC-ANNOTATION-LAYER-3 Accessibility

- **3.1** Marks are paint only; the anchored content keeps its own nodes. The cards are a named
  list of list items in reading order, reachable in one tab stop, with each card's own controls
  inside.
