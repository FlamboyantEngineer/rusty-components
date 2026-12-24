//! Where the pages sit in the page column at a zoom, which page the reader is on, and the reading
//! position that a zoom keeps (RC-PDF-VIEWER-2.3, 3.3, 4.1, 11.4).

use egui::{Pos2, Rect, Vec2, pos2, vec2};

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
        let page = self.page_at(y);
        let Some(rect) = self.pages.get(page) else {
            return PdfPosition::default();
        };
        let top = ((y - rect.top()) / self.scale).max(0.0);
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

/// The quarter turns clockwise the reader put on every page, on top of each page's own rotation
/// (RC-PDF-VIEWER-9.2). Text and links stay in the unturned page's points; these map them onto
/// the page as displayed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Turns(pub u8);

impl Turns {
    /// A quarter turn more, clockwise or counterclockwise.
    pub(crate) fn turned(self, clockwise: bool) -> Self {
        Self((self.0 + if clockwise { 1 } else { 3 }) % 4)
    }

    /// The page's size as displayed: a quarter turn swaps width and height.
    pub(crate) fn size(self, size: Vec2) -> Vec2 {
        if self.0 % 2 == 1 {
            vec2(size.y, size.x)
        } else {
            size
        }
    }

    /// A point of the unturned page of `size` on the page as displayed.
    pub(crate) fn point(self, point: Pos2, size: Vec2) -> Pos2 {
        match self.0 {
            1 => pos2(size.y - point.y, point.x),
            2 => pos2(size.x - point.x, size.y - point.y),
            3 => pos2(point.y, size.x - point.x),
            _ => point,
        }
    }

    /// A point of the page as displayed on the unturned page of `size`.
    pub(crate) fn unpoint(self, point: Pos2, size: Vec2) -> Pos2 {
        match self.0 {
            1 => pos2(point.y, size.y - point.x),
            2 => pos2(size.x - point.x, size.y - point.y),
            3 => pos2(size.x - point.y, point.x),
            _ => point,
        }
    }

    /// A rectangle of the unturned page of `size` on the page as displayed.
    pub(crate) fn rect(self, rect: Rect, size: Vec2) -> Rect {
        Rect::from_two_pos(self.point(rect.min, size), self.point(rect.max, size))
    }

    /// Clockwise degrees, for the caller.
    pub(crate) fn degrees(self) -> u16 {
        u16::from(self.0) * 90
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-PDF-VIEWER-11.4: the page at the view's top edge, the next one in a gap, and how far down
    // it in PDF points, 0 above it. RC-PDF-VIEWER-4.1: the current page fills most of the view.
    #[test]
    fn rc_pdf_viewer_11_4_positions_in_the_column() {
        let column = Column::new(&[vec2(100.0, 200.0), vec2(100.0, 200.0)], 2.0, 300.0);
        let (first, second) = match column.pages.as_slice() {
            [first, second] => (*first, *second),
            other => panic!("two pages: {other:?}"),
        };
        assert_eq!(
            column.position_at(first.top() - 4.0),
            PdfPosition { page: 0, top: 0.0 }
        );
        let inside = column.position_at(first.top() + 50.0);
        assert_eq!(inside.page, 0);
        assert!((inside.top - 25.0).abs() < 1e-4, "{inside:?}");
        let gap = f32::midpoint(first.bottom(), second.top());
        assert_eq!(column.position_at(gap), PdfPosition { page: 1, top: 0.0 });
        let view = Rect::from_min_size(pos2(0.0, first.bottom() - 100.0), vec2(300.0, 400.0));
        assert_eq!(
            column.current_page(view),
            1,
            "the second page fills more of it"
        );
        let view = Rect::from_min_size(pos2(0.0, first.top()), vec2(300.0, 300.0));
        assert_eq!(column.current_page(view), 0);
    }

    #[test]
    fn rc_pdf_viewer_9_2_turns_map_points_both_ways() {
        let size = vec2(420.0, 595.0);
        let corner = pos2(10.0, 20.0);
        for turns in 0..4 {
            let turns = Turns(turns);
            let shown = turns.point(corner, size);
            let room = turns.size(size);
            assert!(shown.x >= 0.0 && shown.x <= room.x && shown.y >= 0.0 && shown.y <= room.y);
            assert_eq!(turns.unpoint(shown, size), corner);
        }
        // A quarter turn clockwise puts the top left corner at the top right.
        assert_eq!(Turns(1).point(pos2(0.0, 0.0), size), pos2(595.0, 0.0));
        assert_eq!(Turns(0).turned(false), Turns(3));
        assert_eq!(Turns(3).turned(true), Turns(0));
        assert_eq!(Turns(3).degrees(), 270);
    }
}
