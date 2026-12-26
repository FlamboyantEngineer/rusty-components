//! Sideways scrolling of content wider than its box, shared by the code block, the math preview,
//! the text diff, the merge view and Markdown.

use crate::common::memory;
#[cfg(feature = "conversation")]
use crate::common::reveal::RevealingScroll as _;

use egui::{FocusDirection, Id, Key, Modifiers, Response, Ui};

/// Leaves the focus where it is for the arrow that just scrolled: egui read it before the pass and
/// would move the focus with it too (RC-FOCUS-1.7).
pub(crate) fn keep_focus(ui: &Ui) {
    ui.memory_mut(|memory| memory.move_focus(FocusDirection::None));
}

/// How far the arrows, Home and End pressed this pass scroll a focused scroller, which keeps its
/// focus.
fn key_step(ui: &Ui) -> f32 {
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
    if step != 0.0 {
        keep_focus(ui);
    }
    step
}

/// Where a [`scroll_area`] stood when it was last drawn, and how far it scrolls.
#[cfg(feature = "conversation")]
#[derive(Clone, Copy, Default, PartialEq)]
struct Reach {
    offset: f32,
    most: f32,
}

/// `content` in a sideways scroll area that joins the tab order, before what it holds, while it is
/// wider than its box, and then scrolls by key too (RC-MARKDOWN-2.4, 2.5). Answers what `content`
/// does, and the focusable box while there is one, which the caller names.
#[cfg(feature = "conversation")]
pub(crate) fn scroll_area<R>(
    ui: &mut Ui,
    key: Id,
    content: impl FnOnce(&mut Ui) -> R,
) -> (R, Option<Response>) {
    let id = key.with("scroller");
    let known: Reach = memory::load(ui.ctx(), id).unwrap_or_default();
    let mut area = egui::ScrollArea::horizontal()
        .id_salt(key)
        .auto_shrink([false, true]);
    let focusable = known.most > 0.5;
    if focusable {
        // Its place in the tab order; its size shows once it is drawn.
        let start = egui::Rect::from_min_size(ui.cursor().min, egui::Vec2::ZERO);
        let scroller = ui.interact(start, id, egui::Sense::FOCUSABLE);
        let step = if scroller.has_focus() {
            key_step(ui)
        } else {
            0.0
        };
        if step != 0.0 {
            area = area.horizontal_scroll_offset((known.offset + step).clamp(0.0, known.most));
        }
    }
    let shown = area.show_revealing(ui, content);
    let reach = Reach {
        offset: shown.state.clamped_offset().x,
        most: (shown.content_size.x - shown.inner_rect.width()).max(0.0),
    };
    if memory::store_if_changed(ui.ctx(), id, reach) && focusable != (reach.most > 0.5) {
        ui.ctx().request_repaint();
    }
    let scroller = focusable.then(|| ui.interact(shown.inner_rect, id, egui::Sense::FOCUSABLE));
    (shown.inner, scroller)
}

/// Scrolls overflowing content sideways (RC-CODE-BLOCK-1.3, RC-MATH-PREVIEW-1.1): the arrows,
/// Home and End while `scroller` has focus, a drag, and the wheel over it. Answers the offset,
/// kept in temp memory under `scroll_id`.
#[cfg(any(feature = "code", feature = "compare", feature = "math"))]
pub(crate) fn scroll_sideways(ui: &Ui, scroller: &Response, scroll_id: Id, max_offset: f32) -> f32 {
    let mut offset: f32 = memory::load(ui.ctx(), scroll_id).unwrap_or(0.0);
    if scroller.has_focus() {
        offset += key_step(ui);
    }
    // A finger that goes down the content scrolls the page.
    let room = [max_offset > 0.0, false];
    let dragged = crate::common::drag::primary(scroller.clone());
    if let Some(drag) = crate::finger::drag(ui, &dragged, room) {
        offset -= drag.x;
    }
    if scroller.hovered() {
        let delta = ui.input(|input| input.smooth_scroll_delta);
        // The axis of the wheel that scrolls sideways: down, too, while Shift is held.
        let axis = if delta.x.abs() > 0.0 {
            Some(0)
        } else if ui.input(|input| input.modifiers.shift) {
            Some(1)
        } else {
            None
        };
        if let Some(axis) = axis {
            // The content scrolls to its edge first; the page around it gets what is left.
            let before = offset.clamp(0.0, max_offset);
            offset = (before - delta[axis]).clamp(0.0, max_offset);
            let used = before - offset;
            ui.input_mut(|input| input.smooth_scroll_delta[axis] -= used);
        }
    }
    offset = offset.clamp(0.0, max_offset);
    memory::store(ui.ctx(), scroll_id, offset);
    offset
}
