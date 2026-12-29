//! Line, word and sequence diffs (RC-DIFF, ui-components `src/utils/diff.ts`): Myers' algorithm
//! with a search from both ends, in linear space, bounded by a shared work budget so no input
//! blocks a frame.

use std::collections::HashMap;
use std::hash::Hash;
use std::ops::Range;

use unicode_general_category::{GeneralCategory, get_general_category};

use crate::common::letters::{is_letter, is_mark};
use crate::common::part::{slice_part, str_part};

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

/// A run of tokens both sides share: where it starts on each, and its length.
#[derive(Clone, Copy)]
struct SharedRun {
    old: usize,
    new: usize,
    len: usize,
}

/// A hunk by the tokens it covers on the old side and on the new one. A deletion's new range and
/// an insertion's old range are empty, at the place of the change.
pub(crate) type RangeHunk = (DiffKind, Range<usize>, Range<usize>);

/// The furthest reach on each diagonal of one direction, and the diagonals trimmed off the grid.
struct Direction {
    reach: Vec<i64>,
    trim_start: i64,
    trim_end: i64,
}

struct Bisection<'a> {
    a: &'a [usize],
    b: &'a [usize],
    offset: i64,
    delta: i64,
    forward: Direction,
    backward: Direction,
}

impl Bisection<'_> {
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
fn find_split(a: &[usize], b: &[usize], work: &mut DiffWork) -> Option<(usize, usize)> {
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

/// The search for the runs two sequences of numbered tokens share.
struct SharedSearch<'w> {
    runs: Vec<SharedRun>,
    /// Whether each number stands in the part being compared; all unset between two comparisons.
    seen: Vec<bool>,
    work: &'w mut DiffWork,
}

impl SharedSearch<'_> {
    fn is_disjoint(&mut self, a: &[usize], b: &[usize]) -> bool {
        self.mark(a, true);
        let shared = b.iter().any(|&token| self.seen.get(token) == Some(&true));
        self.mark(a, false);
        !shared
    }

    fn mark(&mut self, tokens: &[usize], on: bool) {
        for &token in tokens {
            if let Some(seen) = self.seen.get_mut(token) {
                *seen = on;
            }
        }
    }

    /// Adds the `len` tokens shared from `(old, new)` on, to the last run when they go on from it.
    fn push(&mut self, (old, new): (usize, usize), len: usize) {
        match self.runs.last_mut() {
            Some(last) if (last.old + last.len, last.new + last.len) == (old, new) => {
                last.len += len;
            }
            _ if len > 0 => self.runs.push(SharedRun { old, new, len }),
            _ => {}
        }
    }

    /// Adds the runs `a` and `b` share, in order; the two start at `old` and `new` in the whole
    /// sequences.
    fn find(&mut self, a: &[usize], b: &[usize], (old, new): (usize, usize)) {
        self.work.remaining -= to_i64(a.len() + b.len());
        let prefix = a.iter().zip(b).take_while(|(x, y)| x == y).count();
        let (a, b) = (slice_part(a, prefix..), slice_part(b, prefix..));
        let backwards = a.iter().rev().zip(b.iter().rev());
        let suffix = backwards.take_while(|(x, y)| x == y).count();
        let a = slice_part(a, ..a.len() - suffix);
        let b = slice_part(b, ..b.len() - suffix);
        self.push((old, new), prefix);
        let (old, new) = (old + prefix, new + prefix);
        if !a.is_empty()
            && !b.is_empty()
            && !self.is_disjoint(a, b)
            && let Some((x, y)) = find_split(a, b, self.work)
        {
            self.find(slice_part(a, ..x), slice_part(b, ..y), (old, new));
            self.find(slice_part(a, x..), slice_part(b, y..), (old + x, new + y));
        }
        self.push((old + a.len(), new + b.len()), suffix);
    }
}

/// The runs two sequences share. Equal tokens get equal numbers first, so the search neither
/// hashes nor copies them.
fn shared_runs<T: Eq + Hash>(old: &[T], new: &[T], work: &mut DiffWork) -> Vec<SharedRun> {
    let mut numbers: HashMap<&T, usize> = HashMap::with_capacity(old.len());
    let mut number = |token| {
        let next = numbers.len();
        *numbers.entry(token).or_insert(next)
    };
    let a: Vec<usize> = old.iter().map(&mut number).collect();
    let b: Vec<usize> = new.iter().map(&mut number).collect();
    let mut search = SharedSearch {
        runs: Vec::new(),
        seen: vec![false; numbers.len()],
        work,
    };
    search.find(&a, &b, (0, 0));
    search.runs
}

/// The hunks around the shared runs of two sequences of these lengths: what lies between two runs
/// is one deletion followed by one insertion.
fn to_hunks(mut runs: Vec<SharedRun>, (old, new): (usize, usize)) -> Vec<RangeHunk> {
    runs.push(SharedRun { old, new, len: 0 });
    let mut hunks = Vec::new();
    let (mut old, mut new) = (0, 0);
    for run in runs {
        hunks.push((DiffKind::Delete, old..run.old, new..new));
        hunks.push((DiffKind::Insert, run.old..run.old, new..run.new));
        (old, new) = (run.old + run.len, run.new + run.len);
        hunks.push((DiffKind::Equal, run.old..old, run.new..new));
    }
    hunks.retain(|(_, old, new)| !old.is_empty() || !new.is_empty());
    hunks
}

/// The diff of two sequences by the places of their items (RC-DIFF-3).
pub(crate) fn diff_ranges<T: Eq + Hash>(old: &[T], new: &[T]) -> Vec<RangeHunk> {
    let runs = shared_runs(old, new, &mut DiffWork::default());
    to_hunks(runs, (old.len(), new.len()))
}

/// The items a hunk covers: the new side's for an insertion, else the old side's.
pub(crate) fn hunk_items<'t, T>(hunk: RangeHunk, old: &'t [T], new: &'t [T]) -> &'t [T] {
    match hunk {
        (DiffKind::Insert, _, range) => slice_part(new, range),
        (DiffKind::Equal | DiffKind::Delete, range, _) => slice_part(old, range),
    }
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
        lines.push(str_part(rest, ..at).to_owned());
        let skip = if str_part(rest, at..).starts_with("\r\n") {
            2
        } else {
            1
        };
        rest = str_part(rest, at + skip..);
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
    let (old, new) = (split_lines(old_text), split_lines(new_text));
    diff_ranges(&old, &new)
        .into_iter()
        .map(|hunk| LineDiffHunk {
            kind: hunk.0,
            old_start: hunk.1.start + 1,
            new_start: hunk.2.start + 1,
            lines: hunk_items(hunk, &old, &new).to_vec(),
        })
        .collect()
}

pub(crate) fn is_word_char(character: char) -> bool {
    character == '_'
        || is_letter(character)
        || is_mark(character)
        || matches!(
            get_general_category(character),
            GeneralCategory::DecimalNumber
                | GeneralCategory::LetterNumber
                | GeneralCategory::OtherNumber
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
            tokens.push(str_part(text, start..start + character.len_utf8()));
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
        tokens.push(str_part(text, start..end));
    }
    tokens
}

/// The word diff of two texts: equal, deleted and inserted runs of text in order (RC-DIFF-2).
/// `work` bounds the comparisons it makes, and those of the diffs it is shared with (RC-DIFF-2.2).
pub(crate) fn diff_words_with(
    old_text: &str,
    new_text: &str,
    work: &mut DiffWork,
) -> Vec<WordDiffHunk> {
    let (old, new) = (split_words(old_text), split_words(new_text));
    let ends = (old.len(), new.len());
    let mut runs = shared_runs(&old, &new, work);
    // A run of only spaces between two changes goes with them (RC-DIFF-2.3).
    runs.retain(|run| {
        let end = (run.old + run.len, run.new + run.len);
        let words = slice_part(&old, run.old..end.0);
        (run.old, run.new) == (0, 0)
            || end == ends
            || words.iter().any(|token| !token.trim().is_empty())
    });
    to_hunks(runs, ends)
        .into_iter()
        .map(|hunk| WordDiffHunk {
            kind: hunk.0,
            text: hunk_items(hunk, &old, &new).concat(),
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
    diff_ranges(old_items, new_items)
        .into_iter()
        .map(|hunk| SequenceDiffHunk {
            kind: hunk.0,
            items: hunk_items(hunk, old_items, new_items).to_vec(),
        })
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
        // What one diff takes of the allowance, so that a shared one ends where it always did.
        let mut work = DiffWork { remaining: 1000 };
        diff(&mut work);
        assert_eq!(work.remaining, 951);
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
