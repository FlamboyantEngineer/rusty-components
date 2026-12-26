//! Three-way merge of texts (RC-DIFF-4, ui-components `src/utils/three-way-merge.ts`): both
//! sides' line diffs against their common base, walked together into clean chunks and conflicts.

use crate::common::part::slice_part;
use crate::diff::{DiffKind, diff_sequences, split_lines};

/// What a chunk of a three-way merge holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MergeChunkKind {
    /// Lines no side changed.
    Unchanged,
    /// A change only our side made.
    Ours,
    /// A change only their side made.
    Theirs,
    /// The same change on both sides.
    Both,
    /// Different changes to the same lines.
    Conflict,
}

/// A run of the base text and what each side made of it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MergeChunk {
    /// What the chunk holds.
    pub kind: MergeChunkKind,
    /// The base's lines, without their line breaks.
    pub base: Vec<String>,
    /// Our side's lines for the same run.
    pub ours: Vec<String>,
    /// Their side's lines for the same run.
    pub theirs: Vec<String>,
}

/// One side's change: the base lines `start..end` replaced by `lines`.
#[derive(Clone, Debug)]
struct SideChange {
    start: usize,
    end: usize,
    lines: Vec<String>,
}

/// A run of the base.
#[derive(Clone, Copy, Debug)]
struct Span {
    start: usize,
    end: usize,
}

/// The changes one side made to the base, in order: each run of deleted and inserted lines.
fn find_changes(base: &[String], side: &[String]) -> Vec<SideChange> {
    let mut changes: Vec<SideChange> = Vec::new();
    let mut position = 0;
    let mut open = false;
    for hunk in diff_sequences(base, side) {
        if hunk.kind == DiffKind::Equal {
            open = false;
            position += hunk.items.len();
            continue;
        }
        if !open {
            changes.push(SideChange {
                start: position,
                end: position,
                lines: Vec::new(),
            });
            open = true;
        }
        let Some(change) = changes.last_mut() else {
            continue;
        };
        if hunk.kind == DiffKind::Delete {
            position += hunk.items.len();
            change.end = position;
        } else {
            change.lines = hunk.items;
        }
    }
    changes
}

/// Whether a change joins the span of the chunk being built: their base runs overlap, or they
/// touch and one of them only inserts, so the order of the two would be a guess.
fn joins(span: Span, change: &SideChange) -> bool {
    if change.start < span.end && span.start < change.end {
        return true;
    }
    let touches = change.start <= span.end && span.start <= change.end;
    touches && (change.start == change.end || span.start == span.end)
}

/// A side's lines for the base run, with that side's changes in it applied.
fn apply_changes(base: &[String], span: Span, changes: &[&SideChange]) -> Vec<String> {
    let mut lines = Vec::new();
    let mut position = span.start;
    for change in changes {
        lines.extend_from_slice(slice_part(base, position..change.start));
        lines.extend_from_slice(&change.lines);
        position = change.end;
    }
    lines.extend_from_slice(slice_part(base, position..span.end));
    lines
}

fn to_chunk(
    base: &[String],
    span: Span,
    ours: &[&SideChange],
    theirs: &[&SideChange],
) -> MergeChunk {
    let our_lines = apply_changes(base, span, ours);
    let their_lines = apply_changes(base, span, theirs);
    let kind = if theirs.is_empty() {
        MergeChunkKind::Ours
    } else if ours.is_empty() {
        MergeChunkKind::Theirs
    } else if our_lines == their_lines {
        MergeChunkKind::Both
    } else {
        MergeChunkKind::Conflict
    };
    MergeChunk {
        kind,
        base: slice_part(base, span.start..span.end).to_vec(),
        ours: our_lines,
        theirs: their_lines,
    }
}

/// The first change of `changes`, taken off it.
fn take_first<'c>(changes: &mut &'c [SideChange]) -> Option<&'c SideChange> {
    let (first, rest) = changes.split_first()?;
    *changes = rest;
    Some(first)
}

/// The three-way merge of two texts that each changed a common `base`: chunks in reading order,
/// each a run the sides left alone, a change one side made, the same change on both sides, or a
/// conflict where they changed the same lines differently. Changes join a conflict when their
/// base runs overlap, or touch while one of them only inserts lines (RC-DIFF-4).
pub fn merge_three_way(base: &str, ours: &str, theirs: &str) -> Vec<MergeChunk> {
    let base_lines = split_lines(base);
    let queues = [
        find_changes(&base_lines, &split_lines(ours)),
        find_changes(&base_lines, &split_lines(theirs)),
    ];
    // Each side's changes not taken yet.
    let mut rest: [&[SideChange]; 2] = [&queues[0], &queues[1]];
    let mut chunks = Vec::new();
    let mut position = 0;
    let push_unchanged = |chunks: &mut Vec<MergeChunk>, from: usize, end: usize| {
        if end > from {
            let lines = slice_part(&base_lines, from..end).to_vec();
            chunks.push(MergeChunk {
                kind: MergeChunkKind::Unchanged,
                base: lines.clone(),
                ours: lines.clone(),
                theirs: lines,
            });
        }
    };
    loop {
        // The earliest change starts the chunk; ours wins a tie.
        let start = |side: &[SideChange]| side.first().map_or(usize::MAX, |change| change.start);
        let mut taken: [Vec<&SideChange>; 2] = [Vec::new(), Vec::new()];
        let [ours, theirs] = &mut rest;
        let [ours_taken, theirs_taken] = &mut taken;
        let (from, into) = if start(theirs) < start(ours) {
            (theirs, theirs_taken)
        } else {
            (ours, ours_taken)
        };
        let Some(first) = take_first(from) else {
            break;
        };
        into.push(first);
        let mut span = Span {
            start: first.start,
            end: first.end,
        };
        loop {
            let mut grew = false;
            for (from, into) in rest.iter_mut().zip(taken.iter_mut()) {
                if from.first().is_some_and(|next| joins(span, next))
                    && let Some(next) = take_first(from)
                {
                    into.push(next);
                    span.start = span.start.min(next.start);
                    span.end = span.end.max(next.end);
                    grew = true;
                    break;
                }
            }
            if !grew {
                break;
            }
        }
        push_unchanged(&mut chunks, position, span.start);
        chunks.push(to_chunk(&base_lines, span, &taken[0], &taken[1]));
        position = span.end;
    }
    push_unchanged(&mut chunks, position, base_lines.len());
    chunks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(chunks: &[MergeChunk]) -> Vec<MergeChunkKind> {
        chunks.iter().map(|chunk| chunk.kind).collect()
    }

    // RC-DIFF-4.1: clean changes of either side, and the same change on both.
    #[test]
    fn merges_clean_changes() {
        let base = "a\nb\nc\nd\ne\n";
        let chunks = merge_three_way(base, "A\nb\nc\nd\ne\n", "a\nb\nc\nd\nE\n");
        assert_eq!(
            kinds(&chunks),
            vec![
                MergeChunkKind::Ours,
                MergeChunkKind::Unchanged,
                MergeChunkKind::Theirs
            ]
        );
        let both = merge_three_way(base, "a\nB\nc\nd\ne\n", "a\nB\nc\nd\ne\n");
        assert_eq!(both[1].kind, MergeChunkKind::Both);
        let ours: Vec<String> = chunks.iter().flat_map(|chunk| chunk.ours.clone()).collect();
        assert_eq!(ours.join("\n"), "A\nb\nc\nd\ne");
        assert_eq!(merge_three_way("", "", ""), Vec::new());
    }

    // RC-DIFF-4.2: overlapping changes, and two insertions at one place, conflict; neighbouring
    // replacements stay apart.
    #[test]
    fn finds_conflicts() {
        let base = "a\nb\nc\n";
        let chunks = merge_three_way(base, "a\nX\nc\n", "a\nY\nc\n");
        assert_eq!(chunks[1].kind, MergeChunkKind::Conflict);
        assert_eq!(chunks[1].ours, vec!["X".to_owned()]);
        assert_eq!(chunks[1].theirs, vec!["Y".to_owned()]);
        let inserted = merge_three_way(base, "a\nb\nX\nc\n", "a\nb\nY\nc\n");
        assert_eq!(inserted[1].kind, MergeChunkKind::Conflict);
        let apart = merge_three_way(base, "A\nb\nc\n", "a\nB\nc\n");
        assert_eq!(
            kinds(&apart),
            vec![
                MergeChunkKind::Ours,
                MergeChunkKind::Theirs,
                MergeChunkKind::Unchanged
            ]
        );
        // Two changes of one side in one conflict keep the line between them.
        let joined = merge_three_way("a\nb\nc\nd\n", "A\nb\nC\nd\n", "x\ny\nz\nd\n");
        assert_eq!(joined[0].kind, MergeChunkKind::Conflict);
        assert_eq!(joined[0].ours, ["A", "b", "C"]);
    }
}
