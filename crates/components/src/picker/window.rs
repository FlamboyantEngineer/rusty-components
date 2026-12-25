//! The rows near the view of a long list, with room for the others (RC-SELECT-FIELD-3.7,
//! RC-COMPLETION-LIST-1.7).

use egui::{Id, Rangef, Response, Sense, Ui, Vec2, style::ScrollAnimation, vec2};

use crate::common::memory;

/// The heights of a long list's rows, each guessed until the row has been drawn, kept while the
/// list is open.
#[derive(Clone, Default)]
struct Heights {
    /// The rows and the width they belong to.
    key: u64,
    each: Vec<f32>,
    /// The highlighted row still goes into view: rows above it have not been measured yet.
    reveal: bool,
    /// The last frame asked for the scroll, which this frame draws only in part.
    asked: bool,
}

/// A window on the rows of a list that scrolls.
pub(crate) struct RowWindow {
    /// Where the rows' heights are kept.
    pub id: Id,
    /// Tells the rows, at their width, from others.
    pub key: u64,
    /// The gap between two rows.
    pub gap: f32,
    /// How tall the list gets: rows this far from the view are drawn too.
    pub reach: f32,
    /// The highlighted row, which is always drawn.
    pub at: Option<usize>,
    /// Scrolls the highlighted row into view.
    pub scroll: bool,
}

impl RowWindow {
    /// Draws the rows within a list's height of the view and the highlighted one, with room for
    /// the others. `guess` gives every row's usual height, once for a `key`; `draw` draws the row
    /// of an index, in order, and answers the response of one that can be highlighted.
    pub(crate) fn show(
        &self,
        ui: &mut Ui,
        guess: &dyn Fn(&Ui) -> Vec<f32>,
        draw: &mut dyn FnMut(&mut Ui, usize) -> Option<Response>,
    ) {
        let mut heights = memory::recall_drawn(ui.ctx(), self.id)
            .filter(|kept: &Heights| kept.key == self.key)
            .unwrap_or_else(|| Heights {
                key: self.key,
                each: guess(ui),
                ..Heights::default()
            });
        let view = ui.clip_rect();
        let near = view
            .expand2(vec2(0.0, view.height().min(self.reach)))
            .y_range();
        // The reader's own scrolling ends the reveal.
        let scrolls =
            ui.input(|input| input.smooth_scroll_delta != Vec2::ZERO || input.pointer.any_down());
        let reveal = self.scroll || heights.reveal && !scrolls;
        let mut is_measured = true;
        let mut is_in_view = true;
        let asked = std::mem::take(&mut heights.asked);
        let mut skipped = 0.0;
        for (index, height) in heights.each.iter_mut().enumerate() {
            let top = ui.cursor().top() + skipped;
            let is_highlighted = self.at == Some(index);
            if !is_highlighted && !near.intersects(Rangef::new(top, top + *height)) {
                skipped += *height + self.gap;
                continue;
            }
            self.leave_room(ui, &mut skipped);
            let top = ui.cursor().top();
            let response = draw(ui, index);
            let drawn = ui.cursor().top() - top - self.gap;
            if (drawn - *height).abs() > 0.5 {
                *height = drawn;
                is_measured = false;
            }
            if let Some(response) = response.filter(|_| is_highlighted && reveal) {
                is_in_view = response.rect.height() >= view.height()
                    || view.expand(0.5).y_range().contains(response.rect.top())
                        && view.expand(0.5).y_range().contains(response.rect.bottom());
                // egui draws a scroll area a frame behind its offset, so asking in every frame, or
                // while it glides, would add the same distance again and shoot past the row.
                if !is_in_view && !asked {
                    response.scroll_to_me_animation(None, ScrollAnimation::none());
                    heights.asked = true;
                }
            }
        }
        self.leave_room(ui, &mut skipped);
        heights.reveal = reveal && self.at.is_some() && !(is_measured && is_in_view);
        if !is_measured || heights.reveal {
            ui.ctx().request_repaint();
        }
        memory::keep_drawn(ui.ctx(), self.id, heights);
    }

    /// Leaves the room of the rows skipped so far.
    fn leave_room(&self, ui: &mut Ui, skipped: &mut f32) {
        if *skipped > 0.0 {
            // The gap after the room is the one after its last row.
            let size = vec2(ui.available_width(), *skipped - self.gap);
            ui.allocate_exact_size(size, Sense::hover());
            *skipped = 0.0;
        }
    }
}
