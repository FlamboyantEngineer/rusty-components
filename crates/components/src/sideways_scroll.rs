//! Sideways scrolling of content wider than its box, shared by the code block, the math preview,
//! the text diff and the merge view.

use egui::{Id, Key, Modifiers, Response, Ui};

/// Scrolls overflowing content sideways (RC-CODE-BLOCK-1.3, RC-MATH-PREVIEW-1.1): the arrows,
/// Home and End while `scroller` has focus, a drag, and the wheel over it. Answers the offset,
/// kept in temp memory under `scroll_id`.
pub(crate) fn scroll_sideways(ui: &Ui, scroller: &Response, scroll_id: Id, max_offset: f32) -> f32 {
    let mut offset: f32 = ui.data(|data| data.get_temp(scroll_id)).unwrap_or(0.0);
    if scroller.has_focus() {
        let step = ui.input_mut(|input| {
            let mut step = 0.0;
            if input.consume_key(Modifiers::NONE, Key::ArrowRight) {
                step += 40.0;
            }
            if input.consume_key(Modifiers::NONE, Key::ArrowLeft) {
                step -= 40.0;
            }
            if input.consume_key(Modifiers::NONE, Key::Home) {
                step = -f32::INFINITY;
            }
            if input.consume_key(Modifiers::NONE, Key::End) {
                step = f32::INFINITY;
            }
            step
        });
        offset += step;
    }
    // A finger that goes down the content scrolls the page.
    let room = [max_offset > 0.0, false];
    if let Some(drag) = crate::finger::drag(ui, scroller, room) {
        offset -= drag.x;
    }
    if scroller.hovered() {
        let delta = ui.input(|input| input.smooth_scroll_delta);
        let sideways = if delta.x.abs() > 0.0 {
            delta.x
        } else if ui.input(|input| input.modifiers.shift) {
            delta.y
        } else {
            0.0
        };
        offset -= sideways;
    }
    offset = offset.clamp(0.0, max_offset);
    ui.data_mut(|data| data.insert_temp(scroll_id, offset));
    offset
}
