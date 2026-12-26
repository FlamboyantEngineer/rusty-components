//! Moving around the document by its own means and the caller's: links on the pages, named
//! destinations, revealed rectangles, page overlays and the document handle (RC-PDF-VIEWER-2.4,
//! 4.5, 7.1 to 7.3, 11.1).

use std::fmt;
use std::sync::{Arc, PoisonError};

use egui::{CursorIcon, Pos2, Rect, Response, Ui, UiBuilder, Vec2, vec2};

use super::geometry::{Column, PADDING};
use super::navigation::{PageAction, PageLink, PdfDestination, PdfLinkTarget};
use crate::common::access::Describe as _;
use crate::common::part::slice_part;
use crate::link_address::show_link_address;

use super::{Inner, PdfViewer, Phase, Report, Shared, Target, strings};

/// A page as drawn: its index, its bitmap's rectangle on screen and the zoom's scale, in screen
/// points per page point (`PageViewport`, RC-PDF-VIEWER-7.1, 7.2).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PdfPageViewport {
    /// The page, zero-based.
    pub page: usize,
    /// The page's bitmap on screen.
    pub rect: Rect,
    /// Screen points per page point at the applied zoom.
    pub scale: f32,
}

impl PdfPageViewport {
    /// A point in page coordinates as a point on screen.
    pub fn to_screen(&self, point: Pos2) -> Pos2 {
        self.rect.min + point.to_vec2() * self.scale
    }

    /// A rectangle in page coordinates as a rectangle on screen.
    pub fn rect_to_screen(&self, rect: Rect) -> Rect {
        Rect::from_min_max(self.to_screen(rect.min), self.to_screen(rect.max))
    }
}

/// A rectangle of a page to bring into view (`revealRect`, RC-PDF-VIEWER-7.3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PdfRevealRect {
    /// The page, zero-based.
    pub page: usize,
    /// The rectangle, in page coordinates.
    pub rect: Rect,
}

/// A page's text as the document handle reads it (RC-PDF-VIEWER-11.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PdfPageTextRead {
    /// The page's text: its lines, a line break after each.
    Ready(String),
    /// The engine is reading it; the viewer repaints when it has.
    Pending,
    /// The document has no such page.
    NoSuchPage,
    /// The engine could not read the page.
    Failed,
    /// The document this handle belongs to has closed, or its viewer has not been shown for a
    /// while and gave its engine back.
    Closed,
}

/// A handle on the open document (`onDocumentChange`, RC-PDF-VIEWER-11.1): its page count and
/// each page's text, read without drawing the page or scrolling to it. It lasts as long as its
/// document is open in the viewer and the viewer is shown.
#[derive(Clone)]
pub struct PdfDocument {
    shared: Shared,
    /// Woken when a page's text is there.
    ctx: egui::Context,
    lifetime: u64,
    page_count: usize,
}

impl fmt::Debug for PdfDocument {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PdfDocument")
            .field("page_count", &self.page_count)
            .finish_non_exhaustive()
    }
}

impl PartialEq for PdfDocument {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.shared, &other.shared) && self.lifetime == other.lifetime
    }
}

impl PdfDocument {
    pub(super) fn new(ctx: &egui::Context, shared: &Shared, inner: &Inner) -> Self {
        Self {
            shared: Arc::clone(shared),
            ctx: ctx.clone(),
            lifetime: inner.lifetime,
            page_count: inner.sizes.len(),
        }
    }

    /// The document's pages.
    pub fn page_count(&self) -> usize {
        self.page_count
    }

    /// A page's text, asking the engine for it the first time.
    pub fn page_text(&self, page: usize) -> PdfPageTextRead {
        let mut inner = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
        if inner.lifetime != self.lifetime || inner.phase != Phase::Open || inner.released {
            return PdfPageTextRead::Closed;
        }
        if page >= inner.sizes.len() {
            return PdfPageTextRead::NoSuchPage;
        }
        if let Some(text) = inner.texts.get(&page) {
            return PdfPageTextRead::Ready(text.chars.iter().collect());
        }
        if inner.text_failed.contains(&page) {
            return PdfPageTextRead::Failed;
        }
        if inner.text_requested.insert(page) {
            inner.engine.read_text(&self.ctx, page);
        }
        PdfPageTextRead::Pending
    }
}

impl PdfViewer<'_> {
    /// Goes where a link or an outline entry points: a destination, a page, or a web address
    /// the platform opens in a new tab (RC-PDF-VIEWER-2.4).
    pub(super) fn follow(ui: &Ui, inner: &mut Inner, target: &PdfLinkTarget, out: &mut Report) {
        let last = inner.sizes.len().saturating_sub(1);
        match target {
            PdfLinkTarget::Uri(uri) => crate::common::press::open_link(ui.ctx(), uri, true),
            PdfLinkTarget::Destination(destination) => {
                inner.target = Some(Target::Destination(*destination));
            }
            PdfLinkTarget::Page(action) => {
                let page = match action {
                    PageAction::Next => (inner.current_page + 1).min(last),
                    PageAction::Previous => inner.current_page.saturating_sub(1),
                    PageAction::First => 0,
                    PageAction::Last => last,
                };
                inner.target = Some(Target::Page(page));
            }
        }
        out.link_followed = Some(target.clone());
    }

    /// Goes to the caller's named destination when it changes, and when a document opens with
    /// it set; a name the document does not define does nothing (RC-PDF-VIEWER-4.5).
    pub(super) fn take_destination(&self, inner: &mut Inner) {
        if inner.phase != Phase::Open || inner.destination_seen.as_deref() == self.destination {
            return;
        }
        inner.destination_seen = self.destination.map(str::to_owned);
        if let Some(found) = self
            .destination
            .and_then(|name| inner.navigation.destinations.get(name))
        {
            inner.target = Some(Target::Destination(*found));
        }
    }

    /// Brings the caller's rectangle into view each time it changes value; a new document
    /// reveals it again (RC-PDF-VIEWER-7.3).
    pub(super) fn take_reveal(&self, inner: &mut Inner) {
        if inner.phase != Phase::Open || inner.revealed == self.reveal_rect {
            return;
        }
        inner.revealed = self.reveal_rect;
        if let Some(reveal) = self.reveal_rect
            && reveal.page < inner.sizes.len()
        {
            inner.target = Some(Target::Reveal(reveal));
        }
    }

    /// The links over a page: each a link the keyboard reaches and the pointer clicks, named by
    /// its address or the page it goes to (RC-PDF-VIEWER-2.4). Only the links in view are there,
    /// with the one before and after each, and after the focused one, for Tab to go on to.
    pub(super) fn page_links(
        ui: &Ui,
        inner: &mut Inner,
        index: usize,
        page: Rect,
        scale: f32,
        out: &mut Report,
    ) {
        let Some(links) = inner.navigation.links.get(index) else {
            return;
        };
        let mut followed = None;
        let id = |at: usize| ui.scope_id().with(("pdf-link", index, at));
        let place = |link: &PageLink| {
            let shown = inner.turned(index, link.rect);
            Rect::from_min_max(
                page.min + shown.min.to_vec2() * scale,
                page.min + shown.max.to_vec2() * scale,
            )
        };
        let focus = ui.memory(egui::Memory::focused);
        let there: Vec<bool> = links
            .iter()
            .enumerate()
            .map(|(at, link)| ui.is_rect_visible(place(link)) || focus == Some(id(at)))
            .collect();
        for (at, link) in links.iter().enumerate() {
            let first = at.saturating_sub(1);
            if !slice_part(&there, first..links.len().min(at + 2)).contains(&true)
                && at != 0
                && at + 1 != links.len()
            {
                continue;
            }
            let response = crate::common::press::button(ui, place(link), id(at));
            let label = match &link.target {
                PdfLinkTarget::Uri(uri) => uri.clone(),
                PdfLinkTarget::Destination(destination) => {
                    strings::page_number(destination.page + 1)
                }
                PdfLinkTarget::Page(action) => match action {
                    PageAction::Next => strings::NEXT_PAGE.to_owned(),
                    PageAction::Previous => strings::PREVIOUS_PAGE.to_owned(),
                    PageAction::First => strings::page_number(1),
                    PageAction::Last => strings::page_number(inner.sizes.len()),
                },
            };
            response.describe(&|| egui::WidgetInfo::labeled(egui::Role::Link, true, &label));
            let response = response.on_hover_cursor(CursorIcon::PointingHand);
            if response.clicked() {
                followed = Some(link.target.clone());
            }
            paint_link_focus(ui, &response);
            if let PdfLinkTarget::Uri(uri) = &link.target {
                show_link_address(ui, response, "", None, uri);
            }
        }
        if let Some(target) = followed {
            Self::follow(ui, inner, &target, out);
        }
    }

    /// The caller's content over each page drawn (`renderPageOverlay`, RC-PDF-VIEWER-7.1).
    pub(super) fn draw_overlay(&mut self, ui: &mut Ui, viewport: PdfPageViewport) {
        let Some(overlay) = self.page_overlay.as_mut() else {
            return;
        };
        let mut child = ui.new_child(
            UiBuilder::new()
                .id_salt(("pdf-overlay", viewport.page))
                .max_rect(viewport.rect),
        );
        child.set_clip_rect(viewport.rect.intersect(ui.clip_rect()));
        overlay(&mut child, viewport);
    }
}

fn paint_link_focus(ui: &Ui, response: &Response) {
    if crate::common::focus_visible(response) {
        let theme = rusty_theme::Theme::of(ui);
        crate::common::paint_focus_halo(
            ui.painter(),
            response.rect,
            egui::CornerRadius::ZERO,
            &theme,
        );
    }
}

/// Where a destination or a revealed rectangle lands: its top where a page's top lands, and
/// sideways where it says (a destination's left edge) or centred when it does not fit across
/// (a rectangle), else where the view is (RC-PDF-VIEWER-4.5, 7.3).
pub(super) fn landing(column: &Column, target: Target, offset: Vec2, view: Vec2) -> Option<Vec2> {
    let scale = column.scale;
    match target {
        Target::Destination(PdfDestination { page, left, top }) => {
            let rect = column.pages.get(page)?;
            let y = top.map_or(column.landing(page), |top| {
                rect.top() + top * scale - PADDING
            });
            let x = left.map_or(offset.x, |left| rect.left() + left * scale - PADDING);
            Some(vec2(x, y))
        }
        Target::Reveal(reveal) => {
            let page = column.pages.get(reveal.page)?;
            let left = page.left() + reveal.rect.left() * scale;
            let right = page.left() + reveal.rect.right() * scale;
            let x = if left >= offset.x && right <= offset.x + view.x {
                offset.x
            } else {
                f32::midpoint(left, right) - view.x / 2.0
            };
            Some(vec2(x, page.top() + reveal.rect.top() * scale - PADDING))
        }
        Target::Page(_) | Target::Position(_) => None,
    }
}
