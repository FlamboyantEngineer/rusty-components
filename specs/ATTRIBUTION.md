# Attribution

Reference: ui-components `specs/ATTRIBUTION.md`, `labs/reference/attribution.css`.

`Attribution` says who did something and when in one sentence, such as `Edited 5 minutes ago by
Maria Santos`: literal text from a template, a live relative time ([STEPS.md](STEPS.md)) and the
person's name, which can open a card about them. History rows, change lists, activity feeds,
comments and notifications use it, so every "who did it and when" reads one way.

## RC-ATTRIBUTION-1 Contract

- **1.1** The sentence is `template` with its `{time}` token replaced by the time and its
  `{person}` token by the person, in order, every other character kept as literal text (other
  braces included). Without a template it reads `{time} by {person}` with a person and `{time}`
  alone without one. `parse_attribution_template` splits a template into these parts. The
  sentence wraps with the available width; its literal text is muted, md, with a 1.5 line height.
- **1.2** The time is a `RelativeTime` against `now`, in `utc_offset_minutes` or, with the
  `conversation` or `data-views` feature, a `time_zone` that gives each instant its own offset, with
  `fallback_after_days`, live and with its absolute-date tooltip unless `show_tooltip(false)`.
  It is capitalized only when it starts the sentence ("Yesterday by Maria Santos", but "Edited
  yesterday by Maria Santos"). A missing or unreadable time reads "unknown time".
- **1.3** The person is their trimmed name, strong, in the text color, or "Unnamed" when the
  name is blank or there is no person. With `show_avatar`, a decorative extra-small avatar comes
  4 px before the name, centred on it.
- **1.4** With `card`, the person is a button named by their name that opens the card: in a
  popover named by the name on press (`CardTrigger::Press`, the default), or in a hover card on
  hover and keyboard focus (`CardTrigger::Hover`). It reports whether the card is open as its
  expanded state, underlines the name under the pointer and draws the focus ring for keyboard
  focus, with no button padding.
- **1.5** The sentence adds no role or name of its own: it is read as text. Its only tab stop is
  the person's card trigger.
