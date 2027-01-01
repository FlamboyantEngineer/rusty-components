//! The viewer's find: the find row in the toolbar, the search over every page's text, the
//! highlighted matches and stepping through them (RC-PDF-VIEWER-5).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use egui::{Rect, Sense, Ui, Vec2, vec2};
use rusty_theme::{Size, Theme};

use super::search::{PdfMatch, PdfSearchOptions, find_matches, match_from};
use super::text::PageText;
use super::{Inner, PdfViewer, Phase, Report, strings as text};
use crate::common::sort::OrderOnce as _;
use crate::{FindBar, FindOption, find_bar::BarFit};

/// Pages whose text is read at once while the find needs it, so pages still draw meanwhile.
const TEXTS_IN_FLIGHT: usize = 4;
/// `.ui-pdf-viewer__group .ui-find-bar__query { flex-basis: 180px }`, with the count, the match
/// buttons and the options button after it.
pub(super) const FIND_ROW_WIDTH: f32 = 340.0;
/// The narrowest the find row gets beside the other controls, its box shrunk.
pub(super) const FIND_ROW_LEAST: f32 = 250.0;

/// Where the find stands (`status`, RC-PDF-VIEWER-5.10).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PdfSearchStatus {
    /// The query is blank.
    #[default]
    Idle,
    /// The document or some page's text is still coming.
    Loading,
    /// Every page's text was searched.
    Ready,
    /// No page has text to search.
    Unavailable,
    /// The document or a page's text could not be read; the matches found so far remain.
    Error,
}

/// One match of the find, in order (`results`, RC-PDF-VIEWER-5.9).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PdfSearchResult {
    /// The page, zero-based.
    pub page: usize,
    /// The text matched.
    pub text: String,
    /// The first character, as an offset into the page's text.
    pub start: usize,
    /// The character after the last.
    pub end: usize,
}

/// The find as a caller's own controls read it (RC-PDF-VIEWER-5.6, 5.9, 5.10).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PdfSearch {
    /// The query in effect.
    pub query: String,
    /// The options in effect.
    pub options: PdfSearchOptions,
    /// Where the find stands.
    pub status: PdfSearchStatus,
    /// The find has not caught up with the query yet (`isPending`).
    pub pending: bool,
    /// How many matches there are.
    pub total: usize,
    /// The current match, zero-based.
    pub current: Option<usize>,
    /// Every match in order, only while the viewer draws no find controls of its own.
    pub results: Arc<[PdfSearchResult]>,
}

/// What the find keeps between frames.
#[derive(Debug, Default)]
pub(super) struct FindState {
    pub query: String,
    pub options: PdfSearchOptions,
    pub matches: Vec<PdfMatch>,
    /// The matches as the response lists them, until they change: written out once, when a caller
    /// draws the find controls (RC-PDF-VIEWER-5.9).
    results: Option<Arc<[PdfSearchResult]>>,
    /// The query and matching options the matches were found for.
    searched: Option<(String, (bool, bool, bool))>,
    /// The pages the matches were found in.
    searched_pages: HashSet<usize>,
    pub current: Option<usize>,
    /// The current match still waits for a complete search to be chosen.
    choosing: bool,
    /// The current match is to be brought into view.
    pub reveal: bool,
    /// The match index last written to the caller.
    written_index: Option<usize>,
    /// The find box takes focus on the next frame (Ctrl+F).
    pub focus: bool,
    pub pending: bool,
}

impl FindState {
    /// Forgets the matches of a closed document.
    pub(super) fn reset(&mut self) {
        *self = Self {
            query: std::mem::take(&mut self.query),
            options: self.options,
            written_index: self.written_index,
            focus: self.focus,
            ..Self::default()
        };
    }

    /// Starts a new search when the query or the matching options changed; says whether it did.
    fn restart(&mut self) -> bool {
        let key = (self.query.as_str(), self.options.matching());
        if self
            .searched
            .as_ref()
            .is_some_and(|(query, matching)| (query.as_str(), *matching) == key)
        {
            return false;
        }
        self.searched = Some((key.0.to_owned(), key.1));
        self.searched_pages.clear();
        self.matches.clear();
        self.results = None;
        self.current = None;
        self.written_index = None;
        true
    }

    /// Finds the query in the pages of `texts` not searched yet, their matches placed in page
    /// order and the current match kept; answers how many pages it searched.
    fn search_new(&mut self, texts: &HashMap<usize, Arc<PageText>>) -> usize {
        let mut pages: Vec<(usize, &Arc<PageText>)> = texts
            .iter()
            .filter(|(page, _)| !self.searched_pages.contains(page))
            .map(|(page, text)| (*page, text))
            .collect();
        pages.order_by_key(|(page, _)| *page);
        for &(page, text) in &pages {
            self.searched_pages.insert(page);
            self.results = None;
            let found = find_matches([(page, text.as_ref())], &self.query, self.options);
            let at = self.matches.partition_point(|m| m.page < page);
            if let Some(current) = self.current.as_mut().filter(|current| **current >= at) {
                *current += found.len();
            }
            self.matches.splice(at..at, found);
        }
        pages.len()
    }

    /// The matches on `page`, as a range into `matches`, which are in page order.
    pub(super) fn on_page(&self, page: usize) -> std::ops::Range<usize> {
        let start = self.matches.partition_point(|found| found.page < page);
        let end = self.matches.partition_point(|found| found.page <= page);
        start..end
    }
}

/// The ids of the find options, in the menu's order.
const OPTION_IDS: [&str; 4] = ["highlightAll", "matchCase", "ignoreAccents", "wholeWords"];

fn option_set(options: PdfSearchOptions) -> BTreeSet<String> {
    let on = [
        options.highlight_all,
        options.match_case,
        options.ignore_accents,
        options.whole_words,
    ];
    OPTION_IDS
        .iter()
        .zip(on)
        .filter(|(_, on)| *on)
        .map(|(id, _)| (*id).to_owned())
        .collect()
}

fn options_from(set: &BTreeSet<String>) -> PdfSearchOptions {
    PdfSearchOptions {
        highlight_all: set.contains(OPTION_IDS[0]),
        match_case: set.contains(OPTION_IDS[1]),
        ignore_accents: set.contains(OPTION_IDS[2]),
        whole_words: set.contains(OPTION_IDS[3]),
    }
}

impl PdfViewer<'_> {
    /// Takes the caller's query and options in place of the viewer's own (RC-PDF-VIEWER-5.4,
    /// 5.7).
    pub(super) fn take_search(&self, inner: &mut Inner) {
        if let Some(query) = self.search_query.as_deref() {
            query.clone_into(&mut inner.find.query);
        }
        if let Some(options) = self.search_options.as_deref() {
            inner.find.options = *options;
        }
    }

    /// Writes the query, options and match back to the caller.
    pub(super) fn give_search(&mut self, inner: &mut Inner) {
        if let Some(query) = self.search_query.as_deref_mut() {
            inner.find.query.clone_into(query);
        }
        if let Some(options) = self.search_options.as_deref_mut() {
            *options = inner.find.options;
        }
        if let (Some(index), Some(current)) = (self.match_index.as_deref_mut(), inner.find.current)
        {
            *index = current;
            inner.find.written_index = Some(current);
        }
    }

    /// The find row: the find box, the count, Previous and Next match and the options menu
    /// (RC-PDF-VIEWER-5.1 to 5.3, 5.7).
    pub(super) fn find_group(ui: &mut Ui, inner: &mut Inner, out: &mut Report, width: f32) {
        let theme = Theme::of(ui);
        let height = Size::Sm.control_height(theme.tokens);
        let (slot, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let mut child = ui.new_child(crate::common::column_in(slot));
        let options: Vec<FindOption> = OPTION_IDS
            .iter()
            .zip([
                text::HIGHLIGHT_ALL,
                text::MATCH_CASE,
                text::IGNORE_ACCENTS,
                text::WHOLE_WORDS,
            ])
            .map(|(id, label)| FindOption::new(*id, label))
            .collect();
        let mut selected = option_set(inner.find.options);
        let find = &mut inner.find;
        let blank = find.query.trim().is_empty();
        let count = (!blank).then_some(find.matches.len());
        let bar = FindBar::new(&mut find.query)
            .label(text::FIND_IN_DOCUMENT)
            .placeholder(text::FIND_IN_DOCUMENT)
            .matches(count, find.current)
            .pending(find.pending && !blank)
            .options(&options, &mut selected)
            .focus_query(std::mem::take(&mut find.focus))
            .id_salt("pdf-find")
            .landmark(false)
            .fit(BarFit::Line)
            .show(&mut child);
        if bar.query_changed {
            out.query_changed = Some(find.query.clone());
        }
        if bar.options_changed {
            find.options = options_from(&selected);
            out.options_changed = Some(find.options);
        }
        if bar.next {
            Self::step_match(find, true, out);
        }
        if bar.previous {
            Self::step_match(find, false, out);
        }
    }

    /// Moves the current match forwards or backwards, wrapping at either end
    /// (RC-PDF-VIEWER-5.3).
    pub(super) fn step_match(find: &mut FindState, forwards: bool, out: &mut Report) {
        let total = find.matches.len();
        if total == 0 {
            return;
        }
        let current = find.current.unwrap_or(0);
        let next = match (find.current, forwards) {
            (None, _) => 0,
            (Some(_), true) => (current + 1) % total,
            (Some(_), false) => (current + total - 1) % total,
        };
        find.current = Some(next);
        find.choosing = false;
        find.reveal = true;
        out.match_changed = Some(next);
    }

    /// Asks for the page texts the find and the text layer need, and finds the query in them
    /// (RC-PDF-VIEWER-2.2, 5.1, 5.2, 5.5, 5.10).
    pub(super) fn update_search(
        &self,
        ctx: &egui::Context,
        inner: &mut Inner,
        near: &[usize],
        out: &mut Report,
    ) {
        let open = inner.phase == Phase::Open;
        let blank = inner.find.query.trim().is_empty();
        let new_query = inner.find.restart();
        if new_query {
            // A new query asks again for the texts that failed (RC-PDF-VIEWER-5.10).
            inner.text_failed.clear();
        }
        if open {
            let wanted: Vec<usize> = if blank {
                near.to_vec()
            } else {
                near.iter().copied().chain(0..inner.sizes.len()).collect()
            };
            for page in wanted {
                if inner.text_requested.len() >= TEXTS_IN_FLIGHT {
                    break;
                }
                if !inner.texts.contains_key(&page)
                    && !inner.text_failed.contains(&page)
                    && inner.text_requested.insert(page)
                {
                    inner.engine.read_text(ctx, page);
                }
            }
        }
        let pending = !open
            || (!blank
                && (0..inner.sizes.len()).any(|page| {
                    !inner.texts.contains_key(&page) && !inner.text_failed.contains(&page)
                }));
        let find = &mut inner.find;
        find.pending = pending && !blank;
        if !blank {
            find.search_new(&inner.texts);
        }
        if new_query {
            find.choosing = !find.matches.is_empty() || find.pending;
        }
        // A new set of matches starts at the first match on or after the current page, once
        // every page was searched (RC-PDF-VIEWER-5.3).
        if find.choosing && !find.pending {
            find.choosing = false;
            if !find.matches.is_empty() {
                let first = match_from(&find.matches, inner.current_page);
                find.current = Some(first);
                find.reveal = true;
                out.match_changed = Some(first);
            }
        }
        // The caller's match moves the current one when it changes (RC-PDF-VIEWER-5.5).
        if let Some(index) = self.match_index.as_deref().copied()
            && !find.matches.is_empty()
            && !find.choosing
            && find.written_index.is_some_and(|written| written != index)
        {
            find.current = Some(index % find.matches.len());
            find.reveal = true;
        }
        if find.matches.is_empty() {
            find.current = None;
        }
    }

    /// The find as the response reports it.
    pub(super) fn search_report(&self, inner: &mut Inner) -> PdfSearch {
        let find = &mut inner.find;
        let blank = find.query.trim().is_empty();
        let status = if blank {
            PdfSearchStatus::Idle
        } else if matches!(inner.phase, Phase::Failed(_)) || !inner.text_failed.is_empty() {
            PdfSearchStatus::Error
        } else if find.pending {
            PdfSearchStatus::Loading
        } else if inner.texts.values().all(|text| text.is_blank()) {
            PdfSearchStatus::Unavailable
        } else {
            PdfSearchStatus::Ready
        };
        let results = if self.find_controls {
            Arc::default()
        } else {
            let (matches, texts) = (&find.matches, &inner.texts);
            let write = |found: &PdfMatch| PdfSearchResult {
                page: found.page,
                text: texts
                    .get(&found.page)
                    .map(|text| text.slice(found.start..found.end))
                    .unwrap_or_default(),
                start: found.start,
                end: found.end,
            };
            let listed = find
                .results
                .get_or_insert_with(|| matches.iter().map(write).collect());
            Arc::clone(listed)
        };
        PdfSearch {
            query: find.query.clone(),
            options: find.options,
            status,
            pending: find.pending,
            total: find.matches.len(),
            current: find.current,
            results,
        }
    }

    /// Paints a page's matches over its bitmap, the current one stronger; without
    /// `highlight_all`, only the current one (RC-PDF-VIEWER-5.1).
    pub(super) fn paint_matches(ui: &Ui, inner: &Inner, index: usize, page: Rect, scale: f32) {
        let Some(text) = inner.texts.get(&index) else {
            return;
        };
        let find = &inner.find;
        let theme = Theme::of(ui);
        for at in find.on_page(index) {
            let current = find.current == Some(at);
            if !current && !find.options.highlight_all {
                continue;
            }
            let Some(&found) = find.matches.get(at) else {
                continue;
            };
            let color = if current {
                theme.tokens.highlight_current.color()
            } else {
                theme.tokens.highlight.color()
            };
            for rect in text.line_boxes(found.start..found.end) {
                let rect = inner.on_page(index, rect, page, scale);
                // `.ui-pdf-viewer__match { margin: -1px; padding: 1px }`
                ui.painter()
                    .rect_filled(rect.expand(1.0), theme.tokens.radius_sm, color);
            }
        }
    }

    /// The scroll offset that centres the current match, when it is not fully in view
    /// (RC-PDF-VIEWER-5.3).
    pub(super) fn reveal_offset(
        inner: &mut Inner,
        column: &super::geometry::Column,
        view: Vec2,
    ) -> Option<Vec2> {
        if !std::mem::take(&mut inner.find.reveal) {
            return None;
        }
        let found = inner.find.matches.get(inner.find.current?)?;
        let text = inner.texts.get(&found.page)?;
        let page = column.pages.get(found.page)?;
        let bounds = text
            .line_boxes(found.start..found.end)
            .into_iter()
            .fold(Rect::NOTHING, Rect::union);
        if !bounds.is_positive() {
            return None;
        }
        let rect = inner.on_page(found.page, bounds, *page, column.scale);
        let viewport = Rect::from_min_size(inner.offset.to_pos2(), view);
        if viewport.contains_rect(rect) {
            return None;
        }
        Some((rect.center() - view / 2.0).to_vec2().max(Vec2::ZERO))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(text: &str) -> Arc<PageText> {
        let glyphs = text.chars().enumerate().map(|(at, character)| {
            let min = egui::pos2(at as f32 * 6.0, 0.0);
            (
                character.to_string(),
                Rect::from_min_size(min, vec2(6.0, 10.0)),
            )
        });
        Arc::new(PageText::from_glyphs(glyphs))
    }

    // RC-PDF-VIEWER-5.1: each page is searched once as its text arrives; the matches and the
    // current one are those of a search of every page at once.
    #[test]
    fn rc_pdf_viewer_5_1_searches_each_page_once() {
        let pages = [page("rose"), page("rose rose"), page("bean"), page("rose")];
        let start = || {
            let mut find = FindState {
                query: "rose".to_owned(),
                ..FindState::default()
            };
            assert!(find.restart());
            find
        };
        let mut whole = start();
        let all: HashMap<_, _> = pages.iter().cloned().enumerate().collect();
        assert_eq!(whole.search_new(&all), 4);
        assert_eq!(whole.matches.len(), 4);

        let mut parts = start();
        let mut texts = HashMap::from([(1, Arc::clone(&pages[1])), (2, Arc::clone(&pages[2]))]);
        assert_eq!(parts.search_new(&texts), 2);
        parts.current = Some(1);
        let current = parts.matches[1];
        texts.insert(0, Arc::clone(&pages[0]));
        texts.insert(3, Arc::clone(&pages[3]));
        assert_eq!(parts.search_new(&texts), 2);
        assert_eq!(parts.matches, whole.matches);
        assert_eq!(parts.current.map(|at| parts.matches[at]), Some(current));
        assert_eq!(parts.search_new(&texts), 0);

        assert!(!parts.restart());
        parts.options.match_case = true;
        assert!(parts.restart());
        assert_eq!(parts.search_new(&texts), 4);
    }
}
