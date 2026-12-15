//! `compare_blocks` (specs/REDLINE-COMPARE.md, RC-REDLINE-COMPARE-1).

use rusty_components::{
    BlockChange, BlockChangeCounts, BlockId, BlockMove, ComparedBlockRow, DiffKind, DocumentBlock,
    DocumentBlockType, DocumentMark, DocumentMarkType, compare_blocks,
};

fn p(text: &str) -> DocumentBlock {
    DocumentBlock::paragraph(text)
}

fn summarize(rows: &[ComparedBlockRow]) -> Vec<String> {
    rows.iter()
        .map(|row| {
            let change = match row.change {
                BlockChange::Unchanged => "unchanged",
                BlockChange::Changed => "changed",
                BlockChange::Added => "added",
                BlockChange::Removed => "removed",
                BlockChange::Moved => "moved",
            };
            let moved = match row.moved {
                Some(BlockMove::From) => "-from",
                Some(BlockMove::To) => "-to",
                None => "",
            };
            let index = |index: Option<usize>| index.map_or("-".to_owned(), |i| i.to_string());
            format!(
                "{change}{moved}:{}:{}",
                index(row.old_index),
                index(row.new_index)
            )
        })
        .collect()
}

fn counts(added: usize, removed: usize, changed: usize, moved: usize) -> BlockChangeCounts {
    BlockChangeCounts {
        added,
        removed,
        changed,
        moved,
    }
}

#[test]
fn rc_redline_compare_1_1_numeric_and_text_ids_are_distinct_keys() {
    let blocks = [p("Numeric").id(1), p("Text").id("1"), p("Odd").id("x|id:y")];
    let comparison = compare_blocks(&blocks, &blocks);
    let mut keys: Vec<&str> = comparison.rows.iter().map(|row| row.key.as_str()).collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), 3);
    assert_eq!(comparison.counts, counts(0, 0, 0, 0));
}

#[test]
fn rc_redline_compare_1_1_pairs_equal_blocks_and_diffs_changed_ids() {
    let comparison = compare_blocks(
        &[
            p("Intro").id("a"),
            p("Keep the oven hot.").id("b"),
            p("Serve.").id("c"),
        ],
        &[
            p("Intro").id("a"),
            p("Keep the oven warm.").id("b"),
            p("Serve.").id("c"),
        ],
    );
    assert_eq!(
        summarize(&comparison.rows),
        ["unchanged:0:0", "changed:1:1", "unchanged:2:2"]
    );
    let words: Vec<(DiffKind, &str)> = comparison.rows[1]
        .words
        .as_ref()
        .expect("changed text")
        .iter()
        .map(|hunk| (hunk.kind, hunk.text.as_str()))
        .collect();
    assert_eq!(
        words,
        [
            (DiffKind::Equal, "Keep the oven "),
            (DiffKind::Delete, "hot"),
            (DiffKind::Insert, "warm"),
            (DiffKind::Equal, "."),
        ]
    );
    assert_eq!(comparison.rows[0].words, None);
    assert_eq!(comparison.counts, counts(0, 0, 1, 0));
    assert_eq!(compare_blocks(&[], &[]).rows, Vec::new());
}

#[test]
fn rc_redline_compare_1_2_marks_blocks_one_document_holds() {
    let comparison = compare_blocks(
        &[p("Intro"), p("Old step"), p("End")],
        &[p("Intro"), p("End"), p("Appendix")],
    );
    assert_eq!(
        summarize(&comparison.rows),
        ["unchanged:0:0", "removed:1:-", "unchanged:2:1", "added:-:2"]
    );
    assert_eq!(comparison.rows[1].new_block, None);
    assert_eq!(comparison.rows[3].old_block, None);
    assert_eq!(comparison.counts, counts(1, 1, 0, 0));
}

#[test]
fn rc_redline_compare_1_2_pairs_similar_blocks_and_leaves_others() {
    let comparison = compare_blocks(
        &[
            p("Intro"),
            p("Whisk four eggs with the juice."),
            p("Bake it."),
            p("End"),
        ],
        &[
            p("Intro"),
            p("A new note about tins."),
            p("Whisk five eggs with the juice."),
            p("End"),
        ],
    );
    assert_eq!(
        summarize(&comparison.rows),
        [
            "unchanged:0:0",
            "added:-:1",
            "changed:1:2",
            "removed:2:-",
            "unchanged:3:3"
        ]
    );
    assert_eq!(comparison.counts, counts(1, 1, 1, 0));
    let ids = compare_blocks(
        &[p("Same words here").id("a")],
        &[p("Same words here!").id("b")],
    );
    assert_eq!(summarize(&ids.rows), ["removed:0:-", "added:-:0"]);
}

#[test]
fn rc_redline_compare_1_2_keeps_ordered_pairs_after_an_insertion() {
    let old: Vec<DocumentBlock> = (0..200)
        .map(|index| p(&format!("Line {index} has several shared words before.")))
        .collect();
    let mut new = vec![p("Unrelated.")];
    new.extend((0..200).map(|index| p(&format!("Line {index} has several shared words after."))));
    let comparison = compare_blocks(&old, &new);
    assert_eq!(comparison.counts, counts(1, 0, 200, 0));
    let pairs: Vec<(Option<usize>, Option<usize>)> = comparison
        .rows
        .iter()
        .filter(|row| row.change == BlockChange::Changed)
        .map(|row| (row.old_index, row.new_index))
        .collect();
    let expected: Vec<_> = (0..200)
        .map(|index| (Some(index), Some(index + 1)))
        .collect();
    assert_eq!(pairs, expected);
}

#[test]
fn rc_redline_compare_1_3_moved_block_at_both_positions() {
    let comparison = compare_blocks(
        &[p("First").id("a"), p("Second").id("b"), p("Third").id("c")],
        &[
            p("Second").id("b"),
            p("Third").id("c"),
            p("First, revised").id("a"),
        ],
    );
    assert_eq!(
        summarize(&comparison.rows),
        [
            "moved-from:0:-",
            "unchanged:1:0",
            "unchanged:2:1",
            "moved-to:0:2"
        ]
    );
    let rows = &comparison.rows;
    assert_eq!(rows[0].counterpart_key.as_ref(), Some(&rows[3].key));
    assert_eq!(rows[3].counterpart_key.as_ref(), Some(&rows[0].key));
    assert_eq!(rows[0].new_block, None);
    let kinds: Vec<DiffKind> = rows[3]
        .words
        .iter()
        .flatten()
        .map(|hunk| hunk.kind)
        .collect();
    assert_eq!(kinds, [DiffKind::Equal, DiffKind::Insert]);
    assert_eq!(comparison.counts, counts(0, 0, 0, 1));
    assert_eq!(
        rows[3].new_block.as_ref().and_then(|b| b.id.clone()),
        Some(BlockId::from("a"))
    );
}

#[test]
fn rc_redline_compare_1_3_repeated_paragraphs_move_in_order_but_blank_ones_do_not() {
    let repeated: Vec<DocumentBlock> = (0..40).map(|_| p("Repeated paragraph")).collect();
    let anchors: Vec<DocumentBlock> = (0..41)
        .map(|index| p(&format!("Anchor {index}")).id(format!("anchor-{index}")))
        .collect();
    let old: Vec<DocumentBlock> = repeated.iter().chain(&anchors).cloned().collect();
    let new: Vec<DocumentBlock> = anchors.iter().chain(&repeated).cloned().collect();
    let comparison = compare_blocks(&old, &new);
    assert_eq!(comparison.counts, counts(0, 0, 0, 40));
    let moved: Vec<(Option<usize>, Option<usize>)> = comparison
        .rows
        .iter()
        .filter(|row| row.moved == Some(BlockMove::To))
        .map(|row| (row.old_index, row.new_index))
        .collect();
    let expected: Vec<_> = (0..40)
        .map(|index| (Some(index), Some(index + 41)))
        .collect();
    assert_eq!(moved, expected);

    let blank = compare_blocks(
        &[p("Alpha"), p(""), p("Blue"), p("Gamma")],
        &[p("Blue"), p("Gamma"), p(""), p("Alpha")],
    );
    let blank_moves: Vec<Option<BlockMove>> = blank
        .rows
        .iter()
        .filter(|row| row.change == BlockChange::Moved)
        .map(|row| row.moved)
        .collect();
    assert_eq!(blank_moves, [Some(BlockMove::From), Some(BlockMove::To)]);
}

#[test]
fn rc_redline_compare_1_4_notes_type_level_and_format_changes() {
    let bold = DocumentMark::new(DocumentMarkType::Bold, 0, 4);
    let italic = DocumentMark::new(DocumentMarkType::Italic, 0, 4);
    let comparison = compare_blocks(
        &[
            DocumentBlock::heading(2, "Plan").id("h"),
            p("Note").id("q"),
            p("Bold").id("m").mark(bold.clone()),
            p("Same").id("n").mark(bold.clone()),
        ],
        &[
            DocumentBlock::heading(3, "Plan").id("h"),
            DocumentBlock::quote("Note").id("q"),
            p("Bold").id("m").mark(italic),
            p("Same!")
                .id("n")
                .mark(bold)
                .mark(DocumentMark::new(DocumentMarkType::Bold, 0, 0)),
        ],
    );
    let flags: Vec<(BlockChange, bool, bool)> = comparison
        .rows
        .iter()
        .map(|row| (row.change, row.is_type_changed, row.is_format_changed))
        .collect();
    assert_eq!(
        flags,
        [
            (BlockChange::Changed, true, false),
            (BlockChange::Changed, true, false),
            (BlockChange::Changed, false, true),
            (BlockChange::Changed, false, false),
        ]
    );
    assert_eq!(comparison.counts.changed, 4);
    let link = |href: &str| p("Link").mark(DocumentMark::link(0, 4, href));
    let links = compare_blocks(&[link("/a")], &[link("/b")]);
    assert!(links.rows[0].is_format_changed);
    assert_eq!(
        links.rows[0].new_block.as_ref().map(|b| b.kind),
        Some(DocumentBlockType::Paragraph)
    );
}
