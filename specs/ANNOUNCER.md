# Announcer

## RC-ANNOUNCER-1

- **1.1** An `Announcer` keeps two live regions in the accessibility tree, a polite status and an
  assertive alert, and draws nothing.
- **1.2** `announce` adds a message to the region of its politeness without moving focus.
- **1.3** Announcing the same text again adds it again, so it is read again. A message leaves the
  region after 7 seconds.
