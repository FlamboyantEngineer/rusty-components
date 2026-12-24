//! Links inside a laid-out run of text: their rectangles, nodes and clicks (shared by the
//! redline compare and Markdown).

use std::ops::Range;

use egui::{
    CornerRadius, CursorIcon, Galley, Id, Pos2, Response, Sense, Ui, WidgetInfo, accesskit::Role,
};
use rusty_theme::Theme;

use crate::common::memory::{load, store};
use crate::common::{focus_visible, paint_focus_inset, press};
use crate::link_address::show_link_address;
use crate::token_text::text_rects;

/// Up to this many links of a text are all there for the pointer, Tab and assistive technology.
const ALL_LINKS: usize = 100;

/// A link's text range in a galley, by character, and its destination.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct InlineLink {
    pub(crate) chars: Range<usize>,
    pub(crate) href: String,
    pub(crate) text: String,
    /// The title its author gave it, for the tooltip.
    pub(crate) title: Option<String>,
    /// Shows where it goes ([`show_link_address`]): not for a link with a card of its own.
    pub(crate) shows_address: bool,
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
#[expect(
    clippy::too_many_arguments,
    reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
)]
pub(crate) fn interact_links_with(
    ui: &mut Ui,
    theme: &Theme,
    galley: &Galley,
    origin: Pos2,
    links: &[InlineLink],
    id: Id,
    keep: impl Fn(&InlineLink) -> bool,
    mut each: impl FnMut(&mut Ui, usize, &Response),
) -> Option<usize> {
    let mut clicked = None;
    // Of many links, those in view and their neighbours are enough: Tab goes on from each to the
    // next, which scrolls into view.
    let near = (links.len() > ALL_LINKS).then(|| {
        let shown = shown_chars(ui, galley, origin);
        let first = links.partition_point(|link| link.chars.end <= shown.start);
        let last = links.partition_point(|link| link.chars.start < shown.end);
        first.saturating_sub(1)..last + 1
    });
    let focused_id = id.with("focused-link");
    let focused: Option<usize> = near.as_ref().and_then(|_| load(ui.ctx(), focused_id));
    let mut now_focused = None;
    for (index, link) in links.iter().enumerate() {
        let near = near.as_ref().is_none_or(|near| near.contains(&index));
        let beside_focus = focused.is_some_and(|focused| focused.abs_diff(index) <= 1);
        if !keep(link) || !(near || beside_focus) {
            continue;
        }
        // A link over several rows is one link: its first row holds the focus and the node, whose
        // place a press lands on, and the pointer has it on every row.
        let rows = text_rects(galley, &link.chars);
        let mut whole: Option<Response> = None;
        for (row, rect) in rows.iter().enumerate() {
            let sense = if row == 0 {
                Sense::click()
            } else {
                Sense::CLICK
            };
            let rect = rect.translate(origin.to_vec2());
            let response = press::once(ui.interact(rect, id.with(("link", index, row)), sense))
                .on_hover_cursor(CursorIcon::PointingHand);
            whole = Some(if let Some(whole) = whole {
                whole.union(response)
            } else {
                response.widget_info(|| WidgetInfo::labeled(Role::Link, true, &link.text));
                response
            });
        }
        let Some(response) = whole else {
            continue;
        };
        if response.has_focus() {
            now_focused = Some(index);
        }
        if response.clicked() {
            clicked = Some(index);
        }
        if focus_visible(&response) {
            for rect in &rows {
                let rect = rect.translate(origin.to_vec2());
                paint_focus_inset(ui.painter(), rect, CornerRadius::ZERO, theme);
            }
        }
        each(ui, index, &response);
        if link.shows_address {
            show_link_address(ui, response, &link.text, link.title.as_deref(), &link.href);
        }
    }
    if near.is_some() && focused != now_focused {
        store(ui.ctx(), focused_id, now_focused.unwrap_or(usize::MAX));
    }
    clicked
}

/// The characters of a galley drawn at `origin` on the rows in view, and a view's height around
/// it.
fn shown_chars(ui: &Ui, galley: &Galley, origin: Pos2) -> Range<usize> {
    let clip = ui.clip_rect();
    let view = clip.y_range().expand(clip.height());
    let mut chars = 0..0;
    let mut start = 0;
    for row in &galley.rows {
        let end = start + row.char_count_including_newline().0;
        if row.max_y() + origin.y < view.min {
            chars = end..end;
        } else if row.min_y() + origin.y <= view.max {
            chars.end = end;
        } else {
            break;
        }
        start = end;
    }
    chars
}
