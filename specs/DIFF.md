# Diff

Reference: ui-components `specs/DIFF.md`, `src/utils/diff.ts`.

The text diff, and the comparison widgets after it, build on one diff: Myers' algorithm with
bisection, a shared work allowance and the reference's prefix and suffix trimming, ported line
for line so both libraries answer the same hunks.

## RC-DIFF-1 Line diff

- **1.1** `diff_lines(old, new)` answers equal, deleted and inserted hunks in order, each with
  its lines (without their breaks) and its first 1-based line number in the old and the new
  text; the hunks rebuild both texts.
- **1.2** `split_lines` splits at `\n`, `\r\n` and `\r`; a final break ends the last line rather
  than starting an empty one.
- **1.3** Past its work allowance the search stops refining and answers a correct, coarser diff.

## RC-DIFF-2 Word diff

- **2.1** `diff_words(old, new)` diffs runs of letters, digits, marks and `_` (`split_words`),
  and single other characters, answering equal, deleted and inserted runs of text.
- **2.2** `diff_words_with` shares one `DiffWork` allowance across many diffs.
- **2.3** A run of only spaces between two changes folds into them, so a changed phrase reads as
  one change.

## RC-DIFF-3 Sequence diff

- **3.1** `diff_sequences(old, new)` diffs any two slices of comparable items, answering runs of
  equal, deleted and inserted items by index.
