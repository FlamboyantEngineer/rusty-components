//! Links inside a laid-out run of text: their rectangles, nodes and clicks (shared by the
//! redline compare and Markdown).

use std::ops::Range;

use egui::{
    CornerRadius, CursorIcon, Galley, Id, Pos2, Rect, Sense, Ui, WidgetInfo, accesskit::Role,
    epaint::text::CharIndex, pos2,
};
use rusty_theme::Theme;

use crate::common::{focus_visible, paint_focus_inset};

/// A link's text range in a galley, by character, and its destination.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct InlineLink {
    pub(crate) chars: Range<usize>,
    pub(crate) href: String,
    pub(crate) text: String,
}

/// The rectangles a range of characters covers in a galley, one per row it takes width on.
/// Reading the rows rather than cursor positions keeps a range that wraps whole to the next row
/// off the end of the row before (a cursor at a wrap belongs to the earlier row).
pub(crate) fn link_rects(galley: &Galley, chars: &Range<usize>) -> Vec<Rect> {
    let mut rects = Vec::new();
    let mut row_start = 0;
    for row in &galley.rows {
        let count = row.char_count_excluding_newline().0;
        let from = chars.start.max(row_start);
        let to = chars.end.min(row_start + count);
        if from < to {
            let left = row.pos.x + row.x_offset(CharIndex(from - row_start));
            let right = row.pos.x + row.x_offset(CharIndex(to - row_start));
            if right - left >= 0.5 {
                rects.push(Rect::from_min_max(
                    pos2(left, row.min_y()),
                    pos2(right, row.max_y()),
                ));
            }
        }
        row_start += row.char_count_including_newline().0;
    }
    rects
}

/// Makes each link of a galley drawn at `origin` a clickable link node, keyed by `id`; answers
/// the index of the link clicked this frame. `keep` leaves out links that must stay text.
pub(crate) fn interact_links(
    ui: &mut Ui,
    theme: &Theme,
    galley: &Galley,
    origin: Pos2,
    links: &[InlineLink],
    id: Id,
    keep: impl Fn(&InlineLink) -> bool,
) -> Option<usize> {
    interact_links_with(ui, theme, galley, origin, links, id, keep, |_, _, _| {})
}

/// [`interact_links`], handing each link's response to `each` with its index, so a caller can
/// name it or attach a card to it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn interact_links_with(
    ui: &mut Ui,
    theme: &Theme,
    galley: &Galley,
    origin: Pos2,
    links: &[InlineLink],
    id: Id,
    keep: impl Fn(&InlineLink) -> bool,
    mut each: impl FnMut(&mut Ui, usize, &egui::Response),
) -> Option<usize> {
    let mut clicked = None;
    for (index, link) in links.iter().enumerate() {
        if !keep(link) {
            continue;
        }
        for (part, rect) in link_rects(galley, &link.chars).into_iter().enumerate() {
            let rect = rect.translate(origin.to_vec2());
            let response = ui
                .interact(rect, id.with(("link", index, part)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            let text = link.text.clone();
            response.widget_info(|| WidgetInfo::labeled(Role::Link, true, &text));
            if response.clicked() {
                clicked = Some(index);
            }
            if focus_visible(&response) {
                paint_focus_inset(ui.painter(), rect, CornerRadius::ZERO, theme);
            }
            each(ui, index, &response);
        }
    }
    clicked
}
