//! Rows and tabs that move by a drag of their handle or by Alt with an arrow.

use egui::{FocusDirection, Key, Modifiers, Rect, Response, Stroke, Ui};
use rusty_theme::Theme;

/// Takes the arrow `back` or `forward` pressed with Alt alone, which moves the focused item: `true`
/// for forward. The arrow then moves no focus.
pub(crate) fn alt_step(ui: &Ui, back: Key, forward: Key) -> Option<bool> {
    let step = ui.input_mut(|input| {
        let held = input.modifiers;
        if !held.alt || held.shift || held.command || held.ctrl {
            None
        } else if input.consume_key(Modifiers::ALT, back) {
            Some(false)
        } else if input.consume_key(Modifiers::ALT, forward) {
            Some(true)
        } else {
            None
        }
    });
    if step.is_some() {
        ui.memory_mut(|memory| memory.move_focus(FocusDirection::None));
    }
    step
}

/// The row dragged by its handle, by its key.
#[derive(Clone, Debug, Default)]
pub(crate) struct RowDrag {
    row: Option<String>,
    /// The row let go of this pass, to drop where the pointer is.
    dropped: Option<String>,
}

impl RowDrag {
    /// Starts and stops the drag of the row `key` from its `handle`.
    pub fn follow(&mut self, handle: &Response, key: &str) {
        if handle.drag_started() {
            self.row = Some(key.to_owned());
        }
        if handle.drag_stopped() {
            let row = self.row.take();
            self.dropped = row.filter(|_| super::drag_dropped(handle));
        }
    }

    /// Whether the row `key` is being dragged.
    pub fn is(&self, key: &str) -> bool {
        self.row.as_deref() == Some(key)
    }

    /// Lets go of a dragged row that `keeps` refuses.
    pub fn retain(&mut self, keeps: impl FnOnce(&String) -> bool) {
        self.row = self.row.take().filter(keeps);
    }

    /// The row on its way, and whether it was let go of this pass.
    pub fn moving(&mut self) -> Option<(String, bool)> {
        let dropped = self.dropped.take().map(|key| (key, true));
        dropped.or_else(|| self.row.clone().map(|key| (key, false)))
    }
}

/// The place among `rows` of the one the pointer is level with.
pub(crate) fn row_under_pointer(ui: &Ui, mut rows: impl Iterator<Item = Rect>) -> Option<usize> {
    let pointer = super::layer::interact_pos(ui)?;
    rows.position(|rect| rect.y_range().contains(pointer.y))
}

/// Marks where a dragged row lands: a line in the accent, `width` thick and `inset` inside the row
/// `rect`, at its bottom when `after`.
pub(crate) fn drop_line(ui: &Ui, rect: Rect, after: bool, (width, inset): (f32, f32)) {
    let y = if after {
        rect.max.y - inset
    } else {
        rect.min.y + inset
    };
    let stroke = Stroke::new(width, Theme::of(ui).accent());
    ui.painter().hline(rect.x_range(), y, stroke);
}
