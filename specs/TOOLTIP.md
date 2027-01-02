# Tooltip

## RC-TOOLTIP-1

- **1.1** A tooltip shows while its widget is hovered (after egui's tooltip delay) or focused by
  the keyboard, centred 8 px above the widget (below it when there is no room above), at most
  280 px wide.
- **1.2** The label variant draws medium canvas-colored text on the text color; the info variant
  is a raised bordered card in the text color.
- **1.3** Pressing the widget, by pointer or keyboard, or Escape while it has keyboard focus hides
  the tooltip until the pointer and the focus have both left the widget (`shouldCloseOnPress`
  and Escape in ui-components). Focus that returns to the widget because a
  dialog, menu or other overlay it opened closed shows no tooltip; the pointer still does.
- **1.4** One tooltip shows at a time: opening one hides the one that showed, until the pointer and
  the focus have left that one's widget.
- **1.5** Escape is not taken: it hides the tooltip and goes on, so a dialog or menu around the widget
  closes on the same press (UIC-TOOLTIP-1.1).
- **1.6** A widget scrolled out of view shows no tooltip, also while it has the focus.

Differs from ui-components: Escape hides a tooltip that keyboard focus shows, not one the pointer
shows (UIC-TOOLTIP-1.3).

Not ported: delays of a tooltip's own and opening on focus only (1.2), placement (1.5), an open state
the caller holds (1.7), the tooltip as its widget's name (1.9), a tooltip for a rectangle instead of a
widget (2.1), and show more and show less for a cut text (4.1).
