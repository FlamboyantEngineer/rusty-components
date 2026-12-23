# Text Diff

Reference: ui-components `specs/TEXT-DIFF.md`, `labs/reference/text-diff.css`.

Not ported: chunked drawing of long diffs (rows outside the view are skipped while drawing, so a
long diff stays cheap, and their nodes are left out of the accessibility tree), the split panes'
own vertical scrollers (both panes share one vertical scroller, so their rows stay level by
construction), `dir="auto"` per line, caller attributes and hook classes. Word marks have no
rounded corners.

## RC-TEXT-DIFF-1 Lines

- **1.1** `TextDiff::new(old, new).show(ui)` compares the texts with `diff_lines` (RC-DIFF-1)
  and draws each line as a row tinted by its change: added lines with the success tone, removed
  lines with the danger tone. A change is a run of removed lines then added lines between
  unchanged runs; each line knows its old and new 1-based numbers.
- **1.2** Within a change the n-th removed line pairs with the n-th added line; a pair whose word
  diff (RC-DIFF-2) shares a word marks its changed runs with the tone's strong tint. Word diffs
  share a 100,000-byte budget per comparison.
- **1.3** `TextDiffLayout::Unified` (the default) draws one pane: old number, new number, marker
  (`+`, `−`), text; each change lists its removed lines before its added ones.
- **1.4** `TextDiffLayout::Split` draws the old pane beside the new one, each with one number
  column; a change's lines sit side by side, the shorter side filled with hatched filler rows.
- **1.5** The panes scroll vertically together, at most `max_height` (360) tall, and each
  scrolls sideways on its own: the arrows, Home and End while it has focus, Shift and the wheel
  over it.
- **1.6** An unchanged run keeps `context` (3) lines beside each change it touches and folds the
  rest into a row whose "Show N more lines" button (in the new pane when split) shows the whole
  run and focuses its first line; Tab also reaches the next one above and below the view, which
  then scrolls to it. The text's start and end keep no context; a run no longer than
  its context, and texts without a change, stay whole. Opened folds close when either text
  changes.
- **1.7** `.line_widget(&mut draw)` calls `draw(ui, line)` under each drawn line; what it draws
  sits in a surface band between borders, and drawing nothing leaves no band. In the split
  layout a line's widget draws in the new pane when the line has a new number, else in the old
  one. A widget's ids derive from its line's `id`, which names the line within the pair of texts.

## RC-TEXT-DIFF-2 Summary and navigation

- **2.1** A header shows `+n` (success) and `−n` (danger) and reads "n lines added, n lines
  removed".
- **2.2** "Previous change" and "Next change" icon buttons move between changes: Next goes to the
  first change before any move; each disables (staying focusable) at its end and with no change.
  Moving tints the change's rows with the selected color, reports it in `current` and focuses its
  first added line (in the new pane), else its first removed line, scrolling it into view. The
  current change resets when either text changes.
- **2.3** While focus is inside the diff, outside its line widgets and text inputs, `n` and `p`
  (with or without Shift) move as the buttons do; presses with Alt, Control or Command are left
  alone.

## RC-TEXT-DIFF-3 Accessibility

- **3.1** Each line is a row node named by its change and the numbers its pane draws ("Added, new
  line 12"; "Unchanged, old line 3, new line 5"), its value the line's text. Rows take focus only
  from the navigation and the fold buttons; filler rows have no node.
- **3.2** The diff is a group named by `.label`. Each pane is a focusable group named "Lines" in
  the unified layout and "Before" and "After" in the split one, which Up, Down, Page Up and Page
  Down scroll; its focus ring is inset.

## RC-TEXT-DIFF-4 Inline diff values

- **4.1** `split_text_diff(before, after)` splits two values around their one contiguous change
  by code points: the longest common prefix, then the longest common suffix not overlapping it.
- **4.2** `inline_text_diff_excerpt(before, after, context, run)` builds segments for that
  change with at most `context` code points of unchanged text a side and `run` of each changed
  run, cuts marked with `…`, empty segments left out.
- **4.3** `inline_word_diff(before, after)` builds a segment for every hunk of the word diff.

## RC-TEXT-DIFF-5 Inline Text Diff

- **5.1** `InlineTextDiff::new(&segments).show(ui)` draws the segments as wrapping text: removed
  runs in the danger tone, struck through, added runs in the success tone, each over its tone's
  subtle tint. It reads the changes in words ("[deleted: …]", "[inserted: …]").
- **5.2** `.view(InlineTextDiffView::Final)` draws only the final text: `.final_text`, else the
  unchanged and added segments.
