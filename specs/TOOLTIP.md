# Tooltip

## RC-TOOLTIP-1

- **1.1** A tooltip shows while its widget is hovered (after egui's tooltip delay) or focused by
  the keyboard, centred 8 px above the widget (below it when there is no room above), at most
  280 px wide.
- **1.2** The label variant draws medium canvas-colored text on the text color; the info variant
  is a raised bordered card in the text color.
- **1.3** Pressing the widget, by pointer or keyboard, or Escape while it has keyboard focus hides
  the tooltip until the pointer and the focus have both left the widget (`shouldCloseOnPress`
  and Escape in ui-components).
- **1.4** One tooltip shows at a time: opening one hides the one that showed, until the pointer and
  the focus have left that one's widget.
- **1.5** Escape is not taken: it hides the tooltip and goes on, so a dialog or menu around the widget
  closes on the same press (UIC-TOOLTIP-1.1).
