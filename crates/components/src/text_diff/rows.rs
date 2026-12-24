//! The rows a text diff draws (ui-components `diff-rows.ts`): changes and unchanged runs from
//! `diff_lines`, word changes inside paired lines from `diff_words`, and unchanged runs folded
//! down to their context.

use std::collections::BTreeSet;

use crate::common::part::slice_part;
use crate::diff::{DiffKind, DiffWork, diff_lines, diff_words_with};

/// How a line of a text diff changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextDiffChange {
    /// Only the new text has it.
    Added,
    /// Only the old text has it.
    Removed,
    /// Both texts share it.
    Unchanged,
}

/// One line of a text diff.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextDiffLine {
    /// How the line changed.
    pub change: TextDiffChange,
    /// Its 1-based number in the old text; `None` for an added line.
    pub old_number: Option<usize>,
    /// Its 1-based number in the new text; `None` for a removed line.
    pub new_number: Option<usize>,
    /// The line's text, without its line break.
    pub text: String,
    /// Names the line within this pair of texts, the same in both layouts and while folds open.
    pub id: String,
}

/// A run of a line's text, and whether the word diff with its paired line changed it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WordPart {
    pub text: String,
    pub changed: bool,
}

/// A line with, when it pairs with a line on the other side, its word changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DiffLine {
    pub line: TextDiffLine,
    pub words: Option<Vec<WordPart>>,
}

/// A run of unchanged lines, or one change: the lines it removes, then the lines it adds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DiffBlock {
    Unchanged {
        index: usize,
        lines: Vec<DiffLine>,
    },
    Change {
        index: usize,
        change: usize,
        removed: Vec<DiffLine>,
        added: Vec<DiffLine>,
    },
}

/// A row standing for unchanged lines folded away.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Fold {
    /// The unchanged block it folds.
    pub block: usize,
    pub count: usize,
    /// The id of the first line it hides, which takes focus when the fold opens.
    pub first_id: String,
}

/// A row of either layout: a line (unified) or a pair of lines (split), or a fold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Row<'a> {
    Line {
        old: Option<&'a DiffLine>,
        new: Option<&'a DiffLine>,
        change: Option<usize>,
    },
    Fold(Fold),
}

/// Counts of a comparison.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextDiffCounts {
    /// Lines the new text adds.
    pub added: usize,
    /// Lines the new text removes.
    pub removed: usize,
    /// Changes: runs of removed then added lines between unchanged runs.
    pub changes: usize,
}

/// The most text, in bytes, that one comparison diffs by words, counting both lines of each pair.
const WORD_DIFF_BUDGET: usize = 100_000;

fn make_line(
    change: TextDiffChange,
    old: &mut Option<usize>,
    new: &mut Option<usize>,
    text: String,
) -> DiffLine {
    let tag = match change {
        TextDiffChange::Added => 'a',
        TextDiffChange::Removed => 'r',
        TextDiffChange::Unchanged => 'u',
    };
    let number = if change == TextDiffChange::Added {
        *new
    } else {
        *old
    };
    let line = TextDiffLine {
        change,
        old_number: *old,
        new_number: *new,
        text,
        id: format!("{tag}{}", number.unwrap_or(0)),
    };
    if let Some(n) = old {
        *n += 1;
    }
    if let Some(n) = new {
        *n += 1;
    }
    DiffLine { line, words: None }
}

/// Pairs the removed and added lines of a change in order and marks the words each pair changed,
/// unless the two lines share no word (RC-TEXT-DIFF-1.2).
fn pair_words(
    removed: &mut [DiffLine],
    added: &mut [DiffLine],
    budget: &mut usize,
    work: &mut DiffWork,
) {
    for (line, other) in removed.iter_mut().zip(added.iter_mut()) {
        let size = line.line.text.len() + other.line.text.len();
        if size > *budget {
            continue;
        }
        *budget -= size;
        let hunks = diff_words_with(&line.line.text, &other.line.text, work);
        if !hunks
            .iter()
            .any(|hunk| hunk.kind == DiffKind::Equal && !hunk.text.trim().is_empty())
        {
            continue;
        }
        let parts = |changed: DiffKind| {
            hunks
                .iter()
                .filter(|hunk| hunk.kind == DiffKind::Equal || hunk.kind == changed)
                .map(|hunk| WordPart {
                    text: hunk.text.clone(),
                    changed: hunk.kind == changed,
                })
                .collect()
        };
        line.words = Some(parts(DiffKind::Delete));
        other.words = Some(parts(DiffKind::Insert));
    }
}

/// The blocks of the line diff of two texts, changes numbered in order (RC-TEXT-DIFF-1.1).
pub(crate) fn diff_blocks(old_text: &str, new_text: &str) -> Vec<DiffBlock> {
    let mut blocks: Vec<DiffBlock> = Vec::new();
    let mut changes = 0;
    for hunk in diff_lines(old_text, new_text) {
        let mut old = (hunk.kind != DiffKind::Insert).then_some(hunk.old_start);
        let mut new = (hunk.kind != DiffKind::Delete).then_some(hunk.new_start);
        let change = match hunk.kind {
            DiffKind::Equal => TextDiffChange::Unchanged,
            DiffKind::Delete => TextDiffChange::Removed,
            DiffKind::Insert => TextDiffChange::Added,
        };
        let lines: Vec<DiffLine> = hunk
            .lines
            .into_iter()
            .map(|text| make_line(change, &mut old, &mut new, text))
            .collect();
        if hunk.kind == DiffKind::Equal {
            blocks.push(DiffBlock::Unchanged {
                index: blocks.len(),
                lines,
            });
            continue;
        }
        if !matches!(blocks.last(), Some(DiffBlock::Change { .. })) {
            blocks.push(DiffBlock::Change {
                index: blocks.len(),
                change: changes,
                removed: Vec::new(),
                added: Vec::new(),
            });
            changes += 1;
        }
        if let Some(DiffBlock::Change { removed, added, .. }) = blocks.last_mut() {
            if hunk.kind == DiffKind::Delete {
                *removed = lines;
            } else {
                *added = lines;
            }
        }
    }
    let mut budget = WORD_DIFF_BUDGET;
    let mut work = DiffWork::default();
    for block in &mut blocks {
        if let DiffBlock::Change { removed, added, .. } = block {
            pair_words(removed, added, &mut budget, &mut work);
        }
    }
    blocks
}

/// How many lines the texts add and remove, and in how many changes (RC-TEXT-DIFF-2.1).
pub(crate) fn count_changes(blocks: &[DiffBlock]) -> TextDiffCounts {
    let mut counts = TextDiffCounts::default();
    for block in blocks {
        if let DiffBlock::Change { removed, added, .. } = block {
            counts.added += added.len();
            counts.removed += removed.len();
            counts.changes += 1;
        }
    }
    counts
}

/// An unchanged block folded down to `context` lines beside each change; the start and end of
/// the text keep none. An opened block, and the only block of texts without a change, stay whole
/// (RC-TEXT-DIFF-1.6).
fn fold_lines<'a>(
    index: usize,
    lines: &'a [DiffLine],
    blocks: usize,
    context: usize,
    expanded: &BTreeSet<usize>,
) -> (&'a [DiffLine], Option<Fold>, &'a [DiffLine]) {
    if expanded.contains(&index) || blocks == 1 {
        return (lines, None, &[]);
    }
    let lead = if index == 0 { 0 } else { context };
    let trail = if index + 1 == blocks { 0 } else { context };
    // A host asks for every line with the largest context there is.
    if lines.len() <= lead.saturating_add(trail) {
        return (lines, None, &[]);
    }
    let count = lines.len() - lead - trail;
    let Some(first) = lines.get(lead) else {
        return (lines, None, &[]);
    };
    let fold = Fold {
        block: index,
        count,
        first_id: first.line.id.clone(),
    };
    (
        slice_part(lines, ..lead),
        Some(fold),
        slice_part(lines, lines.len() - trail..),
    )
}

/// The rows of a diff: unified (removed lines before added ones, `old` and `new` the same line)
/// or split (each change's lines side by side), unchanged runs folded.
pub(crate) fn diff_rows<'a>(
    blocks: &'a [DiffBlock],
    split: bool,
    context: usize,
    expanded: &BTreeSet<usize>,
) -> Vec<Row<'a>> {
    let mut rows = Vec::new();
    let same = |line: &'a DiffLine, change: Option<usize>| Row::Line {
        old: line.line.old_number.map(|_| line),
        new: line.line.new_number.map(|_| line),
        change,
    };
    for block in blocks {
        match block {
            DiffBlock::Change {
                change,
                removed,
                added,
                ..
            } => {
                if split {
                    for at in 0..removed.len().max(added.len()) {
                        rows.push(Row::Line {
                            old: removed.get(at),
                            new: added.get(at),
                            change: Some(*change),
                        });
                    }
                } else {
                    rows.extend(
                        removed
                            .iter()
                            .chain(added)
                            .map(|line| same(line, Some(*change))),
                    );
                }
            }
            DiffBlock::Unchanged { index, lines } => {
                let (head, fold, tail) = fold_lines(*index, lines, blocks.len(), context, expanded);
                rows.extend(head.iter().map(|line| same(line, None)));
                rows.extend(fold.map(Row::Fold));
                rows.extend(tail.iter().map(|line| same(line, None)));
            }
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(lines: std::ops::Range<usize>) -> String {
        lines
            .flat_map(|n| ["line ".to_owned(), n.to_string(), "\n".to_owned()])
            .collect()
    }

    // RC-TEXT-DIFF-1.1, 1.2: lines know their numbers and paired lines their word changes.
    #[test]
    fn builds_blocks_with_numbers_and_words() {
        let blocks = diff_blocks(
            "one\nthe quick fox\nthree\n",
            "one\nthe slow fox\nthree\nfour\n",
        );
        assert_eq!(
            count_changes(&blocks),
            TextDiffCounts {
                added: 2,
                removed: 1,
                changes: 2
            }
        );
        let DiffBlock::Change { removed, added, .. } = &blocks[1] else {
            panic!("a change");
        };
        assert_eq!(removed[0].line.old_number, Some(2));
        assert_eq!(removed[0].line.new_number, None);
        assert_eq!(added[0].line.id, "a2");
        let words = added[0].words.as_ref().map(|parts| {
            parts
                .iter()
                .filter(|part| part.changed)
                .map(|part| part.text.as_str())
                .collect::<Vec<_>>()
        });
        assert_eq!(words, Some(vec!["slow"]));
    }

    // RC-TEXT-DIFF-1.6: unchanged runs keep their context beside changes only.
    #[test]
    fn folds_unchanged_runs() {
        let old = text(0..20);
        let new = old.replace("line 10\n", "line ten\n");
        let blocks = diff_blocks(&old, &new);
        let rows = diff_rows(&blocks, false, 3, &BTreeSet::new());
        let folds: Vec<usize> = rows
            .iter()
            .filter_map(|row| match row {
                Row::Fold(fold) => Some(fold.count),
                Row::Line { .. } => None,
            })
            .collect();
        assert_eq!(folds, vec![7, 6]);
        let opened = diff_rows(&blocks, false, 3, &BTreeSet::from([0]));
        assert_eq!(opened.len(), rows.len() + 6);
    }

    // RC-TEXT-DIFF-1.4: split rows pair a change's lines and fill the shorter side.
    #[test]
    fn pairs_split_rows() {
        let blocks = diff_blocks("a\nb\n", "a\nx\ny\n");
        let rows = diff_rows(&blocks, true, 3, &BTreeSet::new());
        let sides: Vec<(bool, bool)> = rows
            .iter()
            .map(|row| match row {
                Row::Line { old, new, .. } => (old.is_some(), new.is_some()),
                Row::Fold(_) => (false, false),
            })
            .collect();
        assert_eq!(sides, vec![(true, true), (true, true), (false, true)]);
    }
}
