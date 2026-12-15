//! Where the pages sit in the page column at a zoom, which page the reader is on, and the reading
//! position that a zoom keeps (RC-PDF-VIEWER-2.3, 3.3, 4.1, 11.4).

use egui::{Rect, Vec2, pos2, vec2};

/// `.ui-pdf-viewer__pages { padding: 12px }`.
pub(crate) const PADDING: f32 = 12.0;
/// `.ui-pdf-viewer__pages { gap: 12px }`.
pub(crate) const GAP: f32 = 12.0;

/// Where the top edge of the view falls: the page there and how far down it, in points of the page
/// as displayed (RC-PDF-VIEWER-11.4).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PdfPosition {
    /// The page at the top edge, or the next one when the edge falls between two pages.
    pub page: usize,
    /// How far down the page the edge falls, in PDF points from its top; 0 above it.
    pub top: f32,
}

/// The pages laid out top to bottom, centred in a column at least as wide as the view.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Column {
    /// Each page's rectangle, from the column's top left corner.
    pub pages: Vec<Rect>,
    /// The column's size.
    pub size: Vec2,
    /// Screen points per PDF point.
    pub scale: f32,
}

impl Column {
    /// Lays out pages of `sizes` (PDF points) at `scale` in a view `view_width` wide.
    pub(crate) fn new(sizes: &[Vec2], scale: f32, view_width: f32) -> Self {
        let widest = sizes.iter().map(|size| size.x * scale).fold(0.0, f32::max);
        let width = (widest + 2.0 * PADDING).max(view_width);
        let mut top = PADDING;
        let pages = sizes
            .iter()
            .map(|size| {
                let page_size = *size * scale;
                let rect = Rect::from_min_size(
                    pos2(((width - page_size.x) / 2.0).round(), top),
                    page_size,
                );
                top += page_size.y + GAP;
                rect
            })
            .collect::<Vec<_>>();
        let height = if pages.is_empty() {
            2.0 * PADDING
        } else {
            top - GAP + PADDING
        };
        Self {
            pages,
            size: vec2(width, height),
            scale,
        }
    }

    /// The first page whose bottom lies below `y`: the page at `y`, or the next one in a gap.
    pub(crate) fn page_at(&self, y: f32) -> usize {
        self.pages
            .partition_point(|rect| rect.bottom() <= y)
            .min(self.pages.len().saturating_sub(1))
    }

    /// The page filling most of the view, the first of equals (RC-PDF-VIEWER-4.1).
    pub(crate) fn current_page(&self, view: Rect) -> usize {
        let first = self.page_at(view.top());
        let mut best = (first, f32::NEG_INFINITY);
        for (index, rect) in self.pages.iter().enumerate().skip(first) {
            if rect.top() >= view.bottom() {
                break;
            }
            let shown = rect.bottom().min(view.bottom()) - rect.top().max(view.top());
            if shown > best.1 + 0.5 {
                best = (index, shown);
            }
        }
        best.0
    }

    /// The pages within one view height above or below the view (RC-PDF-VIEWER-2.1).
    pub(crate) fn near_pages(&self, view: Rect) -> std::ops::Range<usize> {
        if self.pages.is_empty() {
            return 0..0;
        }
        let top = view.top() - view.height();
        let bottom = view.bottom() + view.height();
        let first = self.page_at(top);
        let end = self.pages.partition_point(|rect| rect.top() < bottom);
        first..end.max(first)
    }

    /// Where the view's top edge `y` falls (RC-PDF-VIEWER-11.4).
    pub(crate) fn position_at(&self, y: f32) -> PdfPosition {
        if self.pages.is_empty() {
            return PdfPosition::default();
        }
        let page = self.page_at(y);
        let top = ((y - self.pages[page].top()) / self.scale).max(0.0);
        PdfPosition { page, top }
    }

    /// The scroll offset that puts `position` at the view's top edge.
    pub(crate) fn offset_of(&self, position: PdfPosition) -> f32 {
        self.pages.get(position.page).map_or(0.0, |rect| {
            if position.top <= 0.0 {
                rect.top() - PADDING
            } else {
                rect.top() + position.top * self.scale
            }
        })
    }

    /// The scroll offset that lands on `page` where the first page sits at the top
    /// (RC-PDF-VIEWER-4.2).
    pub(crate) fn landing(&self, page: usize) -> f32 {
        self.pages
            .get(page)
            .map_or(0.0, |rect| rect.top() - PADDING)
    }
}
