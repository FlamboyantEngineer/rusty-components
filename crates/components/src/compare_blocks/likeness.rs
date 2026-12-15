//! The cheap bound `compare_blocks`' pairing checks before a similarity diff (RC-REDLINE-COMPARE-1.2):
//! the heaviest word sequence two texts share, in order (after ui-components'
//! `compare-blocks-likeness.ts`).

use std::collections::HashMap;

use crate::diff::{is_word_char, split_words};

/// A text's words in order, by an id shared across the texts weighed together, and their
/// lengths in bytes.
#[derive(Clone, Debug, Default)]
pub(super) struct WordSequence {
    ids: Vec<usize>,
    lengths: Vec<usize>,
    /// The bytes of the text's spaces and punctuation.
    separator_length: usize,
    /// The text's whole length.
    length: usize,
}

impl WordSequence {
    /// The number of words.
    pub(super) fn words(&self) -> usize {
        self.ids.len()
    }

    /// The text's whole length.
    pub(super) fn length(&self) -> usize {
        self.length
    }
}

/// Reads texts into word sequences whose ids are shared by every text it has read.
#[derive(Default)]
pub(super) struct WordReader {
    ids: HashMap<String, usize>,
}

impl WordReader {
    pub(super) fn read(&mut self, text: &str) -> WordSequence {
        let mut sequence = WordSequence {
            length: text.len(),
            ..WordSequence::default()
        };
        for token in split_words(text) {
            if !token.chars().all(is_word_char) {
                sequence.separator_length += token.len();
                continue;
            }
            let next = self.ids.len();
            let id = *self.ids.entry(token.to_owned()).or_insert(next);
            sequence.ids.push(id);
            sequence.lengths.push(token.len());
        }
        sequence
    }
}

/// The most word bytes two sequences keep in the same order (a heaviest common subsequence),
/// found from the matching word pairs alone (Hunt and Szymanski, with a prefix-maximum tree), or
/// `None` once more than `max_matches` pairs match, where it would cost more than a diff.
fn heaviest_common_words(a: &WordSequence, b: &WordSequence, max_matches: usize) -> Option<usize> {
    // The positions of each word of `b`, last first.
    let mut positions: HashMap<usize, Vec<usize>> = HashMap::new();
    for (index, id) in b.ids.iter().enumerate().rev() {
        positions.entry(*id).or_default().push(index);
    }
    let matches: usize = a
        .ids
        .iter()
        .map(|id| positions.get(id).map_or(0, Vec::len))
        .sum();
    if matches > max_matches {
        return None;
    }
    // tree[i] holds the heaviest sequence ending at or before a run of b's positions, 1-based.
    let mut tree = vec![0_usize; b.ids.len() + 1];
    let best = |tree: &[usize], end: usize| {
        let mut found = 0;
        let mut index = end;
        while index > 0 {
            found = found.max(tree[index]);
            index &= index - 1;
        }
        found
    };
    for (id, weight) in a.ids.iter().zip(&a.lengths) {
        // Last position first, so one word of `a` never extends a sequence it has just ended.
        for &position in positions.get(id).map_or(&[][..], Vec::as_slice) {
            let value = best(&tree, position) + weight;
            let mut index = position + 1;
            while index < tree.len() {
                if tree[index] < value {
                    tree[index] = value;
                }
                index += index & index.wrapping_neg();
            }
        }
    }
    Some(best(&tree, b.ids.len()))
}

/// How much of two texts a word diff could keep, and would likely keep, in bytes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct KeptCharacters {
    /// The most it can keep: the heaviest shared word sequence and every space and punctuation
    /// mark the shorter side holds.
    pub(super) most: usize,
    /// What it likely keeps: the heaviest shared word sequence, with the texts' spaces and
    /// punctuation in the same proportion as their words.
    pub(super) likely: f64,
}

/// How much of two texts a word diff can keep and likely keeps; `None` when counting it would
/// cost more than a diff.
pub(super) fn kept_characters(
    a: &WordSequence,
    b: &WordSequence,
    max_matches: usize,
) -> Option<KeptCharacters> {
    let words = heaviest_common_words(a, b, max_matches)?;
    let separators = a.separator_length.min(b.separator_length);
    let word_bytes = a.length - a.separator_length + b.length - b.separator_length;
    let likely = if word_bytes == 0 {
        separators as f64
    } else {
        (words * (a.length + b.length)) as f64 / word_bytes as f64
    };
    Some(KeptCharacters {
        most: words + separators,
        likely,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heaviest_shared_words_in_order() {
        let mut reader = WordReader::default();
        let a = reader.read("alpha beta gamma");
        let b = reader.read("gamma alpha beta");
        // "alpha beta" (9 bytes) beats "gamma" (5).
        assert_eq!(heaviest_common_words(&a, &b, 100), Some(9));
        assert_eq!(heaviest_common_words(&a, &b, 1), None);
        let kept = kept_characters(&a, &b, 100).expect("few matches");
        assert_eq!(kept.most, 11);
    }
}
