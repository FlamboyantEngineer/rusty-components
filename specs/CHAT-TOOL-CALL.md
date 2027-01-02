# Chat Tool Call

Reference: ui-components `specs/CHAT.md` (Chat Tool Call, UIC-CHAT-39 to UIC-CHAT-42),
`labs/reference/chat.css`.

`ChatToolCall` is one call of a tool by an assistant: a collapsible card whose trigger shows the
call's status glyph, label, target, status, duration and badge, over a body with its arguments and
result as copyable JSON, or the host's own body. A call that asks for the reader's approval shows
what it will do with Approve, Deny (with an optional reason) and Always allow; once decided, the
card shows the decision. The call's data is the host's (`ToolCallData`): the response reports the
reader's presses and the host records the decision in the next frames' data.

Not ported: Deny's and Approve's
tooltips with key caps (the tooltip names the keys, and the buttons publish them as keyboard
shortcuts), retained denial drafts across a virtual unmount (the draft lives in egui memory by call
id), focus moving to the trigger when the approval leaves, `aria-busy` on the root (the trigger is
busy instead), the scroll region's focusable viewport, hook classes and caller attributes.

## RC-CHAT-TOOL-CALL-1 Card

- **1.1** Parts: a card (border, radius, surface, at most 560 px wide; the warning color for its
  border while it asks for approval) holding the trigger, then while expanded the body, then the
  approval. The trigger (6 by 10 px of padding, a hover fill) holds the disclosure chevron, the
  16 px status glyph 6 px after it and, 8 px on, the summary: the label strong, muted (in the text
  color while it runs or once it failed) and in the page's text size, 8 px on the
  target, the status and the duration in small muted medium text, and the badge, wrapping as one
  paragraph. The trigger is a button named by the label, the target, the status, the long duration
  and the badge, reporting `expanded`.
- **1.2** Label: `label`, else one derived from `name`: words split at underscores, hyphens, dots,
  slashes, colons, white space and case changes, in lower case except words in capitals, with the
  first letter in upper case (`search_recipes` and `searchRecipes` read `Search recipes`,
  `get_HTTP_status` reads `Get HTTP status`). A name without words is the label as given.
- **1.3** Status: Pending, Running, Needs approval, Done, Failed, Denied or Cancelled, beside a
  glyph: a clock (muted), the kind's animated glyph or the spinner (accent), a raised hand
  (warning), the kind's still glyph (success, 1.7), an exclamation circle (danger), a no symbol (danger) and
  an x circle (muted). A running call's trigger is busy. A running call shows its kind's
  animated glyph (the open book for `Read`, the document for `Edit`) ([RC-GLYPH-3.4](GLYPHS.md)) unless `.animates_glyph(false)`, the
  host gave the tool its own glyph or motion is reduced; then the spinner.
- **1.4** Duration: `350 ms`, `1.2 s`, `2 min 5 s`, the unit following the rounded value (59 950
  ms reads `1 min`); the name reads it long (`1.2 seconds`, `2 minutes 5 seconds`).
- **1.5** Auto-approved: `approval.auto_approved` adds a small neutral "Auto-approved" badge.
- **1.6** Variant: `ToolCallVariant::Row` draws a call among the steps of a reply as a quiet line
  at the small size: the status glyph, the label and target and a small chevron after them, muted
  until hovered, without card or fill; a succeeded or failed call's status and duration leave the
  line but stay in its name. Its body sits 21 px in under a rule, each part a rounded surface card.
  A call waiting for approval keeps its card.
- **1.7** Tool glyph and letter: once a call succeeded its glyph is the tool's own (`.glyph`),
  else for `ChatToolKind::Other` a letter in a rounded outline box: the first
  letter or digit of `source`, else of `name`; else the kind's still glyph, the first frame of
  its animated glyph ([RC-GLYPH-3.5](GLYPHS.md)): the book for `Read`, the document for `Edit`,
  the terminal, magnifier, globe and, for `Other`, the wrench.

## RC-CHAT-TOOL-CALL-2 Body

- **2.1** Arguments and result: each when given, under a title (small, strong, muted) with its
  copy button at the end, then the value in a monospace box (border, small radius, canvas, 6 by
  8 px of padding) scrolling both ways up to 240 px high, as tall as its text until then wherever
  the card stands; the box is a group named by the title. A thin bar shows while there is more to
  scroll to, also away from the pointer. The text of a call with an approval, asked for or decided,
  wraps to the box, so what the reader allows is never cut at its side. While the call waits for the
  reader's decision its boxes are as tall as their text and do not scroll, so nothing of what the
  reader allows is out of view in them.
  JSON text of an object or array is re-indented by two spaces from its own tokens, so every
  number, string and repeated key keeps its text; any other text, malformed JSON included, shows
  as given.
- **2.2** Copying: the copy buttons are named "Copy arguments" and "Copy result" and copy the text
  shown.
- **2.3** Custom body: `.body(|ui| …)` replaces the arguments and result.
- **2.4** No details: without a custom body, arguments or result, the body reads "No details".
- **2.5** Error: a failed call's `error` shows first in the body in the danger color after an
  exclamation glyph, so collapsing the card hides it.

## RC-CHAT-TOOL-CALL-3 Expansion

- **3.1** Pressing the trigger toggles the body. The card follows its status, open while it asks
  for approval and closed otherwise, until the reader toggles it; from then on the reader's choice
  holds. `.default_expanded(b)` sets the state at first instead. `.expanded(&mut Option<bool>)`
  holds the choice with the caller. Choices belong to the call's `id`.

## RC-CHAT-TOOL-CALL-4 Approval

- **4.1** Request: while the call asks (`ApprovalRequested` without a decision), after the body
  and under a rule, 8 by 10 px in, a group named by the prompt (`Allow “Set oven temperature”?`)
  holds the prompt in medium weight and a row of small buttons 8 px apart, each only when the host
  offers it: Approve (primary, `.approvable`), Deny (`.deniable`) and Always allow
  (`.always_allowable`, "Always allow in this conversation" with `scope_label`). Approve and Always
  allow are reported in the response.
- **4.2** Deny with a reason: Deny replaces the buttons with a reason field ("Reason (optional)"),
  which takes focus, Send and Cancel. Send, or Enter in the field, reports the denial with the
  trimmed reason, or none when blank, and moves focus to Deny; Cancel closes the form without
  denying and moves focus to Deny. The form closes when the approval stops waiting.
- **4.3** Keys: while the approval waits and focus is in the card, Ctrl+Enter or Command+Enter approves,
  or sends the denial while the form is open, and Escape moves focus to Deny, or cancels the form;
  on Deny itself Escape goes on to what is around the card. A held key decides once.
  The card takes these keys before the focused control. Approve shows and publishes the platform's own (`Ctrl+Enter`,
  with `⌘` on a Mac) and Deny
  `Escape` as keyboard shortcuts.
- **4.4** Decision: once `approval.decision` is set the prompt leaves, and a status (small, medium
  weight; success for approved and always, danger for denied) reads "Approved", "Denied",
  "Denied: <reason>" or "Always allowed"; the group is named by it.
- **4.5** Focus across changes: when the approval resolves while focus is inside it, its buttons
  stay, disabled but focusable and the pressed one still focused, until focus leaves the approval.
- **4.6** One decision a press (not in ui-components): for 0.7 seconds after the reader decided one call, the buttons of every
  other are disabled and Ctrl+Enter decides none, so a double click on Approve does not approve
  the call that takes its place, which the reader has not seen.
