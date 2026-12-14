# Focus

## RC-FOCUS-1

- **1.1** A widget shows a focus ring only when the keyboard moved focus to it (CSS
  `:focus-visible`); a click focuses without a ring.
- **1.2** Free-standing controls draw `--ref-focus-halo` outside their box: a 2 px focus-colored
  ring clear of the box in the reference flavor, a 1 px ring with a translucent 3 px halo in the
  shadcn flavor. Rows that fill their container (menu rows, tabs, segments) draw the 2 px inset
  ring. Checkboxes, radios and switches draw a 2 px outline 2 px off their mark.
