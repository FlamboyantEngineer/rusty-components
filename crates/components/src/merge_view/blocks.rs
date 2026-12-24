//! The blocks a merge view draws from the chunks of `merge_three_way` (ui-components
//! `merge-blocks.ts`, `merge-result.ts`): each side's numbered lines per chunk, conflicts
//! numbered in order, and the result text from the conflicts' resolutions.

use crate::common::part::str_part;
use crate::{MergeChunk, MergeChunkKind, merge_three_way};

/// How a conflict stands (`MergeConflictResolution`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum MergeConflictResolution {
    /// Not resolved: the result holds both sides between conflict markers.
    #[default]
    Unresolved,
    /// Our lines.
    Ours,
    /// Their lines.
    Theirs,
    /// Our lines, then theirs.
    Both,
    /// The base's lines.
    Base,
    /// The text the reader typed.
    Edited(String),
}

/// The marker lines' names for an unresolved conflict's sides.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConflictMarkers {
    /// Follows `<<<<<<<`.
    pub ours: String,
    /// Follows `>>>>>>>`.
    pub theirs: String,
}

/// The merge after a change (`MergeViewResult`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergeViewResult {
    /// The merged text: clean changes applied, each resolved conflict's result, and each
    /// unresolved conflict's sides between conflict markers.
    pub text: String,
    /// Each conflict's resolution, in order.
    pub resolutions: Vec<MergeConflictResolution>,
    /// How many conflicts are unresolved.
    pub unresolved: usize,
}

/// How a side's line relates to the base.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum LineChange {
    Unchanged,
    Changed,
    Conflict,
}

/// One line of a side.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct MergeLine {
    /// Its 1-based number in the side's text.
    pub number: usize,
    pub text: String,
    pub change: LineChange,
}

/// One chunk as a merge view draws it: each side's lines (ours, base, theirs) and the rows the
/// sides line up on.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct MergeBlock {
    pub chunk: MergeChunk,
    /// The conflict's 0-based number, or `None` for a clean chunk.
    pub conflict: Option<usize>,
    pub lines: [Vec<MergeLine>; 3],
    /// The most lines any side has in the chunk.
    pub rows: usize,
}

fn line_change(kind: MergeChunkKind, side: usize) -> LineChange {
    match kind {
        MergeChunkKind::Conflict => LineChange::Conflict,
        MergeChunkKind::Unchanged => LineChange::Unchanged,
        MergeChunkKind::Both => LineChange::Changed,
        _ if side == 1 => LineChange::Changed,
        MergeChunkKind::Ours if side == 0 => LineChange::Changed,
        MergeChunkKind::Theirs if side == 2 => LineChange::Changed,
        MergeChunkKind::Ours | MergeChunkKind::Theirs => LineChange::Unchanged,
    }
}

/// The blocks of a merge, each side's lines numbered through its text and conflicts in order
/// (RC-MERGE-VIEW-1.2).
pub(crate) fn merge_blocks(chunks: Vec<MergeChunk>) -> Vec<MergeBlock> {
    let mut next = [1_usize; 3];
    let mut conflicts = 0;
    chunks
        .into_iter()
        .map(|chunk| {
            let mut sides = next.iter_mut().enumerate();
            let lines = [&chunk.ours, &chunk.base, &chunk.theirs].map(|texts| {
                let Some((side, next)) = sides.next() else {
                    return Vec::new();
                };
                let change = line_change(chunk.kind, side);
                let start = *next;
                *next += texts.len();
                texts
                    .iter()
                    .enumerate()
                    .map(|(offset, text)| MergeLine {
                        number: start + offset,
                        text: text.clone(),
                        change,
                    })
                    .collect()
            });
            let conflict = (chunk.kind == MergeChunkKind::Conflict).then(|| {
                conflicts += 1;
                conflicts - 1
            });
            let rows = chunk
                .ours
                .len()
                .max(chunk.base.len())
                .max(chunk.theirs.len());
            MergeBlock {
                chunk,
                conflict,
                lines,
                rows,
            }
        })
        .collect()
}

/// The lines a clean chunk merges to: the side that changed, or the base when none did.
pub(crate) fn clean_lines(chunk: &MergeChunk) -> &[String] {
    if chunk.kind == MergeChunkKind::Theirs {
        &chunk.theirs
    } else {
        &chunk.ours
    }
}

/// A conflict's result lines: the lines its resolution takes, as they are; the edited text's
/// lines, none when it is empty; or the sides framed by markers.
fn conflict_lines(
    chunk: &MergeChunk,
    resolution: &MergeConflictResolution,
    markers: &ConflictMarkers,
) -> Vec<String> {
    match resolution {
        MergeConflictResolution::Edited(text) if text.is_empty() => Vec::new(),
        MergeConflictResolution::Edited(text) => text
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .split('\n')
            .map(str::to_owned)
            .collect(),
        MergeConflictResolution::Unresolved => {
            let mut lines = vec![format!("<<<<<<< {}", markers.ours)];
            lines.extend(chunk.ours.iter().cloned());
            lines.push("=======".to_owned());
            lines.extend(chunk.theirs.iter().cloned());
            lines.push(format!(">>>>>>> {}", markers.theirs));
            lines
        }
        MergeConflictResolution::Both => chunk.ours.iter().chain(&chunk.theirs).cloned().collect(),
        MergeConflictResolution::Ours => chunk.ours.clone(),
        MergeConflictResolution::Theirs => chunk.theirs.clone(),
        MergeConflictResolution::Base => chunk.base.clone(),
    }
}

/// A conflict's editor text: its result lines joined by line breaks, or the edited text.
pub(crate) fn conflict_text(
    chunk: &MergeChunk,
    resolution: &MergeConflictResolution,
    markers: &ConflictMarkers,
) -> String {
    match resolution {
        MergeConflictResolution::Edited(text) => text.clone(),
        MergeConflictResolution::Unresolved
        | MergeConflictResolution::Ours
        | MergeConflictResolution::Theirs
        | MergeConflictResolution::Both
        | MergeConflictResolution::Base => conflict_lines(chunk, resolution, markers).join("\n"),
    }
}

/// The first line break of a text, `\n` when it has none.
fn line_break(text: &str) -> &'static str {
    match text.find(['\r', '\n']) {
        Some(at) if str_part(text, at..).starts_with("\r\n") => "\r\n",
        Some(at) if str_part(text, at..).starts_with('\r') => "\r",
        _ => "\n",
    }
}

fn ends_with_break(text: &str) -> bool {
    text.ends_with('\n') || text.ends_with('\r')
}

/// The merged text: clean chunks' lines and each conflict's result lines in order, joined by the
/// first line break `ours` uses, ending with one when the merge keeps a final break (ours's
/// when ours changed it from the base, else theirs's) and has a line (RC-MERGE-VIEW-2.5).
pub(crate) fn merge_text(
    blocks: &[MergeBlock],
    resolutions: &[MergeConflictResolution],
    markers: &ConflictMarkers,
    texts: [&str; 3],
) -> String {
    let [base, ours, theirs] = texts;
    let mut lines: Vec<String> = Vec::new();
    for block in blocks {
        match block.conflict {
            None => lines.extend(clean_lines(&block.chunk).iter().cloned()),
            Some(conflict) => lines.extend(conflict_lines(
                &block.chunk,
                resolutions
                    .get(conflict)
                    .unwrap_or(&MergeConflictResolution::Unresolved),
                markers,
            )),
        }
    }
    let joint = line_break(ours);
    let text = lines.join(joint);
    let ours_break = ends_with_break(ours);
    let final_break = if ours_break == ends_with_break(base) {
        ends_with_break(theirs)
    } else {
        ours_break
    };
    if final_break && !lines.is_empty() {
        text + joint
    } else {
        text
    }
}

/// The result for a list of resolutions.
pub(crate) fn merge_result(
    blocks: &[MergeBlock],
    resolutions: &[MergeConflictResolution],
    markers: &ConflictMarkers,
    texts: [&str; 3],
) -> MergeViewResult {
    MergeViewResult {
        text: merge_text(blocks, resolutions, markers, texts),
        resolutions: resolutions.to_vec(),
        unresolved: resolutions
            .iter()
            .filter(|resolution| **resolution == MergeConflictResolution::Unresolved)
            .count(),
    }
}

/// The merge of three texts before any conflict is resolved, as a merge view opens: a host learns
/// whether a merge needs any action (`unresolved` is 0) without drawing the view
/// (`getMergeViewResult`, RC-MERGE-VIEW-2.5).
pub fn merge_view_result(
    base: &str,
    ours: &str,
    theirs: &str,
    markers: &ConflictMarkers,
) -> MergeViewResult {
    let blocks = merge_blocks(merge_three_way(base, ours, theirs));
    let conflicts = blocks
        .iter()
        .filter(|block| block.conflict.is_some())
        .count();
    let resolutions = vec![MergeConflictResolution::Unresolved; conflicts];
    merge_result(&blocks, &resolutions, markers, [base, ours, theirs])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn markers() -> ConflictMarkers {
        ConflictMarkers {
            ours: "Ours".to_owned(),
            theirs: "Theirs".to_owned(),
        }
    }

    // RC-MERGE-VIEW-1.2: lines are numbered through each side and conflicts in order.
    #[test]
    fn numbers_lines_and_conflicts() {
        let blocks = merge_blocks(merge_three_way("a\nb\nc\n", "a\nX\nc\n", "a\nY\nc\nd\n"));
        let conflicts: Vec<Option<usize>> = blocks.iter().map(|block| block.conflict).collect();
        assert_eq!(conflicts, vec![None, Some(0), None, None]);
        assert_eq!(blocks[2].lines[2][0].number, 3);
        assert_eq!(blocks[3].lines[2][0].change, LineChange::Changed);
        assert_eq!(blocks[1].rows, 1);
    }

    // RC-MERGE-VIEW-2.2, 2.3, 2.5: the result text for each resolution, CRLF kept.
    #[test]
    fn builds_the_result_text() {
        let unresolved = merge_view_result("a\nb\n", "a\nX\n", "a\nY\n", &markers());
        assert_eq!(unresolved.unresolved, 1);
        assert_eq!(
            unresolved.text,
            "a\n<<<<<<< Ours\nX\n=======\nY\n>>>>>>> Theirs\n"
        );
        let blocks = merge_blocks(merge_three_way("a\r\nb\r\n", "a\r\nX\r\n", "a\r\nY\r\n"));
        let texts = ["a\r\nb\r\n", "a\r\nX\r\n", "a\r\nY\r\n"];
        let both = merge_result(&blocks, &[MergeConflictResolution::Both], &markers(), texts);
        assert_eq!(both.text, "a\r\nX\r\nY\r\n");
        assert_eq!(both.unresolved, 0);
        let edited = MergeConflictResolution::Edited(String::new());
        assert_eq!(merge_text(&blocks, &[edited], &markers(), texts), "a\r\n");
    }
}
