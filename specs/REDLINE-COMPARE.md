# Redline Compare

Reference: ui-components `specs/REDLINE-COMPARE.md`, `labs/reference/redline-compare.css`.

Not ported: chunks standing in as their text (rows out of view of a comparison of more than 100
rows are skipped by last frame's height instead, but for those 2.5 names, their nodes left out of
the accessibility tree), document equality by fields (a comparison is kept while the hash of both block lists is
unchanged), compare-owned default decisions (the caller owns them through `.decisions`), the
marker's description of the decision buttons, caller attributes and hook classes. Text offsets
are bytes, not UTF-16 units, and similarity counts bytes.

## RC-REDLINE-COMPARE-1 Alignment

- **1.1** `compare_blocks(old, new)` takes two lists of `DocumentBlock` (a `kind` among
  paragraph, heading, list item, quote and code, an optional `level`, the `text`, inline `marks`
  and an optional `id`, numeric or text, unique within its document) and answers
  `BlockComparison { rows, counts }`: `ComparedBlockRow`s in reading order, each with a unique
  opaque `key`, its `change`, the blocks it holds, their indices and the flags below. Blocks match
  by id, or by equal text without one, on the longest common run of matches (RC-DIFF-3); a match
  is one row, `Unchanged`, or `Changed` with the word diff of the texts in `words` (RC-DIFF-2)
  when they differ. Numeric and text ids are distinct.
- **1.2** Between two matches, blocks without ids on each side whose texts share at least half
  their bytes pair in order into one `Changed` row, each deleted block with the likeliest
  similar inserted block after the last pair; blocks with ids never pair. The rest are `Added`
  or `Removed`, the removed and then the added ones before each pair coming first. Pairing is
  bounded as ui-components' is: each deleted block weighs only the 16 inserted blocks after the
  last pair and those sharing one of its words that at most 64 inserted blocks hold (at most
  128), skips candidates whose length or shared words cannot reach the threshold, weighs at most
  16 by their heaviest shared word sequence and runs at most 8 word diffs, each with its own
  allowance (twice the square of the tokens, at least 16 per byte, at most two million), all of
  them within 25 million comparisons, past which the shared word sequence decides.
- **1.3** A block deleted between two matches and inserted elsewhere with the same id, or the
  same non-blank text without one, is `Moved` and has two rows: its old position (`moved:
  From`, the old block only) and its new one (`moved: To`, both blocks and the word diff), each
  naming the other in `counterpart_key`. Repeated paragraphs pair their positions in reading
  order; a block deleted and inserted within one run of changes is not moved.
- **1.4** A row holding both blocks sets `is_type_changed` when their kind or level differ and
  `is_format_changed` when their texts are equal and their non-empty marks differ in kind, range
  or link; either makes a match `Changed`. `counts` holds the added, removed, changed and moved
  blocks, a moved block counted once.

## RC-REDLINE-COMPARE-2 Rows

- **2.1** `RedlineCompare::new(id_salt, &old, &new).show(ui)` draws one list item per row.
  Inline (the default layout) a row has one cell with its block: kept words plain, removed words
  tinted in the danger tone and struck through, added words tinted in the success tone and
  underlined; an added block draws whole as added, a removed one as removed, a moved block's old
  position its old text. Headings draw strong (levels 1 and 2 larger), list items indented by
  level with a disc, circle or square, quotes italic after a border, code blocks monospace on
  the surface. Added, removed and moved rows take their tone's subtle tint.
- **2.2** `.layout(RedlineCompareLayout::Split)` draws the old cell (kept and removed words)
  beside the new one (kept and added words), with column labels (`.column_labels`, by default
  "Before" and "After") painted above the rows and left out of the accessibility tree. A cell
  whose side does not hold the row's block is hatched.
- **2.3** Marks draw over kept, added and removed words alike: bold strong, italic, underline,
  strike, code monospace, and links in the accent ink (the text color on a changed word),
  underlined. One mark of each kind covers any stretch, the one that starts later winning, then
  the one that ends sooner, then the one listed last. A mark that reaches past the end of the text
  marks it to its end. A link whose destination is safe
  (`is_safe_url` with `DEFAULT_URL_SCHEMES`: http, https, mailto, tel, and relative in a web page)
  is a link node that opens it when clicked.
- **2.4** Each row starts with its change's glyph (pencil, plus, minus or arrows) and is named
  "{change}: {kind}" ("Unchanged", "Changed", "Added", "Removed", "Moved away", "Moved here";
  "Heading 2", "List item, level 2", "Paragraph", "Quote", "Code block"), its value the block's
  text. Under the cells come "• {old kind} became {new kind}", "• Formatting changed", and on a
  moved block's rows the "Go to new position" or "Go to old position" link button, which focuses
  the other position.
- **2.5** A comparison of more than 100 rows draws only the rows in view, the current one, the one
  being focused and the one that holds the focus, itself or in a button. So that Tab goes through
  every button in turn, it also draws the first and the last row with buttons and the nearest ones
  before and after the view and the focus. The others keep last frame's height. Another layout, or another width once
  it is the same for a frame, measures every row again.

## RC-REDLINE-COMPARE-3 Navigation and decisions

- **3.1** The header holds the summary ("1 added, 2 changed", "No differences") and the
  "Previous change" and "Next change" icon buttons. They, and `n` and `p` (either case, without
  Alt, Control or Command, outside text inputs) while focus is inside the compare, move focus to
  the previous or next change (every row that differs, a moved block once at its new position),
  scroll it into view and highlight it; the first Next reaches the first change, and each button
  is disabled where there is no change to move to. The response's `current` holds its key.
  Changing either document forgets it.
- **3.2** With `.decisions(&mut RedlineDecisions)` each change draws "Accept" and "Reject"
  buttons; the decided one is selected and the buttons sit on the success or danger tint. A press,
  unless that decision is already taken, records it by row key and reports it in the response's
  `resolved` (`RedlineResolution { decision, row }`). Without decisions no buttons draw; the
  compare never changes the documents.

## RC-REDLINE-COMPARE-4 Accessibility

- **4.1** The root is a group named by `.label`, by default "Document comparison". Rows take
  focus only from the navigation and jump buttons, so Tab moves between the header, link and
  decision buttons.
