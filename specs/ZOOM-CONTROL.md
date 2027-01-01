# Zoom control

Reference: ui-components `specs/ZOOM-CONTROL.md`, `labs/reference/zoom-control.css`.

## RC-ZOOM-CONTROL-1 Contract

- **1.1** `ZoomControl` draws a group named "Zoom" holding, 4 px apart: a zoom-out icon button
  (minus), a slider, a zoom-in icon button (plus) and the value.
- **1.2** `levels` are percentages, used sorted without duplicates or non-finite entries;
  `DEFAULT_ZOOM_LEVELS` (25, 50, 75, 100, 125, 150, 200, 300 and 400) without them. The bound value
  may lie between levels; every request is applied to it and reported.
- **1.3** Zoom in requests the first level above the value, zoom out the last below it
  (`find_next_zoom_level`). With none on its side a step button is disabled but stays focusable.
- **1.4** The slider runs over the levels, with a value between them as a stop of its own; Left,
  Right, Up and Down step one stop, Home and End reach the ends, and a press or drag picks the
  nearest stop. Its track and thumb grow with the size (72/96/112/136 px wide, 2/4/4/6 px track,
  10/14/16/20 px thumb), as tall as the buttons.
- **1.5** The value shows the percentage unrounded and grouped (`137.5%`, `1,600%`) at least six
  digits wide, end aligned.
- **1.6** `reset(value)` adds a reset button (arrow path glyph) after the value and the preset menu,
  disabled but focusable at that value.
- **1.7** `enabled(false)` disables every part.
- **1.9** `size` sizes the buttons and the slider; small by default.
- **1.10** `presets` add a menu after the value listing percentages, which request that zoom,
  and named presets, which the response reports for the caller to resolve.
- **1.11** The vertical wheel over the control steps a level per notch (50 points or more, or
  one line or page event), smaller deltas adding up and a change of direction starting afresh, and keeps the page from scrolling. The zoom gesture
  (Ctrl or Cmd) and sideways wheels are left alone; `zooms_on_wheel(false)` turns it off.
- **1.12** Several controls in one place, with the same label too, are apart: each has its own
  slider, focus and keys.
- **1.13** `slider(false)` leaves the slider out, for a toolbar without the room: the buttons, the
  value and the wheel stay.

Not ported: the caller's own step buttons (UIC-ZOOM-CONTROL-1.8) and `formatOptions` for the
percentage.
