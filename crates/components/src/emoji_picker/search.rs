//! Emoji search: ranks entries by the emoji itself, shortcode, label and keyword (ui-components
//! `emoji-search.ts`; RC-EMOJI-PICKER-4.2).

use super::catalog::{EmojiEntry, plain_glyph};
use crate::common::sort::OrderOnce as _;
use crate::text_match::{MatchOptions, normalize_match_text};

/// How many matches the picker's search shows at most (RC-EMOJI-PICKER-2.1).
pub const EMOJI_SEARCH_LIMIT: usize = 60;

const GLYPH_WEIGHT: u32 = 120;
const SHORTCODE_WEIGHTS: [u32; 3] = [100, 80, 50];
const LABEL_WEIGHTS: [u32; 3] = [70, 60, 40];
const KEYWORD_WEIGHTS: [u32; 3] = [30, 25, 10];

fn fold(text: &str) -> String {
    normalize_match_text(
        text,
        MatchOptions {
            ignore_accents: true,
            ..MatchOptions::default()
        },
    )
}

/// One entry with the fields the search matches, folded once (no case, no accents).
#[derive(Clone, Debug)]
pub struct IndexedEmoji {
    entry: EmojiEntry,
    /// The plain glyph of a standard emoji, so a query of the emoji itself finds it.
    glyph: Option<String>,
    shortcodes: Vec<String>,
    label: String,
    keywords: Vec<String>,
}

/// The search index of `entries`; a picker builds it when its entries change, not per key
/// (`indexEmoji`).
pub fn index_emoji(entries: &[EmojiEntry]) -> Vec<IndexedEmoji> {
    entries
        .iter()
        .map(|entry| {
            let label = fold(&entry.label());
            match entry {
                EmojiEntry::Native(emoji) => IndexedEmoji {
                    entry: entry.clone(),
                    glyph: Some(plain_glyph(&emoji.unicode)),
                    shortcodes: emoji.shortcodes.iter().map(|s| fold(s)).collect(),
                    label,
                    keywords: emoji.keywords.iter().map(|s| fold(s)).collect(),
                },
                EmojiEntry::Custom(emoji) => IndexedEmoji {
                    entry: entry.clone(),
                    glyph: None,
                    shortcodes: vec![fold(&emoji.shortcode)],
                    label,
                    keywords: emoji.keywords.iter().map(|s| fold(s)).collect(),
                },
            }
        })
        .collect()
}

fn best_score<'a>(
    values: impl IntoIterator<Item = &'a String>,
    query: &str,
    weights: [u32; 3],
) -> u32 {
    let [exact, prefix, contains] = weights;
    let mut best = 0;
    for text in values {
        if text == query {
            return exact;
        }
        if text.starts_with(query) {
            best = best.max(prefix);
        } else if text.contains(query) {
            best = best.max(contains);
        }
    }
    best
}

fn score(item: &IndexedEmoji, query: &str, glyph: &str) -> u32 {
    if item.glyph.as_deref() == Some(glyph) {
        return GLYPH_WEIGHT;
    }
    best_score(&item.shortcodes, query, SHORTCODE_WEIGHTS)
        .max(best_score([&item.label], query, LABEL_WEIGHTS))
        .max(best_score(&item.keywords, query, KEYWORD_WEIGHTS))
}

/// The indexed entries matching `query`, best first and at most `limit`: the emoji itself (in
/// any skin tone), then shortcode, label and keyword matches, each exact, prefix, then
/// substring; ties sort by folded label. Case, accents and surrounding colons are ignored, and a
/// blank query matches nothing (`searchEmojiIndex`).
pub fn search_emoji_index(index: &[IndexedEmoji], query: &str, limit: usize) -> Vec<EmojiEntry> {
    let trimmed = query.trim().trim_matches(':');
    let normalized = fold(trimmed);
    if normalized.trim().is_empty() {
        return Vec::new();
    }
    let glyph = plain_glyph(trimmed);
    let mut matches: Vec<(u32, &IndexedEmoji)> = index
        .iter()
        .filter_map(|item| {
            let score = score(item, &normalized, &glyph);
            (score > 0).then_some((score, item))
        })
        .collect();
    matches.order_by(|(a, x), (b, y)| b.cmp(a).then_with(|| x.label.cmp(&y.label)));
    matches
        .into_iter()
        .take(limit)
        .map(|(_, item)| item.entry.clone())
        .collect()
}

/// The entries matching `query`, as [`search_emoji_index`] ranks them (`searchEmoji`).
pub fn search_emoji(entries: &[EmojiEntry], query: &str, limit: usize) -> Vec<EmojiEntry> {
    search_emoji_index(&index_emoji(entries), query, limit)
}
