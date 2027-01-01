# Chat Parts

Reference: ui-components `specs/CHAT.md` (Chat Parts, UIC-CHAT-25 to UIC-CHAT-30),
`labs/reference/chat.css`.

`ChatParts` draws the content of one message: its ordered parts (`ChatPart`), each by the widget
for its kind. Text renders as Markdown or plain text with citations, code blocks and pills,
reasoning as `ChatReasoning`, tool calls as `ChatToolCall` rows, plans, sources, files, code and
diffs through their own widgets, and custom parts through the host's drawing. Consecutive reasoning
and tool calls fold into a `ChatSteps` group. The widget holds no conversation state: the host owns
the parts and records the reader's approvals, retries and applied code, which the response
reports by message and part id.

Not ported: Markdown's streaming mode (a streaming text part is busy and draws its text as it
stands), DOM ids, hook classes and caller attributes.

## RC-CHAT-PARTS-1 Parts

- **1.1** Order: the parts draw in order, 8 px apart, each keyed by its kind and id, or its kind and
  position without an id, so a part keeps its state while parts stream in after it. The parts of
  each message id keep apart, so the messages of a host's own transcript share no link, button or
  state.
- **1.2** Updates: a text part with `update` is the assistant's word on its work between its steps,
  not its answer. It draws as any text; with `.updates(false)` it does not draw, the reasoning and
  tool calls around it fold into one group (RC-CHAT-PARTS-5.1), and every other part keeps its
  state. (ui-components' chat has no such parts.)

## RC-CHAT-PARTS-2 Text

- **2.1** Format: a text part renders as Markdown unless its `format`, else the widget's
  `.text_format`, is plain. Plain text keeps its line breaks at 1.5 line height and is a label
  named by its text, as wide as its longest line, so a bubble closes around it. A streaming text
  part is busy.
- **2.2** Code and citations: Markdown draws fenced and indented code as a `CodeBlock`, highlighted
  by its fence language, a plain-text fence wrapping its lines; with `.apply_code`, each block shows
  Apply, which reports the block's value with a code part made from the fence. Every code block of
  the parts, fenced or a code part, draws as a rounded card on one surface: no border or rule under
  its header, radius `radius_xl`, its language in the text's color, font and strong weight
  (`.ui-chat-parts .ui-code-block`). `[n]` markers become
  citations of the message's sources, taken in order across its sources parts
  (RC-CHAT-SOURCES-3).
- **2.3** Tokens: each of a text part's `tokens` (byte ranges of its text) shows its trigger and
  label as a pill in place of the text it covers, in both formats: a mention tinted from the
  accent in medium weight, a command tinted from category 2 in the monospace face (padding 0 4px,
  small radius). Tokens outside the text, off character boundaries or overlapping an earlier token
  are ignored. In Markdown the pill takes the place of the token wherever Markdown reads it as text;
  in code it shows as its text, and in an address, a title or an image's text it stays as written.
  The text's own interlinear annotation characters (U+FFF9 to U+FFFB), written as is or as
  character codes, stay text in prose, code and links alike (as UIC-CHAT-26.4): a token's marker
  carries a key that follows no annotation anchor in the text, so no text can spell a token.
- **2.4** Record references: with `.references(resolve)` (`getReference`), a token of kind
  `Reference` draws as a record chip (RC-MESSAGE-REFERENCE-1) in both formats, tinted as a pill,
  with what `resolve` returns for its id and label: its label override, name, icon, label link,
  icon links and description; without `resolve`, or when it returns nothing, it draws as a pill of
  its label. Inside a Markdown link the chip drops its label link and icon links, so no link nests
  in another.
- **2.5** Math: with the `math` feature, Markdown text reads `$…$` as inline math and `$$…$$` as
  display math between its tokens, by the comments' rules (RC-COMMENT-THREAD-3.7), and draws them
  as RC-MARKDOWN-2.16 says; math in code shows as written. Inline math ends with its block, and a
  price or currency sign opens none, by the comments' rules. Math is on by default; `.math(false)`
  (also on `Chat`) keeps the dollars as text, plain text never reads math, and the composer is
  unchanged. `.math_renderer` (also on `Chat`) typesets with the host's renderer.
- **2.6** Images: a Markdown image in text, reasoning or a question loads from its address once it
  comes near the view (RC-IMAGE-1.7). `.images(MarkupImagePolicy::Link)` (also on
  `ChatReasoning` and `ChatQuestion`, and `message_images` on `Chat`) loads none: each is a link to
  its address, for writers the reader does not trust. (ui-components' chat has no such option.)
- **2.7** Links: a link the reader follows in text (a link of a record reference in either format
  and a citation's source included), reasoning or a question is reported in
  `clicked_link` (also on `ChatReasoning`, `ChatQuestion` and `Chat`), as in RC-MARKDOWN-2.3, so a
  host can follow an address of its own, such as `#record`, which outside a web page opens
  nothing.
- **2.8** `link_schemes` (also on `Chat`) keeps the links of the host's own schemes in text, reasoning
  and questions, which are only reported in `clicked_link` (RC-LINK-3.1).
- **2.9** `web_links(true)` (also on `Chat`) makes web addresses written as plain text links: in
  Markdown text, reasoning and questions as RC-MARKDOWN-2.22 says, and in plain text, which has no
  code or math to leave out, chips with a globe that open them. Off by default.
- **2.10** `line_breaks(true)` draws every line break of Markdown text parts as one
  (RC-MARKDOWN-2.24). `Chat::written_line_breaks` turns it on for people's messages.

## RC-CHAT-PARTS-3 Agent parts

- **3.1** Tool calls: a tool-call part renders as a `ChatToolCall` row, in a group of steps unless
  `ToolGrouping::Standalone`. Its details are open by the reader's choice, else its
  `default_expanded`, else while its approval is requested. Approve, Deny and Always allow show
  only with `.approvable`, `.deniable` and `.always_allowable`, and report the message and call
  ids (`approved`, `denied` with the reason, `always_allowed`).
- **3.2** Renderers: `.tool_renderer(name, replaces, render)` draws the calls of tool `name` in
  place of the card's body (`ToolReplaces::Body`, the card keeping its title, status, error and
  approval) or of the whole card (`ToolReplaces::Card`); the drawing may answer a decision, which
  reports as the card's would.
- **3.3** Glyphs: `.tool_glyph(name, glyph)` gives the calls of tool `name` that glyph once they
  succeed.
- **3.4** Reasoning: a reasoning part renders as `ChatReasoning`, opening on its own while it
  streams unless `.expands_activity(false)`.
- **3.5** Questions: a question part renders as a `ChatQuestion` card; with
  `.answers_questions(true)` Submit reports the message and part ids with the answers
  (`answered`), with `.dismisses_questions(true)` Dismiss reports them (`dismissed_question`),
  `.question_request(part_id, request)` passes on how the host handles them, and
  `.question_answered_mark` marks answered tabs.
- **3.6** Compaction: a compaction part (`ChatCompactionPart`) renders as `ChatCompaction`
  (RC-CHAT-ACTIVITY-5) where the conversation was condensed. It ends a run of steps, and a standard
  chat leaves it out with the assistant's other work (RC-CHAT-1.6), as ui-components' does
  (UIC-CHAT-47.3).

## RC-CHAT-PARTS-4 Other parts

- **4.1** Plan: a plan part renders as `ChatPlan`.
- **4.2** Sources: a sources part renders as `ChatSources`, collapsed until the reader opens it,
  numbered on from the sources of earlier parts; one with an `id` keeps the reader's choice by it.
- **4.3** Files: a files part renders as an `AttachmentList`; with `.retries_attachments(true)` a
  failed upload offers Retry, reported by attachment id.
- **4.4** Code: a code part renders as a `CodeBlock` with its language, title and variant; with
  `.apply_code`, Apply reports its value and the part.
- **4.5** Diff: a diff part shows its title (small, muted, monospace), 4 px above a `TextDiff` of its
  texts named by that title.
- **4.6** Custom: a custom part draws what `.render_part` draws, and nothing without it.

## RC-CHAT-PARTS-5 Steps

- **5.1** Grouping: a run of consecutive reasoning and tool-call parts folds into one `ChatSteps`
  group, keyed by its first step's id, when it holds a tool call, even a single one. A run of
  reasoning alone stays ungrouped; a standalone call or any other part ends the run.
- **5.2** Running and summary: a group runs (open, "Working…") while the message streams and the
  group ends the message or a step in it is still at work (reasoning streaming, a call pending or
  running), and in a message that no longer streams while a call in it runs (a reply the reader
  steered, [RC-CHAT-CONTROLLER-1.9](CHAT-CONTROLLER.md)); otherwise it collapses, summed up by how many calls of each kind succeeded and how
  many calls did not: refused, failed, cancelled or left waiting. While its
  latest step is reasoning that streams, it is labelled by that reasoning's title. While a call
  in it runs, its busy indicator is the latest running call's animated glyph
  ([RC-GLYPH-3.4](GLYPHS.md)), as on the call itself; `.animated_tool_glyphs(false)` (also on
  `Chat`) keeps the spinner on groups and calls.
- **5.3** Approvals: when a call in a group starts waiting for approval, or already waits as the
  parts first draw, the group opens as if the reader had opened it, reporting the change; the
  reader can close it again. A failed call opens nothing.

- **5.4** Host labels (`toolGroupLabels`): `.tool_group_labels(&labels)` (also on `Chat`) is
  called for every group with a `ChatToolGroup`: its `kinds` (each once, in the order they first
  appear), its `statuses` (each call's, in order) and whether it is `running` (5.2). What it
  returns labels the group: `running` while it runs, in place of "Working…" and its reasoning's
  title; `complete` once it ended, in place of the summary; and `glyph_kind`, the kind whose glyph
  leads it, animated while it runs and still once it ended (RC-CHAT-ACTIVITY-2.6). `glyph_kind`
  defaults to the group's kind when all its calls are of one kind, so a group that only searches
  shows "Inspecting…" led by the animated search glyph, then "Inspected" led by the still
  magnifying glass. `None`, or a label left out, keeps the default, so a mixed group the host does
  not recognize keeps "Working…" and its summary. The group stays one expandable parent between
  the text around it.

## RC-CHAT-PARTS-6 Expansion

- **6.1** Reader's choices: the reader's open and closed choices are kept by part id and by group
  id (`ChatPartsExpansion`), in egui memory by message id, or with the caller through
  `.expansion(&mut store)` so they outlive the widget, as in a windowed transcript;
  `expansion_changed` reports each change.
