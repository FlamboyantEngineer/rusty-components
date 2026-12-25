# Announcer

## RC-ANNOUNCER-1

- **1.1** An `Announcer` puts each message into the accessibility tree while it lasts, as a live
  status (polite) or alert (assertive), and draws nothing. Without messages it adds nothing.
- **1.2** `announce` adds a message of its politeness without moving focus.
- **1.3** Announcing the same text again adds it again, so it is read again. A message leaves
  after 7 seconds.
