# Hover card

## RC-HOVER-CARD-1 Showing

- **1.1** A hover card shows extra content about its trigger 600 ms after the pointer rests on
  it or keyboard focus reaches it, and hides 200 ms after the pointer leaves both the trigger and
  the card. The pointer may move into the card.
- **1.2** Moving from one trigger to another within the warm-up window (the longer of 500 ms and
  the close delay) shows the new card at once. One card is open at a time.
- **1.3** Escape closes it, and it stays closed until the pointer and focus leave the trigger;
  focus inside it returns to the trigger.
- **1.4** A disabled hover card never opens.
- **1.5** A held card (the caller's `isOpen`) opens at once and stays open whatever the
  pointer does, until Escape closes it; let go and held anew, it opens again.
- **1.6** An open card goes with its trigger: one whose trigger is not drawn any more (its page
  changed) is closed when the trigger comes back, and no other card opens at once for it.

## RC-HOVER-CARD-2 Panel

- **2.1** The card is at most 300 px wide with 12 px padding, a raised bordered panel.
- **2.2** It sits on the bottom of its trigger by default, 8 px away, or 7 with the optional
  arrow unless `offset` says otherwise, placed as RC-OVERLAY-1.1 says.

Differences from ui-components: Tab cannot move from the trigger into the card's content.

Not ported: `PreviewTrigger`, content that opens its card on a press with focus moved into it
(UIC-HOVER-CARD-4), and hover card triggers inside tags (3.1).
