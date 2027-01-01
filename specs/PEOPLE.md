# Avatar, avatar group, user identity

Not ported for the avatar: pressing it (UIC-AVATAR-11.3), the person card (11.6, 11.8), the name
tooltip (11.7), the corner badge (4.2) and the `fill` size. Not ported for the group: `showsList`
(UIC-AVATAR-GROUP-2.2), `overflowCount` and `hiddenNames` for people the caller does not pass,
person actions and cards, the overflow menu (11.4 to 11.7), the dots layout and groups composed by
the caller (13.1).

## RC-AVATAR-1 Content and color

- **1.1** An avatar shows a picture when `image` is set and loads, else initials. An
  `AvatarKind::Group` always shows the users glyph on the surface with a border, whatever its
  `image` and `initials`.
- **1.2** Initials are the first letter or digit of the first and last words of the name, else
  the first two characters of a one-word name without punctuation, spaces and invisible marks,
  upper-cased, as UIC-INITIALS-1.1: `Ana Lopez (Guest)` gives `AG`, `(Guest)` gives `GU`. A word
  without a letter or a digit (an emoji, a dash) does not count beside a word that has one; a
  name made only of such words keeps their first characters. A word's first letter whose
  capital is two letters (`ß`) keeps its own form; a blank name gives `?`; `initials` replaces them. A character
  is what a reader sees as one (a grapheme cluster): a flag or a letter with its accent stays
  whole.
- **1.3** The fill is a categorical color slot picked by ui-components' rolling UTF-16 hash of
  `color_key` (else the name), so both libraries give a person the same color; `color_slot`
  fixes it and `color_count` narrows the palette.

## RC-AVATAR-2 Sizes, variants and shapes

- **2.1** Sizes `Xs` 20, `Sm` 24, `Md` 32 (the default) and `Lg` 40 px, initials scaled with them.
- **2.2** `Filled` (the default) fills the slot color with on-color initials; `Outline` rings it
  and draws the initials in the text color.
- **2.3** Shapes: `Circle` (people, the default), `Rounded` and `Square`.

## RC-AVATAR-3 Naming

- **3.1** An avatar is an image named by `label`, else the name; `decorative` drops the node.

## RC-AVATAR-11 Presence

- **11.1** `status` draws a dot on the bottom end corner, ringed in the canvas: active (success),
  away (warning), busy (danger), idle (hollow).
- **11.2** The status label follows the name ("Ada Lovelace, Away").

## RC-AVATAR-GROUP-1 Stack

- **1.1** Avatars overlap by 6 (`Xs`/`Sm`), 10 (`Md`) or 12 (`Lg`) px, each ringed 2 px in the
  canvas color, later ones on top; `strip` spaces them 4 px apart without rings.
- **1.2** Everyone shows unless `max_visible` is set: past it a circle shows "+N" for the people left
  out.

## RC-AVATAR-GROUP-2 Naming

- **2.1** The group is a `Group` named by `label`, else everyone's names joined; the count is an
  image named "N more people: …".

## RC-USER-IDENTITY-1 Identity row

- **1.1** A decorative avatar, then the name (strong, cut with a tooltip) over a muted
  description, 8 px apart (`Lg`: 12 px; `Xs`: 6 px).
- **1.5** The name identifies the person; the avatar adds no node.
- **1.7** `status` draws the avatar's dot and adds an image named by the status label after the
  name.
