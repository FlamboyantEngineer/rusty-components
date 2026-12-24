# Diff

Reference: ui-components `specs/DIFF.md`, `src/utils/diff.ts`.

The text diff, and the comparison widgets after it, build on one diff: Myers' algorithm with
bisection, a shared work allowance and the reference's prefix and suffix trimming, ported line
for line so both libraries answer the same hunks.

## RC-DIFF-1 Line diff

- **1.1** `diff_lines(old, new)` answers equal, deleted and inserted hunks in order, each with
  its lines (without their breaks) and its first 1-based line number in the old and the new
  text; the hunks rebuild both texts.
- **1.2** Lines end at `\n`, `\r\n` and `\r`; a final break ends the last line rather
  than starting an empty one.
- **1.3** Past its work allowance the search stops refining and answers a correct, coarser diff.

## RC-DIFF-2 Word diff

- **2.1** `diff_words(old, new)` diffs runs of letters, digits, marks and `_`,
  runs of spaces and single other characters, answering equal, deleted and inserted runs of text.
- **2.2** A comparison that diffs the words of many lines or blocks shares one work allowance
  among them; once it is spent, the changed middle of each diff left is one deletion and one
  insertion.
- **2.3** A run of only spaces between two changes folds into them, so a changed phrase reads as
  one change.

## RC-DIFF-3 Sequence diff

- **3.1** `diff_sequences(old, new)` diffs any two slices of comparable items, answering runs of
  equal, deleted and inserted items by index.

## RC-DIFF-4 Three-way merge

- **4.1** `merge_three_way(base, ours, theirs)` compares each side with the base through the
  sequence diff of their lines and answers `MergeChunk`s in reading order, each with its `kind`
  and the base, our and their lines of one run of the base: `Unchanged` where neither side
  changed it, `Ours` or `Theirs` where only that side did, `Both` where both made the same change.
  The chunks' lines joined give each text back; two `Unchanged` chunks never follow each other and
  three empty texts give no chunk.
- **4.2** Changes of the two sides join one `Conflict` chunk when their base runs overlap, or
  touch while one of them only inserts lines; a chain of such changes joins one chunk. Changes of
  neighbouring lines that both replace lines stay separate clean chunks.
