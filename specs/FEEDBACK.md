# Inline error, banner, save status, empty state, copy button

Strings are English: "Retry", "Dismiss", "Copy", "Copied" and the save phases.

Not ported: a banner leaving with an animation (UIC-BANNER-3.2); it goes at once when the caller
stops drawing it.

## RC-INLINE-ERROR-1 Inline error

- **1.1** The message follows a 16 px glyph (`--ref-icon-size-lg`, 6 px before the text) and is the
  only live region: an assertive alert for danger, named by its text. Retry and suggested actions
  flow after the last word as links and wrap with the text.
- **1.2** The glyph is the tone's: `ExclamationCircle` for danger, `WarningTriangle` for warning,
  `CheckCircle` for success; it is decorative.
- **1.3** `retry` draws a "Retry" link reported by `FeedbackResponse::retry`; `retry_with` sets its
  label, glyph, pending and disabled state.
- **1.4** A pending link draws the spinner and refuses activation; a disabled one does nothing.
- **1.6** `action` adds links after Retry, in order, each reported by its id in
  `FeedbackResponse::action`.
- **1.7** Its lines are `line-height: 1.5` of the body size (RC-THEME-3.2).
- **1.8** It is announced once, when it appears or its words change, whatever comes and goes around
  it. Errors of the same words in one place are told apart by their order, or by `id_salt`.

## RC-INLINE-ERROR-2 Tones and pending checks

- **2.1** The message is in the tone's color; warning and success messages are polite statuses.
- **2.2** `pending` replaces the glyph with the spinner, draws the message muted and makes it a
  polite status whatever its tone.

## RC-BANNER-1 Banner

- **1.1** A strong title over a description, then actions (small secondary buttons) and a dismiss
  button, centred on a row with 8/12 px padding, a border and the default radius on the surface.
  An empty title or description draws nothing.
- **1.2** A non-neutral tone washes the fill (`--ref-tint-subtle`) and border (`--ref-tint-border`)
  with its fill color and draws its glyph (info, success, warning, error) in the tone color;
  neutral draws none. `glyph` replaces it and `without_glyph` draws none.
- **1.3** `dismissible` draws a small ghost `XMark` button named "Dismiss" (or `dismiss_label`),
  reported by `FeedbackResponse::dismissed`; removing the banner is the caller's choice.
- **1.4** `inline` drops the chrome: glyph, title and description flow as one line, 4 px apart.
- **1.5** A banner that appears fades in from 4 px above over `--ref-duration`, easing out
  (`ref-banner-enter`, [MOTION](MOTION.md)).
- **1.6** Its title and description lines are `line-height: 1.4` of the md size (`.ui-banner`);
  an inline banner's are the document's 1.5.
- **1.7** The shadcn flavor draws `labs/shadcn/banner.css`: one raised card with the border for every
  tone, 8/10 px padding and 20 px lines, its glyph in the text color beside the first line, a medium
  title and a muted description; only danger colors its glyph, title and description. The title of
  an inline banner is medium there too; the rest of it is as in the reference look.

## RC-BANNER-2 Announcements

- **2.1** The title and description are the live region, named by both: an assertive alert for a
  danger banner, a polite status otherwise. Actions and dismiss sit outside it.
- **2.2** It is announced once, whole, when it appears or its words change, whatever comes and goes
  around it. So are a save status and a loading empty state.

## RC-BANNER-3 States

- **3.1** `pending` replaces the glyph with the spinner and marks the banner busy.

## RC-SAVE-STATUS-1 Save status

- **1.1** Phases `Idle` (nothing), `Dirty` "Unsaved changes", `Saving` "Saving…", `Saved` "Saved"
  with a success check, `Error` "Not saved" in danger with `ExclamationCircle`, `Offline`
  "Offline" with `SignalSlash`, in small muted text with a 14 px glyph 4 px before it. `label`
  replaces a phase's text.
- **1.2** The glyph and label sit in a polite status present in every phase.
- **1.3** With `retry(true)`, the error phase draws an extra-small "Retry" link 8 px after the
  status, outside it, reported by `FeedbackResponse::retry`.
- **1.4** With `hide_saved_after(seconds)`, the saved label fades over `--ref-duration-slow` once
  that long has passed since the phase became saved, then leaves; another phase restarts the
  count.
- **1.5** Each new phase fades in over `--ref-duration`, easing out (`ref-fade`,
  [MOTION](MOTION.md)).

## RC-EMPTY-STATE-1 Empty state

- **1.1** A title heading (level `heading_level`, else one below the enclosing section's, else 3)
  over a muted italic description, in the body size, both on `line-height: 1.5` lines.
- **1.2** Variants `Empty` (the default), `Loading` and `Error`.
- **1.3** `Md` (the default) is centred with 24/16 px padding and a 32 px illustration; `Sm` is
  start-aligned with 4 px vertical padding and a 20 px illustration.
- **1.4** `Loading` draws the spinner in place of the illustration and makes the notice a polite
  status named by its text.
- **1.5** `Empty` and `Error` notices have no role or live region and take no focus.

## RC-EMPTY-STATE-2 Illustration and actions

- **2.1** `glyph` draws a decorative muted illustration 4 px over the title, which is italic like
  the description.
- **2.2** Actions follow the description 8 px apart, centred in `Md` and at the start in `Sm`.

## RC-COPY-BUTTON-1 Copy button

- **1.1** A ghost icon button (`DocumentDuplicate`) that copies its value, whitespace included,
  through egui's clipboard and reports it in `CopyResponse::copied`; for two seconds afterwards
  it draws `Check` in the success color and a polite status reads "Copied".
- **1.2** There is no failed outcome: egui's clipboard never refuses a text.
- **1.3** Named by `label`, "Copy" by default.
- **1.4** `variant`, `size` and `enabled` pass to the button.
- **1.5** The value may be borrowed and is read only on a press. The "Copied" state belongs to the
  button's place in its parent, so buttons sharing a name keep their own; `id_salt` keys it
  instead, for a button that moves between frames.
