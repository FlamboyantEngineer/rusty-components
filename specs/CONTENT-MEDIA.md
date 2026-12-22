# Image, text match

## RC-IMAGE-1 Contract

- **1.2** An image is an `Image` named by `alt`; an empty `alt` makes it decorative, with no node.
- **1.3** `ImageResponse::status` is `Loading` until the picture loads (`Loaded`) or every source
  fails (`Error`); `status_changed` is set on the first frame and on each change. A blank source
  without a backup is an error at once.
- **1.4** While loading, `placeholder` text draws muted in the middle of the box.
- **1.5** `size` reserves the box before the picture loads, scaled down to the available width;
  without it the placeholder and fallback take the width and 48 px. A loaded picture without a
  size draws at its own size, scaled down to the width, with the small radius.
- **1.6** A loaded picture fades in once over `--ref-duration`
  ([MOTION](MOTION.md)); scrolled out and back it is there at once.
- **1.7** A picture is asked for once its box comes within a view's height of the visible area
  (`loading="lazy"`); until then it is `Loading` and nothing is fetched. Once asked for, it stays.

## RC-IMAGE-2 Requests

- **2.2** A change of source or backup starts a new request.
- **2.3** When the source fails or is blank, `fallback_source` is requested once in the same
  frame; when it fails too the image is an error and nothing is requested again until the
  request changes or the reader retries.
- **2.4** An error draws a dashed box holding the muted `fallback` text, named by `alt`.
- **2.5** With `show_retry`, an error offers "Reload image", 6 px below, which forgets the
  pictures and requests the source again.

Pictures load through the egui image loaders the host installed (`egui_extras` or its own).

## RC-TEXT-MATCH-1 Matching

- **1.1** `normalize_match_text` lower-cases, composes letters with their marks (NFC), folds a
  final sigma and turns `/`, `_` and `-` into spaces; `split_match_terms` splits a query into its
  distinct normalized terms.
- **1.2** `find_term_ranges` finds each term left to right, advancing past each hit, and returns
  byte ranges into the original text, sorted, with overlapping or touching hits merged under the
  first one's term. A hit covers whole letters with their marks; one that would end inside a
  letter's marks does not count. No terms give no ranges. `text_matches_terms` is true when every
  term occurs; no terms match everything and an empty term nothing.
- **1.3** With `match_words`, a term matches only where a word starts, and a term shorter than
  three characters must also end the word.
- **1.4** With `ignore_accents`, accented letters match their base letters and `ı` matches `i`.
- **1.5** At most 64 distinct terms are searched; a term that folds like an earlier one is
  searched once under the earlier index.

## RC-TEXT-MATCH-2 Highlighting

- **2.1** `TextMatch` draws its text with each hit on a mark: the selection for the first term,
  then success and warning-fill washes.
- **2.2** Without a query, or without a hit, it draws the plain text.
- **2.3** `with_text_match` publishes a query to every `TextMatch` inside it, restoring the outer
  one after; `TextMatch::query` gives one label its own. Hosts filter with
  `TextMatchQuery::matches`, the same rule.
- **2.4** The marks only split the text: the label reads the whole text.
