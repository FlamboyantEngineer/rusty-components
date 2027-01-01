//! Text match: marks a query's terms inside a label, and the pure helpers that find them
//! (RC-TEXT-MATCH-1, RC-TEXT-MATCH-2).
//!
//! Matching folds case, composition and the separators `/`, `_` and `-`, and optionally accents.
//! Ranges are byte offsets into the original text on whole characters: a range never ends inside
//! a letter's combining marks.

use crate::common::memory;
use crate::common::part::str_part;
use crate::common::sort::OrderOnce as _;
use crate::common::{access::info_labeled, setters};
use std::ops::Range;

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, Response, Role, Sense, Ui, Widget};
use rusty_theme::{Theme, Weight};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// At most this many distinct terms are searched (RC-TEXT-MATCH-1.5).
pub const MAX_MATCH_TERMS: usize = 64;

/// How text and terms are compared.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct MatchOptions {
    /// A term matches only where a word starts, and a term shorter than three characters must
    /// also end the word (RC-TEXT-MATCH-1.3).
    pub match_words: bool,
    /// Accented letters match their base letters, and the dotless `ı` matches `i`
    /// (RC-TEXT-MATCH-1.4).
    pub ignore_accents: bool,
}

/// How the library's collection filters compare text: without case, composition or accents.
pub(crate) const FILTER_MATCH: MatchOptions = MatchOptions {
    match_words: false,
    ignore_accents: true,
};

/// `text` as [`FILTER_MATCH`] compares it.
pub(crate) fn fold_loose(text: &str) -> String {
    normalize_match_text(text, FILTER_MATCH)
}

/// The test a collection filter makes of its texts: they hold every word of `query`, in any order.
/// `None` for a query without words, which filters nothing.
pub(crate) fn text_filter(query: &str) -> Option<impl Fn(&str) -> bool + use<>> {
    let terms = split_match_terms(query, FILTER_MATCH);
    (!terms.is_empty()).then(|| terms_matcher(&terms, FILTER_MATCH))
}

/// One hit: `range` of the original text matched the term at index `term`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchRange {
    /// Byte offsets into the original text, on character boundaries.
    pub range: Range<usize>,
    /// The index of the matching term; a merged range keeps the first one's.
    pub term: usize,
}

/// Whether `c` continues the letter before it: a combining mark or a Hangul vowel or final jamo.
fn continues_cluster(c: char) -> bool {
    is_combining_mark(c) || ('\u{1160}'..='\u{11FF}').contains(&c)
}

/// Hands `push` the letters of `decomposed` text without their marks, composed again: a Hangul
/// syllable is one letter, not the jamo it decomposes to. Compiled once: composing sorts marks.
pub(crate) fn for_bare_letters(
    decomposed: &mut dyn Iterator<Item = char>,
    push: &mut dyn FnMut(char),
) {
    let letters = decomposed.filter(|c| !is_combining_mark(*c));
    letters.nfc().for_each(push);
}

fn fold_cluster(cluster: &str, options: MatchOptions, out: &mut String) {
    // One byte is one ASCII character: it composes to itself and has no accent to drop.
    if let [byte] = cluster.as_bytes() {
        push_folded_char(char::from(*byte), out);
        return;
    }
    let composed: String = cluster.nfc().collect();
    if options.ignore_accents {
        // Composed again: a Hangul syllable is one letter, not the jamo it decomposes to.
        for_bare_letters(&mut composed.nfd(), &mut |c| {
            let c = if c == 'ı' { 'i' } else { c };
            push_folded_char(c, out);
        });
    } else {
        for c in composed.chars() {
            push_folded_char(c, out);
        }
    }
}

fn push_folded_char(c: char, out: &mut String) {
    match c {
        '/' | '_' | '-' => out.push(' '),
        'ς' => out.push('σ'),
        _ => out.extend(c.to_lowercase()),
    }
}

/// `text` with case, accents and the width and kana of its letters folded away and nothing else, as
/// React Aria's collator compares at the base sensitivity; a match's fold also takes separators for
/// spaces. A letter with a stroke and a ligature, which do not decompose, read as
/// their base letters too.
pub(crate) fn fold_base(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    let mut folded = String::with_capacity(text.len());
    let mut push = |c| {
        match c {
            'ς' => folded.push('σ'),
            'ı' => folded.push('i'),
            'ł' => folded.push('l'),
            'ø' => folded.push('o'),
            'đ' | 'ð' => folded.push('d'),
            'ħ' => folded.push('h'),
            'ß' => folded.push_str("ss"),
            'æ' => folded.push_str("ae"),
            'œ' => folded.push_str("oe"),
            // Katakana stands 0x60 after hiragana.
            'ァ'..='ヶ' => folded.push(char::from_u32(u32::from(c) - 0x60).unwrap_or(c)),
            _ => folded.push(c),
        }
    };
    for_bare_letters(&mut text.nfkd(), &mut |c| {
        c.to_lowercase().for_each(&mut push);
    });
    folded
}

/// The characters of `text` without case, composition or accents, as [`FILTER_MATCH`] folds
/// them but keeping separators, each with the index of the character of `text` that starts its
/// cluster.
pub(crate) fn fold_letters(text: &str) -> Vec<(char, usize)> {
    let mut folded = Vec::with_capacity(text.len());
    let mut at = 0;
    for cluster in clusters(text) {
        let cluster = str_part(text, cluster);
        let mut push = |c: char| match c {
            'ς' => folded.push(('σ', at)),
            'ı' => folded.push(('i', at)),
            _ => folded.extend(c.to_lowercase().map(|c| (c, at))),
        };
        if cluster.is_ascii() {
            cluster.chars().for_each(&mut push);
        } else {
            let composed: String = cluster.nfc().collect();
            for_bare_letters(&mut composed.nfd(), &mut push);
        }
        at += cluster.chars().count();
    }
    folded
}

/// The text's letters split into clusters (a letter and the marks that continue it), each with
/// its byte range in the original.
fn clusters(text: &str) -> Vec<Range<usize>> {
    let mut clusters: Vec<Range<usize>> = Vec::new();
    for (start, c) in text.char_indices() {
        let end = start + c.len_utf8();
        match clusters.last_mut() {
            Some(last) if continues_cluster(c) => last.end = end,
            _ => clusters.push(start..end),
        }
    }
    clusters
}

/// Lower-cases `text`, composes its letters with their marks, folds a final sigma and turns
/// `/`, `_` and `-` into spaces; with `ignore_accents` it also drops accents (RC-TEXT-MATCH-1.1).
pub fn normalize_match_text(text: &str, options: MatchOptions) -> String {
    if text.is_ascii() {
        // ASCII folds byte by byte: lower case, and `/`, `_` and `-` to spaces.
        return text
            .bytes()
            .map(|byte| match byte {
                b'/' | b'_' | b'-' => ' ',
                _ => char::from(byte.to_ascii_lowercase()),
            })
            .collect();
    }
    normalize_clusters(text, options)
}

/// [`normalize_match_text`] cluster by cluster, for any text.
fn normalize_clusters(text: &str, options: MatchOptions) -> String {
    let mut out = String::with_capacity(text.len());
    for cluster in clusters(text) {
        fold_cluster(str_part(text, cluster), options, &mut out);
    }
    out
}

/// The query's distinct normalized terms, split on whitespace, in first-seen order, at most
/// [`MAX_MATCH_TERMS`] (RC-TEXT-MATCH-1.1, RC-TEXT-MATCH-1.5).
pub fn split_match_terms(query: &str, options: MatchOptions) -> Vec<String> {
    let mut terms: Vec<String> = Vec::new();
    for word in normalize_match_text(query, options).split_whitespace() {
        if terms.len() == MAX_MATCH_TERMS {
            break;
        }
        if !terms.iter().any(|term| term == word) {
            terms.push(word.to_owned());
        }
    }
    terms
}

/// The terms folded, each distinct one once under its first index, at most
/// [`MAX_MATCH_TERMS`] of them; empty terms stay (they match nothing).
fn folded_terms<S: AsRef<str>>(terms: &[S], options: MatchOptions) -> Vec<(usize, String)> {
    let mut folded: Vec<(usize, String)> = Vec::new();
    for (index, term) in terms.iter().enumerate() {
        let term = normalize_match_text(term.as_ref(), options);
        if folded.iter().any(|(_, seen)| *seen == term) {
            continue;
        }
        if folded.len() == MAX_MATCH_TERMS {
            break;
        }
        folded.push((index, term));
    }
    folded
}

/// A text folded letter by letter, with the way back to the original.
#[derive(Clone, Debug, Default)]
pub(crate) struct Folded {
    pub(crate) text: String,
    /// None for ASCII text, whose every letter folds to one byte in its own place.
    letters: Option<Letters>,
}

/// For each folded byte, the cluster it came from.
#[derive(Clone, Debug, Default)]
struct Letters {
    cluster_of: Vec<usize>,
    starts: Vec<bool>,
    ends: Vec<bool>,
    clusters: Vec<Range<usize>>,
}

impl Folded {
    fn new(original: &str, options: MatchOptions) -> Self {
        Self::by(original, |cluster, out| fold_cluster(cluster, options, out))
    }

    /// `original` folded by `fold`, which appends a cluster (a letter with its marks) folded, and
    /// turns one ASCII character into one.
    pub(crate) fn by(original: &str, fold: impl Fn(&str, &mut String)) -> Self {
        let clusters = clusters(original);
        let mut text = String::with_capacity(original.len());
        if original.is_ascii() {
            for cluster in clusters {
                fold(str_part(original, cluster), &mut text);
            }
            return Self {
                text,
                letters: None,
            };
        }
        let mut cluster_of = Vec::with_capacity(original.len());
        let mut starts = Vec::with_capacity(original.len() + 1);
        let mut ends = vec![true];
        for (index, cluster) in clusters.iter().enumerate() {
            let before = text.len();
            fold(str_part(original, cluster.clone()), &mut text);
            for byte in before..text.len() {
                cluster_of.push(index);
                starts.push(byte == before);
                ends.push(byte + 1 == text.len());
            }
        }
        starts.push(true);
        Self {
            text,
            letters: Some(Letters {
                cluster_of,
                starts,
                ends,
                clusters,
            }),
        }
    }

    /// The original range of folded bytes `start..end`, when they cover whole clusters.
    pub(crate) fn original(&self, start: usize, end: usize) -> Option<Range<usize>> {
        if end <= start {
            return None;
        }
        let Some(letters) = &self.letters else {
            return Some(start..end);
        };
        if !*letters.starts.get(start)? || !*letters.ends.get(end)? {
            return None;
        }
        let first = letters.clusters.get(*letters.cluster_of.get(start)?)?;
        let last = letters.clusters.get(*letters.cluster_of.get(end - 1)?)?;
        Some(first.start..last.end)
    }
}

fn word_char(c: char) -> bool {
    c.is_alphanumeric() || continues_cluster(c)
}

/// Whether a match of `range` in `text` starts a word, and, for a term shorter than three
/// characters, also ends it (RC-TEXT-MATCH-1.3).
pub fn is_word_match_at(text: &str, range: Range<usize>, term_chars: usize) -> bool {
    let starts_word = str_part(text, ..range.start)
        .chars()
        .next_back()
        .is_none_or(|c| !word_char(c));
    let ends_word = term_chars >= 3
        || str_part(text, range.end..)
            .chars()
            .next()
            .is_none_or(|c| !word_char(c));
    starts_word && ends_word
}

/// The next hit of the folded `term` in `folded` at or after folded byte `from`: its original
/// range and where the search continues.
fn next_hit(
    folded: &Folded,
    text: &str,
    term: &str,
    mut from: usize,
    options: MatchOptions,
) -> Option<(Range<usize>, usize)> {
    let chars = term.chars().count();
    while let Some(offset) = str_part(&folded.text, from..).find(term) {
        let start = from + offset;
        let end = start + term.len();
        let hit = folded
            .original(start, end)
            .filter(|range| !options.match_words || is_word_match_at(text, range.clone(), chars));
        if let Some(range) = hit {
            return Some((range, end));
        }
        from = start
            + str_part(&folded.text, start..)
                .chars()
                .next()
                .map_or(1, char::len_utf8);
    }
    None
}

/// Every hit of the terms in `text`, left to right per term, sorted, overlapping or touching
/// hits merged under the first one's term (RC-TEXT-MATCH-1.2).
pub fn find_term_ranges<S: AsRef<str>>(
    text: &str,
    terms: &[S],
    options: MatchOptions,
) -> Vec<MatchRange> {
    let terms = folded_terms(terms, options);
    if terms.iter().all(|(_, term)| term.is_empty()) {
        return Vec::new();
    }
    let folded = Folded::new(text, options);
    let mut hits: Vec<MatchRange> = Vec::new();
    for (index, term) in terms.iter().filter(|(_, term)| !term.is_empty()) {
        let mut from = 0;
        while let Some((range, next)) = next_hit(&folded, text, term, from, options) {
            hits.push(MatchRange {
                range,
                term: *index,
            });
            from = next;
        }
    }
    hits.order_by_key(|hit| (hit.range.start, hit.term));
    let mut merged: Vec<MatchRange> = Vec::with_capacity(hits.len());
    for hit in hits {
        match merged.last_mut() {
            Some(last) if hit.range.start <= last.range.end => {
                last.range.end = last.range.end.max(hit.range.end);
            }
            _ => merged.push(hit),
        }
    }
    merged
}

/// Whether every term occurs in `text`; no terms means no filter, so every text matches, and an
/// empty term matches nothing (RC-TEXT-MATCH-1.2).
pub fn text_matches_terms<S: AsRef<str>>(text: &str, terms: &[S], options: MatchOptions) -> bool {
    terms_matcher(terms, options)(text)
}

/// [`text_matches_terms`] for many texts: the terms are folded once.
pub(crate) fn terms_matcher<S: AsRef<str>>(
    terms: &[S],
    options: MatchOptions,
) -> impl Fn(&str) -> bool + use<S> {
    let terms = folded_terms(terms, options);
    let matchable = terms.iter().all(|(_, term)| !term.is_empty());
    move |text| {
        if !matchable {
            return false;
        }
        let folded = Folded::new(text, options);
        terms
            .iter()
            .all(|(_, term)| next_hit(&folded, text, term, 0, options).is_some())
    }
}

/// Marks in `held` the terms that a text holds, folding the terms once: for texts in pieces, whose
/// terms may stand in different ones.
pub(crate) fn term_marker<S: AsRef<str>>(
    terms: &[S],
    options: MatchOptions,
) -> impl Fn(&str, &mut [bool]) {
    let terms = folded_terms(terms, options);
    move |text, held| {
        if held.iter().all(|held| *held) {
            return;
        }
        let folded = Folded::new(text, options);
        for ((_, term), held) in terms.iter().zip(held) {
            *held |= !term.is_empty() && next_hit(&folded, text, term, 0, options).is_some();
        }
    }
}

/// A query that [`TextMatch`] labels mark: its terms and how they match. Publish it to a region
/// with [`with_text_match`], or give it to one label with [`TextMatch::query`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextMatchQuery {
    terms: Vec<String>,
    options: MatchOptions,
}

impl TextMatchQuery {
    /// The query's terms, split on whitespace.
    pub fn new(query: &str) -> Self {
        Self::with_options(query, MatchOptions::default())
    }

    /// The query's terms, matched with `options`.
    pub fn with_options(query: &str, options: MatchOptions) -> Self {
        Self {
            terms: split_match_terms(query, options),
            options,
        }
    }

    /// The distinct normalized terms.
    pub fn terms(&self) -> &[String] {
        &self.terms
    }

    /// How the terms match.
    pub fn options(&self) -> MatchOptions {
        self.options
    }

    /// Whether every term occurs in `text` (an empty query matches everything), for hosts that
    /// filter rows by the same rule the marks use.
    pub fn matches(&self, text: &str) -> bool {
        text_matches_terms(text, &self.terms, self.options)
    }

    /// The hits in `text`.
    pub fn ranges(&self, text: &str) -> Vec<MatchRange> {
        find_term_ranges(text, &self.terms, self.options)
    }
}

#[cfg(feature = "code")]
/// The query [`with_text_match`] published, if any, and only while it has terms.
pub(crate) fn published_query(ctx: &egui::Context) -> Option<TextMatchQuery> {
    memory::load::<TextMatchQuery>(ctx, query_id()).filter(|query| !query.terms.is_empty())
}

fn query_id() -> egui::Id {
    egui::Id::unique("rusty-components-text-match-query")
}

/// Runs `content` with `query` published, so every [`TextMatch`] in it marks the query's terms;
/// the enclosing query comes back afterwards (RC-TEXT-MATCH-2.3).
pub fn with_text_match<R>(
    ui: &mut Ui,
    query: &TextMatchQuery,
    content: impl FnOnce(&mut Ui) -> R,
) -> R {
    let outer: Option<TextMatchQuery> = memory::load(ui.ctx(), query_id());
    memory::store(ui.ctx(), query_id(), query.clone());
    let result = content(ui);
    ui.ctx().data_mut(|data| match outer {
        Some(outer) => {
            data.insert_temp(query_id(), outer);
        }
        None => data.remove::<TextMatchQuery>(query_id()),
    });
    result
}

/// A label whose text marks each hit of the published query, the terms told apart by their
/// background (RC-TEXT-MATCH-2).
#[must_use = "add it with `ui.add(text_match)`"]
pub struct TextMatch {
    text: String,
    query: Option<TextMatchQuery>,
    font: Option<FontId>,
    color: Option<Color32>,
}

impl TextMatch {
    /// A label of `text`, marked by the query [`with_text_match`] published.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            query: None,
            font: None,
            color: None,
        }
    }

    setters! {
        /// Marks this query instead of the published one.
        query(query: &TextMatchQuery) = Some(query.clone());
        /// The font; the body font by default.
        font(font: FontId) = Some(font);
        /// The text color; the text color by default.
        color(color: Color32) = Some(color);
    }
}

/// A mark's background for term `term`: the selection, then success and warning washes
/// (labs/reference/text-match.css).
pub(crate) fn mark_color(theme: &Theme, term: usize) -> Color32 {
    let tint = theme.tokens.tint;
    match term {
        1 => Theme::mix(Color32::TRANSPARENT, theme.tokens.success.color(), tint),
        2 => Theme::mix(
            Color32::TRANSPARENT,
            theme.tokens.warning_fill.color(),
            tint,
        ),
        _ => theme.selected(),
    }
}

/// `text` in `font` and `color` with each hit of `query` marked, unwrapped.
pub(crate) fn match_job(
    theme: &Theme,
    text: &str,
    query: Option<&TextMatchQuery>,
    font: FontId,
    color: Color32,
) -> LayoutJob {
    let hits = query.map(|query| query.ranges(text)).unwrap_or_default();
    let plain = TextFormat::simple(font, color);
    let marks = hits.into_iter().map(|hit| {
        let mark = TextFormat {
            background: mark_color(theme, hit.term),
            ..plain.clone()
        };
        (hit.range, mark)
    });
    crate::text_runs::job(text, marks, &plain)
}

#[cfg(feature = "conversation")]
/// Marks each hit of `query` in `job`'s text with its term's mark, splitting the sections a hit
/// crosses; the text, and every other format, stay as they were (RC-TEXT-MATCH-2.5).
pub(crate) fn mark_job(theme: &Theme, job: &mut LayoutJob, query: &TextMatchQuery) {
    let hits = query.ranges(&job.text);
    if hits.is_empty() {
        return;
    }
    let sections = std::mem::take(&mut job.sections);
    let mut marked = Vec::with_capacity(sections.len() + 2 * hits.len());
    // The first hit that may reach the section: hits and sections both run in text order.
    let mut first = 0;
    for section in sections {
        let (start, end) = (section.byte_range.start.0, section.byte_range.end.0);
        while hits.get(first).is_some_and(|hit| hit.range.end <= start) {
            first += 1;
        }
        let reaching = hits
            .get(first..)
            .unwrap_or_default()
            .iter()
            .take_while(|hit| hit.range.start < end);
        let mut at = start;
        let mut cut = |range: Range<usize>, background: Option<Color32>| {
            let mut format = section.format.clone();
            if let Some(background) = background {
                format.background = background;
            }
            // The room beside a section and the corners of its box stand at its ends alone, not at
            // each cut inside it.
            if range.start != start {
                format.background_margin.left = 0;
                format.background_corner_radius.nw = 0;
                format.background_corner_radius.sw = 0;
            }
            if range.end != end {
                format.background_margin.right = 0;
                format.background_corner_radius.ne = 0;
                format.background_corner_radius.se = 0;
            }
            marked.push(egui::text::LayoutSection {
                // Only the section's first piece keeps its leading space.
                leading_space: if range.start == start {
                    section.leading_space
                } else {
                    0.0
                },
                byte_range: range.start.into()..range.end.into(),
                format,
                ..section.clone()
            });
        };
        for hit in reaching {
            let (from, to) = (hit.range.start.max(start), hit.range.end.min(end));
            if from > at {
                cut(at..from, None);
            }
            cut(from..to, Some(mark_color(theme, hit.term)));
            at = to;
        }
        // An empty section keeps its place, for the space it leads with.
        if at < end || start == end {
            cut(at..end, None);
        }
    }
    job.sections = marked;
}

impl Widget for TextMatch {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let font = self
            .font
            .unwrap_or_else(|| theme.font(theme.tokens.font_size_md, Weight::Regular));
        let color = self.color.unwrap_or_else(|| theme.text());
        let query = self
            .query
            .or_else(|| memory::load::<TextMatchQuery>(ui.ctx(), query_id()));
        let mut job = match_job(&theme, &self.text, query.as_ref(), font, color);
        job.wrap.max_width = ui.available_width();
        let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
        let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::hover());
        // RC-TEXT-MATCH-2.4: the marks only split the text; the label reads as before.
        info_labeled(&response, Role::Label, true, &self.text);
        if ui.is_rect_visible(rect) {
            ui.painter().galley(rect.min, galley, color);
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-TEXT-MATCH-1.1: the ASCII fast path folds exactly as the cluster by cluster path.
    #[test]
    fn ascii_fast_path_equals_the_general_path() {
        let mut seed: u64 = 0x5eed;
        let mut next = || {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as u8
        };
        for _ in 0..2_000 {
            let length = usize::from(next() % 24);
            let text: String = (0..length).map(|_| char::from(next() % 128)).collect();
            for ignore_accents in [false, true] {
                let options = MatchOptions {
                    ignore_accents,
                    ..MatchOptions::default()
                };
                assert_eq!(
                    normalize_match_text(&text, options),
                    normalize_clusters(&text, options),
                    "{text:?}"
                );
            }
        }
    }

    // The one-byte cluster shortcut folds as composing and decomposing would.
    #[test]
    fn one_byte_clusters_fold_as_composed_text() {
        for byte in 0..128_u8 {
            let cluster = char::from(byte).to_string();
            let mut composed = String::new();
            for c in cluster.nfc().collect::<String>().nfd() {
                push_folded_char(c, &mut composed);
            }
            let mut fast = String::new();
            fold_cluster(&cluster, MatchOptions::default(), &mut fast);
            assert_eq!(fast, composed, "{byte}");
        }
    }

    // RC-TEXT-MATCH-1.2: a Hangul syllable is one letter: another one that begins it is no hit, in
    // text searched whole as in the marks.
    #[test]
    fn a_syllable_is_a_whole_letter() {
        let options = MatchOptions {
            ignore_accents: true,
            ..MatchOptions::default()
        };
        for (text, part) in [("한국", "하"), ("각", "가")] {
            for text in [text.to_owned(), text.nfd().collect()] {
                let folded = normalize_match_text(&text, options);
                assert!(!folded.contains(&normalize_match_text(part, options)));
                assert!(!fold_base(&text).contains(&fold_base(part)), "{part}");
                assert!(!text_matches_terms(&text, &[part], options), "{part}");
            }
        }
        let folded = normalize_match_text("한국", options);
        assert!(folded.contains(&normalize_match_text("국", options)));
        assert!(fold_base("한국").contains(&fold_base("한")));
    }

    // RC-COMBOBOX-2.2, RC-TAGS-INPUT-1.3, RC-LIST-ROW-3.2: letters compare as React Aria's collator
    // does at the base sensitivity; separators and other letters stay apart.
    #[test]
    fn letters_fold_to_their_base() {
        for (text, base) in [
            ("Łódź", "lodz"),
            ("København", "kobenhavn"),
            ("Đà Nẵng", "da nang"),
            ("ＡＢＣ", "abc"),
            ("カメラ", "かめら"),
            ("José", "jose"),
            ("ΟΔΟΣ", "οδος"),
            ("Ħal", "hal"),
            ("Straße", "strasse"),
            ("STRAẞE", "strasse"),
            ("Ærø", "aero"),
            ("Ǽ", "ae"),
            ("Œuvre", "oeuvre"),
            ("Seyðisfjörður", "seydisfjordur"),
        ] {
            assert_eq!(fold_base(text), fold_base(base), "{text}");
        }
        assert_ne!(fold_base("a-b"), fold_base("a b"));
        assert_ne!(fold_base("Łódź"), fold_base("rodz"));
    }

    // RC-TEXT-MATCH-2.5: a hit across two formats marks both pieces; the text, the formats and
    // a section's leading space stay.
    #[cfg(feature = "conversation")]
    #[test]
    fn marks_split_the_sections_they_cross() {
        let theme = Theme::new(rusty_theme::Flavor::Reference, false);
        let italic = TextFormat {
            italics: true,
            ..TextFormat::default()
        };
        let mut job = LayoutJob::default();
        job.append("", 2.0, TextFormat::default());
        job.append("The harb", 1.0, TextFormat::default());
        job.append("our gate", 0.0, italic);
        mark_job(&theme, &mut job, &TextMatchQuery::new("harbour"));
        let pieces: Vec<(&str, bool, bool, f32)> = job
            .sections
            .iter()
            .map(|section| {
                (
                    str_part(
                        &job.text,
                        section.byte_range.start.0..section.byte_range.end.0,
                    ),
                    section.format.background == mark_color(&theme, 0),
                    section.format.italics,
                    section.leading_space,
                )
            })
            .collect();
        assert_eq!(job.text, "The harbour gate");
        assert_eq!(
            pieces,
            [
                ("", false, false, 2.0),
                ("The ", false, false, 1.0),
                ("harb", true, false, 0.0),
                ("our", true, true, 0.0),
                (" gate", false, true, 0.0),
            ]
        );
    }

    // RC-TEXT-MATCH-2.5: a mark inside boxed text, such as inline code, opens no gap in it: the
    // box keeps its room and its round corners at its ends alone.
    #[cfg(feature = "conversation")]
    #[test]
    fn marks_open_no_gap_in_a_box() {
        let theme = Theme::new(rusty_theme::Flavor::Reference, false);
        let boxed = TextFormat {
            background_margin: egui::Margin::symmetric(5, 1),
            background_corner_radius: egui::CornerRadius::same(4),
            ..TextFormat::default()
        };
        let mut job = LayoutJob::default();
        job.append("the harbour gate", 0.0, boxed);
        mark_job(&theme, &mut job, &TextMatchQuery::new("harbour"));
        let ends: Vec<_> = job
            .sections
            .iter()
            .map(|section| {
                let (room, corners) = (
                    section.format.background_margin,
                    section.format.background_corner_radius,
                );
                ((room.left, corners.nw), (room.right, corners.se), room.top)
            })
            .collect();
        assert_eq!(
            ends,
            [
                ((5, 4), (0, 0), 1),
                ((0, 0), (0, 0), 1),
                ((0, 0), (5, 4), 1)
            ]
        );
    }
}
