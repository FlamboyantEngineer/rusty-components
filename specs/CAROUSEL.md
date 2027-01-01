# Carousel

`Carousel` follows ui-components' Carousel: slides shown a page at a time, with previous and next
buttons, dots or thumbnails, arrow keys, swiping and rotation.

## RC-CAROUSEL-1 Slides

- **1.1** A `Region` described as "carousel" and named by `label`, at most 120 + 240 × per-page
  px wide, 8 px between its parts. Its viewport (border, radius, surface) shows one slide, a
  `Group` described as "slide" and named by its position ("2 of 5"); hidden slides are laid out
  invisibly, so the tallest sets the height and moving never shifts what follows.
- **1.2** Small "Previous slide" and "Next slide" buttons end-aligned above the viewport, 4 px
  apart, disabled at the ends unless `looping` but still focusable, so a press that reaches an
  end keeps its focus. `index` controls the first shown slide;
  `changed` reports a move (`carousel_step`).
- **1.3** Below the viewport, a group named "Choose a slide" of pickers named "Slide N", centered
  8 px apart, the current one marked current: 10 px dots (accent when current, a `border_strong` ring otherwise, hover fill) or,
  with `thumbnails`, 64 × 36 pictures at 0.7 opacity (1 when current or hovered),
  the current one over a 2 px accent bar as wide as it, 3 px below. `CarouselPagination::None` draws none.
- **1.4** With no more slides than a page shows, no controls, pickers or rotation.
- **1.5** `slides_per_page` shows that many slides side by side with a hairline between them;
  `slides_per_move` (per page by default) sets a move; the last page starts at count − per page.
- **1.6** `mount_slides(Visited)` renders a slide's content only once it has been shown.
- **1.7** The parts stack in a row and in a grid cell too, no wider than the room there.

## RC-CAROUSEL-2 Keys and swiping

- **2.1** With focus inside, Left and Right show the previous and next page, unless the focused
  control uses the keys itself (a text field, a slider, a select, a group of radios or tabs). An
  arrow held with Alt, Control or Command is left alone.
- **2.2** When the shown slide changes while focus is inside the slides, focus moves to the newly
  shown slide's group.
- **2.3** `swiping` turns a drag across the viewport into a move once it travels 48 px or a fifth
  of the viewport (at least 10 px): leftward shows the next page. A drag that has gone mostly down
  or up after 10 px, or that starts on a control inside a slide, moves no slide; a finger's then
  scrolls the page. Escape gives the drag up.

## RC-CAROUSEL-3 Rotation

- **3.1** `autoplay` shows the next page every `interval` (5 s by default), wrapping to the first;
  while rotating the viewport's live region is off, otherwise polite. The slides stand inside it,
  each slide's content inside its group.
- **3.2** Rotation pauses while the pointer rests on the carousel or focus is inside it, except on
  the rotation button; every slide gets a whole interval.
- **3.3** The controls start with a rotation button: "Stop automatic slide show" (pause) and, once
  stopped, "Start automatic slide show" (play). A stopped carousel stays stopped.
- **3.4** `reduced_motion`, or the egui style asking for reduced motion (RC-MOTION-1.3), starts
  rotation stopped.

## Not ported

Right-to-left mirroring, and slide keys for visits.
