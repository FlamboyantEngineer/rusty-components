//! The text a redline row draws on one side, as runs of kept, added and removed words with marks
//! (RC-REDLINE-COMPARE-2.1 to 2.3, after ui-components' `redline-text.ts`).

use std::collections::BTreeMap;

use crate::{
    compare_blocks::{BlockChange, BlockMove, ComparedBlockRow, DocumentBlock, DocumentMark},
    diff::{DiffKind, WordDiffHunk},
};

/// Which text a cell draws: the old block, the new block, or both inline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RedlineSide {
    Old,
    New,
    Both,
}

/// How a run of words fares: kept, added or removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WordChange {
    Equal,
    Added,
    Removed,
}

/// A piece of text under the same marks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MarkedRun {
    pub(crate) text: String,
    pub(crate) marks: Vec<DocumentMark>,
}

/// A run of words that the side keeps, adds or removes, cut where its marks change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RedlineWords {
    pub(crate) change: WordChange,
    pub(crate) runs: Vec<MarkedRun>,
}

/// Where a hunk's text sits in a block: the block and the byte it starts at.
struct Placed<'r> {
    change: WordChange,
    text: &'r str,
    block: &'r DocumentBlock,
    start: usize,
}

/// Which of two marks of a kind covering the same run a run keeps: the one that starts later,
/// then the one that ends sooner, then the one listed later.
fn is_preferred(mark: &DocumentMark, over: &DocumentMark) -> bool {
    if mark.start != over.start {
        return mark.start > over.start;
    }
    mark.end <= over.end
}

/// The marks a run draws: one of each kind, so no run sits inside two links.
fn pick_run_marks<'m>(marks: impl Iterator<Item = &'m DocumentMark>) -> Vec<DocumentMark> {
    let mut by_kind: BTreeMap<_, &DocumentMark> = BTreeMap::new();
    for mark in marks {
        let keep = by_kind
            .get(&mark.kind)
            .is_none_or(|kept| is_preferred(mark, kept));
        if keep {
            by_kind.insert(mark.kind, mark);
        }
    }
    by_kind.into_values().cloned().collect()
}

/// Cuts a block's text from `start` where a mark starts or ends, keeping the marks over each
/// cut, one of each kind. A mark that reaches past the text ends with it; marks whose ends fall
/// inside a character are left out.
pub(crate) fn cut_at_marks(text: &str, block: &DocumentBlock, start: usize) -> Vec<MarkedRun> {
    let end = start + text.len();
    let source = &block.text;
    let marks: Vec<&DocumentMark> = block
        .marks
        .iter()
        .filter(|mark| {
            let end = mark.end.min(source.len());
            end > mark.start && source.is_char_boundary(mark.start) && source.is_char_boundary(end)
        })
        .collect();
    let mut points = vec![start, end];
    for mark in &marks {
        for point in [mark.start, mark.end] {
            if point > start && point < end {
                points.push(point);
            }
        }
    }
    points.sort_unstable();
    points.dedup();
    points
        .array_windows()
        .map(|&[first, second]| {
            let (from, to) = (first, second);
            MarkedRun {
                text: text
                    .get(from - start..to - start)
                    .unwrap_or_default()
                    .to_owned(),
                marks: pick_run_marks(
                    marks
                        .iter()
                        .copied()
                        .filter(|mark| mark.start <= from && mark.end >= to),
                ),
            }
        })
        .collect()
}

/// The word hunks of a row placed in the old and new blocks, keeping those the side draws.
fn place_hunks<'r>(
    row: &'r ComparedBlockRow,
    words: &'r [WordDiffHunk],
    side: RedlineSide,
) -> Vec<Placed<'r>> {
    let (Some(old_block), Some(new_block)) = (&row.old_block, &row.new_block) else {
        return Vec::new();
    };
    let mut placed = Vec::new();
    let mut old_offset = 0;
    let mut new_offset = 0;
    for WordDiffHunk { kind, text } in words {
        let drawn = !matches!(
            (side, kind),
            (RedlineSide::Old, DiffKind::Insert) | (RedlineSide::New, DiffKind::Delete)
        );
        let is_old =
            *kind == DiffKind::Delete || (*kind == DiffKind::Equal && side == RedlineSide::Old);
        if drawn {
            placed.push(Placed {
                change: match kind {
                    DiffKind::Equal => WordChange::Equal,
                    DiffKind::Insert => WordChange::Added,
                    DiffKind::Delete => WordChange::Removed,
                },
                text,
                block: if is_old { old_block } else { new_block },
                start: if is_old { old_offset } else { new_offset },
            });
        }
        if *kind != DiffKind::Insert {
            old_offset += text.len();
        }
        if *kind != DiffKind::Delete {
            new_offset += text.len();
        }
    }
    placed
}

/// The whole text of the block a side shows, kept, added or removed as the row's change says.
fn place_whole(row: &ComparedBlockRow, side: RedlineSide) -> Vec<Placed<'_>> {
    let block = match side {
        RedlineSide::Old => row.old_block.as_ref(),
        RedlineSide::New => row.new_block.as_ref(),
        RedlineSide::Both => row.new_block.as_ref().or(row.old_block.as_ref()),
    };
    let Some(block) = block else {
        return Vec::new();
    };
    let change = match row.change {
        BlockChange::Added => WordChange::Added,
        BlockChange::Removed => WordChange::Removed,
        BlockChange::Unchanged | BlockChange::Changed | BlockChange::Moved => WordChange::Equal,
    };
    vec![Placed {
        change,
        text: &block.text,
        block,
        start: 0,
    }]
}

/// The block a cell draws: a moved block draws only at its own position on each side.
pub(crate) fn side_block(row: &ComparedBlockRow, side: RedlineSide) -> Option<&DocumentBlock> {
    match side {
        RedlineSide::Old if row.moved == Some(BlockMove::To) => None,
        RedlineSide::Old => row.old_block.as_ref(),
        RedlineSide::New => row.new_block.as_ref(),
        RedlineSide::Both => row.new_block.as_ref().or(row.old_block.as_ref()),
    }
}

/// The words a row draws on one side: the old side keeps and removes words, the new side keeps
/// and adds them, and the inline side shows all three. A row without a word diff draws its block
/// whole; a moved block draws nothing on the side of its other position.
pub(crate) fn redline_words(row: &ComparedBlockRow, side: RedlineSide) -> Vec<RedlineWords> {
    if (side == RedlineSide::Old && row.moved == Some(BlockMove::To))
        || (side == RedlineSide::New && row.moved == Some(BlockMove::From))
    {
        return Vec::new();
    }
    let placed = match &row.words {
        Some(words) => place_hunks(row, words, side),
        None => place_whole(row, side),
    };
    placed
        .into_iter()
        .map(|placed| RedlineWords {
            change: placed.change,
            runs: cut_at_marks(placed.text, placed.block, placed.start),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compare_blocks::{DocumentMarkType, compare_blocks};

    // RC-REDLINE-COMPARE-2.3: marks cut the runs, one of each kind, the later link winning.
    #[test]
    fn cuts_runs_where_marks_change() {
        let block = DocumentBlock::paragraph("read the guide now")
            .mark(DocumentMark::new(DocumentMarkType::Bold, 0, 4))
            .mark(DocumentMark::link(5, 14, "https://example.com/a"))
            .mark(DocumentMark::link(9, 14, "https://example.com/b"));
        let runs = cut_at_marks(&block.text, &block, 0);
        let texts: Vec<&str> = runs.iter().map(|run| run.text.as_str()).collect();
        assert_eq!(texts, ["read", " ", "the ", "guide", " now"]);
        assert_eq!(runs[0].marks[0].kind, DocumentMarkType::Bold);
        assert_eq!(runs[3].marks.len(), 1);
        assert_eq!(
            runs[3].marks[0].href.as_deref(),
            Some("https://example.com/b")
        );
    }

    // RC-REDLINE-COMPARE-2.3: a mark that reaches past the text marks it to its end, one past the
    // text marks nothing.
    #[test]
    fn a_mark_past_the_end_marks_the_text_left() {
        let block = DocumentBlock::paragraph("gamma")
            .mark(DocumentMark::new(DocumentMarkType::Bold, 3, 7))
            .mark(DocumentMark::new(DocumentMarkType::Italic, 6, 9));
        let runs = cut_at_marks(&block.text, &block, 0);
        let drawn: Vec<(&str, Vec<DocumentMarkType>)> = runs
            .iter()
            .map(|run| {
                let kinds = run.marks.iter().map(|mark| mark.kind).collect();
                (run.text.as_str(), kinds)
            })
            .collect();
        assert_eq!(
            drawn,
            [("gam", vec![]), ("ma", vec![DocumentMarkType::Bold])]
        );
    }

    // RC-REDLINE-COMPARE-2.1, 2.2: each side draws its own words.
    #[test]
    fn sides_draw_their_words() {
        let old = [DocumentBlock::paragraph("The quick brown fox jumps")];
        let new = [DocumentBlock::paragraph("The quick red fox jumps")];
        let comparison = compare_blocks(&old, &new);
        let row = &comparison.rows[0];
        let changes = |side| {
            redline_words(row, side)
                .iter()
                .map(|words| {
                    (
                        words.change,
                        words
                            .runs
                            .iter()
                            .map(|r| r.text.clone())
                            .collect::<String>(),
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            changes(RedlineSide::Both),
            [
                (WordChange::Equal, "The quick ".to_owned()),
                (WordChange::Removed, "brown".to_owned()),
                (WordChange::Added, "red".to_owned()),
                (WordChange::Equal, " fox jumps".to_owned()),
            ]
        );
        assert_eq!(changes(RedlineSide::Old).len(), 3);
        assert_eq!(
            changes(RedlineSide::New)[1],
            (WordChange::Added, "red".to_owned())
        );
    }
}
