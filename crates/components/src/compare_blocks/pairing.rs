//! Pairs the similar blocks of a change run in `compare_blocks` (RC-REDLINE-COMPARE-1.2),
//! weighing a bounded number of candidates per block (after ui-components'
//! `compare-blocks-pairing.ts`).

use std::collections::{HashMap, HashSet};

use super::{
    Alignment, ChangeRun,
    likeness::{WordReader, WordSequence, kept_characters},
};
use crate::diff::{DiffKind, DiffWork, diff_words_with, split_words};

/// Paired blocks without ids share at least this fraction of their characters.
const SIMILARITY_THRESHOLD: f64 = 0.5;
/// The most word diffs a deleted block runs against inserted blocks while looking for its pair.
const MAX_SIMILARITY_DIFFS: usize = 8;
/// How many inserted blocks right after the last pair each deleted block always considers.
const NEARBY_CANDIDATES: usize = 16;
/// A word more inserted blocks of a run hold than this is too common to find candidates by.
const MAX_WORD_BLOCKS: usize = 64;
/// The most inserted blocks a deleted block considers while looking for its pair, nearest first.
const MAX_CANDIDATES: usize = 128;
/// The most candidates a deleted block weighs by the words they share in order.
const MAX_WEIGHED: usize = 2 * MAX_SIMILARITY_DIFFS;
/// The token comparisons one similarity diff may make: twice the square of the two texts'
/// tokens, at least sixteen per character, at most `MAX_DIFF_WORK`.
const COMPARISONS_PER_CHARACTER: i64 = 16;
const MAX_DIFF_WORK: i64 = 2_000_000;
/// The token comparisons all the similarity diffs of one comparison make together.
pub(super) const MAX_PAIRING_WORK: i64 = 25_000_000;
/// The most matching word pairs the ordered bound counts, per word of the two texts.
const MATCHES_PER_WORD: usize = 32;

/// The fraction of the two texts their word diff keeps, at least, or `None` when the
/// comparison's total ran out before the diff settled. Each diff has its own allowance; a pair
/// the diff cannot settle within it counts as unlike.
fn measure_similarity(old_text: &str, new_text: &str, total: &mut DiffWork) -> Option<f64> {
    let length = old_text.len() + new_text.len();
    if length == 0 {
        return Some(1.0);
    }
    let tokens = i64::try_from(split_words(old_text).len() + split_words(new_text).len())
        .unwrap_or(i64::MAX);
    let length_work = i64::try_from(length).unwrap_or(i64::MAX);
    let own = MAX_DIFF_WORK.min(
        (COMPARISONS_PER_CHARACTER.saturating_mul(length_work))
            .max(tokens.saturating_mul(tokens).saturating_mul(2)),
    );
    let allowance = own.min(total.remaining);
    let mut work = DiffWork {
        remaining: allowance,
    };
    let kept: usize = diff_words_with(old_text, new_text, &mut work)
        .iter()
        .filter(|hunk| hunk.kind == DiffKind::Equal)
        .map(|hunk| hunk.text.len())
        .sum();
    total.remaining -= allowance - work.remaining;
    if work.remaining <= 0 && allowance < own {
        return None;
    }
    Some((2 * kept) as f64 / length as f64)
}

/// How much of the two texts a word diff likely keeps, judged from the words they share in
/// order; `None` when those words, with all the spaces and punctuation of the shorter side,
/// cannot reach the threshold. `NaN` when counting would cost more than a diff.
fn likely_similarity(old_words: &WordSequence, new_words: &WordSequence) -> Option<f64> {
    let max_matches = MATCHES_PER_WORD * (old_words.words() + new_words.words());
    let length = (old_words.length() + new_words.length()) as f64;
    let Some(kept) = kept_characters(old_words, new_words, max_matches) else {
        return Some(f64::NAN);
    };
    if (2 * kept.most) as f64 / length < SIMILARITY_THRESHOLD {
        return None;
    }
    Some(2.0 * kept.likely / length)
}

/// How many times a text holds each of its word tokens.
type TokenCounts = HashMap<String, usize>;

fn count_tokens(text: &str) -> TokenCounts {
    let mut counts = TokenCounts::new();
    for token in split_words(text) {
        *counts.entry(token.to_owned()).or_default() += 1;
    }
    counts
}

/// A block's text with its token counts and its words in order.
struct Entry {
    length: usize,
    counts: TokenCounts,
    words: WordSequence,
}

/// Whether two texts could reach the similarity threshold, checked without a diff: a word diff
/// keeps at most the shorter text, and at most the tokens both texts hold, as often as both do.
#[expect(
    clippy::iter_over_hash_type,
    reason = "a sum of shared lengths does not depend on the order it is added in"
)]
fn could_be_similar(old: &Entry, new: &Entry) -> bool {
    let needed = SIMILARITY_THRESHOLD * (old.length + new.length) as f64;
    if ((2 * old.length.min(new.length)) as f64) < needed {
        return false;
    }
    let (fewer, more) = if old.counts.len() <= new.counts.len() {
        (&old.counts, &new.counts)
    } else {
        (&new.counts, &old.counts)
    };
    let mut shared = 0;
    for (token, count) in fewer {
        shared += (*count).min(more.get(token).copied().unwrap_or(0)) * token.len();
        if (2 * shared) as f64 >= needed {
            return true;
        }
    }
    false
}

/// Each block's entry, read once, on first use.
struct TokenCache<'b> {
    texts: Vec<&'b str>,
    entries: HashMap<usize, Entry>,
}

impl<'b> TokenCache<'b> {
    fn new(texts: Vec<&'b str>) -> Self {
        Self {
            texts,
            entries: HashMap::new(),
        }
    }

    fn get(&mut self, index: usize, reader: &mut WordReader) -> &Entry {
        let text = self.texts.get(index).copied().unwrap_or_default();
        self.entries.entry(index).or_insert_with(|| Entry {
            length: text.len(),
            counts: count_tokens(text),
            words: reader.read(text),
        })
    }
}

/// An inserted block a deleted block may pair with: run position, index and likely likeness.
struct Candidate {
    inserted: usize,
    new_index: usize,
    likely: f64,
}

/// The run's positions a deleted block considers, from `from` on: the next few after the last
/// pair, and those holding one of its words that few inserted blocks hold, at most
/// `MAX_CANDIDATES`, the nearest ones; those holding more of its few-held words first, then the
/// nearer ones.
#[expect(
    clippy::iter_over_hash_type,
    reason = "hits are counted per position; the order of the words does not change the counts"
)]
fn find_candidates(
    counts: &TokenCounts,
    words: &HashMap<String, Vec<usize>>,
    from: usize,
    end: usize,
) -> Vec<usize> {
    let mut hits: HashMap<usize, usize> = HashMap::new();
    for position in from..end.min(from + NEARBY_CANDIDATES) {
        hits.insert(position, 0);
    }
    for token in counts.keys() {
        let Some(list) = words.get(token) else {
            continue;
        };
        if list.len() > MAX_WORD_BLOCKS {
            continue;
        }
        for &position in list {
            if position >= from {
                *hits.entry(position).or_default() += 1;
            }
        }
    }
    let mut positions: Vec<usize> = hits.keys().copied().collect();
    positions.sort_unstable();
    positions.truncate(MAX_CANDIDATES);
    positions.sort_by(|a, b| hits.get(b).cmp(&hits.get(a)).then(a.cmp(b)));
    positions
}

/// Pairs the deleted and inserted blocks of a run that have no ids and read alike, in order:
/// each deleted block takes a similar inserted block after the last one taken, the likeliest
/// first. Answers the pairs as positions in the run's deleted and inserted lists.
#[expect(
    clippy::iter_over_hash_type,
    reason = "each word's list is ordered by position, whatever order the words come in"
)]
pub(super) fn pair_similar(alignment: &mut Alignment<'_>, run: &ChangeRun) -> Vec<(usize, usize)> {
    let old_blocks = alignment.old_blocks;
    let new_blocks = alignment.new_blocks;
    let moved_from: HashSet<usize> = alignment.moved_from.keys().copied().collect();
    let is_candidate = |new_index: usize| {
        new_blocks
            .get(new_index)
            .is_some_and(|block| block.id.is_none())
            && !moved_from.contains(&new_index)
    };
    let mut reader = WordReader::default();
    let mut old_tokens = TokenCache::new(old_blocks.iter().map(|b| b.text.as_str()).collect());
    let mut new_tokens = TokenCache::new(new_blocks.iter().map(|b| b.text.as_str()).collect());
    // The run's positions of the inserted blocks free to pair that hold each word, in order.
    let mut words: HashMap<String, Vec<usize>> = HashMap::new();
    for (position, &new_index) in run.inserted.iter().enumerate() {
        if !is_candidate(new_index) {
            continue;
        }
        for token in new_tokens.get(new_index, &mut reader).counts.keys() {
            let list = words.entry(token.clone()).or_default();
            if list.len() <= MAX_WORD_BLOCKS {
                list.push(position);
            }
        }
    }
    let mut pairs = Vec::new();
    let mut from = 0;
    for (deleted, &old_index) in run.deleted.iter().enumerate() {
        let Some(old_block) = old_blocks.get(old_index) else {
            continue;
        };
        if old_block.id.is_some() || alignment.moved_to.contains_key(&old_index) {
            continue;
        }
        let positions = {
            let entry = old_tokens.get(old_index, &mut reader);
            find_candidates(&entry.counts, &words, from, run.inserted.len())
        };
        let mut ranked = Vec::new();
        let mut weighed = 0;
        for inserted in positions {
            if weighed == MAX_WEIGHED {
                break;
            }
            let Some(&new_index) = run.inserted.get(inserted) else {
                continue;
            };
            if !is_candidate(new_index) {
                continue;
            }
            new_tokens.get(new_index, &mut reader);
            let old_entry = old_tokens.get(old_index, &mut reader);
            let Some(new_entry) = new_tokens.entries.get(&new_index) else {
                continue;
            };
            if !could_be_similar(old_entry, new_entry) {
                continue;
            }
            weighed += 1;
            if let Some(likely) = likely_similarity(&old_entry.words, &new_entry.words) {
                ranked.push(Candidate {
                    inserted,
                    new_index,
                    likely,
                });
            }
        }
        let rank = |candidate: &Candidate| {
            if candidate.likely.is_nan() {
                -1.0
            } else {
                candidate.likely
            }
        };
        ranked.sort_by(|a, b| rank(b).total_cmp(&rank(a)));
        for candidate in ranked.iter().take(MAX_SIMILARITY_DIFFS) {
            let Some(new_block) = new_blocks.get(candidate.new_index) else {
                continue;
            };
            let similarity = if alignment.pairing_work.remaining > 0 {
                measure_similarity(
                    &old_block.text,
                    &new_block.text,
                    &mut alignment.pairing_work,
                )
            } else {
                None
            };
            let fallback = if candidate.likely.is_nan() {
                0.0
            } else {
                candidate.likely
            };
            if similarity.unwrap_or(fallback) < SIMILARITY_THRESHOLD {
                continue;
            }
            pairs.push((deleted, candidate.inserted));
            from = candidate.inserted + 1;
            break;
        }
    }
    pairs
}
