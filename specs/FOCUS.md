# Focus

## RC-FOCUS-1

- **1.1** A widget shows a focus ring only when the keyboard moved focus to it (CSS
  `:focus-visible`); a click focuses without a ring.
- **1.2** Free-standing controls draw `--ref-focus-halo` outside their box: a 2 px focus-colored
  ring clear of the box in the reference flavor, a 1 px ring with a translucent 3 px halo in the
  shadcn flavor. Rows that fill their container (menu rows, tabs, segments) draw the 2 px inset
  ring. Checkboxes, radios and switches draw a 2 px outline 2 px off their mark.
- **1.4** A widget that takes away the control the reader pressed (a restore or reset button, a
  removed file's button, Retry, a dock's launcher) hands its focus to the control the action was
  about, else to the nearest one left, since egui starts Tab over at the top of the window when
  nothing has focus.
