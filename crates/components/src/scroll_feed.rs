//! The scroll engine of a feed of messages, which [`MessageScroller`](crate::MessageScroller) and
//! [`ChatTranscript`](crate::ChatTranscript) share: where the view starts from last frame's
//! heights, telling the reader's own scroll from the feed's growth, where the view settles once
//! the rows are measured, and the button that jumps to an edge. What the two do apart (the
//! tolerance at the end, glides, kept space, windowing) stays with them.

use egui::{Align, Id, Layout, Rect, Ui, UiBuilder, pos2, vec2};
use rusty_theme::{Size, Theme};

use crate::{Button, Variant};

/// The feed's padding and the gap between its rows (`padding: 12px; gap: 12px`).
pub(crate) const PADDING: f32 = 12.0;
pub(crate) const GAP: f32 = 12.0;

/// Where a drawn row stood in the content: its top and its height.
pub(crate) type Span = (f32, f32);

/// The rows of a feed laid out from the heights they are taken for.
pub(crate) struct Rows {
    pub(crate) heights: Vec<f32>,
    pub(crate) tops: Vec<f32>,
    /// Where the last row ends.
    pub(crate) bottom: f32,
}

impl Rows {
    /// Rows of these `heights`, the first at `start`, a [`GAP`] apart.
    pub(crate) fn stack(start: f32, heights: Vec<f32>) -> Self {
        let mut tops = Vec::with_capacity(heights.len());
        let mut y = start;
        for height in &heights {
            tops.push(y);
            y += height + GAP;
        }
        let bottom = if heights.is_empty() { y } else { y - GAP };
        Self {
            heights,
            tops,
            bottom,
        }
    }

    pub(crate) fn top(&self, index: usize) -> Option<f32> {
        self.tops.get(index).copied()
    }
}

/// The space kept below a feed that ends at `bottom`, so that the row at `anchor_top` can stand at
/// the top of the view.
pub(crate) fn spacer(viewport: f32, bottom: f32, anchor_top: f32) -> f32 {
    (viewport - PADDING - (bottom - (anchor_top - PADDING))).max(0.0)
}

/// How far the page keys scroll: a view less a line.
pub(crate) fn page_step(viewport: f32) -> f32 {
    (viewport - 40.0).max(40.0)
}

/// Where a feed stands between frames.
#[derive(Clone, Debug, Default)]
pub(crate) struct Feed {
    /// The scroll offset handed to the scroll area.
    pub(crate) offset: f32,
    /// Keeps the end in view.
    pub(crate) following: bool,
    /// The row held at the top of the view.
    pub(crate) anchor: Option<String>,
    /// The first message in view and its top's distance below the view's top.
    pub(crate) place: Option<(String, f32)>,
    pub(crate) viewport: f32,
    pub(crate) content: f32,
}

/// What a frame's scroll area told of the reader (see [`Feed::measure`]).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Scrolled {
    /// The furthest offset now.
    pub(crate) limit: f32,
    /// The view stands at the end.
    pub(crate) at_end: bool,
    /// The reader scrolled.
    pub(crate) by_reader: bool,
    /// The view stands where the feed put it.
    pub(crate) still: bool,
    /// The content ended above the offset it was drawn at (it got shorter, as text that wraps
    /// into fewer lines when the feed widens), so the scroll area pulled the view back to the
    /// end: this frame was drawn past it.
    pub(crate) clamped: bool,
}

impl Feed {
    /// The furthest offset of last frame's content.
    pub(crate) fn limit(&self) -> f32 {
        (self.content - self.viewport).max(0.0)
    }

    /// Where the view starts, from the tops the rows are taken for: at the anchor's row, the end
    /// it follows, the reader's place, else where it stood.
    pub(crate) fn start(
        &self,
        anchor_top: Option<f32>,
        end: f32,
        top_of: &dyn Fn(&str) -> Option<f32>,
    ) -> f32 {
        self.target(anchor_top, end, true, top_of)
            .unwrap_or(self.offset)
    }

    /// Where the view settles, from the tops the rows measured: at the anchor's row, the end it
    /// follows, or, while the reader is `still`, the reader's place.
    pub(crate) fn target(
        &self,
        anchor_top: Option<f32>,
        end: f32,
        still: bool,
        top_of: &dyn Fn(&str) -> Option<f32>,
    ) -> Option<f32> {
        if let Some(top) = anchor_top {
            return Some(top - PADDING);
        }
        if self.following {
            return Some(end);
        }
        let (key, delta) = self.place.as_ref().filter(|_| still)?;
        top_of(key).map(|top| top - delta)
    }

    /// Takes in what a scroll area handed the offset `used` measured: the offset it stands `at`,
    /// its `content` and `viewport`. Within `tolerance` of the end counts as there.
    pub(crate) fn measure(
        &mut self,
        (used, at): (f32, f32),
        (content, viewport): (f32, f32),
        tolerance: f32,
    ) -> Scrolled {
        let previous = self.limit();
        self.content = content;
        self.viewport = viewport;
        let limit = self.limit();
        let still = (at - used).abs() < 1.0;
        // An offset past last frame's end is clamped to it before the content grows.
        let clamped = used > at && at >= previous.min(limit) - 0.5;
        Scrolled {
            limit,
            at_end: at >= limit - tolerance,
            by_reader: !still && !clamped,
            still,
            clamped,
        }
    }

    /// Keeps the reader's place: the first of the `rows` that ends below `edge`, against the
    /// view's top at `offset`. A row without a key is no place.
    pub(crate) fn keep_place<'k>(
        &mut self,
        rows: impl Iterator<Item = (Option<&'k str>, Option<Span>)>,
        offset: f32,
        edge: f32,
    ) {
        self.place = rows
            .filter_map(|(key, span)| Some((key?, span?)))
            .find(|(_, (top, height))| top + height > edge)
            .map(|(key, (top, _))| (key.to_owned(), top - offset));
    }
}

/// Where a view standing `at` moves to for `target`, none when it is there.
pub(crate) fn settle(target: Option<f32>, at: f32, limit: f32) -> Option<f32> {
    let target = target?.clamp(0.0, limit);
    ((target - at).abs() > 0.5).then_some(target)
}

/// The layout passes a feed may need in one frame: when its room changes, the first pass places
/// bubbles by their new widths, the second settles the scroll position against the rows it
/// measured, and the third draws them there. egui allows two by default, which shows the second
/// pass's unsettled picture for a frame (a bounce while a side panel is resized); a feed raises
/// the context's limit to this, never lowering a host's higher one.
pub(crate) const SETTLING_PASSES: usize = 3;

/// Lets a frame run [`SETTLING_PASSES`] layout passes.
pub(crate) fn allow_settling_passes(ctx: &egui::Context) {
    if ctx.options(|options| options.max_passes.get()) < SETTLING_PASSES {
        ctx.options_mut(|options| {
            options.max_passes = std::num::NonZeroUsize::MIN.saturating_add(SETTLING_PASSES - 1);
        });
    }
}

/// Lays the pass out again when it was drawn at an offset the scroll area then `clamped` to the
/// content's new end, so a feed that got shorter (a widened feed whose text wraps into fewer
/// lines) is never shown past its end for a frame and then jumps back.
pub(crate) fn redraw_clamped(ctx: &egui::Context, scrolled: Scrolled, reason: &'static str) {
    if scrolled.clamped {
        ctx.request_discard(reason);
        ctx.request_repaint();
    }
}

/// Shows `button` over the feed at `log`, centred 12 px inside its top or bottom edge; tells
/// whether it was pressed.
pub(crate) fn jump_button(ui: &mut Ui, log: Rect, at_top: bool, id: Id, button: Button) -> bool {
    let height = Theme::of(ui).tokens.control_height_sm;
    let y = if at_top {
        log.min.y + 12.0
    } else {
        log.max.y - 12.0 - height
    };
    let rect = Rect::from_min_size(pos2(log.min.x, y), vec2(log.width(), height));
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::Center)),
    );
    let button = button.variant(Variant::Outline).size(Size::Sm);
    // The feed runs under the button, whose own fill is a tint at most.
    let ground = child.painter().add(egui::Shape::Noop);
    let response = child.push_id(id, |ui| ui.add(button)).inner;
    let theme = Theme::of(ui);
    let corner = rusty_theme::radius(theme.tokens.radius);
    child.painter().set(
        ground,
        egui::Shape::rect_filled(response.rect, corner, theme.surface()),
    );
    response.clicked()
}
