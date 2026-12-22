# Disclosure and accordion

## RC-DISCLOSURE-1 Disclosure

- **1.1** A disclosure is a heading row whose trigger, a button with `expanded` state, holds the
  indicator glyph (chevron right when collapsed, down when expanded) and the title. The trigger
  pads 8 px by 6 px, its 16 px indicator 6 px from the title, and shows hover, press and an inset
  focus ring.
- **1.2** The panel's content shows only while expanded; it opens and closes by animating its
  height over the fast duration. The panel pads 28 px at the start (6 px with the indicator at the
  end) and 6 px at the end, with 4 px above and below.
- **1.3** Pressing the trigger, or Enter or Space on it, toggles it. The state is the
  disclosure's own (starting from `default_expanded`) or the caller's (`expanded`).
- **1.4** The indicator sits at the start of the title (the default) or at the end of the row.
- **1.5** The trigger names a heading level, 3 by default.
- **1.6** A disabled disclosure's trigger neither toggles nor takes focus; the panel keeps its
  state.
- **1.7** A submit of the form around a collapsed disclosure checks the fields in its panel too:
  the panel draws once out of sight, and the disclosure opens when the first field that blocks
  is in it (RC-FORM-1.12). In an accordion that item then opens as if pressed.

## RC-DISCLOSURE-2 Header actions

- **2.2** Controls beside the trigger sit at the end of the row. They never toggle the disclosure
  and are not part of the trigger's name.
- **2.3** The trigger leaves them their room from the first frame they show, and when they grow.

## RC-DISCLOSURE-3 Accordion

- **3.1** An accordion groups disclosures by key, with a border between and around them. By
  default one is expanded at a time: expanding one collapses the others.
- **3.2** With `allows_multiple_expanded`, several may be expanded together. The expanded keys are
  the group's own (from `default_expanded_keys`) or the caller's.
- **3.3** A disabled accordion disables every disclosure in it.

## RC-DISCLOSURE-4 Keyboard

- **4.1** Tab moves through the triggers and the expanded panels' content in order.
- **4.2** In an accordion, ArrowDown and ArrowUp move between the enabled triggers, wrapping, and
  Home and End go to the first and last.
