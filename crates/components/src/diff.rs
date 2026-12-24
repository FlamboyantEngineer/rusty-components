//! Line, word and sequence diffs (RC-DIFF, ui-components `src/utils/diff.ts`): Myers' algorithm
//! with a search from both ends, in linear space, bounded by a shared work budget so no input
//! blocks a frame.

use std::collections::HashSet;
use std::hash::Hash;

use unicode_general_category::{GeneralCategory, get_general_category};

/// What a hunk does to the old text: keeps, inserts or deletes its content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DiffKind {
    /// Both sides share it.
    Equal,
    /// Only the new side has it.
    Insert,
    /// Only the old side has it.
    Delete,
}

/// A run of lines that the two texts share, or that one of them adds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineDiffHunk {
    /// What the hunk does.
    pub kind: DiffKind,
    /// The hunk's lines, without their line breaks.
    pub lines: Vec<String>,
    /// The 1-based number the hunk's first line has, or would have, in the old text.
    pub old_start: usize,
    /// The 1-based number the hunk's first line has, or would have, in the new text.
    pub new_start: usize,
}

/// A run of words, spaces and punctuation that the two texts share, or that one of them adds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WordDiffHunk {
    /// What the hunk does.
    pub kind: DiffKind,
    /// The hunk's text.
    pub text: String,
}

/// A run of items that two sequences share, or that one of them adds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SequenceDiffHunk<T> {
    /// What the hunk does.
    pub kind: DiffKind,
    /// The hunk's items.
    pub items: Vec<T>,
}

/// The token comparisons a diff may still make, shared by its recursive searches, and by several
/// diffs when a caller bounds their total. Once spent, each middle left is one deletion and one
/// insertion, so the diff stays correct but keeps fewer tokens in common.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DiffWork {
    /// Units of work left.
    pub remaining: i64,
}

impl Default for DiffWork {
    fn default() -> Self {
        Self {
            remaining: DIFF_BUDGET,
        }
    }
}

// The limits of ui-components' diff: one search's steps, and a whole diff's work.
const SEARCH_BUDGET: usize = 200_000_000;
const DIFF_BUDGET: i64 = 40_000_000;
const MAX_SEARCH_STEPS: usize = 1000;
const MIN_SEARCH_STEPS: usize = 64;

type Edit<T> = (DiffKind, Vec<T>);

/// The furthest reach on each diagonal of one direction, and the diagonals trimmed off the grid.
struct Direction {
    reach: Vec<i64>,
    trim_start: i64,
    trim_end: i64,
}

struct Bisection<'a, T> {
    a: &'a [T],
    b: &'a [T],
    offset: i64,
    delta: i64,
    forward: Direction,
    backward: Direction,
}

impl<T: PartialEq> Bisection<'_, T> {
    fn reach(&self, backward: bool, index: i64) -> i64 {
        let direction = if backward {
            &self.backward
        } else {
            &self.forward
        };
        usize::try_from(index)
            .ok()
            .and_then(|index| direction.reach.get(index))
            .copied()
            .unwrap_or(-1)
    }

    /// Extends diagonal `k` at step `d` and returns how far along the old text its snake ends.
    fn extend(&mut self, step: i64, diagonal: i64, backward: bool, work: &mut DiffWork) -> i64 {
        let index = self.offset + diagonal;
        let below = self.reach(backward, index - 1);
        let above = self.reach(backward, index + 1);
        let mut x = if diagonal == -step || (diagonal != step && below < above) {
            above
        } else {
            below + 1
        };
        let mut y = x - diagonal;
        let start = x;
        let (len_a, len_b) = (to_i64(self.a.len()), to_i64(self.b.len()));
        while x < len_a && y < len_b && x >= 0 && y >= 0 {
            let (at_a, at_b) = if backward {
                (len_a - 1 - x, len_b - 1 - y)
            } else {
                (x, y)
            };
            if self.a.get(to_usize(at_a)) != self.b.get(to_usize(at_b)) {
                break;
            }
            x += 1;
            y += 1;
        }
        let direction = if backward {
            &mut self.backward
        } else {
            &mut self.forward
        };
        if let Some(slot) = usize::try_from(index)
            .ok()
            .and_then(|index| direction.reach.get_mut(index))
        {
            *slot = x;
        }
        work.remaining -= x - start + 1;
        x
    }

    fn scan(&mut self, d: i64, backward: bool, work: &mut DiffWork) -> Option<(i64, i64)> {
        let (len_a, len_b) = (to_i64(self.a.len()), to_i64(self.b.len()));
        let (trim_start, trim_end) = {
            let direction = if backward {
                &self.backward
            } else {
                &self.forward
            };
            (direction.trim_start, direction.trim_end)
        };
        let mut k = -d + trim_start;
        while k <= d - trim_end {
            let x = self.extend(d, k, backward, work);
            let y = x - k;
            let direction = if backward {
                &mut self.backward
            } else {
                &mut self.forward
            };
            if x > len_a {
                direction.trim_end += 2;
            } else if y > len_b {
                direction.trim_start += 2;
            } else if !backward && self.delta % 2 != 0 {
                let other = self.reach(true, self.offset + self.delta - k);
                if other != -1 && x >= len_a - other {
                    return Some((x, y));
                }
            } else if backward && self.delta % 2 == 0 {
                let index = self.offset + self.delta - k;
                let other = self.reach(false, index);
                if other != -1 && other >= len_a - x {
                    return Some((other, self.offset + other - index));
                }
            }
            k += 2;
        }
        None
    }

    /// The point either direction reached furthest along the texts, as a split.
    fn furthest(&self) -> Option<(i64, i64)> {
        let (len_a, len_b) = (to_i64(self.a.len()), to_i64(self.b.len()));
        let mut best = None;
        let mut progress = 0;
        for (backward, direction) in [(false, &self.forward), (true, &self.backward)] {
            for (index, &x) in direction.reach.iter().enumerate() {
                let y = x - (to_i64(index) - self.offset);
                if x < 0 || y < 0 || x > len_a || y > len_b || x + y <= progress {
                    continue;
                }
                progress = x + y;
                best = Some(if backward {
                    (len_a - x, len_b - y)
                } else {
                    (x, y)
                });
            }
        }
        (progress > 0 && progress < len_a + len_b)
            .then_some(best)
            .flatten()
    }
}

fn to_i64(value: usize) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn to_usize(value: i64) -> usize {
    usize::try_from(value).unwrap_or(0)
}

/// Finds a point on a shortest edit path by searching from both ends (Myers' middle snake),
/// bounded in steps; `None` once the whole diff's work is spent.
fn find_split<T: PartialEq>(a: &[T], b: &[T], work: &mut DiffWork) -> Option<(usize, usize)> {
    let length = a.len() + b.len();
    let max_d = length.div_ceil(2);
    let steps = max_d
        .min(MAX_SEARCH_STEPS)
        .min(MIN_SEARCH_STEPS.max(SEARCH_BUDGET / length.max(1)));
    let direction = || {
        let mut reach = vec![-1; 2 * steps + 2];
        if let Some(start) = reach.get_mut(steps + 1) {
            *start = 0;
        }
        Direction {
            reach,
            trim_start: 0,
            trim_end: 0,
        }
    };
    let mut search = Bisection {
        a,
        b,
        offset: to_i64(steps),
        delta: to_i64(a.len()) - to_i64(b.len()),
        forward: direction(),
        backward: direction(),
    };
    for d in 0..to_i64(steps) {
        if work.remaining <= 0 {
            return None;
        }
        if let Some((x, y)) = search
            .scan(d, false, work)
            .or_else(|| search.scan(d, true, work))
        {
            return Some((to_usize(x), to_usize(y)));
        }
    }
    search.furthest().map(|(x, y)| (to_usize(x), to_usize(y)))
}

fn is_disjoint<T: Eq + Hash>(a: &[T], b: &[T]) -> bool {
    let seen: HashSet<&T> = a.iter().collect();
    !b.iter().any(|token| seen.contains(token))
}

fn diff_tokens<T: Clone + Eq + Hash>(
    a: &[T],
    b: &[T],
    edits: &mut Vec<Edit<T>>,
    work: &mut DiffWork,
) {
    work.remaining -= to_i64(a.len() + b.len());
    let prefix = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let suffix = a
        .get(prefix..)
        .unwrap_or_default()
        .iter()
        .rev()
        .zip(b.get(prefix..).unwrap_or_default().iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let old_middle = a.get(prefix..a.len() - suffix).unwrap_or_default();
    let new_middle = b.get(prefix..b.len() - suffix).unwrap_or_default();
    edits.push((
        DiffKind::Equal,
        a.get(..prefix).unwrap_or_default().to_vec(),
    ));
    let split =
        if old_middle.is_empty() || new_middle.is_empty() || is_disjoint(old_middle, new_middle) {
            None
        } else {
            find_split(old_middle, new_middle, work)
        };
    if let Some((x, y)) = split {
        diff_tokens(
            old_middle.get(..x).unwrap_or_default(),
            new_middle.get(..y).unwrap_or_default(),
            edits,
            work,
        );
        diff_tokens(
            old_middle.get(x..).unwrap_or_default(),
            new_middle.get(y..).unwrap_or_default(),
            edits,
            work,
        );
    } else {
        edits.push((DiffKind::Delete, old_middle.to_vec()));
        edits.push((DiffKind::Insert, new_middle.to_vec()));
    }
    edits.push((
        DiffKind::Equal,
        a.get(a.len() - suffix..).unwrap_or_default().to_vec(),
    ));
}

/// Merges edits into hunks: empty edits go, neighbours of one kind join, and each run of changes
/// between two equal hunks becomes one deletion followed by one insertion.
fn to_hunks<T>(edits: Vec<Edit<T>>) -> Vec<Edit<T>> {
    let mut hunks: Vec<Edit<T>> = Vec::new();
    let mut deleted: Vec<T> = Vec::new();
    let mut inserted: Vec<T> = Vec::new();
    let flush = |hunks: &mut Vec<Edit<T>>, deleted: &mut Vec<T>, inserted: &mut Vec<T>| {
        if !deleted.is_empty() {
            hunks.push((DiffKind::Delete, std::mem::take(deleted)));
        }
        if !inserted.is_empty() {
            hunks.push((DiffKind::Insert, std::mem::take(inserted)));
        }
    };
    for (kind, tokens) in edits {
        match kind {
            DiffKind::Delete => deleted.extend(tokens),
            DiffKind::Insert => inserted.extend(tokens),
            DiffKind::Equal if !tokens.is_empty() => {
                flush(&mut hunks, &mut deleted, &mut inserted);
                match hunks.last_mut() {
                    Some((DiffKind::Equal, last)) => last.extend(tokens),
                    _ => hunks.push((DiffKind::Equal, tokens)),
                }
            }
            DiffKind::Equal => {}
        }
    }
    flush(&mut hunks, &mut deleted, &mut inserted);
    hunks
}

fn diff_hunks<T: Clone + Eq + Hash>(a: &[T], b: &[T], work: &mut DiffWork) -> Vec<Edit<T>> {
    let mut edits = Vec::new();
    diff_tokens(a, b, &mut edits, work);
    to_hunks(edits)
}

/// Splits a text into lines at `\n`, `\r\n` or `\r`; a final line break ends the last line
/// (RC-DIFF-1.2).
pub(crate) fn split_lines(text: &str) -> Vec<String> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut lines = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(['\r', '\n']) {
        lines.push(rest.get(..at).unwrap_or_default().to_owned());
        let skip = if rest.get(at..).unwrap_or_default().starts_with("\r\n") {
            2
        } else {
            1
        };
        rest = rest.get(at + skip..).unwrap_or_default();
    }
    lines.push(rest.to_owned());
    if lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines
}

/// The line diff of two texts: equal, deleted and inserted runs of lines in order, each with the
/// numbers its first line has in the old and the new text; a change deletes before it inserts
/// (RC-DIFF-1).
pub fn diff_lines(old_text: &str, new_text: &str) -> Vec<LineDiffHunk> {
    let hunks = diff_hunks(
        &split_lines(old_text),
        &split_lines(new_text),
        &mut DiffWork::default(),
    );
    let (mut old_start, mut new_start) = (1, 1);
    hunks
        .into_iter()
        .map(|(kind, lines)| {
            let hunk = LineDiffHunk {
                kind,
                lines,
                old_start,
                new_start,
            };
            if kind != DiffKind::Insert {
                old_start += hunk.lines.len();
            }
            if kind != DiffKind::Delete {
                new_start += hunk.lines.len();
            }
            hunk
        })
        .collect()
}

pub(crate) fn is_word_char(character: char) -> bool {
    character == '_'
        || matches!(
            get_general_category(character),
            GeneralCategory::UppercaseLetter
                | GeneralCategory::LowercaseLetter
                | GeneralCategory::TitlecaseLetter
                | GeneralCategory::ModifierLetter
                | GeneralCategory::OtherLetter
                | GeneralCategory::DecimalNumber
                | GeneralCategory::LetterNumber
                | GeneralCategory::OtherNumber
                | GeneralCategory::NonspacingMark
                | GeneralCategory::SpacingMark
                | GeneralCategory::EnclosingMark
        )
}

/// The tokens `diff_words` compares whole: words, runs of spaces and single punctuation marks
/// (RC-DIFF-2.1).
pub(crate) fn split_words(text: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some((start, character)) = chars.next() {
        let same: fn(char) -> bool = if is_word_char(character) {
            is_word_char
        } else if character.is_whitespace() {
            char::is_whitespace
        } else {
            tokens.push(
                text.get(start..start + character.len_utf8())
                    .unwrap_or_default(),
            );
            continue;
        };
        let mut end = start + character.len_utf8();
        while let Some(&(at, next)) = chars.peek() {
            if !same(next) {
                break;
            }
            end = at + next.len_utf8();
            chars.next();
        }
        tokens.push(text.get(start..end).unwrap_or_default());
    }
    tokens
}

/// Folds a run of only spaces between two changes into them (RC-DIFF-2.3).
fn join_spaced_changes(hunks: Vec<Edit<&str>>) -> Vec<Edit<&str>> {
    let count = hunks.len();
    let kinds: Vec<DiffKind> = hunks.iter().map(|(kind, _)| *kind).collect();
    let mut edits = Vec::new();
    for (index, (kind, tokens)) in hunks.into_iter().enumerate() {
        let space = kind == DiffKind::Equal && tokens.iter().all(|token| token.trim().is_empty());
        let between = index > 0
            && index + 1 < count
            && kinds
                .get(index + 1)
                .is_some_and(|kind| *kind != DiffKind::Equal);
        if space && between {
            edits.push((DiffKind::Delete, tokens.clone()));
            edits.push((DiffKind::Insert, tokens));
        } else {
            edits.push((kind, tokens));
        }
    }
    to_hunks(edits)
}

/// The word diff of two texts: equal, deleted and inserted runs of text in order (RC-DIFF-2).
/// `work` bounds the comparisons it makes, and those of the diffs it is shared with (RC-DIFF-2.2).
pub(crate) fn diff_words_with(
    old_text: &str,
    new_text: &str,
    work: &mut DiffWork,
) -> Vec<WordDiffHunk> {
    let hunks = diff_hunks(&split_words(old_text), &split_words(new_text), work);
    join_spaced_changes(hunks)
        .into_iter()
        .map(|(kind, tokens)| WordDiffHunk {
            kind,
            text: tokens.concat(),
        })
        .collect()
}

/// The word diff of two texts with a diff's own work allowance (RC-DIFF-2).
pub fn diff_words(old_text: &str, new_text: &str) -> Vec<WordDiffHunk> {
    diff_words_with(old_text, new_text, &mut DiffWork::default())
}

/// The diff of two sequences of items: equal, deleted and inserted runs in order (RC-DIFF-3).
pub fn diff_sequences<T: Clone + Eq + Hash>(
    old_items: &[T],
    new_items: &[T],
) -> Vec<SequenceDiffHunk<T>> {
    diff_hunks(old_items, new_items, &mut DiffWork::default())
        .into_iter()
        .map(|(kind, items)| SequenceDiffHunk { kind, items })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rebuild(hunks: &[LineDiffHunk], skip: DiffKind) -> Vec<String> {
        hunks
            .iter()
            .filter(|hunk| hunk.kind != skip)
            .flat_map(|hunk| hunk.lines.clone())
            .collect()
    }

    // RC-DIFF-1.1, 1.3: hunks rebuild both texts and carry line numbers.
    #[test]
    fn diffs_lines_with_numbers() {
        let old = "a\nb\nc\nd\n";
        let new = "a\nx\nc\nd\ne";
        let hunks = diff_lines(old, new);
        assert_eq!(rebuild(&hunks, DiffKind::Insert), split_lines(old));
        assert_eq!(rebuild(&hunks, DiffKind::Delete), split_lines(new));
        assert_eq!(
            hunks
                .iter()
                .map(|h| (h.kind, h.old_start, h.new_start))
                .collect::<Vec<_>>(),
            vec![
                (DiffKind::Equal, 1, 1),
                (DiffKind::Delete, 2, 2),
                (DiffKind::Insert, 3, 2),
                (DiffKind::Equal, 3, 3),
                (DiffKind::Insert, 5, 5),
            ]
        );
        assert_eq!(diff_lines("", ""), Vec::<LineDiffHunk>::new());
    }

    // RC-DIFF-1.2: line breaks.
    #[test]
    fn splits_lines() {
        assert_eq!(
            split_lines("one\r\ntwo\rthree\n"),
            vec!["one", "two", "three"]
        );
        assert_eq!(split_lines("one\n\n"), vec!["one", ""]);
    }

    // RC-DIFF-2.1, 2.3: whole words, and changes joined across spaces.
    #[test]
    fn diffs_words() {
        assert_eq!(
            split_words("héllo, wörld_1  x"),
            vec!["héllo", ",", " ", "wörld_1", "  ", "x"]
        );
        let hunks = diff_words("the quick brown fox", "the slow red fox");
        let kinds: Vec<_> = hunks.iter().map(|h| (h.kind, h.text.as_str())).collect();
        assert_eq!(
            kinds,
            vec![
                (DiffKind::Equal, "the "),
                (DiffKind::Delete, "quick brown"),
                (DiffKind::Insert, "slow red"),
                (DiffKind::Equal, " fox"),
            ]
        );
    }

    // RC-DIFF-2.2: diffs share one work allowance; once spent, a middle is replaced whole.
    #[test]
    fn a_shared_allowance_runs_out() {
        let mut work = DiffWork { remaining: 40 };
        let diff = |work: &mut DiffWork| diff_words_with("x a b y", "z a b w", work).len();
        let first = diff(&mut work);
        assert!(first > 2, "the shared words are found");
        while work.remaining > 0 {
            diff(&mut work);
        }
        assert_eq!(diff(&mut work), 2, "one deletion and one insertion");
    }

    // RC-DIFF-1.3: a long text with scattered changes keeps its shared lines.
    #[test]
    fn keeps_shared_lines_of_long_texts() {
        let old: Vec<String> = (0..5000).map(|n| format!("line {n}")).collect();
        let mut new = old.clone();
        for n in (0..5000).step_by(97) {
            new[n] = format!("changed {n}");
        }
        let hunks = diff_lines(&old.join("\n"), &new.join("\n"));
        let removed: usize = hunks
            .iter()
            .filter(|h| h.kind == DiffKind::Delete)
            .map(|h| h.lines.len())
            .sum();
        assert_eq!(removed, (0..5000).step_by(97).count());
    }

    // RC-DIFF-3.1: sequences.
    #[test]
    fn diffs_sequences() {
        let hunks = diff_sequences(&[1, 2, 3], &[1, 3, 4]);
        assert_eq!(
            hunks,
            vec![
                SequenceDiffHunk {
                    kind: DiffKind::Equal,
                    items: vec![1]
                },
                SequenceDiffHunk {
                    kind: DiffKind::Delete,
                    items: vec![2]
                },
                SequenceDiffHunk {
                    kind: DiffKind::Equal,
                    items: vec![3]
                },
                SequenceDiffHunk {
                    kind: DiffKind::Insert,
                    items: vec![4]
                },
            ]
        );
    }
}
