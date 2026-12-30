# Chat Activity

Reference: ui-components `specs/CHAT.md` (Chat Activity, UIC-CHAT-7 to UIC-CHAT-10),
`labs/reference/chat.css`, `labs/reference/trace.css`.

The activity parts show what an assistant does while it answers, as parts of a reply in a chat
transcript. `ChatReasoning` is the assistant's reasoning: open while it streams in, collapsed to how
long it took once complete. `ChatSteps` folds the consecutive reasoning and tool calls of one reply
into one group: open while the run goes on, collapsed once it ends to one line summing up what it
did ("Edited files, ran a command"). `ChatPlan` is an ordered list of steps that each say where they
stand. `ChatStatusLine` is one live line saying what the assistant does now. `ChatCompaction` marks where
the conversation was condensed. Reasoning and groups of
steps are trace steps ([TRACE.md](TRACE.md)): a muted line with a chevron after it and a panel
ruled at its start.

Not ported: forced colors (egui does not report them), wrapping of a long trigger label (it is cut
with an ellipsis), Markdown reasoning at the small size (it draws at the body size, muted),
Markdown's streaming mode, hook classes and caller attributes.

## RC-CHAT-ACTIVITY-1 Reasoning

- **1.1** Disclosure: a trace step whose trigger button holds the label and, after it, the chevron
  (right while collapsed, down while open), at the small text size; the trigger reports
  `expanded`. The panel is a group (`Role::Group`) named by the label, holding the text.
- **1.2** Streaming (`ReasoningStatus::Streaming`, the default): open, labelled by `title`, else
  "Thinking…", the label shimmering (a brighter band of the text color sweeping across the muted
  label every two loop durations); the panel is busy. With `.expands_automatically(false)` it
  stays closed until the reader opens it. `.show_spinner(true)` adds the busy indicator after the
  label.
- **1.3** Complete: collapsed and labelled by how long it took, `duration_ms` in whole seconds,
  rounded: "Thought for 4 s", "Thought for 1 min 5 s"; without a duration, or under half a
  second, "Thought for a moment".
- **1.4** Format: Markdown by default ([MARKDOWN.md](MARKDOWN.md)) in muted text;
  `ReasoningFormat::Plain` shows the text as written.
- **1.5** Reader's choice: pressing the trigger opens or closes it, and that choice wins over the
  status from then on. `.default_expanded(b)` starts it open or closed as if the reader had
  chosen. `.expanded(&mut Option<bool>)` holds the choice with the caller: `None` follows the
  status, the reader's presses write it, and the response reports each press (`toggled`). While
  focus is inside the panel, it does not collapse on its own.

## RC-CHAT-ACTIVITY-2 Steps

- **2.1** Group: a trace step like reasoning whose line starts with the still glyph of its first
  action's kind, the first frame of its animated glyph ([RC-GLYPH-3.5](GLYPHS.md): read a book,
  edit a document, command a terminal, search a magnifier, fetch a globe, other a wrench), and whose
  panel holds the steps, 2 px apart.
- **2.2** Running (`.running(true)`): open, labelled by `title`, else "Working…", shimmering,
  with the spinner after the label: `.running_kind(kind)` (the latest running call's kind) shows
  that kind's animated glyph in its place ([RC-GLYPH-3.4](GLYPHS.md)), unless
  `.animates_glyph(false)` or motion is reduced.
  `.expands_automatically(false)` keeps it closed.
- **2.3** End of the run: collapsed and labelled by its `actions`, each kind's phrase in the
  singular for one call and the plural for more ("read a file", "read files", "edited a file",
  "ran a command", "ran a search", "fetched a page", "used a tool"), then the calls that did not
  succeed, `.undone_count(n)` ("1 step not done", "2 steps not done"), joined by commas with the
  first letter in upper case. An action with the count 0 has no phrase, though the first one's
  glyph still leads the line. Without any phrase, by how long the run took ("Worked for 12 s",
  "Worked for a moment").
- **2.4** Reader's choice: as for reasoning (1.5).
- **2.6** Labels and lead glyph (`completeLabel`, `glyphKind`): `.complete_label(label)` labels
  the run once it ended, in place of its actions' summary. `.glyph_kind(kind)` leads the line with
  that kind's glyph in place of the first action's: while the run goes on, its animated glyph
  ([RC-GLYPH-3.4](GLYPHS.md)) with no busy indicator after the label, and once it ended its still
  glyph. Where the glyph cannot move (`.animates_glyph(false)`, reduced motion) the still
  glyph leads and the busy indicator stays after the label (2.2).

## RC-CHAT-ACTIVITY-3 Plan

- **3.1** Parts: a card (10 px by 12 px padding, border, large radius, canvas background) holding
  a header with the `title` in strong text and the progress in small muted text at the end, then
  the steps 4 px apart. The steps form a list (`Role::List`) named by the title, else "Plan", and
  described by the progress.
- **3.2** Step status: each step is a list item with a 16 px glyph 8 px before its label: pending
  an ellipsis circle, done a check circle in the success color, failed an exclamation circle in the
  danger color, skipped a minus circle; a step in progress shows the spinner in the accent color,
  its label in medium weight, and is the current step (`aria-current="step"`). Pending and skipped
  labels are muted, skipped struck through. Each item is named by its label and status words
  ("Pack the bags, In progress").
- **3.3** Progress: "2 of 5 done".
- **3.4** Announcements: the steps whose status changed are announced politely ("Book the hotel:
  done, Pack the bags: in progress"), at most once every two seconds: changes that arrive sooner
  are announced together once the interval ends, each with its latest status. The statuses of the
  first frame, and steps added as pending, are not announced.

## RC-CHAT-ACTIVITY-4 Status line

- **4.1** Line: while running (the default) a muted small line: the indicator, then 8 px on, the
  `text` cut to one line and shimmering ("Thinking…" without a text). `StatusLineIcon::Auto` (the
  default) shows no indicator while thinking and the spinner while writing; `Spinner` shows the
  spinner in both; `Glyph(g)` shows the caller's glyph, pulsing (opacity to 0.55 and scale to 0.85
  and back each loop duration); `Hidden` none. With `StatusLineActivity::Writing` the indicator
  shows alone. Once `.running(false)` it draws nothing.
- **4.2** Announcements: the text is announced politely when the line appears and whenever it
  changes, at most once every two seconds; only the latest waiting text is announced. While
  writing, nothing is announced.

## RC-CHAT-ACTIVITY-5 Compaction

ui-components: UIC-CHAT-47.

- **5.1** `ChatCompaction::new(status)` marks the place where the conversation so far was condensed,
  because it had outgrown what the model reads at once: a line across the chat, as a date separator
  draws it (RC-CHAT-TRANSCRIPT-5.2), around an icon and extra-small muted words in medium weight, cut
  with an ellipsis where they do not fit. `Running` shows the busy indicator and "Compacting the
  conversation…", shimmering; `Complete` the compaction glyph (three lines of text between two
  turning arrows, `Glyph::Compaction`) and "Conversation compacted", followed by
  the tokens before and after when `.tokens(before, after)` gives both, such as "182k to 24k tokens";
  `Stopped` and `Failed` say so with their own icon, a stop and a warning.
  `CompactionStatus::glyph` names each status's icon.
- **5.2** It is a polite status named by its words, busy while it runs. Reduced motion stills the
  shimmer.
